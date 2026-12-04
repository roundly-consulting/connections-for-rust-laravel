//! What every action shares (PHP's `ResolvesConnections`, `GuardsStatusTransitions` and
//! `ResolvesConfigDefaults` concerns).

use laravel::db::Builder;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::cache;
use crate::config::ConnectionsConfig;
use crate::data::PermissionSet;
use crate::error::{ConnectionsError, Result};
use crate::models::Connection;
use crate::status::ConnectionStatus;
use crate::time;

/// The package settings.
pub(crate) fn config() -> ConnectionsConfig {
    laravel::config().section::<ConnectionsConfig>().clone()
}

/// A model's integer key (only `bigint` keys are supported).
pub(crate) fn key(model: &ModelRef) -> Result<i64> {
    model
        .id
        .to_string()
        .parse()
        .map_err(|_| ConnectionsError::UnsupportedKey(format!("{}:{}", model.kind, model.id)))
}

/// Every row of the pair, trashed included (the unique index spans them all).
pub(crate) fn any_pair(connector: &ModelRef, connectable: &ModelRef) -> Result<Builder<Connection>> {
    Ok(Connection::query()
        .filter(Connection::connector_type.eq(connector.kind.as_str()))
        .filter(Connection::connector_id.eq(key(connector)?))
        .filter(Connection::connectable_type.eq(connectable.kind.as_str()))
        .filter(Connection::connectable_id.eq(key(connectable)?)))
}

/// The pair's live row.
pub(crate) fn live_pair(connector: &ModelRef, connectable: &ModelRef) -> Result<Builder<Connection>> {
    Ok(any_pair(connector, connectable)?.filter(Connection::deleted_at.is_null()))
}

/// The pair's live connection, in any status.
pub(crate) async fn find(connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
    Ok(live_pair(connector, connectable)?.first().await?)
}

/// The pair's live connection, or [`ConnectionsError::NotFound`].
pub(crate) async fn find_or_fail(connector: &ModelRef, connectable: &ModelRef) -> Result<Connection> {
    find(connector, connectable)
        .await?
        .ok_or_else(|| not_found(connector, connectable))
}

/// The error for a pair without a live connection.
pub(crate) fn not_found(connector: &ModelRef, connectable: &ModelRef) -> ConnectionsError {
    ConnectionsError::NotFound {
        connector: connector.clone(),
        connectable: connectable.clone(),
    }
}

/// The pair's trashed row.
pub(crate) async fn find_trashed(connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
    Ok(any_pair(connector, connectable)?
        .filter(Connection::deleted_at.is_not_null())
        .first()
        .await?)
}

/// The pair's single row, live or trashed, locked for the rest of the transaction.
pub(crate) async fn find_any_for_update(connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
    Ok(any_pair(connector, connectable)?.lock_for_update().first().await?)
}

/// Like [`find_any_for_update`], but locks only a row that exists: a plain read probes first. On
/// `InnoDB` a locking read that matches nothing takes a gap lock, and two writers holding one each
/// then deadlock on their inserts instead of one losing on the unique index.
pub(crate) async fn lock_existing(connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
    if !any_pair(connector, connectable)?.exists().await? {
        return Ok(None);
    }
    find_any_for_update(connector, connectable).await
}

/// The pair's live row locked for the rest of the transaction, probing without a lock first
/// (see [`lock_existing`]).
pub(crate) async fn lock_live(connector: &ModelRef, connectable: &ModelRef) -> Result<Option<Connection>> {
    if !live_pair(connector, connectable)?.exists().await? {
        return Ok(None);
    }
    Ok(live_pair(connector, connectable)?.lock_for_update().first().await?)
}

/// Forgets the pair's cached lookup.
pub(crate) async fn invalidate(connector: &ModelRef, connectable: &ModelRef) {
    cache::forget(&cache::key_for(connector, connectable)).await;
}

/// Runs `work` in a transaction (a savepoint when one is open), three attempts on a deadlock.
pub(crate) async fn transaction<T, F>(work: F) -> Result<T>
where
    F: AsyncFnOnce() -> Result<T> + Clone,
{
    laravel::db::transaction_with_attempts(3, async move |_tx| work().await.map_err(laravel::Error::from))
        .await
        .map_err(ConnectionsError::lift)
}

/// Refuses a move the status machine doesn't allow.
pub(crate) fn guard_transition(current: ConnectionStatus, target: ConnectionStatus) -> Result<()> {
    if current.can_transition_to(target) {
        Ok(())
    } else {
        Err(ConnectionsError::InvalidTransition {
            from: current,
            to: target,
        })
    }
}

/// The connect-side guard (connect, invite, toggle, sync): on top of the status machine, a block
/// is never lifted here; only accept may.
pub(crate) fn guard_connect_transition(current: ConnectionStatus, target: ConnectionStatus) -> Result<()> {
    if current == ConnectionStatus::Blocked && target != ConnectionStatus::Blocked {
        return Err(ConnectionsError::Blocked(target));
    }
    guard_transition(current, target)
}

/// The caller's permissions, else the configured defaults.
pub(crate) fn resolve_permissions(permissions: Option<&Vec<String>>, config: &ConnectionsConfig) -> Vec<String> {
    match permissions {
        Some(permissions) => PermissionSet::new(permissions.iter().cloned()).into_vec(),
        None => PermissionSet::new(config.default_permissions.iter().cloned()).into_vec(),
    }
}

/// The caller's expiry, else now plus the configured default, else none.
pub(crate) fn resolve_expiry(
    expires_at: Option<laravel::time::Timestamp>,
    config: &ConnectionsConfig,
) -> Option<laravel::time::Timestamp> {
    match expires_at {
        Some(expires_at) => Some(time::second(expires_at)),
        None => config
            .expiry_default
            .map(|expiry| time::second(expiry.add_to(time::now()))),
    }
}
