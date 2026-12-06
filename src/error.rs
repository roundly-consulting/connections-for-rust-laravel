//! The package's errors (the PHP `ConnectionsException` family), with the PHP messages.

use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::status::ConnectionStatus;

/// Everything the package can fail with.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
pub enum ConnectionsError {
    /// The pair has no live connection (`ConnectionNotFound`).
    #[error(
        "No connection exists between [{}:{}] and [{}:{}].",
        connector.kind,
        connector.id,
        connectable.kind,
        connectable.id
    )]
    #[status(404)]
    NotFound {
        /// The connector.
        connector: ModelRef,
        /// The connectable.
        connectable: ModelRef,
    },

    /// The status machine refuses the move (`InvalidStatusTransition::from`).
    #[error("A connection cannot move from [{from}] to [{to}].")]
    #[status(409)]
    InvalidTransition {
        /// The current status.
        from: ConnectionStatus,
        /// The requested status.
        to: ConnectionStatus,
    },

    /// A connect-side verb tried to lift a block (`InvalidStatusTransition::blocked`); only
    /// `accept` may.
    #[error("The connection is blocked; only accept() may lift a block, not a move to [{0}].")]
    #[status(409)]
    Blocked(ConnectionStatus),

    /// A pair verb without a connectable (`MissingConnectable::make`).
    #[error("No connectable model was provided. Call to() or between() before a terminal verb.")]
    MissingConnectable,

    /// A bulk verb without connectables (`MissingConnectable::collection`).
    #[error("No connectables were provided. Call toMany() with at least one model before a bulk verb.")]
    MissingConnectables,

    /// A model whose key the table can't store: an integer (`CONNECTIONS_KEY_TYPE=bigint`), or a
    /// UUID / ULID with the `uuid-keys` / `ulid-keys` feature, each in its canonical spelling.
    #[error("The model [{model}] has a key the connections table cannot store: only {kind} keys are supported.", model = .0, kind = crate::keys::described())]
    UnsupportedKey(String),

    /// A database or framework failure.
    #[error("{0}")]
    Framework(laravel::Error),
}

impl From<laravel::Error> for ConnectionsError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl ConnectionsError {
    /// The error as it is, when a framework error wraps one.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        error.downcast_ref::<Self>().cloned().unwrap_or(Self::Framework(error))
    }

    /// Whether a unique index refused the write (a racing first connect).
    pub(crate) fn is_unique_violation(&self) -> bool {
        matches!(self, Self::Framework(error) if laravel::db::is_unique_violation(error))
    }
}

/// The package's result.
pub type Result<T, E = ConnectionsError> = std::result::Result<T, E>;
