<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/connections-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=connections-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/connections-for-rust-laravel/main/art/hero.png" alt="Connections for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/connections-for-rust-laravel"><img src="https://img.shields.io/crates/v/connections-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/connections-for-rust-laravel"><img src="https://img.shields.io/docsrs/connections-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/connections-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/connections-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/connections-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/connections-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=connections-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Connections for Rust Laravel

Typed, permissioned relationships between any two models in Laravel Rust: a user connects to a
team with `posts.*`-style wildcard permissions, an invite/accept/block status, an optional expiry
and free-form meta. The Rust twin of
[connections-for-laravel](https://github.com/roundly-consulting/connections-for-laravel): same
table, same rules.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add connections-for-rust-laravel
```

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql`
or `database-sqlite`) completes the build. Models keyed by UUID or ULID (`CONNECTIONS_KEY_TYPE`)
enable the matching feature:

```toml
connections-for-rust-laravel = { version = "0.2", features = ["uuid-keys"] } # or "ulid-keys"
```

Register the provider; its migration runs with yours:

```rust
Application::configure().with_providers(|providers| {
    providers.add(connections_for_rust_laravel::ConnectionsServiceProvider);
});
```

## Usage

Give your models the trait, then connect them:

```rust
use connections_for_rust_laravel::{Expiry, HasConnections, between};

impl HasConnections for User {}
impl HasConnections for Team {}

between(&user, &team)
    .with_permissions(["posts.*", "billing.view"])
    .expires_in(Expiry::parse("30 days")?)
    .connect()
    .await?;

assert!(user.has_permission_through_connection(&team, "posts.edit", false).await?);
assert!(!user.has_permission_through_connection(&team, "billing.edit", false).await?);

// Invitations: pending until the other side accepts.
user.invite_connection(&other_team).await?;
other_team.accept_connection_from(&user).await?;

user.revoke_through_connection(&team, ["posts.*"]).await?;
user.disconnect_from(&team).await?;
```

Tests swap in the fake, which records every write:

```rust
let fake = Arc::new(ConnectionsFake::default());
app.swap_as(fake.clone() as Arc<dyn ConnectionsApi>);
user.grant_through_connection(&team, ["posts.edit"]).await?;
fake.assert_granted(&user, &team, Some("posts.edit"));
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/connections-for-rust-laravel](https://roundly-consulting.com/open-source/docs/connections-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=connections-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=connections-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=connections-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
