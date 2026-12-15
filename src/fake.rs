//! The test double (PHP `ConnectionFake`).

use std::sync::{Mutex, PoisonError};

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::ConnectionsApi;
use crate::data::{ConnectionData, ConnectionQuery, PermissionCheck, SyncResult, SyncTarget};
use crate::error::Result;
use crate::manager::ConnectionsManager;
use crate::models::Connection;
use crate::status::ConnectionStatus;
use crate::traits::Connectable;

/// What a recorded operation did (the PHP fake's verbs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Verb {
    /// A connect that created or updated a connection, not as an invitation.
    Connect,
    /// A connect that created or re-staged an invitation (`invite`, or a pending connect).
    Invite,
    /// An accept.
    Accept,
    /// A block.
    Block,
    /// A disconnect.
    Disconnect,
    /// A reconnect / restore.
    Reconnect,
    /// An expiry change.
    Extend,
    /// A `sync` reconcile.
    Sync,
    /// A prune.
    Prune,
    /// A permission grant.
    Grant,
    /// A permission revocation.
    Revoke,
    /// A permission sync (or clear, as a sync to nothing).
    SyncPermissions,
}

/// One operation the fake recorded (PHP `RecordedOperation`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedOperation {
    /// What it did.
    pub verb: Verb,
    /// The connector (`None` for a prune).
    pub connector: Option<ModelRef>,
    /// The connectable (`None` for a prune or a sync).
    pub connectable: Option<ModelRef>,
    /// The permissions it carried.
    pub permissions: Vec<String>,
    /// The desired set of a `sync`.
    pub targets: Vec<ModelRef>,
}

impl RecordedOperation {
    fn new(verb: Verb, connector: &ModelRef, connectable: &ModelRef, permissions: Vec<String>) -> Self {
        Self {
            verb,
            connector: Some(connector.clone()),
            connectable: Some(connectable.clone()),
            permissions,
            targets: Vec::new(),
        }
    }

    /// Whether this is `verb` for `connector` (and, when given, `connectable`).
    pub fn matches(&self, verb: Verb, connector: Option<&ModelRef>, connectable: Option<&ModelRef>) -> bool {
        self.verb == verb
            && connector.is_none_or(|wanted| self.connector.as_ref().is_some_and(|own| same(own, wanted)))
            && connectable.is_none_or(|wanted| self.connectable.as_ref().is_some_and(|own| same(own, wanted)))
    }

    /// Whether it carried `permission`.
    pub fn has_permission(&self, permission: &str) -> bool {
        self.permissions.iter().any(|carried| carried == permission)
    }

    /// Whether the recorded `sync` targets are exactly `models`, in any order.
    pub fn targets_are(&self, models: &[ModelRef]) -> bool {
        keys(models) == keys(&self.targets)
    }
}

/// Whether `a` and `b` name the same model, as the real API reads them (a ULID in either case).
fn same(a: &ModelRef, b: &ModelRef) -> bool {
    a.kind == b.kind && crate::cache::canonical_id(a) == crate::cache::canonical_id(b)
}

fn keys(models: &[ModelRef]) -> Vec<String> {
    let mut keys: Vec<String> = models
        .iter()
        .map(|model| format!("{}#{}", model.kind, crate::cache::canonical_id(model)))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn normalised(permissions: &[String]) -> Vec<String> {
    let mut permissions = permissions.to_vec();
    permissions.sort();
    permissions.dedup();
    permissions
}

/// A pass-through [`ConnectionsApi`] that records every write, so a test asserts intent (PHP
/// `Connections::fake()`). Reads and writes still run against the database; an operation is
/// recorded once it succeeds. The bulk verbs record per target, as the bulk actions write: a pair
/// they skip (no live connection) isn't recorded, and a failing target keeps the records of the
/// ones before it. A single verb whose write committed but whose call still failed (a
/// listener's error after the commit) isn't recorded.
///
/// ```ignore
/// let fake = Arc::new(ConnectionsFake::default());
/// app.swap_as(fake.clone() as Arc<dyn ConnectionsApi>);
/// user.connect_to(&team, None, None, None).await?;
/// fake.assert_connected(&user, &team);
/// ```
#[derive(Debug, Default)]
pub struct ConnectionsFake {
    inner: ConnectionsManager,
    recorded: Mutex<Vec<RecordedOperation>>,
}

impl ConnectionsFake {
    /// A fake with nothing recorded.
    pub fn new() -> Self {
        Self::default()
    }

    fn record(&self, operation: RecordedOperation) {
        self.recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(operation);
    }

    /// Every operation recorded so far, in order.
    pub fn recorded(&self) -> Vec<RecordedOperation> {
        self.recorded.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn any(&self, predicate: impl Fn(&RecordedOperation) -> bool) -> bool {
        self.recorded().iter().any(predicate)
    }

    fn count(&self, verb: Verb) -> usize {
        self.recorded()
            .iter()
            .filter(|operation| operation.verb == verb)
            .count()
    }

    fn has(&self, verb: Verb, connector: &impl Connectable, connectable: &impl Connectable) -> bool {
        let (connector, connectable) = (connector.connectable_ref(), connectable.connectable_ref());
        self.any(|operation| operation.matches(verb, Some(&connector), Some(&connectable)))
    }

    #[track_caller]
    fn assert_verb(&self, verb: Verb, connector: &impl Connectable, connectable: &impl Connectable, noun: &str) {
        assert!(
            self.has(verb, connector, connectable),
            "Failed asserting that {noun} was recorded between the given models."
        );
    }

    #[track_caller]
    fn assert_no_verb(&self, verb: Verb, noun: &str) {
        let count = self.count(verb);
        assert!(
            count == 0,
            "Failed asserting that no {noun} was recorded; recorded {count}."
        );
    }

    #[track_caller]
    fn assert_permission_verb(
        &self,
        verb: Verb,
        connector: &impl Connectable,
        connectable: &impl Connectable,
        permission: Option<&str>,
        noun: &str,
    ) {
        let (connector, connectable) = (connector.connectable_ref(), connectable.connectable_ref());
        let found = self.any(|operation| {
            operation.matches(verb, Some(&connector), Some(&connectable))
                && permission.is_none_or(|permission| operation.has_permission(permission))
        });
        match permission {
            None => assert!(
                found,
                "Failed asserting that {noun} was recorded between the given models."
            ),
            Some(permission) => assert!(
                found,
                "Failed asserting that {noun} of [{permission}] was recorded between the given models."
            ),
        }
    }

    /// Asserts nothing was recorded.
    ///
    /// # Panics
    ///
    /// When something was.
    #[track_caller]
    pub fn assert_nothing_recorded(&self) {
        let recorded = self.recorded();
        assert!(
            recorded.is_empty(),
            "Failed asserting that no connection operation was recorded; recorded {:?}.",
            recorded.iter().map(|operation| operation.verb).collect::<Vec<_>>()
        );
    }

    /// Asserts a connect (or invitation) between the pair was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_connected(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        assert!(
            self.has(Verb::Connect, connector, connectable) || self.has(Verb::Invite, connector, connectable),
            "Failed asserting that a connection was recorded between the given models."
        );
    }

    /// Asserts no connect (or invitation) between the pair was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_not_connected(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        assert!(
            !(self.has(Verb::Connect, connector, connectable) || self.has(Verb::Invite, connector, connectable)),
            "Failed asserting that no connection was recorded between the given models."
        );
    }

    /// Asserts no connect (or invitation) was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_connected(&self) {
        assert!(
            self.count(Verb::Connect) + self.count(Verb::Invite) == 0,
            "Failed asserting that no connection was recorded."
        );
    }

    /// Asserts exactly `count` connects (invitations included) were recorded.
    ///
    /// # Panics
    ///
    /// When another number was.
    #[track_caller]
    pub fn assert_connected_times(&self, count: usize) {
        let actual = self.count(Verb::Connect) + self.count(Verb::Invite);
        assert!(
            actual == count,
            "Failed asserting that {count} connection(s) were recorded; recorded {actual}."
        );
    }

    /// Asserts an invitation between the pair was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_invited(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        self.assert_verb(Verb::Invite, connector, connectable, "an invitation");
    }

    /// Asserts no invitation was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_invited(&self) {
        self.assert_no_verb(Verb::Invite, "invitation");
    }

    /// Asserts an accept of the pair was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_accepted(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        self.assert_verb(Verb::Accept, connector, connectable, "an acceptance");
    }

    /// Asserts no accept was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_accepted(&self) {
        self.assert_no_verb(Verb::Accept, "acceptance");
    }

    /// Asserts a block of the pair was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_blocked(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        self.assert_verb(Verb::Block, connector, connectable, "a block");
    }

    /// Asserts no block was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_blocked(&self) {
        self.assert_no_verb(Verb::Block, "block");
    }

    /// Asserts a disconnect of the pair was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_disconnected(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        self.assert_verb(Verb::Disconnect, connector, connectable, "a disconnection");
    }

    /// Asserts no disconnect was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_disconnected(&self) {
        self.assert_no_verb(Verb::Disconnect, "disconnection");
    }

    /// Asserts a reconnect of the pair was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_reconnected(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        self.assert_verb(Verb::Reconnect, connector, connectable, "a reconnection");
    }

    /// Asserts no reconnect was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_reconnected(&self) {
        self.assert_no_verb(Verb::Reconnect, "reconnection");
    }

    /// Asserts an expiry change of the pair was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_extended(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        self.assert_verb(Verb::Extend, connector, connectable, "an expiry change");
    }

    /// Asserts no expiry change was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_extended(&self) {
        self.assert_no_verb(Verb::Extend, "expiry change");
    }

    /// Asserts a `sync` reconcile was recorded for `connector`, and, when `connectables` is
    /// given, that its desired set was exactly those models.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_synced(&self, connector: &impl Connectable, connectables: Option<&[ModelRef]>) {
        let connector = connector.connectable_ref();
        assert!(
            self.any(|operation| operation.matches(Verb::Sync, Some(&connector), None)
                && connectables.is_none_or(|expected| operation.targets_are(expected))),
            "Failed asserting that a connection sync was recorded for the given connector{}",
            if connectables.is_none() {
                "."
            } else {
                " with the given set."
            }
        );
    }

    /// Asserts no `sync` reconcile was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_synced(&self) {
        self.assert_no_verb(Verb::Sync, "connection sync");
    }

    /// Asserts a prune was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_pruned(&self) {
        assert!(
            self.count(Verb::Prune) > 0,
            "Failed asserting that a prune was recorded."
        );
    }

    /// Asserts no prune was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_pruned(&self) {
        self.assert_no_verb(Verb::Prune, "prune");
    }

    /// Asserts a grant on the pair (of `permission`, when given) was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_granted(
        &self,
        connector: &impl Connectable,
        connectable: &impl Connectable,
        permission: Option<&str>,
    ) {
        self.assert_permission_verb(Verb::Grant, connector, connectable, permission, "a grant");
    }

    /// Asserts no grant was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_granted(&self) {
        self.assert_no_verb(Verb::Grant, "grant");
    }

    /// Asserts a revocation on the pair (of `permission`, when given) was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_revoked(
        &self,
        connector: &impl Connectable,
        connectable: &impl Connectable,
        permission: Option<&str>,
    ) {
        self.assert_permission_verb(Verb::Revoke, connector, connectable, permission, "a revocation");
    }

    /// Asserts no revocation was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_revoked(&self) {
        self.assert_no_verb(Verb::Revoke, "revocation");
    }

    /// Asserts a permission sync (or clear) on the pair was recorded, and, when `permissions`
    /// is given, that it synced to exactly that set.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_permissions_synced(
        &self,
        connector: &impl Connectable,
        connectable: &impl Connectable,
        permissions: Option<&[&str]>,
    ) {
        let (connector, connectable) = (connector.connectable_ref(), connectable.connectable_ref());
        let expected =
            permissions.map(|permissions| normalised(&permissions.iter().map(|&p| p.to_owned()).collect::<Vec<_>>()));
        assert!(
            self.any(
                |operation| operation.matches(Verb::SyncPermissions, Some(&connector), Some(&connectable))
                    && expected
                        .as_ref()
                        .is_none_or(|expected| normalised(&operation.permissions) == *expected)
            ),
            "Failed asserting that a permission sync was recorded between the given models{}",
            if expected.is_none() {
                "."
            } else {
                " with the given set."
            }
        );
    }

    /// Asserts the pair's permissions were cleared.
    ///
    /// # Panics
    ///
    /// When they weren't.
    #[track_caller]
    pub fn assert_permissions_cleared(&self, connector: &impl Connectable, connectable: &impl Connectable) {
        self.assert_permissions_synced(connector, connectable, Some(&[]));
    }

    /// Asserts no permission sync was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_permissions_synced(&self) {
        self.assert_no_verb(Verb::SyncPermissions, "permission sync");
    }

    /// Asserts any recorded operation between the pair carried `permission` (a connect with
    /// permissions, a grant, a sync, …).
    ///
    /// # Panics
    ///
    /// When none did.
    #[track_caller]
    pub fn assert_has_permission_through(
        &self,
        connector: &impl Connectable,
        connectable: &impl Connectable,
        permission: &str,
    ) {
        let (connector, connectable) = (connector.connectable_ref(), connectable.connectable_ref());
        assert!(
            self.any(
                |operation| operation.matches(operation.verb, Some(&connector), Some(&connectable))
                    && operation.has_permission(permission)
            ),
            "Failed asserting that permission [{permission}] was recorded between the given models."
        );
    }

    /// Whether a connect may create or re-stage an invitation: a pending status is staged, or
    /// none is and the pair has no live row (the configured default then decides). Read before
    /// the write, which is what tells a new pair from an update.
    async fn may_invite(&self, connector: &ModelRef, connectable: &ModelRef, data: &ConnectionData) -> Result<bool> {
        Ok(match data.status {
            Some(status) => status == ConnectionStatus::Pending,
            None => self.inner.find(connector, connectable).await?.is_none(),
        })
    }

    fn connect_verb(may_invite: bool, connection: &Connection) -> Verb {
        if may_invite && connection.is_pending() {
            Verb::Invite
        } else {
            Verb::Connect
        }
    }
}

#[async_trait]
impl ConnectionsApi for ConnectionsFake {
    async fn connect(&self, connector: &ModelRef, connectable: &ModelRef, data: ConnectionData) -> Result<Connection> {
        let may_invite = self.may_invite(connector, connectable, &data).await?;
        let permissions = data.permissions.clone().unwrap_or_default();
        let connection = self.inner.connect(connector, connectable, data).await?;
        let verb = Self::connect_verb(may_invite, &connection);
        self.record(RecordedOperation::new(verb, connector, connectable, permissions));
        Ok(connection)
    }

    async fn invite(&self, connector: &ModelRef, connectable: &ModelRef, data: ConnectionData) -> Result<Connection> {
        let permissions = data.permissions.clone().unwrap_or_default();
        let connection = self.inner.invite(connector, connectable, data).await?;
        self.record(RecordedOperation::new(
            Verb::Invite,
            connector,
            connectable,
            permissions,
        ));
        Ok(connection)
    }

    async fn connect_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        data: ConnectionData,
    ) -> Result<Vec<Connection>> {
        let mut may_invite = Vec::with_capacity(connectables.len());
        for connectable in connectables {
            may_invite.push(self.may_invite(connector, connectable, &data).await?);
        }
        let permissions = data.permissions.clone().unwrap_or_default();
        let connections = self.inner.connect_many(connector, connectables, data).await?;
        for ((connectable, may_invite), connection) in connectables.iter().zip(may_invite).zip(&connections) {
            let verb = Self::connect_verb(may_invite, connection);
            self.record(RecordedOperation::new(
                verb,
                connector,
                connectable,
                permissions.clone(),
            ));
        }
        Ok(connections)
    }

    async fn accept(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let connection = self.inner.accept(connector, connectable).await?;
        self.record(RecordedOperation::new(Verb::Accept, connector, connectable, Vec::new()));
        Ok(connection)
    }

    async fn block(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let connection = self.inner.block(connector, connectable).await?;
        self.record(RecordedOperation::new(Verb::Block, connector, connectable, Vec::new()));
        Ok(connection)
    }

    async fn disconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<()> {
        self.inner.disconnect(connector, connectable).await?;
        self.record(RecordedOperation::new(
            Verb::Disconnect,
            connector,
            connectable,
            Vec::new(),
        ));
        Ok(())
    }

    async fn disconnect_many(&self, connector: &ModelRef, connectables: &[ModelRef]) -> Result<()> {
        // The bulk disconnect skips a pair without a live connection: only the others are recorded.
        let mut live = Vec::with_capacity(connectables.len());
        for connectable in connectables {
            if self.inner.find(connector, connectable).await?.is_some() {
                live.push(connectable);
            }
        }
        self.inner.disconnect_many(connector, connectables).await?;
        for connectable in live {
            self.record(RecordedOperation::new(
                Verb::Disconnect,
                connector,
                connectable,
                Vec::new(),
            ));
        }
        Ok(())
    }

    async fn toggle(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        data: ConnectionData,
    ) -> Result<Option<Connection>> {
        let may_invite = self.may_invite(connector, connectable, &data).await?;
        let permissions = data.permissions.clone().unwrap_or_default();
        let toggled = self.inner.toggle(connector, connectable, data).await?;
        let operation = match &toggled {
            None => RecordedOperation::new(Verb::Disconnect, connector, connectable, Vec::new()),
            Some(connection) => RecordedOperation::new(
                Self::connect_verb(may_invite, connection),
                connector,
                connectable,
                permissions,
            ),
        };
        self.record(operation);
        Ok(toggled)
    }

    async fn reconnect(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let connection = self.inner.reconnect(connector, connectable).await?;
        self.record(RecordedOperation::new(
            Verb::Reconnect,
            connector,
            connectable,
            Vec::new(),
        ));
        Ok(connection)
    }

    async fn extend(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        expires_at: Option<Timestamp>,
    ) -> Result<Connection> {
        let connection = self.inner.extend(connector, connectable, expires_at).await?;
        self.record(RecordedOperation::new(Verb::Extend, connector, connectable, Vec::new()));
        Ok(connection)
    }

    async fn grant(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        let connection = self.inner.grant(connector, connectable, permissions.clone()).await?;
        self.record(RecordedOperation::new(Verb::Grant, connector, connectable, permissions));
        Ok(connection)
    }

    async fn revoke(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        let connection = self.inner.revoke(connector, connectable, permissions.clone()).await?;
        self.record(RecordedOperation::new(
            Verb::Revoke,
            connector,
            connectable,
            permissions,
        ));
        Ok(connection)
    }

    async fn sync_permissions(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        permissions: Vec<String>,
    ) -> Result<Connection> {
        let connection = self
            .inner
            .sync_permissions(connector, connectable, permissions.clone())
            .await?;
        self.record(RecordedOperation::new(
            Verb::SyncPermissions,
            connector,
            connectable,
            permissions,
        ));
        Ok(connection)
    }

    async fn clear_permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
        let connection = self.inner.clear_permissions(connector, connectable).await?;
        self.record(RecordedOperation::new(
            Verb::SyncPermissions,
            connector,
            connectable,
            Vec::new(),
        ));
        Ok(connection)
    }

    async fn grant_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        // Target by target, like the bulk grant (not a transaction): a failure keeps, and records,
        // the grants before it.
        let mut connections = Vec::with_capacity(connectables.len());
        for connectable in connectables {
            connections.push(self.grant(connector, connectable, permissions.clone()).await?);
        }
        Ok(connections)
    }

    async fn revoke_many(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        permissions: Vec<String>,
    ) -> Result<Vec<Connection>> {
        // Target by target, like the bulk revoke: a pair without a live connection is skipped (and
        // not recorded), and a failure keeps, and records, the revokes before it.
        let mut connections = Vec::with_capacity(connectables.len());
        for connectable in connectables {
            if self.inner.find(connector, connectable).await?.is_none() {
                continue;
            }
            connections.push(self.revoke(connector, connectable, permissions.clone()).await?);
        }
        Ok(connections)
    }

    async fn sync(&self, connector: &ModelRef, targets: Vec<SyncTarget>) -> Result<SyncResult> {
        let models = targets.iter().map(|target| target.model.clone()).collect();
        let result = self.inner.sync(connector, targets).await?;
        self.record(RecordedOperation {
            verb: Verb::Sync,
            connector: Some(connector.clone()),
            connectable: None,
            permissions: Vec::new(),
            targets: models,
        });
        Ok(result)
    }

    async fn find(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
        self.inner.find(connector, connectable).await
    }

    async fn permissions(&self, connector: &ModelRef, connectable: &ModelRef) -> Result<Vec<String>> {
        self.inner.permissions(connector, connectable).await
    }

    async fn check(&self, connector: &ModelRef, connectable: &ModelRef, check: PermissionCheck) -> Result<bool> {
        self.inner.check(connector, connectable, check).await
    }

    async fn list(&self, query: ConnectionQuery) -> Result<Vec<Connection>> {
        self.inner.list(query).await
    }

    async fn exists(&self, query: ConnectionQuery) -> Result<bool> {
        self.inner.exists(query).await
    }

    async fn expiring(&self, days: u32) -> Result<Vec<Connection>> {
        self.inner.expiring(days).await
    }

    async fn prune(&self) -> Result<u64> {
        let count = self.inner.prune().await?;
        self.record(RecordedOperation {
            verb: Verb::Prune,
            connector: None,
            connectable: None,
            permissions: Vec::new(),
            targets: Vec::new(),
        });
        Ok(count)
    }

    async fn notify_expiring(&self, days: u32) -> Result<u64> {
        self.inner.notify_expiring(days).await
    }

    async fn authorize(&self, user: &ModelRef, ability: &str, target: &ModelRef) -> Result<Option<bool>> {
        self.inner.authorize(user, ability, target).await
    }
}
