use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::error::Result;
use crate::events::{self, ConnectionRemoved};
use crate::time;

/// Disconnects a pair: trashes its connection, which keeps holding the pair's unique index (a
/// later connect revives it, a blocked one still blocked).
#[derive(Debug, Clone, Copy, Default)]
pub struct DisconnectConnection;

impl DisconnectConnection {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Trashes the pair's connection; dispatches `ConnectionRemoved`.
    ///
    /// # Errors
    ///
    /// [`NotFound`](crate::ConnectionsError::NotFound) without a live connection, or a database
    /// failure.
    pub async fn execute(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<()> {
        // Read under the row lock and trashed in the same transaction: of two concurrent calls,
        // the second finds nothing to remove (no second event).
        let trashed = support::transaction(async || {
            let Some(mut connection) = support::lock_live(connector, connectable).await? else {
                return Err(support::not_found(connector, connectable));
            };
            update!(connection {
                deleted_at: Some(time::now())
            })
            .await?;
            Ok(connection)
        })
        .await;
        support::invalidate(connector, connectable).await;
        let connection = trashed?;
        events::dispatch(ConnectionRemoved { connection }).await?;
        Ok(())
    }
}
