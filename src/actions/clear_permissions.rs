use laravel::db::Json;
use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::error::Result;
use crate::events::{self, ConnectionPermissionsChanged};
use crate::models::Connection;

/// Removes every permission from a pair's connection. Unlike [`SyncPermissions`] it never
/// creates one: clearing a pair without a live connection must not connect it.
///
/// [`SyncPermissions`]: super::SyncPermissions
#[derive(Debug, Clone, Copy, Default)]
pub struct ClearPermissions;

impl ClearPermissions {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Clears the pair's permissions; dispatches `ConnectionPermissionsChanged` when it had any.
    ///
    /// # Errors
    ///
    /// [`NotFound`](crate::ConnectionsError::NotFound) without a live connection, or a database
    /// failure.
    pub async fn execute(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let connection = support::transaction(async || {
            let mut connection = support::lock_live(connector, connectable)
                .await?
                .ok_or_else(|| support::not_found(connector, connectable))?;
            let previous = connection.granted().to_vec();
            update!(connection {
                permissions: Json(Vec::<String>::new())
            })
            .await?;
            // Forgotten before the event: its listeners run at commit, inside this call, and
            // must read the new set rather than the request's cached answer.
            support::invalidate(connector, connectable).await;
            if !previous.is_empty() {
                events::dispatch(ConnectionPermissionsChanged {
                    connection: connection.clone(),
                    previous,
                    current: Vec::new(),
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
