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
        let mut connection = support::find_or_fail(connector, connectable).await?;
        let updated = update!(connection {
            deleted_at: Some(time::now())
        })
        .await;
        support::invalidate(connector, connectable).await;
        updated?;
        events::dispatch(ConnectionRemoved { connection }).await?;
        Ok(())
    }
}
