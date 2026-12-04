//! The per-request connection cache (PHP's container-scoped `Cache`).
//!
//! Entries live in the current context's memo storage: one request, one command or one queued
//! job. A new context never sees another's entries, so a permission revoked elsewhere stops
//! authorizing on the next request or job at the latest. Outside a context nothing is cached.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::context::Context;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::models::Connection;

#[derive(Default)]
struct Store(Mutex<HashMap<String, Option<Connection>>>);

/// The current context's store (memoized for as long as the context lasts), or `None` outside
/// one.
async fn store() -> Option<Arc<Store>> {
    Context::current()?;
    Some(laravel::context::once(async || Arc::new(Store::default())).await)
}

/// The cache key of a pair: `Connector#user#1#Connectable#team#2`, as in PHP. A string key that
/// reads as an integer (`"007"`) is that integer, the row the database finds for it, so every
/// spelling of a pair shares one entry.
#[must_use]
pub fn key_for(connector: &ModelRef, connectable: &ModelRef) -> String {
    format!(
        "Connector#{}#{}#Connectable#{}#{}",
        connector.kind,
        canonical_id(connector),
        connectable.kind,
        canonical_id(connectable)
    )
}

fn canonical_id(model: &ModelRef) -> String {
    match &model.id {
        RefKey::Int(id) => id.to_string(),
        RefKey::String(text) => text.parse::<i64>().map_or_else(|_| text.clone(), |id| id.to_string()),
    }
}

/// The cached lookup of `key`: `Some(None)` when the pair was looked up and had no connection.
pub(crate) async fn get(key: &str) -> Option<Option<Connection>> {
    let store = store().await?;
    let entries = store.0.lock().unwrap_or_else(PoisonError::into_inner);
    entries.get(key).cloned()
}

/// Remembers the lookup of `key`.
pub(crate) async fn put(key: String, connection: Option<Connection>) {
    if let Some(store) = store().await {
        store
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, connection);
    }
}

/// Forgets the lookup of `key`.
pub(crate) async fn forget(key: &str) {
    if let Some(store) = store().await {
        store.0.lock().unwrap_or_else(PoisonError::into_inner).remove(key);
    }
}

/// Forgets every lookup of the current context.
pub(crate) async fn flush() {
    if let Some(store) = store().await {
        store.0.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
}
