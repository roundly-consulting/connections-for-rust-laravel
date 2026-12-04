//! The service provider: config, the API, migrations and commands.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::config::ConnectionsConfig;
use crate::contract::ConnectionsApi;
use crate::manager::ConnectionsManager;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the package: its config, API, migration (`CONNECTIONS_RUN_MIGRATIONS`) and the
/// `connections:prune` / `connections:notify-expiring` commands. A bad setting fails the boot.
#[derive(Debug, Clone, Copy, Default)]
pub struct ConnectionsServiceProvider;

impl ServiceProvider for ConnectionsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        app.instance_as(Arc::new(ConnectionsManager) as Arc<dyn ConnectionsApi>);
        if app.config().section::<ConnectionsConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    // `ServiceProvider` declares `boot` async.
    #[allow(clippy::unused_async_trait_impl)]
    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.config().section::<ConnectionsConfig>().validate()?;
        Ok(())
    }
}
