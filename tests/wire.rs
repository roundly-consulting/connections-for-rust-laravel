//! What the package hands a host to serialize carries no type paths, and the plain values
//! behave.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use connections_for_rust_laravel::actions::{
    AcceptConnection, BlockConnection, CreateConnection, DisconnectConnection, FindConnection, PruneConnections,
};
use connections_for_rust_laravel::data::{ConnectionData, ConnectionQuery, PermissionSet, SyncResult, Timing};
use connections_for_rust_laravel::{
    Connection, ConnectionFactory, ConnectionStatus, HasConnections, ModelRef, SyncTarget, cache_key,
};
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test(app = common::create)]
async fn a_serialized_connection_names_no_types(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = (common::user().await?, common::team().await?);
    let connection = user.connect_to(&team, Some(vec!["a".into()]), None, None).await?;
    let value = serde_json::to_value(&connection).unwrap_or_default();
    testing_for_rust_laravel::json::assert_no_class_names(&value);
    assert_eq!(value["connector_type"], json!("user"));
    assert_eq!(value["status"], json!("accepted"));
    assert_eq!(value["permissions"], json!(["a"]));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_factory_and_its_states(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let plain = Connection::factory().create().await?;
    assert!(plain.is_active());
    assert_eq!(plain.granted().len(), 0);
    assert!(Connection::factory().pending().create().await?.is_pending());
    assert!(Connection::factory().blocked().create().await?.is_blocked());
    let expired = Connection::factory().expired().create().await?;
    assert!(expired.is_expired());
    assert!(!expired.is_active());
    let _: ConnectionFactory = Connection::factory();
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_actions_run_on_their_own(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = (common::user().await?, common::team().await?);
    let (connector, connectable) = (user.connection_ref(), team.connection_ref());
    CreateConnection::new()
        .execute(
            &connector,
            &connectable,
            ConnectionData::new().status(ConnectionStatus::Pending),
        )
        .await?;
    assert!(
        AcceptConnection::new()
            .execute(&connector, &connectable)
            .await?
            .is_accepted()
    );
    assert!(
        BlockConnection::new()
            .execute(&connector, &connectable)
            .await?
            .is_blocked()
    );
    DisconnectConnection::new().execute(&connector, &connectable).await?;
    assert!(FindConnection::new().execute(&connector, &connectable).await?.is_none());
    assert_eq!(PruneConnections::new().execute().await?, 0);
    Ok(())
}

#[test]
fn the_values_build_as_documented() {
    let set = PermissionSet::new(["a", "b", "a"]).with(["c"]).without(&["b"]);
    assert_eq!(set.all(), ["a", "c"]);
    assert!(set.has("a"));
    assert!(!set.has("b"));
    assert!(!set.is_empty());
    assert!(PermissionSet::default().is_empty());

    let data = ConnectionData::new()
        .permissions(["a"])
        .permissions(["b", "a"])
        .meta(serde_json::Map::new())
        .expires_at(None)
        .merge_permissions();
    assert_eq!(data.permissions, Some(vec!["a".to_owned(), "b".to_owned()]));
    assert!(data.merge_permissions);

    let target = SyncTarget::from(ModelRef::new("team", 1))
        .permissions(["x"])
        .meta(serde_json::Map::new())
        .expires_at(laravel::time::Timestamp::UNIX_EPOCH);
    assert_eq!(target.permissions, Some(vec!["x".to_owned()]));

    assert!(SyncResult::default().is_empty());
    let query = ConnectionQuery::to_connectable(&ModelRef::new("team", 1))
        .connector(&ModelRef::new("user", 2))
        .expired();
    assert_eq!(query.timing, Some(Timing::Expired));
    assert_eq!(
        cache_key(&ModelRef::new("user", 1), &ModelRef::new("team", 2)),
        "Connector#user#1#Connectable#team#2"
    );
}
