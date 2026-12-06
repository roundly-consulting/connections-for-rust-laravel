//! Grants, revocations, syncs, wildcards, access enforcement and the request cache (the PHP
//! `Permissions`, `Status/AccessEnforcement`, `Scopes` and `Feature/CacheScope` suites).

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use common::{Team, User};
use connections_for_rust_laravel::data::{ConnectionQuery, PermissionCheck};
use connections_for_rust_laravel::{
    Connection, ConnectionsApi, ConnectionsError, HasConnections, between, connections,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::SignedDuration;

async fn pair() -> laravel::Result<(User, Team)> {
    Ok((common::user().await?, common::team().await?))
}

#[laravel::test(app = common::create)]
async fn grant_creates_adds_and_ignores_duplicates(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    assert_eq!(user.grant_through_connection(&team, ["a"]).await?.granted(), ["a"]);
    assert_eq!(
        user.grant_through_connection(&team, ["b", "a"]).await?.granted(),
        ["a", "b"]
    );
    assert_eq!(user.grant_through_connection(&team, ["a"]).await?.granted(), ["a", "b"]);
    assert_eq!(user.permissions_through_connection(&team).await?, ["a", "b"]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn revoke_removes_and_needs_a_connection(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    assert!(matches!(
        user.revoke_through_connection(&team, ["a"]).await,
        Err(ConnectionsError::NotFound { .. })
    ));
    user.grant_through_connection(&team, ["a", "b"]).await?;
    assert_eq!(
        user.revoke_through_connection(&team, ["a", "zzz"]).await?.granted(),
        ["b"]
    );
    assert_eq!(user.revoke_through_connection(&team, ["zzz"]).await?.granted(), ["b"]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn sync_replaces_and_clear_empties(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    assert_eq!(
        user.sync_connection_permissions(&team, ["x", "y", "x"])
            .await?
            .granted(),
        ["x", "y"]
    );
    assert_eq!(user.sync_connection_permissions(&team, ["z"]).await?.granted(), ["z"]);
    assert_eq!(
        user.sync_connection_permissions(&team, Vec::<String>::new())
            .await?
            .granted()
            .len(),
        0
    );
    user.grant_through_connection(&team, ["a"]).await?;
    let cleared = user.clear_connection_permissions(&team).await?;
    assert_eq!(cleared.granted().len(), 0);
    assert!(cleared.is_accepted());

    // Clearing never connects, nor revives a trashed pair.
    let other = common::team().await?;
    assert!(matches!(
        user.clear_connection_permissions(&other).await,
        Err(ConnectionsError::NotFound { .. })
    ));
    assert_eq!(Connection::query().count().await?, 1);
    user.disconnect_from(&team).await?;
    assert!(user.clear_connection_permissions(&team).await.is_err());
    assert_eq!(Connection::trashed().count().await?, 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_pair_handle_reads_and_writes(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let permissions = between(&user, &team).permissions()?;
    permissions.grant(["posts.edit", "posts.view"]).await?;
    assert!(permissions.has("posts.edit").await?);
    assert!(permissions.has_any(["nope", "posts.view"]).await?);
    assert!(!permissions.has_all(["nope", "posts.view"]).await?);
    permissions.revoke(["posts.view"]).await?;
    assert_eq!(permissions.all().await?, ["posts.edit"]);
    permissions.sync(["a"]).await?;
    assert_eq!(permissions.all().await?, ["a"]);
    permissions.clear().await?;
    assert_eq!(permissions.all().await?.len(), 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn wildcards_grant_their_families(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    user.connect_to(&team, Some(vec!["posts.*".into()]), None, None).await?;
    assert!(
        user.has_permission_through_connection(&team, "posts.edit", false)
            .await?
    );
    assert!(
        !user
            .has_permission_through_connection(&team, "comments.edit", false)
            .await?
    );
    assert!(!user.has_permission_through_connection(&team, "posts", false).await?);
    assert!(
        user.has_any_permission_through_connection(&team, ["x", "posts.a"])
            .await?
    );
    assert!(
        !user
            .has_all_permissions_through_connection(&team, ["x", "posts.a"])
            .await?
    );
    assert!(
        !user
            .has_any_permission_through_connection(&team, Vec::<String>::new())
            .await?
    );
    assert!(
        user.has_all_permissions_through_connection(&team, Vec::<String>::new())
            .await?
    );

    let other = common::team().await?;
    user.connect_to(&other, Some(vec!["*".into()]), None, None).await?;
    assert!(
        user.has_all_permissions_through_connection(&other, ["a", "b.c"])
            .await?
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn only_active_connections_grant_while_enforced(app: Application) -> laravel::Result<()> {
    let (user, team) = pair().await?;
    user.invite_connection(&team).await?;
    user.grant_through_connection(&team, ["a"]).await?;
    assert!(!user.has_permission_through_connection(&team, "a", true).await?);
    team.accept_connection_from(&user).await?;
    assert!(user.has_permission_through_connection(&team, "a", true).await?);
    team.block_connection_from(&user).await?;
    assert!(!user.has_permission_through_connection(&team, "a", true).await?);
    team.accept_connection_from(&user).await?;
    between(&user, &team)
        .extend(Some(laravel::now().timestamp() + SignedDuration::from_hours(1)))
        .await?;
    app.travel(2.hours());
    assert!(!user.has_permission_through_connection(&team, "a", true).await?);
    assert!(!user.is_connected_to(&team).await?);
    assert_eq!(user.connections_with_permission("a").await?.len(), 0);
    Ok(())
}

#[laravel::test(app = common::lenient)]
async fn inactive_connections_count_when_enforcement_is_off(app: Application) -> laravel::Result<()> {
    let (user, team) = pair().await?;
    user.invite_connection(&team).await?;
    user.grant_through_connection(&team, ["a"]).await?;
    assert!(user.is_connected_to(&team).await?);
    between(&user, &team)
        .extend(Some(laravel::now().timestamp() + SignedDuration::from_hours(1)))
        .await?;
    app.travel(2.hours());
    assert!(user.has_permission_through_connection(&team, "a", true).await?);
    assert_eq!(user.connections_with_permission("a").await?.len(), 1);
    assert_eq!(user.connectables_of_type("team").await?.len(), 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn scopes_split_by_timing(app: Application) -> laravel::Result<()> {
    let user = common::user().await?;
    let now = laravel::now().timestamp();
    let (active, expired, soon, later, pending) = (
        common::team().await?,
        common::team().await?,
        common::team().await?,
        common::team().await?,
        common::team().await?,
    );
    between(&user, &active).connect().await?;
    between(&user, &expired)
        .expiring_at(Some(now + SignedDuration::from_hours(1)))
        .connect()
        .await?;
    between(&user, &soon)
        .expiring_at(Some(now + SignedDuration::from_hours(24 * 3)))
        .connect()
        .await?;
    between(&user, &later)
        .expiring_at(Some(now + SignedDuration::from_hours(24 * 30)))
        .connect()
        .await?;
    between(&user, &pending).invite().await?;
    app.travel(2.hours());

    let ids = |connections: Vec<Connection>| connections.iter().map(|c| c.connectable_id).collect::<Vec<_>>();
    assert_eq!(ids(user.active_connections().await?), [active.id, soon.id, later.id]);
    assert_eq!(ids(user.expired_connections().await?), [expired.id]);
    assert_eq!(ids(user.expiring_connections(7).await?), [soon.id]);
    assert_eq!(ids(user.expiring_connections(30).await?), [soon.id, later.id]);
    assert_eq!(ids(connections().await?.expiring(7).await?), [soon.id]);
    assert_eq!(
        ids(connections()
            .await?
            .list(ConnectionQuery::all().to_type("team").active())
            .await?),
        [active.id, soon.id, later.id]
    );
    assert!(
        connections()
            .await?
            .exists(ConnectionQuery::all().from_type("user"))
            .await?
    );
    assert!(
        !connections()
            .await?
            .exists(ConnectionQuery::all().from_type("team"))
            .await?
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn connections_with_permission_honours_wildcards(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let (a, b, c) = (common::team().await?, common::team().await?, common::team().await?);
    user.connect_to(&a, Some(vec!["posts.edit".into()]), None, None).await?;
    user.connect_to(&b, Some(vec!["posts.*".into()]), None, None).await?;
    user.connect_to(&c, Some(vec!["comments.*".into()]), None, None).await?;
    let ids: Vec<i64> = user
        .connections_with_permission("posts.edit")
        .await?
        .iter()
        .map(|connection| connection.connectable_id)
        .collect();
    assert_eq!(ids, [a.id, b.id]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_cache_serves_reads_until_a_write_or_a_force(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    assert!(!user.has_permission_through_connection(&team, "a", false).await?);
    user.grant_through_connection(&team, ["a"]).await?;
    // The grant forgot the cached miss.
    assert!(user.has_permission_through_connection(&team, "a", false).await?);

    // A write behind the package's back stays unseen until a forced read.
    let mut connection = connections()
        .await?
        .find(&user.connection_ref(), &team.connection_ref())
        .await?
        .unwrap_or_else(|| panic!("connected"));
    update!(connection {
        permissions: laravel::db::Json(Vec::<String>::new())
    })
    .await?;
    assert!(user.has_permission_through_connection(&team, "a", false).await?);
    assert!(!user.has_permission_through_connection(&team, "a", true).await?);

    update!(connection {
        permissions: laravel::db::Json(vec!["a".to_owned()])
    })
    .await?;
    connections().await?.flush_cache().await;
    assert!(user.has_permission_through_connection(&team, "a", false).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_new_context_never_sees_another_contexts_cache(app: Application) -> laravel::Result<()> {
    let (user, team) = pair().await?;
    user.grant_through_connection(&team, ["a"]).await?;
    assert!(user.has_permission_through_connection(&team, "a", false).await?);
    let mut connection = Connection::query()
        .first()
        .await?
        .unwrap_or_else(|| panic!("connected"));
    update!(connection {
        permissions: laravel::db::Json(Vec::<String>::new())
    })
    .await?;
    let (user_id, team_id) = (user.id, team.id);
    let fresh = app
        .scope(async move || {
            let user = User::find(user_id).await?.unwrap_or_else(|| panic!("user"));
            let team = Team::find(team_id).await?.unwrap_or_else(|| panic!("team"));
            Ok::<_, laravel::Error>(user.has_permission_through_connection(&team, "a", false).await?)
        })
        .await?;
    assert!(!fresh);
    Ok(())
}

fn uncached() -> Application {
    common::configure()
        .with_env("CONNECTIONS_CACHE_ENABLED", "false")
        .create()
}

#[laravel::test(app = uncached)]
async fn the_cache_can_be_switched_off(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    user.grant_through_connection(&team, ["a"]).await?;
    assert!(user.has_permission_through_connection(&team, "a", false).await?);
    let mut connection = Connection::query()
        .first()
        .await?
        .unwrap_or_else(|| panic!("connected"));
    update!(connection {
        permissions: laravel::db::Json(Vec::<String>::new())
    })
    .await?;
    assert!(!user.has_permission_through_connection(&team, "a", false).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_manager_checks_and_reads_directly(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let manager = connections_for_rust_laravel::ConnectionsManager;
    let user = create!(User { name: "Ada" }).await?;
    let team = create!(Team { name: "Acme" }).await?;
    let (connector, connectable) = (user.connection_ref(), team.connection_ref());
    assert_eq!(manager.permissions(&connector, &connectable).await?.len(), 0);
    manager.grant(&connector, &connectable, vec!["a".into()]).await?;
    assert!(
        manager
            .check(&connector, &connectable, PermissionCheck::one("a").forced())
            .await?
    );
    assert!(
        manager
            .check(&connector, &connectable, PermissionCheck::all(["a"]))
            .await?
    );
    assert!(
        !manager
            .check(&connector, &connectable, PermissionCheck::any(["b"]))
            .await?
    );
    Ok(())
}
