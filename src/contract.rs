//! The package's API: what [`connections()`](crate::connections) resolves.

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{ConnectionData, ConnectionQuery, PermissionCheck, SyncResult, SyncTarget};
use crate::error::Result;
use crate::models::Connection;

/// Connections between host models: connect, invite, accept, block, disconnect, permissions,
/// expiry and reads. Models come in as [`ModelRef`]s (morph name + key); the
/// [`PendingConnection`](crate::PendingConnection) builder and the
/// [`HasConnections`](crate::HasConnections) trait wrap these calls.
#[async_trait]
pub trait ConnectionsApi: Send + Sync {
    /// Creates the pair's connection, or updates its existing one with what `data` supplies.
    async fn connect(&self, connector: &ModelRef, connectable: &ModelRef, data: ConnectionData) -> Result<Connection>;

    /// Connects the pair as pending: an invitation. Re-inviting a pending pair is fine; inviting
    /// over an accepted or blocked one fails.
    async fn invite(&self, connector: &ModelRef, connectable: &ModelRef, data: ConnectionData) -> Result<Connection>;

    /// Connects `connector` to each of `connectables` with `data`, in one transaction.
    async fn connect_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        data: ConnectionData,
    ) -> Result<Vec<Connection>>;

    /// Accepts the pair's connection (an invitation, or a block lifted).
    async fn accept(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection>;

    /// Blocks the pair's connection.
    async fn block(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection>;

    /// Disconnects (trashes) the pair's connection.
    async fn disconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<()>;

    /// Disconnects `connector` from each of `connectables` that it is connected to.
    async fn disconnect_many(&self, connector: &ModelRef, connectables: &[ModelRef]) -> Result<()>;

    /// Disconnects a connected pair (`None`), connects one that isn't (with `data`).
    async fn toggle(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        data: ConnectionData,
    ) -> Result<Option<Connection>>;

    /// Restores the pair's trashed connection, or connects afresh.
    async fn reconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection>;

    /// Sets (or clears) the pair's expiry.
    async fn extend(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        expires_at: Option<Timestamp>,
    ) -> Result<Connection>;

    /// Adds permissions to the pair's connection, creating it when absent.
    async fn grant(&self, connector: &ModelRef, connectable: &ModelRef, permissions: Vec<String>)
    -> Result<Connection>;

    /// Removes permissions from the pair's connection.
    async fn revoke(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection>;

    /// Replaces the pair's permissions, creating the connection when absent.
    async fn sync_permissions(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection>;

    /// Removes every permission from the pair's connection; never creates one.
    async fn clear_permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection>;

    /// Grants `permissions` on each of `connectables`.
    async fn grant_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>>;

    /// Revokes `permissions` on each of `connectables` that has a connection.
    async fn revoke_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>>;

    /// Reconciles `connector`'s connections to exactly `targets`.
    async fn sync(&self, connector: &ModelRef, targets: Vec<SyncTarget>) -> Result<SyncResult>;

    /// The pair's live connection in any status.
    async fn find(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>>;

    /// The permissions stored on the pair's connection (empty without one).
    async fn permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Vec<String>>;

    /// Whether the pair's connection grants `check`'s permissions.
    async fn check(&self, connector: &ModelRef, connectable: &ModelRef, check: PermissionCheck) -> Result<bool>;

    /// The live connections `query` selects, oldest first.
    async fn list(&self, query: ConnectionQuery) -> Result<Vec<Connection>>;

    /// Whether `query` selects any live connection.
    async fn exists(&self, query: ConnectionQuery) -> Result<bool>;

    /// Every live connection expiring within `days` days (PHP `Connections::expiring`).
    async fn expiring(&self, days: u32) -> Result<Vec<Connection>>;

    /// Trashes every expired connection; how many.
    async fn prune(&self) -> Result<u64>;

    /// Dispatches `ConnectionExpiring` for each connection expiring within `days` days; how many.
    async fn notify_expiring(&self, days: u32) -> Result<u64>;

    /// `Some(true)` when `user`'s connection to `target` grants `ability`, else `None` (the PHP
    /// Gate hook, for a host policy to call).
    async fn authorize(&self, user: &ModelRef, ability: &str, target: &ModelRef) -> Result<Option<bool>>;

    /// Forgets every connection cached for this request, command or job.
    async fn flush_cache(&self) {
        crate::cache::flush().await;
    }
}
