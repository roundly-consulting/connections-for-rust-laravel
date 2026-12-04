//! The fluent builder (PHP `PendingConnection` and `ConnectionPermissions`).

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::{Map, Value};

use crate::data::{ConnectionData, PermissionCheck, PermissionSet, SyncResult, SyncTarget};
use crate::error::{ConnectionsError, Result};
use crate::expiry::Expiry;
use crate::models::Connection;
use crate::status::ConnectionStatus;
use crate::traits::Connectable;
use crate::{connections, time};

/// Starts a builder for the pair `connector` → `connectable` (PHP `Connections::between`).
///
/// ```ignore
/// connections_for_rust_laravel::between(&user, &team)
///     .with_permissions(["posts.edit"])
///     .expires_in(Expiry::parse("30 days")?)
///     .connect()
///     .await?;
/// ```
pub fn between(connector: &impl Connectable, connectable: &impl Connectable) -> PendingConnection {
    from(connector).to(connectable)
}

/// Starts a builder from `connector`; name the connectable with [`to`](PendingConnection::to),
/// stage many with [`to_many`](PendingConnection::to_many), or reconcile with
/// [`sync`](PendingConnection::sync) (PHP `Connections::from`).
pub fn from(connector: &impl Connectable) -> PendingConnection {
    PendingConnection {
        connector: connector.connectable_ref(),
        connectable: None,
        connectables: Vec::new(),
        permissions: None,
        expires_at: None,
        status: None,
        meta: None,
        replace_meta: false,
    }
}

/// A connection operation being built. Every verb goes through [`connections()`], so the
/// application's binding (or a test's fake) sees it.
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub struct PendingConnection {
    connector: ModelRef,
    connectable: Option<ModelRef>,
    connectables: Vec<ModelRef>,
    permissions: Option<Vec<String>>,
    expires_at: Option<Timestamp>,
    status: Option<ConnectionStatus>,
    meta: Option<Map<String, Value>>,
    replace_meta: bool,
}

impl PendingConnection {
    /// Names the connectable.
    pub fn to(mut self, connectable: &impl Connectable) -> Self {
        self.connectable = Some(connectable.connectable_ref());
        self
    }

    /// Stages connectables for a bulk verb.
    pub fn to_many<'a, C, I>(mut self, connectables: I) -> Self
    where
        C: Connectable + 'a,
        I: IntoIterator<Item = &'a C>,
    {
        self.connectables = connectables.into_iter().map(Connectable::connectable_ref).collect();
        self
    }

    /// Stages permissions, added to any staged before (de-duplicated).
    pub fn with_permissions<I, S>(mut self, permissions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let staged = PermissionSet::new(self.permissions.take().unwrap_or_default()).with(permissions);
        self.permissions = Some(staged.into_vec());
        self
    }

    /// Stages an expiry. `None` stages none: a new connection then takes the configured default,
    /// an existing one keeps its own (clear an expiry with [`extend(None)`](Self::extend)).
    pub fn expiring_at(mut self, expires_at: Option<Timestamp>) -> Self {
        self.expires_at = expires_at;
        self
    }

    /// Stages an expiry `expiry` from now.
    pub fn expires_in(mut self, expiry: impl Into<Expiry>) -> Self {
        self.expires_at = Some(expiry.into().add_to(time::now()));
        self
    }

    /// Merges values into the staged meta.
    pub fn with_meta(mut self, meta: Map<String, Value>) -> Self {
        let mut staged = self.meta.take().unwrap_or_default();
        staged.extend(meta);
        self.meta = Some(staged);
        self
    }

    /// On an existing connection, replaces the stored meta instead of merging into it.
    pub fn replace_meta(mut self) -> Self {
        self.replace_meta = true;
        self
    }

    /// Stages the pending status (an invitation).
    pub fn as_pending(mut self) -> Self {
        self.status = Some(ConnectionStatus::Pending);
        self
    }

    fn data(&self) -> ConnectionData {
        ConnectionData {
            permissions: self.permissions.clone(),
            expires_at: self.expires_at,
            status: self.status,
            meta: self.meta.clone(),
            replace_meta: self.replace_meta,
            merge_permissions: false,
        }
    }

    fn connectable(&self) -> Result<&ModelRef> {
        self.connectable.as_ref().ok_or(ConnectionsError::MissingConnectable)
    }

    fn connectables(&self) -> Result<&[ModelRef]> {
        if self.connectables.is_empty() {
            return Err(ConnectionsError::MissingConnectables);
        }
        Ok(&self.connectables)
    }

    /// Creates the connection, or updates the pair's existing one. On an existing connection
    /// only what was staged changes, and a block is never lifted (only [`accept`](Self::accept)
    /// may). After a disconnect or prune the pair is revived as a fresh connection, still blocked
    /// if it was blocked.
    ///
    /// # Errors
    ///
    /// No connectable, a refused status, or a database failure.
    pub async fn connect(self) -> Result<Connection> {
        let connectable = self.connectable()?;
        connections()
            .await?
            .connect(&self.connector, connectable, self.data())
            .await
    }

    /// Connects as pending. Re-inviting a pending pair is fine; inviting over an accepted or
    /// blocked one fails.
    ///
    /// # Errors
    ///
    /// No connectable, a refused status, or a database failure.
    pub async fn invite(self) -> Result<Connection> {
        let connectable = self.connectable()?;
        connections()
            .await?
            .invite(&self.connector, connectable, self.data())
            .await
    }

    /// Accepts the pair's connection.
    ///
    /// # Errors
    ///
    /// No connectable, no live connection, or a database failure.
    pub async fn accept(self) -> Result<Connection> {
        let connectable = self.connectable()?;
        connections().await?.accept(&self.connector, connectable).await
    }

    /// Blocks the pair's connection.
    ///
    /// # Errors
    ///
    /// No connectable, no live connection, or a database failure.
    pub async fn block(self) -> Result<Connection> {
        let connectable = self.connectable()?;
        connections().await?.block(&self.connector, connectable).await
    }

    /// Disconnects (trashes) the pair's connection.
    ///
    /// # Errors
    ///
    /// No connectable, no live connection, or a database failure.
    pub async fn disconnect(self) -> Result<()> {
        let connectable = self.connectable()?;
        connections().await?.disconnect(&self.connector, connectable).await
    }

    /// Disconnects a connected pair (`None`), otherwise connects with what was staged.
    ///
    /// # Errors
    ///
    /// No connectable, a refused status, or a database failure.
    pub async fn toggle(self) -> Result<Option<Connection>> {
        let connectable = self.connectable()?;
        connections()
            .await?
            .toggle(&self.connector, connectable, self.data())
            .await
    }

    /// Restores the pair's trashed connection, or connects afresh.
    ///
    /// # Errors
    ///
    /// No connectable, or a database failure.
    pub async fn reconnect(self) -> Result<Connection> {
        let connectable = self.connectable()?;
        connections().await?.reconnect(&self.connector, connectable).await
    }

    /// Same as [`reconnect`](Self::reconnect).
    ///
    /// # Errors
    ///
    /// No connectable, or a database failure.
    pub async fn restore(self) -> Result<Connection> {
        self.reconnect().await
    }

    /// Sets (or, with `None`, clears) the pair's expiry.
    ///
    /// # Errors
    ///
    /// No connectable, no live connection, or a database failure.
    pub async fn extend(self, expires_at: Option<Timestamp>) -> Result<Connection> {
        let connectable = self.connectable()?;
        connections()
            .await?
            .extend(&self.connector, connectable, expires_at)
            .await
    }

    /// Whether the pair is connected: an active connection while access checks are enforced,
    /// any live one otherwise.
    ///
    /// # Errors
    ///
    /// No connectable, or a database failure.
    pub async fn exists(self) -> Result<bool> {
        let connectable = self.connectable()?;
        let query = crate::data::ConnectionQuery::from_connector(&self.connector)
            .connectable(connectable)
            .checked();
        connections().await?.exists(query).await
    }

    /// The pair's live connection in any status.
    ///
    /// # Errors
    ///
    /// No connectable, or a database failure.
    pub async fn find(self) -> Result<Option<Connection>> {
        let connectable = self.connectable()?;
        connections().await?.find(&self.connector, connectable).await
    }

    /// The pair's permission set: grant, revoke, sync, clear and the checks.
    ///
    /// # Errors
    ///
    /// No connectable.
    pub fn permissions(&self) -> Result<PairPermissions> {
        Ok(PairPermissions {
            connector: self.connector.clone(),
            connectable: self.connectable()?.clone(),
        })
    }

    /// Reconciles the connector's connections to exactly `targets` (a staged connectable is
    /// ignored).
    ///
    /// # Errors
    ///
    /// A refused status, a non-integer key, or a database failure.
    pub async fn sync<I, T>(self, targets: I) -> Result<SyncResult>
    where
        I: IntoIterator<Item = T>,
        T: Into<SyncTarget>,
    {
        let targets = targets.into_iter().map(Into::into).collect();
        connections().await?.sync(&self.connector, targets).await
    }

    /// Connects the connector to every staged connectable.
    ///
    /// # Errors
    ///
    /// Nothing staged, a refused status, or a database failure.
    pub async fn connect_all(self) -> Result<Vec<Connection>> {
        let connectables = self.connectables()?;
        connections()
            .await?
            .connect_many(&self.connector, connectables, self.data())
            .await
    }

    /// Disconnects the connector from every staged connectable.
    ///
    /// # Errors
    ///
    /// Nothing staged, or a database failure.
    pub async fn disconnect_all(self) -> Result<()> {
        let connectables = self.connectables()?;
        connections()
            .await?
            .disconnect_many(&self.connector, connectables)
            .await
    }

    /// Grants `permissions` (none given: the staged ones) on every staged connectable.
    ///
    /// # Errors
    ///
    /// Nothing staged, or a database failure.
    pub async fn grant_all<I, S>(self, permissions: I) -> Result<Vec<Connection>>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let connectables = self.connectables()?;
        let mut permissions: Vec<String> = permissions.into_iter().map(Into::into).collect();
        if permissions.is_empty() {
            permissions = self.permissions.clone().unwrap_or_default();
        }
        connections()
            .await?
            .grant_many(&self.connector, connectables, permissions)
            .await
    }

    /// Revokes `permissions` on every staged connectable that has a connection in any status.
    ///
    /// # Errors
    ///
    /// Nothing staged, or a database failure.
    pub async fn revoke_all<I, S>(self, permissions: I) -> Result<Vec<Connection>>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let connectables = self.connectables()?;
        let permissions = permissions.into_iter().map(Into::into).collect();
        connections()
            .await?
            .revoke_many(&self.connector, connectables, permissions)
            .await
    }
}

/// The permission set on one pair (PHP `ConnectionPermissions`). Writes and reads go through
/// [`connections()`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairPermissions {
    connector: ModelRef,
    connectable: ModelRef,
}

impl PairPermissions {
    /// Adds permissions, creating the connection when absent.
    ///
    /// # Errors
    ///
    /// A database failure.
    pub async fn grant<I, S>(&self, permissions: I) -> Result<Connection>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let permissions = permissions.into_iter().map(Into::into).collect();
        connections()
            .await?
            .grant(&self.connector, &self.connectable, permissions)
            .await
    }

    /// Removes permissions.
    ///
    /// # Errors
    ///
    /// No live connection, or a database failure.
    pub async fn revoke<I, S>(&self, permissions: I) -> Result<Connection>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let permissions = permissions.into_iter().map(Into::into).collect();
        connections()
            .await?
            .revoke(&self.connector, &self.connectable, permissions)
            .await
    }

    /// Replaces the permissions with exactly this set, creating the connection when absent.
    ///
    /// # Errors
    ///
    /// A database failure.
    pub async fn sync<I, S>(&self, permissions: I) -> Result<Connection>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let permissions = permissions.into_iter().map(Into::into).collect();
        connections()
            .await?
            .sync_permissions(&self.connector, &self.connectable, permissions)
            .await
    }

    /// Removes every permission; never creates a connection.
    ///
    /// # Errors
    ///
    /// No live connection, or a database failure.
    pub async fn clear(&self) -> Result<Connection> {
        connections()
            .await?
            .clear_permissions(&self.connector, &self.connectable)
            .await
    }

    /// The stored permissions (empty without a connection).
    ///
    /// # Errors
    ///
    /// A database failure.
    pub async fn all(&self) -> Result<Vec<String>> {
        connections()
            .await?
            .permissions(&self.connector, &self.connectable)
            .await
    }

    /// Whether the connection grants `permission` (wildcards honoured, an active connection
    /// required while access checks are enforced).
    ///
    /// # Errors
    ///
    /// A database failure.
    pub async fn has(&self, permission: impl Into<String>) -> Result<bool> {
        self.check(PermissionCheck::one(permission)).await
    }

    /// Whether it grants any of `permissions`.
    ///
    /// # Errors
    ///
    /// A database failure.
    pub async fn has_any<I, S>(&self, permissions: I) -> Result<bool>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.check(PermissionCheck::any(permissions)).await
    }

    /// Whether it grants every one of `permissions`.
    ///
    /// # Errors
    ///
    /// A database failure.
    pub async fn has_all<I, S>(&self, permissions: I) -> Result<bool>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.check(PermissionCheck::all(permissions)).await
    }

    async fn check(&self, check: PermissionCheck) -> Result<bool> {
        connections()
            .await?
            .check(&self.connector, &self.connectable, check)
            .await
    }
}
