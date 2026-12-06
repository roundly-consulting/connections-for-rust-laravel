//! The package's input and output values (the PHP DTOs).

use std::collections::HashSet;

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::status::ConnectionStatus;

/// What a connect writes (PHP `ConnectionData` without the pair).
///
/// Every `None` means "not supplied": a new connection takes the configured default
/// (`CONNECTIONS_DEFAULT_PERMISSIONS`, `CONNECTIONS_EXPIRY_DEFAULT`, `CONNECTIONS_DEFAULT_STATUS`),
/// an existing one keeps what it has. An explicit empty permission set means no permissions.
///
/// ```
/// use connections_for_rust_laravel::data::ConnectionData;
///
/// let data = ConnectionData::new().permissions(["posts.edit", "posts.*"]).replace_meta();
/// assert_eq!(data.permissions.as_deref(), Some(&["posts.edit".to_owned(), "posts.*".to_owned()][..]));
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConnectionData {
    /// The permissions (de-duplicated, in order), or `None` for the default / the stored set.
    pub permissions: Option<Vec<String>>,
    /// The expiry, or `None` for the default / the stored expiry.
    pub expires_at: Option<Timestamp>,
    /// The status, or `None` for the default / the stored status.
    pub status: Option<ConnectionStatus>,
    /// Meta merged into the stored meta (replacing it with [`replace_meta`](Self::replace_meta)).
    pub meta: Option<Map<String, Value>>,
    /// Replace the stored meta instead of merging into it.
    pub replace_meta: bool,
    /// Add the permissions to a stored set instead of replacing it (grant semantics).
    pub merge_permissions: bool,
}

impl ConnectionData {
    /// Nothing supplied.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds permissions (de-duplicated, in order).
    #[must_use]
    pub fn permissions<I, S>(mut self, permissions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut set = PermissionSet::new(self.permissions.take().unwrap_or_default());
        set = set.with(permissions);
        self.permissions = Some(set.into_vec());
        self
    }

    /// Sets the expiry (`None` stages none).
    #[must_use]
    pub fn expires_at(mut self, expires_at: Option<Timestamp>) -> Self {
        self.expires_at = expires_at;
        self
    }

    /// Sets the status.
    #[must_use]
    pub fn status(mut self, status: ConnectionStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// Merges values into the staged meta.
    #[must_use]
    pub fn meta(mut self, meta: Map<String, Value>) -> Self {
        let mut staged = self.meta.take().unwrap_or_default();
        staged.extend(meta);
        self.meta = Some(staged);
        self
    }

    /// Replaces the stored meta instead of merging into it.
    #[must_use]
    pub fn replace_meta(mut self) -> Self {
        self.replace_meta = true;
        self
    }

    /// Adds to a stored permission set instead of replacing it.
    #[must_use]
    pub fn merge_permissions(mut self) -> Self {
        self.merge_permissions = true;
        self
    }
}

/// A de-duplicated, ordered set of permission names (PHP `PermissionSet`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PermissionSet(Vec<String>);

impl PermissionSet {
    /// The set of `permissions`, first occurrence kept.
    pub fn new<I, S>(permissions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::default().with(permissions)
    }

    /// The set with `permissions` appended (new ones only).
    #[must_use]
    pub fn with<I, S>(mut self, permissions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut seen: HashSet<String> = self.0.iter().cloned().collect();
        for permission in permissions {
            let permission = permission.into();
            if seen.insert(permission.clone()) {
                self.0.push(permission);
            }
        }
        self
    }

    /// The set without `permissions`.
    #[must_use]
    pub fn without<S: AsRef<str>>(mut self, permissions: &[S]) -> Self {
        let removed: HashSet<&str> = permissions.iter().map(AsRef::as_ref).collect();
        self.0.retain(|permission| !removed.contains(permission.as_str()));
        self
    }

    /// Whether `permission` is in the set (exactly; no wildcard matching).
    pub fn has(&self, permission: &str) -> bool {
        self.0.iter().any(|stored| stored == permission)
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The permissions, in order.
    pub fn all(&self) -> &[String] {
        &self.0
    }

    /// The permissions, in order.
    pub fn into_vec(self) -> Vec<String> {
        self.0
    }
}

/// One desired connectable of a [`sync`](crate::ConnectionsApi::sync), with the attributes it
/// should carry (PHP `SyncTarget`).
#[derive(Debug, Clone, PartialEq)]
pub struct SyncTarget {
    /// The connectable.
    pub model: ModelRef,
    /// Its permissions, or `None` for the default / the stored set.
    pub permissions: Option<Vec<String>>,
    /// Its expiry, or `None` for the default / the stored expiry.
    pub expires_at: Option<Timestamp>,
    /// Meta merged into its stored meta.
    pub meta: Option<Map<String, Value>>,
}

impl SyncTarget {
    /// The connectable, with nothing else supplied.
    pub fn new(model: ModelRef) -> Self {
        Self {
            model,
            permissions: None,
            expires_at: None,
            meta: None,
        }
    }

    /// Sets its permissions.
    #[must_use]
    pub fn permissions<I, S>(mut self, permissions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.permissions = Some(PermissionSet::new(permissions).into_vec());
        self
    }

    /// Sets its expiry.
    #[must_use]
    pub fn expires_at(mut self, expires_at: Timestamp) -> Self {
        self.expires_at = Some(expires_at);
        self
    }

    /// Sets meta to merge into its stored meta.
    #[must_use]
    pub fn meta(mut self, meta: Map<String, Value>) -> Self {
        self.meta = Some(meta);
        self
    }
}

impl From<ModelRef> for SyncTarget {
    fn from(model: ModelRef) -> Self {
        Self::new(model)
    }
}

/// What a [`sync`](crate::ConnectionsApi::sync) changed, by connectable key (PHP `SyncResult`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncResult {
    /// Connectables connected afresh.
    pub attached: Vec<crate::keys::HostKey>,
    /// Connectables disconnected.
    pub detached: Vec<crate::keys::HostKey>,
    /// Connectables whose existing connection was updated.
    pub updated: Vec<crate::keys::HostKey>,
}

impl SyncResult {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.attached.is_empty() && self.detached.is_empty() && self.updated.is_empty()
    }
}

/// How many of a [`PermissionCheck`]'s permissions must be covered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Require {
    /// At least one.
    #[default]
    Any,
    /// Every one.
    All,
}

/// A permission check through a pair's connection (PHP `hasPermissionThroughConnection` and
/// its `Any`/`All` siblings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionCheck {
    /// The permissions to check.
    pub permissions: Vec<String>,
    /// How many must be covered.
    pub require: Require,
    /// Read the connection again instead of the request's cached copy.
    pub force: bool,
}

impl PermissionCheck {
    /// One permission.
    pub fn one(permission: impl Into<String>) -> Self {
        Self {
            permissions: vec![permission.into()],
            require: Require::Any,
            force: false,
        }
    }

    /// Any of `permissions` (none given: `false`).
    pub fn any<I, S>(permissions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            permissions: permissions.into_iter().map(Into::into).collect(),
            require: Require::Any,
            force: false,
        }
    }

    /// All of `permissions` (none given: `true`).
    pub fn all<I, S>(permissions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            permissions: permissions.into_iter().map(Into::into).collect(),
            require: Require::All,
            force: false,
        }
    }

    /// Reads the connection again, refreshing the request's cached copy.
    #[must_use]
    pub fn forced(mut self) -> Self {
        self.force = true;
        self
    }
}

/// Which timing a [`ConnectionQuery`] keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
    /// Accepted and not expired.
    Active,
    /// Expired.
    Expired,
    /// Expiring within this many days, not yet expired.
    ExpiringWithin(u32),
}

/// A read of live connections (the PHP relations and scopes: `connections()`, `connectors()`,
/// `activeConnections()`, `expiringConnections()`, `connectionsWithPermission()`,
/// `connectablesOfType()`, …). Trashed rows never count.
///
/// ```
/// use connections_for_rust_laravel::data::ConnectionQuery;
/// use connections_for_rust_laravel::ModelRef;
///
/// let user = ModelRef::new("user", 1);
/// let query = ConnectionQuery::from_connector(&user).to_type("team").with_permission("posts.edit").checked();
/// assert!(query.checked);
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConnectionQuery {
    /// Only connections this model made.
    pub connector: Option<ModelRef>,
    /// Only connections made by models of this morph name.
    pub connector_type: Option<String>,
    /// Only connections to this model.
    pub connectable: Option<ModelRef>,
    /// Only connections to models of this morph name.
    pub connectable_type: Option<String>,
    /// Only connections of this timing.
    pub timing: Option<Timing>,
    /// Only connections storing a grant that covers this permission (the permission itself,
    /// `*` or a trailing segment wildcard).
    pub permission: Option<String>,
    /// Count only active connections while `CONNECTIONS_ENFORCE_ACTIVE_ON_CHECK` is on, as
    /// the access checks do.
    pub checked: bool,
}

impl ConnectionQuery {
    /// Every live connection.
    pub fn all() -> Self {
        Self::default()
    }

    /// The live connections `connector` made.
    pub fn from_connector(connector: &ModelRef) -> Self {
        Self {
            connector: Some(connector.clone()),
            ..Self::default()
        }
    }

    /// The live connections made to `connectable`.
    pub fn to_connectable(connectable: &ModelRef) -> Self {
        Self {
            connectable: Some(connectable.clone()),
            ..Self::default()
        }
    }

    /// Only connections to `connectable`.
    #[must_use]
    pub fn connectable(mut self, connectable: &ModelRef) -> Self {
        self.connectable = Some(connectable.clone());
        self
    }

    /// Only connections made by `connector`.
    #[must_use]
    pub fn connector(mut self, connector: &ModelRef) -> Self {
        self.connector = Some(connector.clone());
        self
    }

    /// Only connections to models of morph name `kind`.
    #[must_use]
    pub fn to_type(mut self, kind: impl Into<String>) -> Self {
        self.connectable_type = Some(kind.into());
        self
    }

    /// Only connections made by models of morph name `kind`.
    #[must_use]
    pub fn from_type(mut self, kind: impl Into<String>) -> Self {
        self.connector_type = Some(kind.into());
        self
    }

    /// Only active connections (accepted, not expired).
    #[must_use]
    pub fn active(mut self) -> Self {
        self.timing = Some(Timing::Active);
        self
    }

    /// Only expired connections.
    #[must_use]
    pub fn expired(mut self) -> Self {
        self.timing = Some(Timing::Expired);
        self
    }

    /// Only connections expiring within `days` days.
    #[must_use]
    pub fn expiring_within(mut self, days: u32) -> Self {
        self.timing = Some(Timing::ExpiringWithin(days));
        self
    }

    /// Only connections whose grants cover `permission`.
    #[must_use]
    pub fn with_permission(mut self, permission: impl Into<String>) -> Self {
        self.permission = Some(permission.into());
        self
    }

    /// Counts only active connections while access checks are enforced.
    #[must_use]
    pub fn checked(mut self) -> Self {
        self.checked = true;
        self
    }
}
