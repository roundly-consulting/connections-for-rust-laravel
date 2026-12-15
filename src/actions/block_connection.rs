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
        // Read under the row lock and written in the same transaction: of two concurrent calls,
        // the second sees the first's write and changes nothing (no second event).
        let written = support::transaction(async || {
            let Some(mut connection) = support::lock_live(connector, connectable).await? else {
                return Err(support::not_found(connector, connectable));
            };
            if connection.is_blocked() {
                return Ok((connection, false));
            }
            support::guard_transition(connection.status, ConnectionStatus::Blocked)?;
            update!(connection {
                status: ConnectionStatus::Blocked
            })
            .await?;
            Ok((connection, true))
        })
        .await;
        support::invalidate(connector, connectable).await;
        let (connection, changed) = written?;
        if changed {
            events::dispatch(ConnectionBlocked {
                connection: connection.clone(),
            })
            .await?;
        }
        Ok(connection)
    }
}
