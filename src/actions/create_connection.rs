use laravel::db::Json;
use laravel::model::{create, update};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Map, Value};

use super::support;
use crate::data::{ConnectionData, PermissionSet};
use crate::error::{ConnectionsError, Result};
use crate::events::{self, ConnectionCreated, ConnectionInvited, ConnectionRestored, ConnectionUpdated};
use crate::models::Connection;
use crate::time;

/// Creates a connection between two models, or updates the pair's existing one.
///
/// - **New pair**: every value the caller leaves out takes its configured default
///   (`CONNECTIONS_DEFAULT_PERMISSIONS`, `CONNECTIONS_EXPIRY_DEFAULT`, `CONNECTIONS_DEFAULT_STATUS`).
/// - **Live row**: only what the caller supplies changes. Meta is merged unless
///   [`replace_meta`](ConnectionData::replace_meta); permissions are replaced unless
///   [`merge_permissions`](ConnectionData::merge_permissions). A status must pass
///   [`can_transition_to`](crate::ConnectionStatus::can_transition_to), and a block is never
///   lifted here: only accept may.
/// - **Trashed row** (it still holds the pair's unique index): revived as a fresh connection with
///   the new-pair rules, except a blocked row, which is restored still blocked.
///
/// A racing writer that creates the pair first gets this write applied to its row, under the
/// same rules.
#[derive(Debug, Clone, Copy, Default)]
pub struct CreateConnection;

enum Written {
    Created(Connection),
    Updated(Connection),
    Restored(Connection),
}

impl CreateConnection {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Connects `connector` to `connectable` with `data`; dispatches `ConnectionCreated` (and
    /// `ConnectionInvited` for a pending one), `ConnectionUpdated` or `ConnectionRestored`.
    ///
    /// # Errors
    ///
    /// [`ConnectionsError::InvalidTransition`] / [`ConnectionsError::Blocked`] for a refused
    /// status, [`ConnectionsError::UnsupportedKey`] for a non-integer key, or a database failure.
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        data: ConnectionData,
    ) -> Result<Connection> {
        let connector_id = support::key(connector)?;
        let connectable_id = support::key(connectable)?;
        let written = support::transaction(async || {
            if let Some(existing) = support::lock_existing(connector, connectable).await? {
                return apply_to(existing, &data).await;
            }
            let fresh = Fresh::of(&data)?;
            let created = laravel::db::transaction(async |_tx| {
                create!(Connection {
                    connector_type: connector.kind.as_str(),
                    connector_id: connector_id,
                    connectable_type: connectable.kind.as_str(),
                    connectable_id: connectable_id,
                    permissions: Json(fresh.permissions.clone()),
                    status: fresh.status,
                    meta: fresh.meta.clone().map(Value::Object),
                    expires_at: fresh.expires_at,
                })
                .await
            })
            .await;
            match created.map_err(ConnectionsError::lift) {
                Ok(connection) => Ok(Written::Created(connection)),
                Err(error) if error.is_unique_violation() => {
                    // A concurrent writer created the pair between the probe and the insert:
                    // apply this write to its row.
                    let existing = support::find_any_for_update(connector, connectable)
                        .await?
                        .ok_or(error)?;
                    apply_to(existing, &data).await
                }
                Err(error) => Err(error),
            }
        })
        .await;
        // Forgotten on failure too: a listener that fails after the commit leaves the write
        // saved, and the request must not keep reading the old row.
        support::invalidate(connector, connectable).await;
        let written = written?;
        Ok(match written {
            Written::Created(connection) => {
                events::dispatch(ConnectionCreated {
                    connection: connection.clone(),
                })
                .await?;
                if connection.is_pending() {
                    events::dispatch(ConnectionInvited {
                        connection: connection.clone(),
                    })
                    .await?;
                }
                connection
            }
            Written::Updated(connection) => {
                events::dispatch(ConnectionUpdated {
                    connection: connection.clone(),
                })
                .await?;
                connection
            }
            Written::Restored(connection) => {
                events::dispatch(ConnectionRestored {
                    connection: connection.clone(),
                })
                .await?;
                connection
            }
        })
    }
}

/// A new connection's values: what the caller supplied, the configured defaults for the rest.
struct Fresh {
    permissions: Vec<String>,
    expires_at: Option<laravel::time::Timestamp>,
    status: crate::ConnectionStatus,
    meta: Option<Map<String, Value>>,
}

impl Fresh {
    fn of(data: &ConnectionData) -> Result<Self> {
        let config = support::config()?;
        Ok(Self {
            permissions: support::resolve_permissions(data.permissions.as_ref(), &config),
            expires_at: support::resolve_expiry(data.expires_at, &config),
            status: data.status.unwrap_or(config.default_status),
            meta: data.meta.clone(),
        })
    }
}

async fn apply_to(mut connection: Connection, data: &ConnectionData) -> Result<Written> {
    if !connection.is_trashed() {
        write_supplied(&mut connection, data, data.merge_permissions, false).await?;
        return Ok(Written::Updated(connection));
    }
    if connection.is_blocked() {
        // A block outlives a disconnect or prune: the row comes back still blocked rather than
        // handing the pair a fresh start.
        write_supplied(&mut connection, data, false, true).await?;
        return Ok(Written::Restored(connection));
    }
    let fresh = Fresh::of(data)?;
    update!(connection {
        permissions: Json(fresh.permissions),
        expires_at: fresh.expires_at,
        status: fresh.status,
        meta: fresh.meta.map(Value::Object),
        deleted_at: None,
        created_at: Some(time::now()),
    })
    .await?;
    Ok(Written::Created(connection))
}

/// Changes only what the caller supplied. Supplied permissions replace the stored set, or are
/// added to it with `merge`; `restore` brings a trashed row back.
async fn write_supplied(connection: &mut Connection, data: &ConnectionData, merge: bool, restore: bool) -> Result<()> {
    let mut status = connection.status;
    if let Some(target) = data.status {
        support::guard_connect_transition(connection.status, target)?;
        status = target;
    }
    let permissions = match &data.permissions {
        Some(supplied) if merge => PermissionSet::new(connection.granted().iter().cloned())
            .with(supplied.iter().cloned())
            .into_vec(),
        Some(supplied) => PermissionSet::new(supplied.iter().cloned()).into_vec(),
        None => connection.granted().to_vec(),
    };
    let expires_at = data.expires_at.map(time::second).or(connection.expires_at);
    let meta = resolve_meta(connection.meta.clone(), data.meta.clone(), data.replace_meta);
    let deleted_at = if restore { None } else { connection.deleted_at };
    update!(connection {
        status: status,
        permissions: Json(permissions),
        expires_at: expires_at,
        meta: meta,
        deleted_at: deleted_at,
    })
    .await?;
    Ok(())
}

/// The meta to store: the supplied meta shallow-merged over the stored one, or replacing it with
/// `replace`; no supplied meta keeps the stored one.
fn resolve_meta(current: Option<Value>, supplied: Option<Map<String, Value>>, replace: bool) -> Option<Value> {
    let Some(supplied) = supplied else {
        return current;
    };
    match current {
        Some(Value::Object(mut current)) if !replace => {
            current.extend(supplied);
            Some(Value::Object(current))
        }
        _ => Some(Value::Object(supplied)),
    }
}
