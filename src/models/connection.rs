//! The `connections` row: one connector → connectable link.

use laravel::db::{Builder, Condition, Json};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::Value;

use crate::matching::{granting_patterns, wildcard_matches};
use crate::status::ConnectionStatus;
use crate::time;

/// A connection from a host model (the connector) to another (the connectable), with a set of
/// permissions, a status, free-form meta and an optional expiry.
///
/// Disconnecting trashes a connection: `deleted_at` is set and the row stays, still holding the
/// pair's unique index, so a later connect revives it. Every read of the package skips trashed
/// rows; [`Connection::query()`] does not, so use [`Connection::live()`] for your own queries.
#[model(table = "connections")]
pub struct Connection {
    /// The key.
    pub id: i64,
    /// The connector's morph name.
    pub connector_type: String,
    /// The connector's key.
    pub connector_id: crate::keys::HostKey,
    /// The connectable's morph name.
    pub connectable_type: String,
    /// The connectable's key.
    pub connectable_id: crate::keys::HostKey,
    /// The granted permissions, in the order they were granted. `*` grants everything, a
    /// segment wildcard (`posts.*`) a family.
    pub permissions: Json<Vec<String>>,
    /// The lifecycle state.
    #[default]
    pub status: ConnectionStatus,
    /// Free-form data.
    pub meta: Option<Value>,
    /// When it stops counting as active, if ever.
    pub expires_at: Option<Timestamp>,
    /// When it was created (or revived).
    pub created_at: Option<Timestamp>,
    /// When it was last changed.
    pub updated_at: Option<Timestamp>,
    /// When it was trashed.
    pub deleted_at: Option<Timestamp>,
}

impl Connection {
    /// Live (not trashed) connections.
    pub fn live() -> Builder<Self> {
        Self::query().filter(Self::deleted_at.is_null())
    }

    /// Trashed connections only.
    pub fn trashed() -> Builder<Self> {
        Self::query().filter(Self::deleted_at.is_not_null())
    }

    /// The live connections `connector` made.
    ///
    /// # Errors
    ///
    /// [`UnsupportedKey`](crate::ConnectionsError::UnsupportedKey) when the reference's key
    /// isn't an integer.
    pub fn from_connector(connector: &ModelRef) -> crate::Result<Builder<Self>> {
        Ok(Self::live()
            .filter(Self::connector_type.eq(connector.kind.as_str()))
            .filter(Self::connector_id.eq(crate::actions::support::key(connector)?)))
    }

    /// Live and active: not trashed, accepted and not expired (PHP's `active` scope on its
    /// soft-deleting query).
    pub fn is_live_and_active() -> Condition {
        Self::deleted_at.is_null()
            & Self::status.eq(ConnectionStatus::Accepted)
            & (Self::expires_at.is_null() | Self::expires_at.gt(time::now()))
    }

    /// Expired: an expiry at or before now (PHP's `expired` scope).
    pub fn has_expired() -> Condition {
        Self::expires_at.is_not_null() & Self::expires_at.le(time::now())
    }

    /// Expiring within `days` days from now, not yet expired (PHP's `expiringSoon` scope).
    pub fn expires_within(days: u32) -> Condition {
        let now = time::now();
        Self::expires_at.is_not_null() & Self::expires_at.gt(now) & Self::expires_at.le(time::add_days(now, days))
    }

    /// Stores a grant that covers `permission`: the permission itself, `*`, or a trailing
    /// segment wildcard (PHP's `withPermission` scope). Status-agnostic; other pattern shapes
    /// (`posts.*.edit`) only [`has_permission`](Self::has_permission) finds.
    pub fn grants(permission: &str) -> Condition {
        let mut patterns = granting_patterns(permission).into_iter();
        let first = patterns.next().unwrap_or_default();
        patterns.fold(Self::permissions.json_contains(first), |condition, pattern| {
            condition | Self::permissions.json_contains(pattern)
        })
    }

    /// The connector, as a morph name and key.
    pub fn connector(&self) -> ModelRef {
        ModelRef::new(self.connector_type.clone(), self.connector_id)
    }

    /// The connectable, as a morph name and key.
    pub fn connectable(&self) -> ModelRef {
        ModelRef::new(self.connectable_type.clone(), self.connectable_id)
    }

    /// The stored permissions, in order.
    pub fn granted(&self) -> &[String] {
        &self.permissions.0
    }

    /// Whether a stored grant covers `permission` (`*` covers any, `posts.*` its family).
    pub fn has_permission(&self, permission: &str) -> bool {
        self.granted()
            .iter()
            .any(|granted| wildcard_matches(granted, permission))
    }

    /// Whether any of `permissions` is covered.
    pub fn has_any_permission<S: AsRef<str>>(&self, permissions: &[S]) -> bool {
        permissions
            .iter()
            .any(|permission| self.has_permission(permission.as_ref()))
    }

    /// Whether every one of `permissions` is covered.
    pub fn has_all_permissions<S: AsRef<str>>(&self, permissions: &[S]) -> bool {
        permissions
            .iter()
            .all(|permission| self.has_permission(permission.as_ref()))
    }

    /// Whether it waits to be accepted.
    pub fn is_pending(&self) -> bool {
        self.status == ConnectionStatus::Pending
    }

    /// Whether it was accepted.
    pub fn is_accepted(&self) -> bool {
        self.status == ConnectionStatus::Accepted
    }

    /// Whether it is blocked.
    pub fn is_blocked(&self) -> bool {
        self.status == ConnectionStatus::Blocked
    }

    /// Whether its expiry has passed.
    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|expires_at| expires_at <= time::now())
    }

    /// Whether it counts for access checks: accepted and not expired.
    pub fn is_active(&self) -> bool {
        self.is_accepted() && !self.is_expired()
    }

    /// Whether it was trashed (disconnected or pruned).
    pub fn is_trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// A value of the meta bag by dot path (`"nested.level"`), or `None` (PHP's `meta($key)`).
    pub fn meta_value(&self, path: &str) -> Option<&Value> {
        let meta = self.meta.as_ref()?;
        let mut segments = path.split('.');
        let mut current = meta.get(segments.next()?)?;
        for segment in segments {
            current = match current {
                Value::Object(map) => map.get(segment)?,
                Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(current)
    }
}

/// Builds connection rows: accepted, no permissions, between `connector` #random and
/// `connectable` #random, like the PHP factory.
#[factory(Connection)]
pub struct ConnectionFactory;

impl ConnectionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Connection> {
        create!(Connection {
            connector_type: "connector",
            connector_id: crate::keys::fake(fake),
            connectable_type: "connectable",
            connectable_id: crate::keys::fake(fake),
            permissions: Json(Vec::<String>::new()),
            status: ConnectionStatus::Accepted,
        })
    }

    /// Expired a day ago.
    #[must_use]
    pub fn expired(self) -> Self {
        self.state(|connection, _| connection.expires_at(Some(time::days_ago(1))))
    }

    /// Pending (an invitation).
    #[must_use]
    pub fn pending(self) -> Self {
        self.state(|connection, _| connection.status(ConnectionStatus::Pending))
    }

    /// Blocked.
    #[must_use]
    pub fn blocked(self) -> Self {
        self.state(|connection, _| connection.status(ConnectionStatus::Blocked))
    }
}
