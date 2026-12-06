//! Connecting, reconnecting, the status machine, defaults, meta and revival (the PHP `Actions`,
//! `Status`, `Dx` and `Metadata` suites).

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use common::{Team, User};
use connections_for_rust_laravel::actions::CreateConnection;
use connections_for_rust_laravel::data::ConnectionData;
use connections_for_rust_laravel::{
    Connection, ConnectionStatus, ConnectionsError, Expiry, HasConnections, ModelRef, between, connections, from,
};
use laravel::testing::prelude::*;
use laravel::time::{SignedDuration, Timestamp};
use serde_json::{Map, Value, json};

fn meta(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

fn second(instant: Timestamp) -> Timestamp {
    Timestamp::from_second(instant.as_second()).unwrap_or(instant)
}

async fn pair() -> laravel::Result<(User, Team)> {
    Ok((common::user().await?, common::team().await?))
}

async fn stored(user: &User, team: &Team) -> laravel::Result<Connection> {
    Ok(Connection::query()
        .filter(Connection::connector_id.eq(user.id))
        .filter(Connection::connectable_id.eq(team.id))
        .first()
        .await?
        .unwrap_or_else(|| panic!("no row")))
}

#[laravel::test(app = common::create)]
async fn a_user_connects_with_permissions_and_an_expiry(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let (user, team) = pair().await?;
    let expires = now() + SignedDuration::from_hours(48);
    let connection = user
        .connect_to(
            &team,
            Some(vec!["posts.edit".into(), "posts.edit".into()]),
            Some(expires),
            None,
        )
        .await?;
    assert_eq!(connection.granted(), ["posts.edit"]);
    assert_eq!(connection.expires_at, Some(expires));
    assert!(connection.is_active());
    assert_eq!(connection.connector(), ModelRef::new("user", user.id));
    assert_eq!(connection.connectable(), ModelRef::new("team", team.id));
    assert!(user.is_connected_to(&team).await?);
    assert!(team.has_connector(&user).await?);
    assert!(user.is_connected_to_any("team").await?);
    assert!(!user.is_connected_to_any("user").await?);
    assert!(team.has_connector_from_any("user").await?);
    assert_eq!(user.connections().await?.len(), 1);
    assert_eq!(team.connectors().await?.len(), 1);
    assert_eq!(
        user.connectables_of_type("team").await?,
        [ModelRef::new("team", team.id)]
    );
    assert_eq!(team.connectors_of_type("user").await?, [ModelRef::new("user", user.id)]);
    assert_eq!(user.connectables_of_type("user").await?.len(), 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_reconnect_changes_only_what_is_supplied(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let expires = second(now() + SignedDuration::from_hours(5));
    between(&user, &team)
        .with_permissions(["a"])
        .expiring_at(Some(expires))
        .with_meta(meta(json!({"role": "editor"})))
        .connect()
        .await?;

    let merged = between(&user, &team)
        .with_meta(meta(json!({"level": 2})))
        .connect()
        .await?;
    assert_eq!(merged.granted(), ["a"]);
    assert_eq!(merged.expires_at, Some(expires));
    assert_eq!(merged.meta, Some(json!({"role": "editor", "level": 2})));

    let replaced = between(&user, &team)
        .with_permissions(["b"])
        .with_meta(meta(json!({"only": true})))
        .replace_meta()
        .connect()
        .await?;
    assert_eq!(replaced.granted(), ["b"]);
    assert_eq!(replaced.meta, Some(json!({"only": true})));
    assert_eq!(replaced.meta_value("only"), Some(&json!(true)));
    assert_eq!(replaced.meta_value("missing.path"), None);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn meta_reads_by_dot_path(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let connection = user
        .connect_to(
            &team,
            None,
            None,
            Some(meta(json!({"nested": {"level": 2, "tags": ["a", "b"]}}))),
        )
        .await?;
    assert_eq!(connection.meta_value("nested.level"), Some(&json!(2)));
    assert_eq!(connection.meta_value("nested.tags.1"), Some(&json!("b")));
    assert_eq!(connection.meta_value("nested.tags.x"), None);
    assert_eq!(connection.meta_value("nested.level.deeper"), None);
    let plain = between(&team, &user).connect().await?;
    assert_eq!(plain.meta, None);
    assert_eq!(plain.meta_value("anything"), None);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn invitations_are_accepted_or_blocked_by_the_receiver(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let invited = user.invite_connection(&team).await?;
    assert!(invited.is_pending());
    assert!(!user.is_connected_to(&team).await?);
    // Re-inviting a pending pair is fine.
    assert!(user.invite_connection(&team).await?.is_pending());

    let accepted = team.accept_connection_from(&user).await?;
    assert!(accepted.is_accepted());
    assert!(user.is_connected_to(&team).await?);
    // Accepting twice is a no-op.
    assert!(team.accept_connection_from(&user).await?.is_accepted());

    let error = user.invite_connection(&team).await.err();
    assert!(matches!(
        error,
        Some(ConnectionsError::InvalidTransition {
            from: ConnectionStatus::Accepted,
            to: ConnectionStatus::Pending
        })
    ));

    let blocked = team.block_connection_from(&user).await?;
    assert!(blocked.is_blocked());
    assert!(team.block_connection_from(&user).await?.is_blocked());
    assert!(!user.is_connected_to(&team).await?);

    // A connect leaves a block alone; only accept lifts it.
    assert!(user.connect_to(&team, None, None, None).await?.is_blocked());
    assert!(team.accept_connection_from(&user).await?.is_accepted());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_block_outlives_disconnects_and_connects(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    between(&user, &team).connect().await?;
    between(&user, &team).block().await?;

    // A plain connect keeps it blocked (no status supplied).
    assert!(between(&user, &team).connect().await?.is_blocked());
    // An invite or toggle can't lift it.
    assert!(matches!(
        between(&user, &team).invite().await,
        Err(ConnectionsError::Blocked(ConnectionStatus::Pending))
    ));
    assert!(
        user.toggle_connection(&team, None)
            .await?
            .is_some_and(|c| c.is_blocked())
    );

    between(&user, &team).disconnect().await?;
    let revived = between(&user, &team).with_permissions(["x"]).connect().await?;
    assert!(revived.is_blocked());
    assert_eq!(revived.granted(), ["x"]);
    between(&user, &team).disconnect().await?;
    assert!(matches!(
        between(&user, &team).invite().await,
        Err(ConnectionsError::Blocked(ConnectionStatus::Pending))
    ));

    // The raw action refuses an explicit status over a block.
    let error = CreateConnection::new()
        .execute(
            &user.connection_ref(),
            &team.connection_ref(),
            ConnectionData::new().status(ConnectionStatus::Accepted),
        )
        .await
        .err();
    assert!(matches!(
        error,
        Some(ConnectionsError::Blocked(ConnectionStatus::Accepted))
    ));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_raw_action_may_accept_or_block_explicitly(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let (connector, connectable) = (user.connection_ref(), team.connection_ref());
    between(&user, &team).invite().await?;
    let accepted = CreateConnection::new()
        .execute(
            &connector,
            &connectable,
            ConnectionData::new().status(ConnectionStatus::Accepted),
        )
        .await?;
    assert!(accepted.is_accepted());
    let blocked = CreateConnection::new()
        .execute(
            &connector,
            &connectable,
            ConnectionData::new().status(ConnectionStatus::Blocked),
        )
        .await?;
    assert!(blocked.is_blocked());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_inviter_cannot_self_accept_by_reconnecting(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    between(&user, &team).invite().await?;
    assert!(between(&user, &team).connect().await?.is_pending());
    Ok(())
}

fn pending_default() -> Application {
    common::configure()
        .with_env("CONNECTIONS_DEFAULT_STATUS", "pending")
        .create()
}

#[laravel::test(app = pending_default)]
async fn the_default_status_comes_from_config(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    assert!(user.connect_to(&team, None, None, None).await?.is_pending());
    team.accept_connection_from(&user).await?;
    // Re-connecting doesn't demote an accepted connection.
    assert!(user.connect_to(&team, None, None, None).await?.is_accepted());
    Ok(())
}

fn defaults() -> Application {
    common::configure()
        .with_env("CONNECTIONS_DEFAULT_PERMISSIONS", "posts.view,comments.view")
        .with_env("CONNECTIONS_EXPIRY_DEFAULT", "30 days")
        .create()
}

#[laravel::test(app = defaults)]
async fn configured_defaults_apply_to_new_connections_only(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let (user, team) = pair().await?;
    let connection = user.connect_to(&team, None, None, None).await?;
    assert_eq!(connection.granted(), ["posts.view", "comments.view"]);
    assert_eq!(connection.expires_at, Some(now() + SignedDuration::from_hours(720)));

    // A re-connect doesn't re-apply them.
    user.revoke_through_connection(&team, ["posts.view"]).await?;
    assert_eq!(
        user.connect_to(&team, None, None, None).await?.granted(),
        ["comments.view"]
    );

    // Explicit values win; an explicit empty set stays empty.
    let other = common::team().await?;
    let explicit = between(&user, &other)
        .with_permissions(Vec::<String>::new())
        .expiring_at(Some(now() + SignedDuration::from_hours(1)))
        .connect()
        .await?;
    assert_eq!(explicit.granted().len(), 0);
    assert_eq!(explicit.expires_at, Some(now() + SignedDuration::from_hours(1)));

    // A revived row re-applies them.
    user.disconnect_from(&team).await?;
    let revived = user.connect_to(&team, None, None, None).await?;
    assert_eq!(revived.granted(), ["posts.view", "comments.view"]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn expires_in_takes_seconds_words_and_iso(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let (user, team) = pair().await?;
    let a = between(&user, &team)
        .expires_in(Expiry::from_seconds(90).unwrap_or_default())
        .connect()
        .await?;
    assert_eq!(a.expires_at, Some(now() + SignedDuration::from_secs(90)));
    let b = between(&user, &team)
        .expires_in(Expiry::parse("P1M")?)
        .connect()
        .await?;
    assert_eq!(b.expires_at, "2026-11-02T08:00:00Z".parse().ok());
    let c = between(&user, &team)
        .expires_in(std::time::Duration::from_secs(60))
        .connect()
        .await?;
    assert_eq!(c.expires_at, Some(now() + SignedDuration::from_secs(60)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn extend_sets_and_clears_the_expiry(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let missing = between(&user, &team).extend(None).await.err();
    assert!(matches!(missing, Some(ConnectionsError::NotFound { .. })));
    between(&user, &team).connect().await?;
    let later = second(now() + SignedDuration::from_hours(3));
    assert_eq!(between(&user, &team).extend(Some(later)).await?.expires_at, Some(later));
    assert_eq!(between(&user, &team).extend(None).await?.expires_at, None);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn disconnect_trashes_and_reconnect_restores(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    assert!(matches!(
        user.disconnect_from(&team).await,
        Err(ConnectionsError::NotFound { .. })
    ));
    user.connect_to(&team, Some(vec!["a".into()]), None, None).await?;
    user.disconnect_from(&team).await?;
    assert!(stored(&user, &team).await?.is_trashed());
    assert_eq!(Connection::trashed().count().await?, 1);
    assert!(between(&user, &team).find().await?.is_none());
    assert!(!between(&user, &team).exists().await?);

    let restored = user.reconnect_to(&team).await?;
    assert!(!restored.is_trashed());
    assert_eq!(restored.granted(), ["a"]);
    // restore is an alias; with nothing trashed it updates the live row with nothing.
    assert_eq!(between(&user, &team).restore().await?.granted(), ["a"]);

    // With nothing at all it connects afresh.
    let other = common::team().await?;
    assert!(user.reconnect_to(&other).await?.is_accepted());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn revival_starts_fresh(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    between(&user, &team)
        .with_permissions(["old"])
        .with_meta(meta(json!({"old": true})))
        .connect()
        .await?;
    user.disconnect_from(&team).await?;
    let revived = between(&user, &team).with_permissions(["new"]).connect().await?;
    assert_eq!(revived.granted(), ["new"]);
    assert_eq!(revived.meta, None);
    assert_eq!(Connection::query().count().await?, 1);

    user.disconnect_from(&team).await?;
    let granted = user.grant_through_connection(&team, ["g"]).await?;
    assert_eq!(granted.granted(), ["g"]);

    user.disconnect_from(&team).await?;
    let invited = user.invite_connection(&team).await?;
    assert!(invited.is_pending());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn toggle_flips_the_pair(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    let on = user.toggle_connection(&team, Some(vec!["a".into()])).await?;
    assert!(on.is_some_and(|connection| connection.granted() == ["a"]));
    assert!(user.toggle_connection(&team, None).await?.is_none());
    assert!(!user.is_connected_to(&team).await?);
    assert!(between(&user, &team).toggle().await?.is_some());
    assert!(between(&user, &team).toggle().await?.is_none());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn toggle_on_an_expired_connection_keeps_its_expiry(app: Application) -> laravel::Result<()> {
    let (user, team) = pair().await?;
    let soon = second(now() + SignedDuration::from_hours(1));
    between(&user, &team).expiring_at(Some(soon)).connect().await?;
    app.travel(2.hours());
    // Expired: not connected, so the toggle connects; the expiry stays.
    let toggled = user.toggle_connection(&team, None).await?;
    assert!(toggled.is_some_and(|connection| connection.expires_at == Some(soon)));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn builder_verbs_need_a_connectable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    assert!(matches!(
        from(&user).connect().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).invite().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).accept().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).block().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).disconnect().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).toggle().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).reconnect().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).extend(None).await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).exists().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).find().await,
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).permissions(),
        Err(ConnectionsError::MissingConnectable)
    ));
    assert!(matches!(
        from(&user).connect_all().await,
        Err(ConnectionsError::MissingConnectables)
    ));
    assert!(matches!(
        from(&user).disconnect_all().await,
        Err(ConnectionsError::MissingConnectables)
    ));
    assert!(matches!(
        from(&user).grant_all(["a"]).await,
        Err(ConnectionsError::MissingConnectables)
    ));
    assert!(matches!(
        from(&user).revoke_all(["a"]).await,
        Err(ConnectionsError::MissingConnectables)
    ));
    let team = common::team().await?;
    assert!(from(&user).to(&team).connect().await?.is_accepted());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_string_key_is_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = common::user().await?;
    let error = between(&user, &ModelRef::new("team", "0190-uuid"))
        .connect()
        .await
        .err();
    assert!(matches!(&error, Some(ConnectionsError::UnsupportedKey(key)) if key == "team:0190-uuid"));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn host_models_and_refs_are_interchangeable(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = pair().await?;
    between(&user.connection_ref(), &ModelRef::new("team", team.id))
        .connect()
        .await?;
    assert!(
        connections()
            .await?
            .find(&user.connection_ref(), &team.connection_ref())
            .await?
            .is_some()
    );
    Ok(())
}
