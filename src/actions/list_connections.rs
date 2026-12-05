use laravel::db::Builder;

use super::support;
use crate::data::{ConnectionQuery, Timing};
use crate::error::Result;
use crate::models::Connection;

/// The live connections a [`ConnectionQuery`] selects, oldest first.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListConnections;

impl ListConnections {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// The connections `query` selects.
    ///
    /// # Errors
    ///
    /// A non-integer key, or a database failure.
    pub async fn execute(&self, query: &ConnectionQuery) -> Result<Vec<Connection>> {
        Ok(builder(query)?.order_by(Connection::id).get().await?)
    }
}

/// The query builder for `query`.
pub(crate) fn builder(query: &ConnectionQuery) -> Result<Builder<Connection>> {
    let mut builder = Connection::live();
    if let Some(connector) = &query.connector {
        builder = builder
            .filter(Connection::connector_type.eq(connector.kind.as_str()))
            .filter(Connection::connector_id.eq(support::key(connector)?));
    }
    if let Some(kind) = &query.connector_type {
        builder = builder.filter(Connection::connector_type.eq(kind.as_str()));
    }
    if let Some(connectable) = &query.connectable {
        builder = builder
            .filter(Connection::connectable_type.eq(connectable.kind.as_str()))
            .filter(Connection::connectable_id.eq(support::key(connectable)?));
    }
    if let Some(kind) = &query.connectable_type {
        builder = builder.filter(Connection::connectable_type.eq(kind.as_str()));
    }
    builder = match query.timing {
        Some(Timing::Active) => builder.filter(Connection::is_live_and_active()),
        Some(Timing::Expired) => builder.filter(Connection::has_expired()),
        Some(Timing::ExpiringWithin(days)) => builder.filter(Connection::expires_within(days)),
        None => builder,
    };
    if let Some(permission) = &query.permission {
        builder = builder.filter(Connection::grants(permission));
    }
    if query.checked && support::config()?.enforce_active_on_check {
        builder = builder.filter(Connection::is_live_and_active());
    }
    Ok(builder)
}
