use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::disconnect_connection::DisconnectConnection;
use super::support;
use crate::error::Result;

/// Disconnects a connector from many connectables in one transaction, skipping any pair without
/// a live connection.
#[derive(Debug, Clone, Copy, Default)]
pub struct BulkDisconnect {
    disconnect: DisconnectConnection,
}

impl BulkDisconnect {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Disconnects `connector` from each of `connectables`.
    ///
    /// # Errors
    ///
    /// A non-integer key, or a database failure (nothing is kept then).
    pub async fn execute(&self, connector: &ModelRef, connectables: &[ModelRef]) -> Result<()> {
        let disconnect = self.disconnect;
        support::transaction(async || {
            for connectable in connectables {
                if support::find(connector, connectable).await?.is_some() {
                    disconnect.execute(connector, connectable).await?;
                }
            }
            Ok(())
        })
        .await
    }
}
