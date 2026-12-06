//! Connections for Laravel Rust: typed, permissioned relationships between any two models.
//!
//! A connection points from a connector (a user) to a connectable (a team, a project) and
//! carries a permission set with wildcards (`posts.*`, `*`), a status (pending, accepted,
//! blocked), an optional expiry and free-form meta. Disconnects are soft, so a block outlives
//! them. The Rust twin of `connections-for-laravel`: same table, same rules.
//!
//! The public API comes in three layers that run the same code:
//!
//! - [`connections()`]: the facade stand-in, resolving the [`ConnectionsApi`] contract from the
//!   container (a test can swap in [`ConnectionsFake`]); [`between()`] / [`from()`] build on it,
//!   and so does the [`HasConnections`] trait for host models;
//! - [`ConnectionsManager`]: the contract's implementation, for dependency injection;
//! - [`actions`]: the use cases themselves.
//!
//! Register [`ConnectionsServiceProvider`] in your application:
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(connections_for_rust_laravel::ConnectionsServiceProvider);
//! });
//! ```

use laravel::container::Inject;

pub mod actions;
mod cache;
/// The `connections:*` console commands.
pub mod commands;
mod config;
mod contract;
pub mod data;
mod error;
pub mod events;
mod expiry;
mod fake;
mod keys;
mod manager;
mod matching;
pub mod models;
mod pending;
mod provider;
mod status;
mod time;
mod traits;

pub use cache::key_for as cache_key;
pub use config::ConnectionsConfig;
pub use contract::ConnectionsApi;
pub use data::{
    ConnectionData, ConnectionQuery, PermissionCheck, PermissionSet, Require, SyncResult, SyncTarget, Timing,
};
pub use error::{ConnectionsError, Result};
pub use expiry::{Expiry, InvalidExpiry};
pub use fake::{ConnectionsFake, RecordedOperation, Verb};
pub use keys::{HostKey, host_key_type};
pub use manager::ConnectionsManager;
pub use matching::{granting_patterns, wildcard_matches};
pub use models::{Connection, ConnectionFactory};
// Hosts read the status labels (`Helpers`) without adding the enums crate themselves.
pub use enums_for_rust_laravel::Helpers;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};
pub use pending::{PairPermissions, PendingConnection, between, from};
pub use provider::ConnectionsServiceProvider;
pub use status::{ConnectionStatus, UnknownStatus};
pub use traits::{Connectable, HasConnections};

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) outside a running
/// application (never a panic), or the container's error when the provider isn't registered.
pub async fn connections() -> laravel::Result<Inject<dyn ConnectionsApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn ConnectionsApi>().await
}
