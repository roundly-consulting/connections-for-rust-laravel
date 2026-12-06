//! A bad setting stops the application at boot, naming the variable.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
// The test app runs async tests that only read config.
#![allow(clippy::unused_async)]

mod common;

use connections_for_rust_laravel::{ConnectionStatus, ConnectionsConfig, Expiry};
use laravel::testing::prelude::*;

/// Boots an app with `name=value` and returns the boot error's message.
async fn refused(name: &'static str, value: &'static str) -> String {
    let app = common::configure().with_envs([(name, value)]).create();
    match app.boot().await {
        Ok(()) => panic!("{name}={value} booted"),
        Err(error) => error.to_string(),
    }
}

#[tokio::test]
async fn another_table_stops_the_app() {
    let message = refused("CONNECTIONS_TABLE", "links").await;
    assert!(message.contains("CONNECTIONS_TABLE"), "{message}");
}

#[tokio::test]
async fn a_non_bigint_key_type_stops_the_app() {
    let message = refused("CONNECTIONS_KEY_TYPE", "uuid").await;
    assert!(message.contains("CONNECTIONS_KEY_TYPE"), "{message}");
}

#[laravel::test(app = common::create)]
async fn a_blank_default_permission_set_in_code_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let mut config = laravel::config().section::<ConnectionsConfig>().clone();
    assert!(config.validate().is_ok());
    config.default_permissions = vec!["a".into(), " ".into()];
    let message = config
        .validate()
        .err()
        .map_or_else(String::new, |error| error.to_string());
    assert!(message.contains("CONNECTIONS_DEFAULT_PERMISSIONS"), "{message}");
    Ok(())
}

#[test]
#[should_panic(expected = "CONNECTIONS_DEFAULT_STATUS")]
fn an_unknown_default_status_stops_the_app() {
    let _ = common::configure()
        .with_envs([("CONNECTIONS_DEFAULT_STATUS", "maybe")])
        .create();
}

#[test]
#[should_panic(expected = "CONNECTIONS_EXPIRY_DEFAULT")]
fn a_bad_default_expiry_stops_the_app() {
    let _ = common::configure()
        .with_envs([("CONNECTIONS_EXPIRY_DEFAULT", "soon")])
        .create();
}

#[test]
#[should_panic(expected = "CONNECTIONS_CACHE_ENABLED")]
fn a_bad_flag_stops_the_app() {
    let _ = common::configure()
        .with_envs([("CONNECTIONS_CACHE_ENABLED", "perhaps")])
        .create();
}

fn tuned() -> Application {
    common::configure()
        .with_envs([
            ("CONNECTIONS_EXPIRY_DEFAULT", "86400"),
            ("CONNECTIONS_DEFAULT_STATUS", "pending"),
            ("CONNECTIONS_CACHE_ENABLED", "off"),
            ("CONNECTIONS_EVENTS_ENABLED", "no"),
            ("CONNECTIONS_DEFAULT_PERMISSIONS", ""),
        ])
        .create()
}

#[laravel::test(app = tuned)]
async fn settings_are_read_from_the_environment(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let config = laravel::config().section::<ConnectionsConfig>().clone();
    assert_eq!(config.expiry_default, Expiry::from_seconds(86_400));
    assert_eq!(config.default_status, ConnectionStatus::Pending);
    assert!(!config.cache_enabled);
    assert!(!config.events_enabled);
    assert_eq!(config.default_permissions.len(), 0);
    assert!(config.run_migrations);
    Ok(())
}

fn blank_expiry() -> Application {
    common::configure().with_env("CONNECTIONS_EXPIRY_DEFAULT", "").create()
}

#[laravel::test(app = blank_expiry)]
async fn a_blank_default_expiry_means_none(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert_eq!(laravel::config().section::<ConnectionsConfig>().expiry_default, None);
    Ok(())
}

fn without_migrations() -> Application {
    testing_for_rust_laravel::app::configure(common::DIR, connections_for_rust_laravel::ConnectionsServiceProvider)
        .with_envs(common::database())
        .with_env("CONNECTIONS_RUN_MIGRATIONS", "false")
        .with_migrations(common::host_migrations())
        .refresh_database()
        .create()
}

#[laravel::test(app = without_migrations)]
async fn the_migration_can_be_left_to_the_host(app: Application) -> laravel::Result<()> {
    let _ = &app;
    assert!(connections_for_rust_laravel::Connection::query().count().await.is_err());
    Ok(())
}
