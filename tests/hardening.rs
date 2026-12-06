//! Fixes from the wave 2b dual review: extreme expiries, non-canonical keys (refused), the request
//! cache, large permission sets, the cache after a failing listener, and the model helpers.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::time::{Duration, Instant};

use common::{Team, User};
use connections_for_rust_laravel::data::{ConnectionData, PermissionCheck, PermissionSet};
use connections_for_rust_laravel::events::ConnectionPermissionsChanged;
use connections_for_rust_laravel::{
    Connection, ConnectionsError, Expiry, HasConnections, ModelRef, between, cache_key, connections,
};
use laravel::event::Event;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

async fn pair() -> laravel::Result<(User, Team)> {
    Ok((common::user().await?, common::team().await?))
}

#[test]
fn a_huge_expiry_never_panics_and_lies_in_the_future() -> Result<(), connections_for_rust_laravel::InvalidExpiry> {
    let now: Timestamp = "2026-01-31T10:00:00Z".parse().unwrap_or_default();
    for text in ["8000 years", "P8000Y", "100000 months", "999999999999 seconds"] {
        let at = Expiry::parse(text)?.add_to(now);
        assert!(at > now, "{text}: {at}");
    }
    assert!(Expiry::parse("9223372036854775807 months 1 month").is_err());
    assert!(Expiry::parse("9223372036854775807 seconds 1 second").is_err());
    let forever = Expiry::from(Duration::MAX).add_to(now);
    assert!(forever > now);
    Ok(())
}

fn create_with_long_default() -> Application {
    common::configure()
        .with_env("CONNECTIONS_EXPIRY_DEFAULT", "8000 years")
        .create()
}

#[laravel::test(app = create_with_long_default)]
async fn a_long_default_expiry_connects_and_stays_active(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let connection = between(&user, &team).connect().await?;
    assert!(!connection.is_expired());
    let forever = between(&user, &common::team().await?)
        .expires_in(Duration::MAX)
        .connect()
        .await?;
    assert!(!forever.is_expired());
    assert!(user.is_connected_to(&team).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn only_the_canonical_spelling_of_a_key_reaches_the_row(app: Application) -> laravel::Result<()> {
    let (user, team) = pair().await?;
    let connector = ModelRef::of(&user);
    let canonical = ModelRef::of(&team);
    let spelled = ModelRef::new("team", team.id.to_string());
    assert_eq!(cache_key(&connector, &spelled), cache_key(&connector, &canonical));
    app.scope(async || {
        let api = connections().await?;
        api.grant(&connector, &canonical, vec!["posts.edit".to_owned()]).await?;
        assert!(
            api.check(&connector, &spelled, PermissionCheck::one("posts.edit"))
                .await?
        );
        for alias in [
            format!("0{}", team.id),
            format!("+{}", team.id),
            format!(" {}", team.id),
        ] {
            let alias = ModelRef::new("team", alias);
            assert_ne!(cache_key(&connector, &alias), cache_key(&connector, &canonical));
            let refused = api.check(&connector, &alias, PermissionCheck::one("posts.edit")).await;
            assert!(matches!(refused, Err(ConnectionsError::UnsupportedKey(_))), "{alias:?}");
            assert!(matches!(
                between(&connector, &alias).connect().await,
                Err(ConnectionsError::UnsupportedKey(_))
            ));
        }
        Ok::<_, laravel::Error>(())
    })
    .await
}

#[test]
fn large_permission_sets_build_in_linear_time() {
    let names: Vec<String> = (0..60_000).map(|n| format!("permission.{n}")).collect();
    let started = Instant::now();
    let set = PermissionSet::new(names.iter().cloned().chain(names.iter().cloned()));
    let set = set.without(&names[..30_000]);
    assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
    assert_eq!(set.into_vec().len(), 30_000);
}

/// No per-test transaction around this one: the listener must run after a real commit. A file
/// database of its own, migrated by the test.
fn create_with_failing_listener() -> Application {
    let path = std::env::temp_dir().join(format!("connections-listener-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    testing_for_rust_laravel::app::configure(common::DIR, connections_for_rust_laravel::ConnectionsServiceProvider)
        .with_envs([
            ("DB_CONNECTION", "sqlite".to_owned()),
            ("DATABASE_URL", format!("sqlite://{}?mode=rwc", path.display())),
        ])
        .with_migrations(common::host_migrations())
        .with_events(|events, _config| {
            events.listen(async |_event: Event<ConnectionPermissionsChanged>| {
                Err::<(), _>(laravel::Error::msg("listener failed"))
            });
        })
        .create()
}

#[laravel::test(app = create_with_failing_listener)]
async fn a_failing_listener_still_forgets_the_cached_grant(app: Application) -> laravel::Result<()> {
    if std::env::var("DB_CONNECTION").is_ok_and(|driver| driver != "sqlite") {
        return Ok(());
    }
    app.command("migrate").await.assert_successful();
    let (user, team) = pair().await?;
    let (connector, connectable) = (ModelRef::of(&user), ModelRef::of(&team));
    app.scope(async || {
        let api = connections().await?;
        api.connect(&connector, &connectable, ConnectionData::default()).await?;
        // Each write commits, then its `ConnectionPermissionsChanged` listener fails.
        let check = async |permission: &str| {
            api.check(&connector, &connectable, PermissionCheck::one(permission))
                .await
        };
        assert!(api.grant(&connector, &connectable, vec!["a".to_owned()]).await.is_err());
        assert!(check("a").await?);
        assert!(
            api.revoke(&connector, &connectable, vec!["a".to_owned()])
                .await
                .is_err()
        );
        assert!(!check("a").await?);
        assert!(api.grant(&connector, &connectable, vec!["b".to_owned()]).await.is_err());
        assert!(check("b").await?);
        assert!(
            api.sync_permissions(&connector, &connectable, vec!["c".to_owned()])
                .await
                .is_err()
        );
        assert!(!check("b").await?);
        assert!(check("c").await?);
        assert!(api.clear_permissions(&connector, &connectable).await.is_err());
        assert!(!check("c").await?);
        Ok::<_, laravel::Error>(())
    })
    .await
}

#[laravel::test(app = common::create)]
async fn the_model_helpers_use_the_refs_key_and_skip_trashed_rows(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let other = common::user().await?;
    between(&user, &team).connect().await?;
    let mut trashed = between(&other, &team).connect().await?;
    assert_eq!(Connection::from_connector(&ModelRef::of(&user))?.count().await?, 1);
    update!(trashed {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;
    assert_eq!(
        Connection::query()
            .filter(Connection::is_live_and_active())
            .count()
            .await?,
        1
    );
    Ok(())
}
