use laravel::db::Json;
use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::data::PermissionSet;
use crate::error::Result;
use crate::events::{self, ConnectionPermissionsChanged};
use crate::models::Connection;

/// Removes permissions from a pair's connection. Never creates one. The read-modify-write runs
/// in one transaction with the row locked, so a concurrent grant can't bring a revoked
/// permission back.
#[derive(Debug, Clone, Copy, Default)]
pub struct RevokePermissions;

impl RevokePermissions {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Revokes `permissions`; dispatches `ConnectionPermissionsChanged` when the set changed.
    ///
    /// # Errors
    ///
    /// [`NotFound`](crate::ConnectionsError::NotFound) without a live connection, or a database
    /// failure.
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        let connection = support::transaction(async || {
            let mut connection = support::lock_live(connector, connectable)
                .await?
                .ok_or_else(|| support::not_found(connector, connectable))?;
            let previous = connection.granted().to_vec();
            let next = PermissionSet::new(previous.iter().cloned())
                .without(&permissions)
                .into_vec();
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
