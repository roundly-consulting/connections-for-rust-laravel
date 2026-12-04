use super::list_connections::builder;
use crate::data::ConnectionQuery;
use crate::error::Result;

/// Whether a [`ConnectionQuery`] selects any live connection (PHP `isConnectedTo`,
/// `isConnectedToAny`, `hasConnector`, `hasConnectorFromAny`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ConnectionsExist;

impl ConnectionsExist {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Whether `query` selects anything.
    ///
    /// # Errors
    ///
    /// A non-integer key, or a database failure.
    pub async fn execute(&self, query: &ConnectionQuery) -> Result<bool> {
        Ok(builder(query)?.exists().await?)
    }
}
