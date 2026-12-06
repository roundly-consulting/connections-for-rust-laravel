//! `connections:prune` and `connections:notify-expiring`.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use connections_for_rust_laravel::events::ConnectionExpiring;
use connections_for_rust_laravel::{Connection, between};
use laravel::event;
use laravel::testing::prelude::*;
use laravel::time::SignedDuration;

#[laravel::test(app = common::create)]
async fn prune_trashes_expired_connections(app: Application) -> laravel::Result<()> {
    let user = common::user().await?;
    let (soon, never) = (common::team().await?, common::team().await?);
    between(&user, &soon)
        .expiring_at(Some(laravel::now().timestamp() + SignedDuration::from_hours(1)))
        .connect()
        .await?;
    between(&user, &never).connect().await?;
    app.command("connections:prune")
        .await
        .assert_successful()
        .assert_error_output_contains("Pruned 0 expired connection(s).");
    app.travel(2.hours());
    app.command("connections:prune")
        .await
        .assert_successful()
        .assert_error_output_contains("Pruned 1 expired connection(s).");
    assert_eq!(Connection::trashed().count().await?, 1);
    assert_eq!(Connection::live().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn notify_expiring_dispatches_per_connection(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let user = common::user().await?;
    let (soon, later) = (common::team().await?, common::team().await?);
    let now = laravel::now().timestamp();
    between(&user, &soon)
        .expiring_at(Some(now + SignedDuration::from_hours(36)))
        .connect()
        .await?;
    between(&user, &later)
        .expiring_at(Some(now + SignedDuration::from_hours(24 * 20)))
        .connect()
        .await?;
    let events = event::fake().only::<ConnectionExpiring>();
    app.command("connections:notify-expiring")
        .await
        .assert_successful()
        .assert_error_output_contains("Notified 1 expiring connection(s).");
    events.assert_dispatched_where::<ConnectionExpiring>(|event| {
        event.days_until_expiry == 2 && event.connection.connectable_id == soon.id
    });
    app.command("connections:notify-expiring --days=30")
        .await
        .assert_successful()
        .assert_error_output_contains("Notified 2 expiring connection(s).");
    events.assert_dispatched_where::<ConnectionExpiring>(|event| event.days_until_expiry == 20);
    Ok(())
}
