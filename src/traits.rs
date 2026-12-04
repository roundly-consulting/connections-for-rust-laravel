//! The host-model traits (PHP `Connectable` + `HasConnections`).

use laravel::model::Model;
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
use serde_json::{Map, Value};

use crate::cache;
use crate::connections;
use crate::data::{ConnectionQuery, PermissionCheck, SyncResult, SyncTarget};
use crate::error::Result;
use crate::models::Connection;
use crate::pending::between;

/// Anything that names a model a connection can point at: a [`ModelRef`], or a model that
/// implements [`HasConnections`].
pub trait Connectable {
    /// The model's morph name and key.
    fn connectable_ref(&self) -> ModelRef;
}

impl Connectable for ModelRef {
    fn connectable_ref(&self) -> ModelRef {
        self.clone()
    }
}

impl<M> Connectable for M
where
    M: HasConnections,
    M::Key: Into<RefKey>,
{
    fn connectable_ref(&self) -> ModelRef {
        ModelRef::of(self)
    }
}

/// Lets a host model connect to other models, and be connected to (PHP `HasConnections`). Every
/// method goes through [`connections()`], so a test's fake sees each call.
///
/// ```ignore
/// impl HasConnections for User {}
///
/// user.connect_to(&team, Some(vec!["posts.edit".into()]), None, None).await?;
/// assert!(user.has_permission_through_connection(&team, "posts.edit", false).await?);
/// ```
pub trait HasConnections: Model + Send + Sync
where
    Self::Key: Into<RefKey>,
{
    /// This model's morph name and key.
    fn connection_ref(&self) -> ModelRef {
        ModelRef::of(self)
    }

    /// The live connections this model made (PHP's `connections` relation), oldest first.
    fn connections(&self) -> impl Future<Output = Result<Vec<Connection>>> + Send {
        list(ConnectionQuery::from_connector(&self.connection_ref()))
    }

    /// The live connections made to this model (PHP's `connectors` relation), oldest first.
    fn connectors(&self) -> impl Future<Output = Result<Vec<Connection>>> + Send {
        list(ConnectionQuery::to_connectable(&self.connection_ref()))
    }

    /// The active connections this model made.
    fn active_connections(&self) -> impl Future<Output = Result<Vec<Connection>>> + Send {
        list(ConnectionQuery::from_connector(&self.connection_ref()).active())
    }

    /// The expired connections this model made.
    fn expired_connections(&self) -> impl Future<Output = Result<Vec<Connection>>> + Send {
        list(ConnectionQuery::from_connector(&self.connection_ref()).expired())
    }

    /// The connections this model made that expire within `days` days.
    fn expiring_connections(&self, days: u32) -> impl Future<Output = Result<Vec<Connection>>> + Send {
        list(ConnectionQuery::from_connector(&self.connection_ref()).expiring_within(days))
    }

    /// The connections this model made whose grants cover `permission` (exact, `*` or a trailing
    /// segment wildcard such as `posts.*`); only active ones while access checks are enforced,
    /// as [`has_permission_through_connection`](Self::has_permission_through_connection).
    fn connections_with_permission(
        &self,
        permission: impl Into<String>,
    ) -> impl Future<Output = Result<Vec<Connection>>> + Send {
        list(
            ConnectionQuery::from_connector(&self.connection_ref())
                .with_permission(permission)
                .checked(),
        )
    }

    /// Whether this model is connected to `connectable`: an active connection while
    /// `CONNECTIONS_ENFORCE_ACTIVE_ON_CHECK` is on, any live one otherwise.
    fn is_connected_to(&self, connectable: &impl Connectable) -> impl Future<Output = Result<bool>> + Send {
        exists(
            ConnectionQuery::from_connector(&self.connection_ref())
                .connectable(&connectable.connectable_ref())
                .checked(),
        )
    }

    /// Whether this model is connected to any model of morph name `kind`.
    fn is_connected_to_any(&self, kind: impl Into<String>) -> impl Future<Output = Result<bool>> + Send {
        exists(
            ConnectionQuery::from_connector(&self.connection_ref())
                .to_type(kind)
                .checked(),
        )
    }

    /// Whether `connector` is connected to this model.
    fn has_connector(&self, connector: &impl Connectable) -> impl Future<Output = Result<bool>> + Send {
        exists(
            ConnectionQuery::to_connectable(&self.connection_ref())
                .connector(&connector.connectable_ref())
                .checked(),
        )
    }

    /// Whether any model of morph name `kind` is connected to this model.
    fn has_connector_from_any(&self, kind: impl Into<String>) -> impl Future<Output = Result<bool>> + Send {
        exists(
            ConnectionQuery::to_connectable(&self.connection_ref())
                .from_type(kind)
                .checked(),
        )
    }

    /// The models of morph name `kind` this model is connected to (active only while access
    /// checks are enforced). Host models are the host's to load; these are their references.
    fn connectables_of_type(&self, kind: impl Into<String>) -> impl Future<Output = Result<Vec<ModelRef>>> + Send {
        let query = ConnectionQuery::from_connector(&self.connection_ref())
            .to_type(kind)
            .checked();
        async move { Ok(list(query).await?.iter().map(Connection::connectable).collect()) }
    }

    /// The models of morph name `kind` connected to this model.
    fn connectors_of_type(&self, kind: impl Into<String>) -> impl Future<Output = Result<Vec<ModelRef>>> + Send {
        let query = ConnectionQuery::to_connectable(&self.connection_ref())
            .from_type(kind)
            .checked();
        async move { Ok(list(query).await?.iter().map(Connection::connector).collect()) }
    }

    /// The request-cache key of the pair (`Connector#user#1#Connectable#team#2`).
    fn connection_cache_key(&self, connectable: &impl Connectable) -> String {
        cache::key_for(&self.connection_ref(), &connectable.connectable_ref())
    }

    /// Whether this model's connection to `connectable` grants `permission` (wildcards honoured);
    /// `force` reads the connection again instead of the request's cached copy.
    fn has_permission_through_connection(
        &self,
        connectable: &impl Connectable,
        permission: impl Into<String>,
        force: bool,
    ) -> impl Future<Output = Result<bool>> + Send {
        let mut check = PermissionCheck::one(permission);
        if force {
            check = check.forced();
        }
        self.check_through_connection(connectable, check)
    }

    /// Whether it grants any of `permissions`.
    fn has_any_permission_through_connection<I, S>(
        &self,
        connectable: &impl Connectable,
        permissions: I,
    ) -> impl Future<Output = Result<bool>> + Send
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.check_through_connection(connectable, PermissionCheck::any(permissions))
    }

    /// Whether it grants every one of `permissions`.
    fn has_all_permissions_through_connection<I, S>(
        &self,
        connectable: &impl Connectable,
        permissions: I,
    ) -> impl Future<Output = Result<bool>> + Send
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.check_through_connection(connectable, PermissionCheck::all(permissions))
    }

    /// Runs a [`PermissionCheck`] through the connection to `connectable`.
    fn check_through_connection(
        &self,
        connectable: &impl Connectable,
        check: PermissionCheck,
    ) -> impl Future<Output = Result<bool>> + Send {
        let connector = self.connection_ref();
        let connectable = connectable.connectable_ref();
        async move { connections().await?.check(&connector, &connectable, check).await }
    }

    /// The permissions stored on the connection to `connectable` (empty without one).
    fn permissions_through_connection(
        &self,
        connectable: &impl Connectable,
    ) -> impl Future<Output = Result<Vec<String>>> + Send {
        let connector = self.connection_ref();
        let connectable = connectable.connectable_ref();
        async move { connections().await?.permissions(&connector, &connectable).await }
    }

    /// Creates or updates the connection to `connectable` with what is given.
    fn connect_to(
        &self,
        connectable: &impl Connectable,
        permissions: Option<Vec<String>>,
        expires_at: Option<Timestamp>,
        meta: Option<Map<String, Value>>,
    ) -> impl Future<Output = Result<Connection>> + Send {
        let mut pending = between(&self.connection_ref(), connectable).expiring_at(expires_at);
        if let Some(permissions) = permissions {
            pending = pending.with_permissions(permissions);
        }
        if let Some(meta) = meta {
            pending = pending.with_meta(meta);
        }
        pending.connect()
    }

    /// Disconnects from `connectable`.
    fn disconnect_from(&self, connectable: &impl Connectable) -> impl Future<Output = Result<()>> + Send {
        between(&self.connection_ref(), connectable).disconnect()
    }

    /// Disconnects from `connectable` when connected (`None`), otherwise connects.
    fn toggle_connection(
        &self,
        connectable: &impl Connectable,
        permissions: Option<Vec<String>>,
    ) -> impl Future<Output = Result<Option<Connection>>> + Send {
        let mut pending = between(&self.connection_ref(), connectable);
        if let Some(permissions) = permissions {
            pending = pending.with_permissions(permissions);
        }
        pending.toggle()
    }

    /// Restores the trashed connection to `connectable`, or connects afresh.
    fn reconnect_to(&self, connectable: &impl Connectable) -> impl Future<Output = Result<Connection>> + Send {
        between(&self.connection_ref(), connectable).reconnect()
    }

    /// Invites `connectable`: a pending connection.
    fn invite_connection(&self, connectable: &impl Connectable) -> impl Future<Output = Result<Connection>> + Send {
        between(&self.connection_ref(), connectable).invite()
    }

    /// Accepts the invitation this model received from `connector`.
    fn accept_connection_from(&self, connector: &impl Connectable) -> impl Future<Output = Result<Connection>> + Send {
        between(connector, &self.connection_ref()).accept()
    }

    /// Blocks the connection this model received from `connector`.
    fn block_connection_from(&self, connector: &impl Connectable) -> impl Future<Output = Result<Connection>> + Send {
        between(connector, &self.connection_ref()).block()
    }

    /// Grants permissions on `connectable`, creating the connection when absent.
    fn grant_through_connection<I, S>(
        &self,
        connectable: &impl Connectable,
        permissions: I,
    ) -> impl Future<Output = Result<Connection>> + Send
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let connector = self.connection_ref();
        let connectable = connectable.connectable_ref();
        let permissions: Vec<String> = permissions.into_iter().map(Into::into).collect();
        async move { connections().await?.grant(&connector, &connectable, permissions).await }
    }

    /// Revokes permissions on `connectable`.
    fn revoke_through_connection<I, S>(
        &self,
        connectable: &impl Connectable,
        permissions: I,
    ) -> impl Future<Output = Result<Connection>> + Send
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let connector = self.connection_ref();
        let connectable = connectable.connectable_ref();
        let permissions: Vec<String> = permissions.into_iter().map(Into::into).collect();
        async move { connections().await?.revoke(&connector, &connectable, permissions).await }
    }

    /// Replaces the permissions on `connectable`, creating the connection when absent.
    fn sync_connection_permissions<I, S>(
        &self,
        connectable: &impl Connectable,
        permissions: I,
    ) -> impl Future<Output = Result<Connection>> + Send
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let connector = self.connection_ref();
        let connectable = connectable.connectable_ref();
        let permissions: Vec<String> = permissions.into_iter().map(Into::into).collect();
        async move {
            connections()
                .await?
                .sync_permissions(&connector, &connectable, permissions)
                .await
        }
    }

    /// Removes every permission on `connectable`; never connects.
    fn clear_connection_permissions(
        &self,
        connectable: &impl Connectable,
    ) -> impl Future<Output = Result<Connection>> + Send {
        let connector = self.connection_ref();
        let connectable = connectable.connectable_ref();
        async move { connections().await?.clear_permissions(&connector, &connectable).await }
    }

    /// Reconciles this model's connections to exactly `targets`.
    fn sync_connections<I, T>(&self, targets: I) -> impl Future<Output = Result<SyncResult>> + Send
    where
        I: IntoIterator<Item = T>,
        T: Into<SyncTarget>,
    {
        let connector = self.connection_ref();
        let targets: Vec<SyncTarget> = targets.into_iter().map(Into::into).collect();
        async move { connections().await?.sync(&connector, targets).await }
    }
}

async fn list(query: ConnectionQuery) -> Result<Vec<Connection>> {
    connections().await?.list(query).await
}

async fn exists(query: ConnectionQuery) -> Result<bool> {
    connections().await?.exists(query).await
}
