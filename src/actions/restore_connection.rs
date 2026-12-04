use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::create_connection::CreateConnection;
use super::support;
use crate::data::ConnectionData;
use crate::error::Result;
use crate::events::{self, ConnectionRestored};
use crate::models::Connection;

/// Restores the pair's trashed connection as it was, or connects afresh when nothing is trashed
/// (a live connection is then updated with nothing).
#[derive(Debug, Clone, Copy, Default)]
pub struct RestoreConnection {
    create: CreateConnection,
}

impl RestoreConnection {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Restores or connects the pair; dispatches `ConnectionRestored` (or the connect's events).
    ///
    /// # Errors
    ///
    /// A non-integer key, or a database failure.
    pub async fn execute(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let Some(mut trashed) = support::find_trashed(connector, connectable).await? else {
            return self.create.execute(connector, connectable, ConnectionData::new()).await;
        };
        let updated = update!(trashed { deleted_at: None }).await;
        support::invalidate(connector, connectable).await;
        updated?;
        events::dispatch(ConnectionRestored {
            connection: trashed.clone(),
        })
        .await?;
        Ok(trashed)
    }
}
