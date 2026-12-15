use laravel::db::Json;
use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::create_connection::CreateConnection;
use super::support;
use crate::data::{ConnectionData, PermissionSet};
use crate::error::Result;
use crate::events::{self, ConnectionPermissionsChanged};
use crate::models::Connection;

/// Replaces a pair's permissions with exactly the given set, creating the connection when absent.
/// Runs in one transaction with the row locked.
#[derive(Debug, Clone, Copy, Default)]
pub struct SyncPermissions {
    create: CreateConnection,
}

impl SyncPermissions {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Syncs the pair's permissions to `permissions`; dispatches `ConnectionPermissionsChanged`
    /// when the set changed (or the connect's events for a new connection).
    ///
    /// # Errors
    ///
    /// A non-integer key, a refused revival, or a database failure.
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        let create = self.create;
        let connection = support::transaction(async || {
            let next = PermissionSet::new(permissions.iter().cloned()).into_vec();
            let Some(mut connection) = support::lock_live(connector, connectable).await? else {
                let data = ConnectionData::new().permissions(next);
                return create.execute(connector, connectable, data).await;
            };
            let previous = connection.granted().to_vec();
            update!(connection {
                permissions: Json(next.clone())
            })
            .await?;
            // Forgotten before the event: its listeners run at commit, inside this call, and
            // must read the new set rather than the request's cached answer.
            support::invalidate(connector, connectable).await;
            if previous != next {
                events::dispatch(ConnectionPermissionsChanged {
                    connection: connection.clone(),
                    previous,
                    current: next,
                })
                .await?;
            }
            Ok(connection)
        })
        .await;
        // Forgotten on failure too: a listener that fails after the commit leaves the write
        // saved, and the request must not keep reading the old row.
        support::invalidate(connector, connectable).await;
        let connection = connection?;
        Ok(connection)
    }
}
