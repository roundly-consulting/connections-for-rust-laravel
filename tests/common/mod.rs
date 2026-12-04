//! The test application: the provider with `User` and `Team` host models on an in-memory
//! database (or the CI leg's PostgreSQL).

#![allow(dead_code)]

use connections_for_rust_laravel::{ConnectionsServiceProvider, HasConnections};
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::time::Timestamp;

laravel::db::migrations!(pub fn host_migrations = "tests/migrations");

pub const DIR: &str = env!("CARGO_MANIFEST_DIR");

/// A host model that connects.
#[model(morph = "user")]
pub struct User {
    pub id: i64,
    #[default]
    pub name: String,
}

impl HasConnections for User {}

/// A host model connected to.
#[model(morph = "team")]
pub struct Team {
    pub id: i64,
    #[default]
    pub name: String,
}

impl HasConnections for Team {}

/// In-memory SQLite, unless the CI leg sets `DB_CONNECTION` and `DATABASE_URL`.
pub fn database() -> [(&'static str, String); 2] {
    [
        (
            "DB_CONNECTION",
            std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned()),
        ),
        (
            "DATABASE_URL",
            std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned()),
        ),
    ]
}

/// The application builder every test starts from.
pub fn configure() -> ApplicationBuilder {
    testing_for_rust_laravel::app::configure(DIR, ConnectionsServiceProvider)
        .with_envs(database())
        .with_env("QUEUE_CONNECTION", "sync")
        .with_migrations(host_migrations())
        .refresh_database()
}

/// The default test application.
pub fn create() -> Application {
    configure().create()
}

/// Access checks off: inactive connections count.
pub fn lenient() -> Application {
    configure()
        .with_env("CONNECTIONS_ENFORCE_ACTIVE_ON_CHECK", "false")
        .create()
}

/// 2026-10-02 08:00:00 UTC, the contract scenario's clock.
pub fn contract_now() -> Timestamp {
    "2026-10-02T08:00:00Z".parse().unwrap_or_default()
}

/// A saved user.
pub async fn user() -> laravel::Result<User> {
    create!(User { name: "Ada" }).await
}

/// A saved team.
pub async fn team() -> laravel::Result<Team> {
    create!(Team { name: "Acme" }).await
}
