use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::check_permissions::CheckPermissions;
use super::support;
use crate::data::PermissionCheck;
use crate::error::Result;

/// The PHP Gate hook's answer, for a host policy to call: `Some(true)` when `user`'s connection
/// to `target` grants `ability`, otherwise `None` so the policy's own outcome stands. It never
/// denies.
///
/// With `CONNECTIONS_GATE_WILDCARDS=false` only a grant naming the exact ability answers, so a
/// stored `*` or `posts.*` doesn't (the direct permission checks keep honouring them).
///
/// Laravel Rust has no global gate hooks; call it first in a policy method to let a connection
/// grant before the policy's own rules (PHP's `before` mode), or last to let it answer only what
/// the policy left open (`after` mode).
#[derive(Debug, Clone, Copy, Default)]
pub struct AuthorizeThroughConnection {
    check: CheckPermissions,
}

impl AuthorizeThroughConnection {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Some(true)` when the connection grants `ability`, else `None`.
    ///
    /// # Errors
    ///
    /// A non-integer key, or a database failure.
    pub async fn execute(&self, user: &ModelRef, ability: &str, target: &ModelRef) -> Result<Option<bool>> {
        if !self.check.execute(user, target, &PermissionCheck::one(ability)).await? {
            return Ok(None);
        }
        if !support::config()?.gate_wildcards && !grants_exactly(user, ability, target).await? {
            return Ok(None);
        }
        Ok(Some(true))
    }
}

async fn grants_exactly(user: &ModelRef, ability: &str, target: &ModelRef) -> Result<bool> {
    // An ability that is itself a pattern could only match a stored pattern.
    if ability.contains('*') {
        return Ok(false);
    }
    Ok(support::find(user, target)
        .await?
        .is_some_and(|connection| connection.granted().iter().any(|granted| granted == ability)))
}
