//! The fake: a pass-through that records every write (the PHP `ConnectionFakeTest`).

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use common::{Team, User};
use connections_for_rust_laravel::{
    ConnectionsApi, ConnectionsFake, HasConnections, ModelRef, RecordedOperation, SyncTarget, Verb, between, from,
};
use laravel::testing::prelude::*;

async fn faked(app: &Application) -> laravel::Result<(Arc<ConnectionsFake>, User, Team)> {
    let fake = Arc::new(ConnectionsFake::new());
    app.swap_as(fake.clone() as Arc<dyn ConnectionsApi>);
    Ok((fake, common::user().await?, common::team().await?))
}

#[laravel::test(app = common::create)]
async fn it_records_connects_and_invitations(app: Application) -> laravel::Result<()> {
    let (fake, user, team) = faked(&app).await?;
    fake.assert_nothing_recorded();
    fake.assert_nothing_connected();
    fake.assert_not_connected(&user, &team);

    between(&user, &team).with_permissions(["a"]).connect().await?;
    fake.assert_connected(&user, &team);
    fake.assert_connected_times(1);
    fake.assert_has_permission_through(&user, &team, "a");
    fake.assert_nothing_invited();

    let other = common::team().await?;
    user.invite_connection(&other).await?;
    fake.assert_invited(&user, &other);
    // A pending connect counts as an invitation too.
    let third = common::team().await?;
    between(&user, &third).as_pending().connect().await?;
    fake.assert_invited(&user, &third);
    fake.assert_connected_times(3);

    // Real rows were written.
    assert!(user.is_connected_to(&team).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_records_status_changes(app: Application) -> laravel::Result<()> {
    let (fake, user, team) = faked(&app).await?;
    fake.assert_nothing_accepted();
    fake.assert_nothing_blocked();
    fake.assert_nothing_disconnected();
    fake.assert_nothing_reconnected();
    fake.assert_nothing_extended();
    user.invite_connection(&team).await?;
    team.accept_connection_from(&user).await?;
    fake.assert_accepted(&user, &team);
    team.block_connection_from(&user).await?;
    fake.assert_blocked(&user, &team);
    between(&user, &team).extend(None).await?;
    fake.assert_extended(&user, &team);
    user.disconnect_from(&team).await?;
    fake.assert_disconnected(&user, &team);
    user.reconnect_to(&team).await?;
    fake.assert_reconnected(&user, &team);
    // A failing verb records nothing.
    let stranger = common::team().await?;
    assert!(user.disconnect_from(&stranger).await.is_err());
    assert_eq!(
        fake.recorded()
            .iter()
            .filter(|operation| operation.verb == Verb::Disconnect)
            .count(),
        1
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_records_permission_writes(app: Application) -> laravel::Result<()> {
    let (fake, user, team) = faked(&app).await?;
    fake.assert_nothing_granted();
    fake.assert_nothing_revoked();
    fake.assert_nothing_permissions_synced();
    user.grant_through_connection(&team, ["a", "b"]).await?;
    fake.assert_granted(&user, &team, None);
    fake.assert_granted(&user, &team, Some("b"));
    user.revoke_through_connection(&team, ["a"]).await?;
    fake.assert_revoked(&user, &team, Some("a"));
    user.sync_connection_permissions(&team, ["y", "x"]).await?;
    fake.assert_permissions_synced(&user, &team, Some(&["x", "y"]));
    fake.assert_permissions_synced(&user, &team, None);
    user.clear_connection_permissions(&team).await?;
    fake.assert_permissions_cleared(&user, &team);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_records_bulk_verbs_per_target(app: Application) -> laravel::Result<()> {
    let (fake, user, team) = faked(&app).await?;
    let other = common::team().await?;
    let teams = [team.connection_ref(), other.connection_ref()];
    from(&user).to_many(&teams).connect_all().await?;
    fake.assert_connected(&user, &team);
    fake.assert_connected(&user, &other);
    from(&user).to_many(&teams).grant_all(["g"]).await?;
    fake.assert_granted(&user, &other, Some("g"));
    from(&user).to_many(&teams).revoke_all(["g"]).await?;
    fake.assert_revoked(&user, &team, Some("g"));
    from(&user).to_many(&teams).disconnect_all().await?;
    fake.assert_disconnected(&user, &other);
    user.toggle_connection(&team, None).await?;
    user.toggle_connection(&team, None).await?;
    fake.assert_connected_times(3);

    fake.assert_nothing_synced();
    user.sync_connections([SyncTarget::new(other.connection_ref())]).await?;
    fake.assert_synced(&user, None);
    fake.assert_synced(&user, Some(&[other.connection_ref()]));

    fake.assert_nothing_pruned();
    connections_for_rust_laravel::connections().await?.prune().await?;
    fake.assert_pruned();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn reads_pass_through_unrecorded(app: Application) -> laravel::Result<()> {
    let (fake, user, team) = faked(&app).await?;
    assert!(!user.is_connected_to(&team).await?);
    assert!(!user.has_permission_through_connection(&team, "a", false).await?);
    assert_eq!(user.permissions_through_connection(&team).await?.len(), 0);
    assert_eq!(user.connections().await?.len(), 0);
    let api = connections_for_rust_laravel::connections().await?;
    assert_eq!(api.expiring(7).await?.len(), 0);
    assert_eq!(api.notify_expiring(7).await?, 0);
    assert!(
        api.authorize(&user.connection_ref(), "a", &team.connection_ref())
            .await?
            .is_none()
    );
    assert!(
        api.find(&user.connection_ref(), &team.connection_ref())
            .await?
            .is_none()
    );
    fake.assert_nothing_recorded();
    Ok(())
}

#[test]
fn recorded_operations_match_models_by_key_text() {
    let operation = RecordedOperation {
        verb: Verb::Sync,
        connector: Some(ModelRef::new("user", 1)),
        connectable: None,
        permissions: vec!["a".into()],
        targets: vec![
            ModelRef::new("team", 2),
            ModelRef::new("team", 1),
            ModelRef::new("team", 2),
        ],
    };
    assert!(operation.matches(Verb::Sync, Some(&ModelRef::new("user", "1")), None));
    assert!(!operation.matches(Verb::Sync, Some(&ModelRef::new("team", 1)), None));
    assert!(!operation.matches(Verb::Sync, None, Some(&ModelRef::new("team", 1))));
    assert!(!operation.matches(Verb::Prune, None, None));
    assert!(operation.has_permission("a"));
    assert!(operation.targets_are(&[ModelRef::new("team", 1), ModelRef::new("team", 2)]));
    assert!(!operation.targets_are(&[ModelRef::new("team", 1)]));
}

#[test]
#[should_panic(expected = "Failed asserting that a connection was recorded between the given models.")]
fn a_missing_connect_fails() {
    ConnectionsFake::new().assert_connected(&ModelRef::new("user", 1), &ModelRef::new("team", 1));
}

#[test]
#[should_panic(expected = "Failed asserting that a grant of [x] was recorded between the given models.")]
fn a_missing_grant_fails() {
    ConnectionsFake::new().assert_granted(&ModelRef::new("user", 1), &ModelRef::new("team", 1), Some("x"));
}

#[test]
#[should_panic(expected = "Failed asserting that 2 connection(s) were recorded; recorded 0.")]
fn a_wrong_count_fails() {
    ConnectionsFake::new().assert_connected_times(2);
}

#[test]
#[should_panic(
    expected = "Failed asserting that a connection sync was recorded for the given connector with the given set."
)]
fn a_missing_sync_fails() {
    ConnectionsFake::new().assert_synced(&ModelRef::new("user", 1), Some(&[]));
}

#[test]
#[should_panic(expected = "Failed asserting that a prune was recorded.")]
fn a_missing_prune_fails() {
    ConnectionsFake::new().assert_pruned();
}

#[test]
#[should_panic(expected = "Failed asserting that permission [x] was recorded between the given models.")]
fn a_missing_permission_fails() {
    ConnectionsFake::new().assert_has_permission_through(&ModelRef::new("user", 1), &ModelRef::new("team", 1), "x");
}

#[test]
#[should_panic(expected = "Failed asserting that a permission sync was recorded between the given models.")]
fn a_missing_permission_sync_fails() {
    ConnectionsFake::new().assert_permissions_synced(&ModelRef::new("user", 1), &ModelRef::new("team", 1), None);
}

#[laravel::test(app = common::create)]
async fn bulk_verbs_record_only_the_targets_they_changed(app: Application) -> laravel::Result<()> {
    let (fake, user, team) = faked(&app).await?;
    let stranger = common::team().await?;
    between(&user, &team).connect().await?;
    let teams = [team.connection_ref(), stranger.connection_ref()];
    // The bulk actions skip a pair without a live connection: so does the record.
    from(&user).to_many(&teams).revoke_all(["x"]).await?;
    fake.assert_revoked(&user, &team, Some("x"));
    from(&user).to_many(&teams).disconnect_all().await?;
    fake.assert_disconnected(&user, &team);
    let touched = |verb: Verb| {
        fake.recorded()
            .into_iter()
            .filter(|operation| operation.verb == verb && operation.connectable == Some(stranger.connection_ref()))
            .count()
    };
    assert_eq!(touched(Verb::Revoke), 0, "never connected: nothing revoked");
    assert_eq!(touched(Verb::Disconnect), 0, "never connected: nothing disconnected");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_failing_bulk_grant_records_the_targets_it_granted(app: Application) -> laravel::Result<()> {
    let (fake, user, team) = faked(&app).await?;
    let api: &dyn ConnectionsApi = fake.as_ref();
    let refused = ModelRef::new(team.connection_ref().kind, "07");
    let result = api
        .grant_many(
            &user.connection_ref(),
            &[team.connection_ref(), refused],
            vec!["g".to_owned()],
        )
        .await;
    assert!(result.is_err());
    // The first grant is stored (the bulk grant isn't a transaction), and recorded.
    assert!(user.has_permission_through_connection(&team, "g", true).await?);
    fake.assert_granted(&user, &team, Some("g"));
    Ok(())
}
