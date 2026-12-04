use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::error::Result;
use crate::models::Connection;

/// The pair's live connection in any status (PHP `find()`), read from the database.
#[derive(Debug, Clone, Copy, Default)]
pub struct FindConnection;

impl FindConnection {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The pair's connection, or `None` (none, or only a trashed one).
    ///
    /// # Errors
    ///
    /// A non-integer key, or a database failure.
    pub async fn execute(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
        support::find(connector, connectable).await
    }
}
