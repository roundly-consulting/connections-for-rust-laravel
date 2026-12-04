use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::grant_permissions::GrantPermissions;
use crate::error::Result;
use crate::models::Connection;

/// Grants the same permissions on many connectables (PHP `grantAll`), creating the connections
/// that are missing.
#[derive(Debug, Clone, Copy, Default)]
pub struct BulkGrant {
    grant: GrantPermissions,
}

impl BulkGrant {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Grants `permissions` from `connector` on each of `connectables`, in order.
    ///
    /// # Errors
    ///
    /// The first grant that fails (the ones before it stay).
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        let mut connections = Vec::with_capacity(connectables.len());
        for connectable in connectables {
            connections.push(self.grant.execute(connector, connectable, permissions.clone()).await?);
        }
        Ok(connections)
    }
}
