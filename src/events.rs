//! The package's events, with the PHP twin's names and payloads.
//!
//! Each waits for the surrounding transaction to commit (immediately outside one), so a write
//! that rolls back never announces itself, as the PHP events implement
//! `ShouldDispatchAfterCommit`. `CONNECTIONS_EVENTS_ENABLED=false` silences them all.

use laravel::event::Event;

use crate::models::Connection;

/// A pair was connected afresh (a new row, or a trashed one revived).
#[derive(Debug, Clone, Event)]
pub struct ConnectionCreated {
    /// The connection.
    pub connection: Connection,
}

/// A fresh connection started pending: an invitation (after [`ConnectionCreated`]).
#[derive(Debug, Clone, Event)]
pub struct ConnectionInvited {
    /// The connection.
    pub connection: Connection,
}

/// A connection was accepted (an invitation, or a block lifted).
#[derive(Debug, Clone, Event)]
pub struct ConnectionAccepted {
    /// The connection.
    pub connection: Connection,
}

/// A connection was blocked.
#[derive(Debug, Clone, Event)]
pub struct ConnectionBlocked {
    /// The connection.
    pub connection: Connection,
}

/// An existing connection was written over (connect again, extend).
#[derive(Debug, Clone, Event)]
pub struct ConnectionUpdated {
    /// The connection.
    pub connection: Connection,
}

/// A connection was disconnected (trashed).
#[derive(Debug, Clone, Event)]
pub struct ConnectionRemoved {
    /// The connection, as trashed.
    pub connection: Connection,
}

/// A trashed connection was restored (reconnect, or a blocked pair connected again).
#[derive(Debug, Clone, Event)]
pub struct ConnectionRestored {
    /// The connection.
    pub connection: Connection,
}

/// A connection's permissions changed.
#[derive(Debug, Clone, Event)]
pub struct ConnectionPermissionsChanged {
    /// The connection, as stored after the change.
    pub connection: Connection,
    /// The permissions before.
    pub previous: Vec<String>,
    /// The permissions after.
    pub current: Vec<String>,
}

/// A connection expires soon (`connections:notify-expiring`).
#[derive(Debug, Clone, Event)]
pub struct ConnectionExpiring {
    /// The connection.
    pub connection: Connection,
    /// Whole days until it expires, rounded up.
    pub days_until_expiry: i64,
}

/// Dispatches `event` unless `CONNECTIONS_EVENTS_ENABLED` is off.
pub(crate) async fn dispatch<E: Send + Sync + 'static>(event: E) -> laravel::Result<()> {
    if laravel::config().section::<crate::ConnectionsConfig>().events_enabled {
        laravel::event::dispatch(event).await?;
    }
    Ok(())
}
