use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::error::Result;
use crate::events::{self, ConnectionBlocked};
use crate::models::Connection;
use crate::status::ConnectionStatus;

/// Blocks a connection, from any status.
/// A no-op without an event when it is already blocked.
#[derive(Debug, Clone, Copy, Default)]
pub struct BlockConnection;

impl BlockConnection {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Blocks the pair's connection; dispatches `ConnectionBlocked`.
    ///
    /// # Errors
    ///
    /// [`NotFound`](crate::ConnectionsError::NotFound) without a live connection, or a database
    /// failure.
    pub async fn execute(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let mut connection = support::find_or_fail(connector, connectable).await?;
        if connection.is_blocked() {
            return Ok(connection);
        }
        support::guard_transition(connection.status, ConnectionStatus::Blocked)?;
        let updated = update!(connection {
            status: ConnectionStatus::Blocked
        })
        .await;
        support::invalidate(connector, connectable).await;
        updated?;
        events::dispatch(ConnectionBlocked {
            connection: connection.clone(),
        })
        .await?;
        Ok(connection)
    }
}
