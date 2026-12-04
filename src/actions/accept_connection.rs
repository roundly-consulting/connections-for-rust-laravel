use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::error::Result;
use crate::events::{self, ConnectionAccepted};
use crate::models::Connection;
use crate::status::ConnectionStatus;

/// Accepts a connection: an invitation (pending), or a block lifted (the one explicit unblock).
/// A no-op without an event when it is already accepted.
#[derive(Debug, Clone, Copy, Default)]
pub struct AcceptConnection;

impl AcceptConnection {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Accepts the pair's connection; dispatches `ConnectionAccepted`.
    ///
    /// # Errors
    ///
    /// [`NotFound`](crate::ConnectionsError::NotFound) without a live connection, or a database
    /// failure.
    pub async fn execute(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let mut connection = support::find_or_fail(connector, connectable).await?;
        if connection.is_accepted() {
            return Ok(connection);
        }
        support::guard_transition(connection.status, ConnectionStatus::Accepted)?;
        let updated = update!(connection {
            status: ConnectionStatus::Accepted
        })
        .await;
        support::invalidate(connector, connectable).await;
        updated?;
        events::dispatch(ConnectionAccepted {
            connection: connection.clone(),
        })
        .await?;
        Ok(connection)
    }
}
