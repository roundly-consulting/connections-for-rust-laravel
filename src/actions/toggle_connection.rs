use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::connections_exist::ConnectionsExist;
use super::create_connection::CreateConnection;
use super::disconnect_connection::DisconnectConnection;
use crate::data::{ConnectionData, ConnectionQuery};
use crate::error::Result;
use crate::models::Connection;

/// Disconnects a pair that is connected, connects one that isn't.
///
/// "Connected" is [`is_connected_to`](crate::HasConnections::is_connected_to)'s answer: an active
/// connection while access checks are enforced. Connecting over a stored but inactive row
/// (pending, blocked, expired) keeps its status and expiry: a toggle never lifts a block or
/// renews an expiry.
#[derive(Debug, Clone, Copy, Default)]
pub struct ToggleConnection {
    exists: ConnectionsExist,
    create: CreateConnection,
    disconnect: DisconnectConnection,
}

impl ToggleConnection {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggles the pair: `None` after a disconnect, the connection after a connect with `data`.
    ///
    /// # Errors
    ///
    /// A refused status, a non-integer key, or a database failure.
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectable: &ModelRef,
        data: ConnectionData,
    ) -> Result<Option<Connection>> {
        let query = ConnectionQuery::from_connector(connector)
            .connectable(connectable)
            .checked();
        if self.exists.execute(&query).await? {
            self.disconnect.execute(connector, connectable).await?;
            return Ok(None);
        }
        Ok(Some(self.create.execute(connector, connectable, data).await?))
    }
}
