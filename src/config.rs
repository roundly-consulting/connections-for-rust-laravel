//! The package settings (`CONNECTIONS_*`).

use laravel::config::Section;
use package_toolkit_for_rust_laravel::config::ConfigError;

use crate::expiry::Expiry;
use crate::status::ConnectionStatus;

// One switch per PHP config flag: the twin's settings, one to one.
#[allow(clippy::struct_excessive_bools)]
/// The package's settings, read from the environment (the PHP twin's `config/connections.php`).
///
/// Hosts may also change them in code with `config.section_mut::<ConnectionsConfig>()`.
#[derive(Clone, Debug, Section)]
pub struct ConnectionsConfig {
    /// Run the package migration (`CONNECTIONS_RUN_MIGRATIONS`); off when the host copies it.
    #[env("CONNECTIONS_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The table (`CONNECTIONS_TABLE`): only `connections`, since table names are fixed at
    /// compile time.
    #[env("CONNECTIONS_TABLE", default = "connections")]
    pub table: String,

    /// The key type of connected models (`CONNECTIONS_KEY_TYPE`: `bigint`, `uuid` or `ulid`). It
    /// must be the type this build stores ([`host_key_type`](crate::host_key_type)): `uuid` and
    /// `ulid` need the `uuid-keys` / `ulid-keys` feature.
    #[env("CONNECTIONS_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// Remember resolved connections for the rest of the request, command or job
    /// (`CONNECTIONS_CACHE_ENABLED`); writes forget the entries they touch.
    #[env("CONNECTIONS_CACHE_ENABLED", default = true)]
    pub cache_enabled: bool,

    /// Dispatch the package's events (`CONNECTIONS_EVENTS_ENABLED`).
    #[env("CONNECTIONS_EVENTS_ENABLED", default = true)]
    pub events_enabled: bool,

    /// Whether wildcard grants (`*`, `posts.*`) answer [`authorize`](crate::ConnectionsApi::authorize)
    /// (`CONNECTIONS_GATE_WILDCARDS`). The direct permission checks always honour them.
    #[env("CONNECTIONS_GATE_WILDCARDS", default = true)]
    pub gate_wildcards: bool,

    /// The permissions a new connection gets when the caller supplies none
    /// (`CONNECTIONS_DEFAULT_PERMISSIONS`, comma-separated). An explicit empty set still means
    /// none.
    #[env("CONNECTIONS_DEFAULT_PERMISSIONS", separator = ",")]
    pub default_permissions: Vec<String>,

    /// The status of a new connection when none is given (`CONNECTIONS_DEFAULT_STATUS`):
    /// `pending`, `accepted` or `blocked`.
    #[env("CONNECTIONS_DEFAULT_STATUS", default = "accepted")]
    pub default_status: ConnectionStatus,

    /// Count only active connections (accepted, not expired) in access checks and
    /// `is_connected_to` (`CONNECTIONS_ENFORCE_ACTIVE_ON_CHECK`). Off: any stored connection
    /// counts.
    #[env("CONNECTIONS_ENFORCE_ACTIVE_ON_CHECK", default = true)]
    pub enforce_active_on_check: bool,

    /// How long a new connection lives when the caller gives no expiry
    /// (`CONNECTIONS_EXPIRY_DEFAULT`: `30 days`, `P2W` or seconds); unset means never.
    #[env("CONNECTIONS_EXPIRY_DEFAULT")]
    pub expiry_default: Option<Expiry>,
}

impl ConnectionsConfig {
    /// Checks what the environment can't: the fixed table, bigint keys and non-blank default
    /// permissions.
    ///
    /// # Errors
    ///
    /// The first setting that is out of bounds.
    pub fn validate(&self) -> Result<(), ConfigError> {
        package_toolkit_for_rust_laravel::config::ensure_one_of(
            "CONNECTIONS_TABLE",
            self.table.trim(),
            &["connections"],
        )?;
        let key_type = self.key_type.trim().to_ascii_lowercase();
        let key_type = if key_type.is_empty() {
            "bigint".to_owned()
        } else {
            key_type
        };
        package_toolkit_for_rust_laravel::config::ensure_one_of(
            "CONNECTIONS_KEY_TYPE",
            &key_type,
            &["bigint", "uuid", "ulid"],
        )?;
        if key_type != crate::keys::host_key_type() {
            return Err(ConfigError::invalid(
                "CONNECTIONS_KEY_TYPE",
                &self.key_type,
                format!(
                    "expected {}, the type this build stores (enable the `uuid-keys` or `ulid-keys` feature for another)",
                    crate::keys::host_key_type()
                ),
            ));
        }
        if let Some(blank) = self
            .default_permissions
            .iter()
            .find(|permission| permission.trim().is_empty())
        {
            return Err(ConfigError::invalid(
                "CONNECTIONS_DEFAULT_PERMISSIONS",
                format!("'{blank}'"),
                "a list of non-empty permission names",
            ));
        }
        Ok(())
    }
}
