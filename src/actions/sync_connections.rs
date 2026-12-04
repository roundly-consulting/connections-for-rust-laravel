use laravel::model::update;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::create_connection::CreateConnection;
use super::support;
use crate::cache;
use crate::data::{ConnectionData, SyncResult, SyncTarget};
use crate::error::Result;
use crate::events::{self, ConnectionRemoved};
use crate::models::Connection;
use crate::time;

/// Reconciles a connector's connections to exactly the given set: connects what is missing,
/// disconnects the extras and updates the overlap. One transaction: a failing item rolls the whole
/// reconcile back. A model listed twice is written once, with its last target's values.
#[derive(Debug, Clone, Copy, Default)]
pub struct SyncConnections {
    create: CreateConnection,
}

impl SyncConnections {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Syncs `connector`'s connections to `targets`.
    ///
    /// # Errors
    ///
    /// A refused status, a non-integer key, or a database failure (nothing is kept then).
    pub async fn execute(&self, connector: &ModelRef, targets: Vec<SyncTarget>) -> Result<SyncResult> {
        let create = self.create;
        let connector_id = support::key(connector)?;
        let mut desired: Vec<(String, SyncTarget)> = Vec::new();
        for target in targets {
            let key = format!("{}#{}", target.model.kind, support::key(&target.model)?);
            match desired.iter_mut().find(|(existing, _)| *existing == key) {
                Some(slot) => slot.1 = target,
                None => desired.push((key, target)),
            }
        }
        support::transaction(async || {
            let mut result = SyncResult::default();
            for (_, target) in &desired {
                let existed = support::find(connector, &target.model).await?.is_some();
                let data = ConnectionData {
                    permissions: target.permissions.clone(),
                    expires_at: target.expires_at,
                    meta: target.meta.clone(),
                    ..ConnectionData::default()
                };
                create.execute(connector, &target.model, data).await?;
                let key = support::key(&target.model)?;
                if existed {
                    result.updated.push(key);
                } else {
                    result.attached.push(key);
                }
            }
            let current = Connection::live()
                .filter(Connection::connector_type.eq(connector.kind.as_str()))
                .filter(Connection::connector_id.eq(connector_id))
                .order_by(Connection::id)
                .get()
                .await?;
            for mut connection in current {
                let key = format!("{}#{}", connection.connectable_type, connection.connectable_id);
                if desired.iter().any(|(wanted, _)| *wanted == key) {
                    continue;
                }
                update!(connection {
                    deleted_at: Some(time::now())
                })
                .await?;
                cache::forget(&cache::key_for(connector, &connection.connectable())).await;
                result.detached.push(connection.connectable_id);
                events::dispatch(ConnectionRemoved { connection }).await?;
            }
            Ok(result)
        })
        .await
    }
}
