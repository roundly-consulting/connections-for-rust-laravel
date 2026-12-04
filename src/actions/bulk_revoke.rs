use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::revoke_permissions::RevokePermissions;
use super::support;
use crate::error::Result;
use crate::models::Connection;

/// Revokes the same permissions on many connectables (PHP `revokeAll`): every pair with a live
/// connection in any status (pending, blocked and expired included, so a revoked permission
/// can't come back on accept or extend). Pairs without one are skipped.
#[derive(Debug, Clone, Copy, Default)]
pub struct BulkRevoke {
    revoke: RevokePermissions,
}

impl BulkRevoke {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Revokes `permissions` from `connector` on each of `connectables` that has a connection.
    ///
    /// # Errors
    ///
    /// The first revoke that fails (the ones before it stay).
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        let mut connections = Vec::with_capacity(connectables.len());
        for connectable in connectables {
            if support::find(connector, connectable).await?.is_none() {
                continue;
            }
            connections.push(self.revoke.execute(connector, connectable, permissions.clone()).await?);
        }
        Ok(connections)
    }
}
