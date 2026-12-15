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
        // Read under the row lock and written in the same transaction: of two concurrent calls,
        // the second sees the first's write and changes nothing (no second event).
        let written = support::transaction(async || {
            let Some(mut connection) = support::lock_live(connector, connectable).await? else {
                return Err(support::not_found(connector, connectable));
            };
            if connection.is_accepted() {
                return Ok((connection, false));
            }
            support::guard_transition(connection.status, ConnectionStatus::Accepted)?;
            update!(connection {
                status: ConnectionStatus::Accepted
            })
            .await?;
            Ok((connection, true))
        })
        .await;
        support::invalidate(connector, connectable).await;
        let (connection, changed) = written?;
        if changed {
            events::dispatch(ConnectionAccepted {
                connection: connection.clone(),
            })
            .await?;
        }
        Ok(connection)
    }
}
