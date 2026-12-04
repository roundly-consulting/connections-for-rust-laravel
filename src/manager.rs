//! The contract's implementation: one action per method.

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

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
        CreateConnection::new().execute(connector, connectable, data).await
    }

    async fn invite(&self, connector: &ModelRef, connectable: &ModelRef, data: ConnectionData) -> Result<Connection> {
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
        BulkConnect::new().execute(connector, connectables, data).await
    }

    async fn accept(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        AcceptConnection::new().execute(connector, connectable).await
    }

    async fn block(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        BlockConnection::new().execute(connector, connectable).await
    }

    async fn disconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<()> {
        DisconnectConnection::new().execute(connector, connectable).await
    }

    async fn disconnect_many(&self, connector: &ModelRef, connectables: &[ModelRef]) -> Result<()> {
        BulkDisconnect::new().execute(connector, connectables).await
    }

    async fn toggle(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        data: ConnectionData,
    ) -> Result<Option<Connection>> {
        ToggleConnection::new().execute(connector, connectable, data).await
    }

    async fn reconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        RestoreConnection::new().execute(connector, connectable).await
    }

    async fn extend(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        expires_at: Option<Timestamp>,
    ) -> Result<Connection> {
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
        SyncPermissions::new()
            .execute(connector, connectable, permissions)
            .await
    }

    async fn clear_permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        ClearPermissions::new().execute(connector, connectable).await
    }

    async fn grant_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        BulkGrant::new().execute(connector, connectables, permissions).await
    }

    async fn revoke_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        BulkRevoke::new().execute(connector, connectables, permissions).await
    }

    async fn sync(&self, connector: &ModelRef, targets: Vec<SyncTarget>) -> Result<SyncResult> {
        SyncConnections::new().execute(connector, targets).await
    }

    async fn find(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
        FindConnection::new().execute(connector, connectable).await
    }

    async fn permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Vec<String>> {
        Ok(FindConnection::new()
            .execute(connector, connectable)
            .await?
            .map_or_else(Vec::new, |connection| connection.permissions.0))
    }

    async fn check(&self, connector: &ModelRef, connectable: &ModelRef, check: PermissionCheck) -> Result<bool> {
        CheckPermissions::new().execute(connector, connectable, &check).await
    }

    async fn list(&self, query: ConnectionQuery) -> Result<Vec<Connection>> {
        ListConnections::new().execute(&query).await
    }

    async fn exists(&self, query: ConnectionQuery) -> Result<bool> {
        ConnectionsExist::new().execute(&query).await
    }

    async fn expiring(&self, days: u32) -> Result<Vec<Connection>> {
        ListConnections::new()
            .execute(&ConnectionQuery::all().expiring_within(days))
            .await
    }

    async fn prune(&self) -> Result<u64> {
        PruneConnections::new().execute().await
    }

    async fn notify_expiring(&self, days: u32) -> Result<u64> {
        NotifyExpiringConnections::new().execute(days).await
    }

    async fn authorize(&self, user: &ModelRef, ability: &str, target: &ModelRef) -> Result<Option<bool>> {
        AuthorizeThroughConnection::new().execute(user, ability, target).await
    }
}
