use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::support;
use crate::cache;
use crate::data::{PermissionCheck, Require};
use crate::error::Result;
use crate::models::Connection;

/// Whether a pair's connection grants permissions (PHP `hasPermissionThroughConnection`,
/// `hasAnyPermissionThroughConnection`, `hasAllPermissionsThroughConnection`).
///
/// Wildcards count (`*`, `posts.*`). While `CONNECTIONS_ENFORCE_ACTIVE_ON_CHECK` is on only an
/// active connection grants anything. The pair's connection is read once per request, command or
/// job (`CONNECTIONS_CACHE_ENABLED`); writes forget it, and a forced check reads it again.
#[derive(Debug, Clone, Copy, Default)]
pub struct CheckPermissions;

impl CheckPermissions {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Whether `check` holds through `connector`'s connection to `connectable`.
    ///
    /// # Errors
    ///
    /// A non-integer key, or a database failure.
    pub async fn execute(&self, connector: &ModelRef, connectable: &ModelRef, check: &PermissionCheck) -> Result<bool> {
        let config = support::config()?;
        let connection = if config.cache_enabled {
            let key = cache::key_for(connector, connectable);
            match cache::get(&key).await {
                Some(cached) if !check.force => cached,
                _ => {
                    let connection = support::find(connector, connectable).await?;
                    cache::put(key, connection.clone()).await;
                    connection
                }
            }
        } else {
            support::find(connector, connectable).await?
        };
        let grants = |permission: &String| {
            connection.as_ref().is_some_and(|connection: &Connection| {
                (!config.enforce_active_on_check || connection.is_active()) && connection.has_permission(permission)
            })
        };
        Ok(match check.require {
            Require::Any => check.permissions.iter().any(grants),
            Require::All => check.permissions.iter().all(grants),
        })
    }
}
