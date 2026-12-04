use super::list_connections::ListConnections;
use crate::data::ConnectionQuery;
use crate::error::Result;
use crate::events::{self, ConnectionExpiring};
use crate::time;

/// Dispatches `ConnectionExpiring` for every live connection expiring within the next days
/// (`connections:notify-expiring`).
#[derive(Debug, Clone, Copy, Default)]
pub struct NotifyExpiringConnections {
    list: ListConnections,
}

impl NotifyExpiringConnections {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Notifies about the connections expiring within `days` days; how many.
    ///
    /// # Errors
    ///
    /// A database or listener failure.
    pub async fn execute(&self, days: u32) -> Result<u64> {
        let mut count = 0;
        for connection in self.list.execute(&ConnectionQuery::all().expiring_within(days)).await? {
            let days_until_expiry = connection.expires_at.map_or(0, time::days_until);
            events::dispatch(ConnectionExpiring {
                connection,
                days_until_expiry,
            })
            .await?;
            count += 1;
        }
        Ok(count)
    }
}
