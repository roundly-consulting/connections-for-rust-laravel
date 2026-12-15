//! The package's events (the PHP `EventsTest` and status-event suites).

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use common::{Team, User};
use connections_for_rust_laravel::events::{
    ConnectionAccepted, ConnectionBlocked, ConnectionCreated, ConnectionInvited, ConnectionPermissionsChanged,
    ConnectionRemoved, ConnectionRestored, ConnectionUpdated,
};
use connections_for_rust_laravel::{HasConnections, between};
use laravel::event;
use laravel::testing::prelude::*;

async fn pair() -> laravel::Result<(User, Team)> {
    Ok((common::user().await?, common::team().await?))
}

#[laravel::test(app = common::create)]
async fn every_write_announces_itself(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let events = event::fake();
    user.connect_to(&team, None, None, None).await?;
    events.assert_dispatched_times::<ConnectionCreated>(1);
    events.assert_not_dispatched::<ConnectionInvited>();
    user.connect_to(&team, None, None, None).await?;
    events.assert_dispatched_times::<ConnectionUpdated>(1);
    user.grant_through_connection(&team, ["a"]).await?;
    events.assert_dispatched_where::<ConnectionPermissionsChanged>(|event| {
        event.previous.is_empty() && event.current == ["a"]
    });
    // Nothing changed: no event.
    user.grant_through_connection(&team, ["a"]).await?;
    user.revoke_through_connection(&team, ["zzz"]).await?;
    user.sync_connection_permissions(&team, ["a"]).await?;
    events.assert_dispatched_times::<ConnectionPermissionsChanged>(1);
    user.revoke_through_connection(&team, ["a"]).await?;
    user.sync_connection_permissions(&team, ["b"]).await?;
    user.clear_connection_permissions(&team).await?;
    user.clear_connection_permissions(&team).await?;
    events.assert_dispatched_times::<ConnectionPermissionsChanged>(4);
    team.block_connection_from(&user).await?;
    team.block_connection_from(&user).await?;
    events.assert_dispatched_times::<ConnectionBlocked>(1);
    team.accept_connection_from(&user).await?;
    team.accept_connection_from(&user).await?;
    events.assert_dispatched_times::<ConnectionAccepted>(1);
    between(&user, &team).extend(None).await?;
    events.assert_dispatched_times::<ConnectionUpdated>(2);
    user.disconnect_from(&team).await?;
    events.assert_dispatched_times::<ConnectionRemoved>(1);
    user.reconnect_to(&team).await?;
    events.assert_dispatched_times::<ConnectionRestored>(1);

    let other = common::team().await?;
    user.invite_connection(&other).await?;
    events.assert_dispatched_times::<ConnectionCreated>(2);
    events.assert_dispatched_times::<ConnectionInvited>(1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_blocked_revival_is_a_restore(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    between(&user, &team).connect().await?;
    between(&user, &team).block().await?;
    between(&user, &team).disconnect().await?;
    let events = event::fake();
    between(&user, &team).connect().await?;
    events.assert_dispatched::<ConnectionRestored>();
    events.assert_not_dispatched::<ConnectionCreated>();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn events_wait_for_the_host_transaction(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let events = event::fake();
    let rolled_back: laravel::Result<()> = laravel::db::transaction(async |_tx| {
        user.connect_to(&team, None, None, None).await?;
        Err(laravel::Error::msg("roll back"))
    })
    .await;
    assert!(rolled_back.is_err());
    events.assert_not_dispatched::<ConnectionCreated>();
    assert!(!user.is_connected_to(&team).await?);
    Ok(())
}

fn silent() -> Application {
    common::configure()
        .with_env("CONNECTIONS_EVENTS_ENABLED", "false")
        .create()
}

#[laravel::test(app = silent)]
async fn events_can_be_switched_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let events = event::fake();
    user.connect_to(&team, None, None, None).await?;
    team.block_connection_from(&user).await?;
    user.disconnect_from(&team).await?;
    // The model's own lifecycle events still fire, as Eloquent's do in PHP.
    events
        .assert_not_dispatched::<ConnectionCreated>()
        .assert_not_dispatched::<ConnectionBlocked>()
        .assert_not_dispatched::<ConnectionRemoved>();
    Ok(())
}

/// Two concurrent calls on one pair: the second must see the first's write (one event), not the
/// status both read before either wrote.
#[laravel::test(app = common::create)]
async fn concurrent_status_writes_announce_once(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let (connector, connectable) = (
        connections_for_rust_laravel::ModelRef::of(&user),
        connections_for_rust_laravel::ModelRef::of(&team),
    );
    user.invite_connection(&team).await?;
    let events = event::fake();
    let api = connections_for_rust_laravel::connections().await?;
    let (first, second) = tokio::join!(
        api.accept(&connector, &connectable),
        api.accept(&connector, &connectable)
    );
    first?;
    second?;
    events.assert_dispatched_times::<ConnectionAccepted>(1);
    let (first, second) = tokio::join!(api.block(&connector, &connectable), api.block(&connector, &connectable));
    first?;
    second?;
    events.assert_dispatched_times::<ConnectionBlocked>(1);
    let (first, second) = tokio::join!(
        api.disconnect(&connector, &connectable),
        api.disconnect(&connector, &connectable)
    );
    assert!(first.is_ok() != second.is_ok(), "one disconnect, one NotFound");
    events.assert_dispatched_times::<ConnectionRemoved>(1);
    Ok(())
}
