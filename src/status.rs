//! A connection's lifecycle state.

use std::fmt;
use std::str::FromStr;

use enums_for_rust_laravel::Helpers;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// The lifecycle state of a connection (PHP `ConnectionStatus`), stored as `pending`, `accepted`
/// or `blocked`.
///
/// A connection is created in one of these states (`CONNECTIONS_DEFAULT_STATUS` by default) and
/// moves between them through `accept` and `block` (see [`can_transition_to`]). Only an
/// accepted, unexpired connection is active for access checks.
///
/// [`can_transition_to`]: ConnectionStatus::can_transition_to
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    /// An invitation, waiting to be accepted.
    Pending,
    /// A live connection.
    #[default]
    Accepted,
    /// A blocked connection: only `accept` lifts it.
    Blocked,
}

impl ConnectionStatus {
    /// Every case, in declaration order.
    pub const ALL: [Self; 3] = [Self::Pending, Self::Accepted, Self::Blocked];

    /// The stored value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Blocked => "blocked",
        }
    }

    /// Whether a move from this state to `target` is allowed.
    ///
    /// Accepting is allowed from pending or blocked (accepting a blocked connection is the
    /// explicit unblock), blocking from any state, nothing moves back to pending, and staying in
    /// the current state is always allowed. The connect-side verbs (connect, invite, toggle,
    /// sync) are stricter still and never lift a block.
    #[must_use]
    pub const fn can_transition_to(self, target: Self) -> bool {
        match target {
            Self::Accepted | Self::Blocked => true,
            Self::Pending => matches!(self, Self::Pending),
        }
    }
}

impl fmt::Display for ConnectionStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A text that names no status (`CONNECTIONS_DEFAULT_STATUS=active`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a connection status: expected one of pending, accepted, blocked")]
pub struct UnknownStatus(pub String);

impl FromStr for ConnectionStatus {
    type Err = UnknownStatus;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == text.trim())
            .ok_or_else(|| UnknownStatus(text.to_owned()))
    }
}

impl From<&str> for ConnectionStatus {
    /// A default written in code (`default = "accepted"`).
    ///
    /// # Panics
    ///
    /// Panics when the text names no status: a bad default is a bug in the package.
    fn from(text: &str) -> Self {
        match text.parse() {
            Ok(status) => status,
            Err(error) => panic!("the default `{text}` is invalid: {error}"),
        }
    }
}
