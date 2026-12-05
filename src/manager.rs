//! The contract's implementation: one action per method.

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use package_toolkit_for_rust_laravel::{app, async_trait};

use crate::actions::{
    AcceptConnection, AuthorizeThroughConnection, BlockConnection, BulkConnect, BulkDisconnect, BulkGrant, BulkRevoke,
    CheckPermissions, ClearPermissions, ConnectionsExist, CreateConnection, DisconnectConnection, ExtendConnection,
    FindConnection, GrantPermissions, ListConnections, NotifyExpiringConnections, PruneConnections, RestoreConnection,
    RevokePermissions, SyncConnections, SyncPermissions, ToggleConnection,
};
use crate::contract::ConnectionsApi;
use crate::data::{ConnectionData, ConnectionQuery, PermissionCheck, SyncResult, SyncTarget};
use crate::error::Result;
use crate::models::Connection;
use crate::status::ConnectionStatus;

/// The package's API: thin methods that run an action each.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConnectionsManager;

#[async_trait]
impl ConnectionsApi for ConnectionsManager {
    async fn connect(&self, connector: &ModelRef, connectable: &ModelRef, data: ConnectionData) -> Result<Connection> {
        running()?;
        CreateConnection::new().execute(connector, connectable, data).await
    }

    async fn invite(&self, connector: &ModelRef, connectable: &ModelRef, data: ConnectionData) -> Result<Connection> {
        running()?;
        CreateConnection::new()
            .execute(connector, connectable, data.status(ConnectionStatus::Pending))
            .await
    }

    async fn connect_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        data: ConnectionData,
    ) -> Result<Vec<Connection>> {
        running()?;
        BulkConnect::new().execute(connector, connectables, data).await
    }

    async fn accept(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        running()?;
        AcceptConnection::new().execute(connector, connectable).await
    }

    async fn block(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        running()?;
        BlockConnection::new().execute(connector, connectable).await
    }

    async fn disconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<()> {
        running()?;
        DisconnectConnection::new().execute(connector, connectable).await
    }

    async fn disconnect_many(&self, connector: &ModelRef, connectables: &[ModelRef]) -> Result<()> {
        running()?;
        BulkDisconnect::new().execute(connector, connectables).await
    }

    async fn toggle(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        data: ConnectionData,
    ) -> Result<Option<Connection>> {
        running()?;
        ToggleConnection::new().execute(connector, connectable, data).await
    }

    async fn reconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        running()?;
        RestoreConnection::new().execute(connector, connectable).await
    }

    async fn extend(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        expires_at: Option<Timestamp>,
    ) -> Result<Connection> {
        running()?;
        ExtendConnection::new()
            .execute(connector, connectable, expires_at)
            .await
    }

    async fn grant(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        running()?;
        GrantPermissions::new()
            .execute(connector, connectable, permissions)
            .await
    }

    async fn revoke(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        running()?;
        RevokePermissions::new()
            .execute(connector, connectable, permissions)
            .await
    }

    async fn sync_permissions(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        running()?;
        SyncPermissions::new()
            .execute(connector, connectable, permissions)
            .await
    }

    async fn clear_permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        running()?;
        ClearPermissions::new().execute(connector, connectable).await
    }

    async fn grant_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        running()?;
        BulkGrant::new().execute(connector, connectables, permissions).await
    }

    async fn revoke_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        running()?;
        BulkRevoke::new().execute(connector, connectables, permissions).await
    }

    async fn sync(&self, connector: &ModelRef, targets: Vec<SyncTarget>) -> Result<SyncResult> {
        running()?;
        SyncConnections::new().execute(connector, targets).await
    }

    async fn find(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
        running()?;
        FindConnection::new().execute(connector, connectable).await
    }

    async fn permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Vec<String>> {
        running()?;
        Ok(FindConnection::new()
            .execute(connector, connectable)
            .await?
            .map_or_else(Vec::new, |connection| connection.permissions.0))
    }

    async fn check(&self, connector: &ModelRef, connectable: &ModelRef, check: PermissionCheck) -> Result<bool> {
        running()?;
        CheckPermissions::new().execute(connector, connectable, &check).await
    }

    async fn list(&self, query: ConnectionQuery) -> Result<Vec<Connection>> {
        running()?;
        ListConnections::new().execute(&query).await
    }

    async fn exists(&self, query: ConnectionQuery) -> Result<bool> {
        running()?;
        ConnectionsExist::new().execute(&query).await
    }

    async fn expiring(&self, days: u32) -> Result<Vec<Connection>> {
        running()?;
        ListConnections::new()
            .execute(&ConnectionQuery::all().expiring_within(days))
            .await
    }

    async fn prune(&self) -> Result<u64> {
        running()?;
        PruneConnections::new().execute().await
    }

    async fn notify_expiring(&self, days: u32) -> Result<u64> {
        running()?;
        NotifyExpiringConnections::new().execute(days).await
    }

    async fn authorize(&self, user: &ModelRef, ability: &str, target: &ModelRef) -> Result<Option<bool>> {
        running()?;
        AuthorizeThroughConnection::new().execute(user, ability, target).await
    }
}

/// The actions read the settings and the database: an error, not a panic, outside a running
/// application.
fn running() -> Result<()> {
    Ok(app::ensure_running("ConnectionsManager")?)
}
