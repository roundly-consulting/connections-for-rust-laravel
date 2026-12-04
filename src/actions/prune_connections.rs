use laravel::model::update;

use crate::cache;
use crate::error::Result;
use crate::models::Connection;
use crate::time;

/// Trashes every expired connection. A mass write touches many pairs, so the whole request
/// cache is dropped rather than left serving pruned rows.
#[derive(Debug, Clone, Copy, Default)]
pub struct PruneConnections;

impl PruneConnections {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Trashes the live connections whose expiry is at or before now; how many it trashed.
    ///
    /// # Errors
    ///
    /// A database failure.
    pub async fn execute(&self) -> Result<u64> {
        let now = time::now();
        let pruned = update!(Connection::live().filter(Connection::expires_at.le(now)) {
            deleted_at: Some(now),
        })
        .await?;
        if pruned > 0 {
            cache::flush().await;
        }
        Ok(pruned)
    }
}
