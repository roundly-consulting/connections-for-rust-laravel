use laravel::model::update;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::error::Result;
use crate::events::{self, ConnectionUpdated};
use crate::models::Connection;
use crate::time;

/// Sets (or, with `None`, clears) a connection's expiry.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExtendConnection;

impl ExtendConnection {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Sets the pair's expiry to `expires_at`; dispatches `ConnectionUpdated`.
    ///
    /// # Errors
    ///
    /// [`NotFound`](crate::ConnectionsError::NotFound) without a live connection, or a database
    /// failure.
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        expires_at: Option<Timestamp>,
    ) -> Result<Connection> {
        let mut connection = support::find_or_fail(connector, connectable).await?;
        let updated = update!(connection {
            expires_at: expires_at.map(time::second)
        })
        .await;
        support::invalidate(connector, connectable).await;
        updated?;
        events::dispatch(ConnectionUpdated {
            connection: connection.clone(),
        })
        .await?;
        Ok(connection)
    }
}
