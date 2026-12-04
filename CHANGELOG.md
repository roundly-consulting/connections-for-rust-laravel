# Changelog

All notable changes to `connections-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- The Laravel Rust twin of `connections-for-laravel`: the `connections` table (schema-identical to
  PHP), the `Connection` model and factory, wildcard permissions (`*`, `posts.*`) with PHP's
  `Str::is` rules, the pending → accepted → blocked status machine (only accept lifts a block),
  expiry, soft disconnects with revival, and a per-request permission cache.
- The API in three layers: `connections()` / `between()` / `from()`, `ConnectionsManager`, and one
  action per use case; the `HasConnections` trait for host models and `ConnectionsFake` for tests.
- Nine events with the PHP names and payloads, dispatched after commit.
- `connections:prune` and `connections:notify-expiring --days=7`.
- `authorize()`: the PHP Gate hook's answer for host policies (`CONNECTIONS_GATE_WILDCARDS`).
