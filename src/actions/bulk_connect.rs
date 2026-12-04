use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::create_connection::CreateConnection;
use super::support;
use crate::data::ConnectionData;
use crate::error::Result;
use crate::models::Connection;

/// Connects a connector to many connectables in one transaction. Each goes through
/// [`CreateConnection`], so events and the cache stay right; one failure rolls them all back.
#[derive(Debug, Clone, Copy, Default)]
pub struct BulkConnect {
    create: CreateConnection,
}

impl BulkConnect {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Connects `connector` to each of `connectables` with `data`, in order.
    ///
    /// # Errors
    ///
    /// The first connect that fails (nothing is kept then).
    pub async fn execute(
        &self,
        connector: &ModelRef,
        connectables: &[ModelRef],
        data: ConnectionData,
    ) -> Result<Vec<Connection>> {
        let create = self.create;
        support::transaction(async || {
            let mut connections = Vec::with_capacity(connectables.len());
            for connectable in connectables {
                connections.push(create.execute(connector, connectable, data.clone()).await?);
            }
            Ok(connections)
        })
        .await
    }
}
