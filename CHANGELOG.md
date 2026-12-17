# Changelog

All notable changes to `connections-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates.
- **Breaking:** with `ulid-keys`, `HostKey` is `laravel::str::Ulid` (the toolkit's `LowerUlid` is gone).
  It still binds, stores and prints lower case, as PHP's `HasUlids` writes it; mixed-case keys stay
  refused (`UnsupportedKey`).

## 0.1.0 - 2026-12-16

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- With `ulid-keys`, `HostKey` is the toolkit's `LowerUlid`: `connector_id` and `connectable_id` are
  bound and stored lower case, as PHP's `HasUlids` writes them, so rows the PHP twin wrote match on
  PostgreSQL and SQLite.
- `connections()`, `ConnectionsManager` and the actions return an error instead of panicking
  outside a running application.
- Host keys are read only in their canonical spelling: the string `"7"` is the integer `7`, and
  `"07"`, `"+7"` or `" 7"` are refused (`UnsupportedKey`) instead of being read as `7`.
- The enums' `Helpers` is re-exported at the crate root; the README installs with a plain
  `cargo add` line.
- CI runs the doctests.

### Added

- UUID and ULID keys, as in PHP: the `uuid-keys` / `ulid-keys` features retype the connector and
  connectable columns and `SyncResult`'s keys (`CONNECTIONS_KEY_TYPE`, `HostKey`,
  `host_key_type()`); a mismatched variable stops the boot. CI runs both builds on SQLite and
  PostgreSQL.
- The Laravel Rust twin of `connections-for-laravel`: the `connections` table (schema-identical to
  PHP), the `Connection` model and factory, wildcard permissions (`*`, `posts.*`) with PHP's
  `Str::is` rules, the pending → accepted → blocked status machine (only accept lifts a block),
  expiry, soft disconnects with revival, and a per-request permission cache.
- The API in three layers: `connections()` / `between()` / `from()`, `ConnectionsManager`, and one
  action per use case; the `HasConnections` trait for host models and `ConnectionsFake` for tests.
- Nine events with the PHP names and payloads, dispatched after commit.
- `connections:prune` and `connections:notify-expiring --days=7`.
- `authorize()`: the PHP Gate hook's answer for host policies (`CONNECTIONS_GATE_WILDCARDS`).

### Fixed

- A very long expiry (`CONNECTIONS_EXPIRY_DEFAULT=8000 years`, `expires_in(Duration::MAX)`) no
  longer panics or creates an already-expired connection; it is capped at the end of year 9999.
- Writes retry a deadlock or busy database three times, as documented.
- A write whose listener fails after the commit still forgets the pair's cached connection.
- The string key `"7"` shares the request cache entry of key `7`.
- `PermissionSet` builds and subtracts in linear time.
- `Connection::from_connector` takes the connector's own key; `Connection::is_live_and_active()`
  skips trashed rows.
- A `ConnectionPermissionsChanged` listener reads the new permission set: the request cache is
  forgotten before the event, not only after the transaction.
- `ConnectionsFake` records bulk verbs per target as the bulk actions write: `disconnect_many` /
  `revoke_many` skip pairs without a live connection, and a failing `grant_many` / `revoke_many`
  keeps the records of the targets before it.
- `ConnectionsFake` matches models by their canonical key, as the real API reads them: in the
  `ulid-keys` build a lower-case ULID names the same model as the upper-case one.
- Accept, block and disconnect read the pair under its row lock and write in one transaction: of
  two concurrent calls on one pair only the first writes and dispatches its event.
