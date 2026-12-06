//! Bulk verbs and the `sync` reconcile (the PHP `Bulk` suite).

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use common::Team;
use connections_for_rust_laravel::events::{ConnectionCreated, ConnectionRemoved};
use connections_for_rust_laravel::{Connection, ConnectionsError, HasConnections, ModelRef, SyncTarget, from};
use laravel::event;
use laravel::testing::prelude::*;
use serde_json::{Map, json};

async fn teams(count: usize) -> laravel::Result<Vec<Team>> {
    let mut teams = Vec::new();
    for _ in 0..count {
        teams.push(common::team().await?);
    }
    Ok(teams)
}

#[laravel::test(app = common::create)]
async fn connect_all_and_disconnect_all(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let teams = teams(3).await?;
    let connections = from(&user)
        .to_many(&teams)
        .with_permissions(["shared"])
        .connect_all()
        .await?;
    assert_eq!(connections.len(), 3);
    assert!(connections.iter().all(|connection| connection.granted() == ["shared"]));

    // The skipped pair isn't connected; the others go.
    let stranger = common::team().await?;
    let mut staged: Vec<ModelRef> = teams.iter().map(HasConnections::connection_ref).collect();
    staged.push(stranger.connection_ref());
    from(&user).to_many(&staged).disconnect_all().await?;
    assert_eq!(user.connections().await?.len(), 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn connect_all_replaces_meta_when_asked(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let teams = teams(2).await?;
    let mut first = Map::new();
    first.insert("a".into(), json!(1));
    from(&user).to_many(&teams).with_meta(first).connect_all().await?;
    let mut second = Map::new();
    second.insert("b".into(), json!(2));
    let replaced = from(&user)
        .to_many(&teams)
        .with_meta(second)
        .replace_meta()
        .connect_all()
        .await?;
    assert!(
        replaced
            .iter()
            .all(|connection| connection.meta == Some(json!({"b": 2})))
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_blocked_target_stays_blocked_through_connect_all(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let teams = teams(2).await?;
    from(&user).to(&teams[0]).connect().await?;
    from(&user).to(&teams[0]).block().await?;
    let connections = from(&user).to_many(&teams).connect_all().await?;
    assert!(connections[0].is_blocked());
    assert!(connections[1].is_accepted());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_failed_connect_all_rolls_back(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let team = common::team().await?;
    let events = event::fake().only::<ConnectionCreated>();
    let staged = [team.connection_ref(), ModelRef::new("team", "not-an-int")];
    let error = from(&user).to_many(&staged).connect_all().await.err();
    assert!(matches!(error, Some(ConnectionsError::UnsupportedKey(_))));
    assert_eq!(Connection::query().count().await?, 0);
    events.assert_not_dispatched::<ConnectionCreated>();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn grant_all_and_revoke_all(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let teams = teams(3).await?;
    from(&user).to_many(&teams[..2]).grant_all(["a", "b"]).await?;
    // No permissions given: the staged ones.
    from(&user)
        .to_many(&teams[2..])
        .with_permissions(["c"])
        .grant_all(Vec::<String>::new())
        .await?;
    assert_eq!(user.permissions_through_connection(&teams[2]).await?, ["c"]);

    // Revoke reaches pending and blocked connections, and skips pairs without one.
    from(&user).to(&teams[0]).block().await?;
    let stranger = common::team().await?;
    let mut staged: Vec<ModelRef> = teams.iter().map(HasConnections::connection_ref).collect();
    staged.push(stranger.connection_ref());
    let revoked = from(&user).to_many(&staged).revoke_all(["a"]).await?;
    assert_eq!(revoked.len(), 3);
    assert_eq!(user.permissions_through_connection(&teams[0]).await?, ["b"]);
    assert_eq!(user.permissions_through_connection(&teams[1]).await?, ["b"]);
    assert!(!user.is_connected_to(&stranger).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn sync_attaches_detaches_and_updates(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let teams = teams(4).await?;
    from(&user).to(&teams[0]).with_permissions(["keep"]).connect().await?;
    from(&user).to(&teams[1]).connect().await?;

    let events = event::fake().only::<ConnectionRemoved>();
    let result = user
        .sync_connections([
            SyncTarget::new(teams[0].connection_ref()),
            SyncTarget::new(teams[2].connection_ref()).permissions(["new"]),
            SyncTarget::new(teams[3].connection_ref()),
            // A model listed twice is written once, with its last values.
            SyncTarget::new(teams[3].connection_ref()).permissions(["last"]),
        ])
        .await?;
    assert_eq!(result.attached, [teams[2].id, teams[3].id]);
    assert_eq!(result.updated, [teams[0].id]);
    assert_eq!(result.detached, [teams[1].id]);
    assert!(!result.is_empty());
    events.assert_dispatched_times::<ConnectionRemoved>(1);
    // The overlap keeps what the target didn't restate.
    assert_eq!(user.permissions_through_connection(&teams[0]).await?, ["keep"]);
    assert_eq!(user.permissions_through_connection(&teams[2]).await?, ["new"]);
    assert_eq!(user.permissions_through_connection(&teams[3]).await?, ["last"]);

    // Re-adding a detached target revives it as attached.
    let again = from(&user)
        .sync([teams[0].connection_ref(), teams[1].connection_ref()])
        .await?;
    assert_eq!(again.attached, [teams[1].id]);
    assert_eq!(again.detached, [teams[2].id, teams[3].id]);

    let empty = user.sync_connections(Vec::<SyncTarget>::new()).await?;
    assert_eq!(empty.detached.len(), 2);
    assert_eq!(user.connections().await?.len(), 0);
    assert!(user.sync_connections(Vec::<SyncTarget>::new()).await?.is_empty());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn sync_keeps_a_blocked_or_pending_overlap(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let teams = teams(2).await?;
    from(&user).to(&teams[0]).connect().await?;
    from(&user).to(&teams[0]).block().await?;
    from(&user).to(&teams[1]).invite().await?;
    user.sync_connections([teams[0].connection_ref(), teams[1].connection_ref()])
        .await?;
    let all = user.connections().await?;
    assert!(all[0].is_blocked());
    assert!(all[1].is_pending());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_failing_sync_rolls_back_entirely(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let team = common::team().await?;
    let kept = common::team().await?;
    from(&user).to(&kept).connect().await?;
    let error = user
        .sync_connections([team.connection_ref(), ModelRef::new("team", "uuid")])
        .await
        .err();
    assert!(error.is_some());
    assert_eq!(Connection::live().count().await?, 1);
    assert!(user.is_connected_to(&kept).await?);
    Ok(())
}
