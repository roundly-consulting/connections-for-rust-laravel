//! The PHP twin's contract fixtures: schema, permission rules, stored rows, cache key and error
//! messages.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use common::{Team, User};
use connections_for_rust_laravel::{
    Connection, ConnectionQuery, ConnectionStatus, ConnectionsError, HasConnections, ModelRef, between, connections,
    wildcard_matches,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::{SignedDuration, Timestamp};
use serde_json::{Map, Value, json};

const GOLDEN: &str = "contract/wire.json";

fn golden() -> Value {
    testing_for_rust_laravel::goldens::json(common::DIR, GOLDEN)
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn iso(instant: Option<Timestamp>) -> Value {
    instant.map_or(Value::Null, |instant| {
        json!(instant.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
    })
}

#[laravel::test(app = common::create)]
async fn the_schema_matches_the_php_twin(app: Application) -> laravel::Result<()> {
    let _ = &app;
    // The golden is the PHP twin's SQLite schema; the PostgreSQL leg checks behaviour only.
    if laravel::db::default_connection()?.driver() != laravel::db::Driver::Sqlite {
        return Ok(());
    }
    testing_for_rust_laravel::schema::assert_matches_golden(
        common::DIR,
        "contract/schema.sqlite.json",
        &["connections"],
    )
    .await
}

#[test]
fn wildcard_matching_follows_the_php_rules() {
    let golden = golden();
    let cases = golden["matching"].as_array().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 19);
    for case in cases {
        let granted = case["granted"].as_str().unwrap_or_default();
        let ability = case["ability"].as_str().unwrap_or_default();
        assert_eq!(
            wildcard_matches(granted, ability),
            case["matches"].as_bool().unwrap_or_default(),
            "{granted:?} vs {ability:?}"
        );
    }
}

#[test]
fn status_transitions_follow_the_php_matrix() {
    let mut matrix = Map::new();
    for from in ConnectionStatus::ALL {
        let mut row = Map::new();
        for to in ConnectionStatus::ALL {
            row.insert(to.as_str().to_owned(), json!(from.can_transition_to(to)));
        }
        matrix.insert(from.as_str().to_owned(), Value::Object(row));
    }
    assert_eq!(Value::Object(matrix), golden()["transitions"]);
}

#[test]
fn error_messages_match_the_php_twin() {
    let errors = json!({
        "not_found": ConnectionsError::NotFound {
            connector: ModelRef::new("user", 1),
            connectable: ModelRef::new("team", 99),
        }
        .to_string(),
        "transition": ConnectionsError::InvalidTransition {
            from: ConnectionStatus::Accepted,
            to: ConnectionStatus::Pending,
        }
        .to_string(),
        "blocked": ConnectionsError::Blocked(ConnectionStatus::Accepted).to_string(),
        "missing_connectable": ConnectionsError::MissingConnectable.to_string(),
        "missing_connectables": ConnectionsError::MissingConnectables.to_string(),
    });
    assert_eq!(errors, golden()["errors"]);
}

/// A stored row as the PHP fixture writes it, with keys relative to the scenario's first rows (a
/// PostgreSQL leg keeps counting across tests).
fn row(connection: &Connection, first: (i64, i64, i64)) -> Value {
    let (row, user, team) = first;
    json!({
        "id": connection.id - row + 1,
        "connector_type": connection.connector_type,
        "connector_id": connection.connector_id - user + 1,
        "connectable_type": connection.connectable_type,
        "connectable_id": connection.connectable_id - team + 1,
        "permissions": connection.granted(),
        "status": connection.status.as_str(),
        "meta": connection.meta,
        "expires_at": iso(connection.expires_at),
        "created_at": iso(connection.created_at),
        "updated_at": iso(connection.updated_at),
        "deleted_at": iso(connection.deleted_at),
    })
}

#[laravel::test(app = common::create)]
async fn the_stored_rows_match_the_php_twin(app: Application) -> laravel::Result<()> {
    app.travel_to(common::contract_now());
    let ada = create!(User { name: "Ada" }).await?;
    let bob = create!(User { name: "Bob" }).await?;
    let scoped = create!(User { name: "Scoped" }).await?;
    let mut teams = Vec::new();
    for _ in 0..4 {
        teams.push(create!(Team { name: "Team" }).await?);
    }
    let now = laravel::now().timestamp();

    between(&ada, &teams[0])
        .with_permissions(["posts.edit", "posts.*", "posts.edit"])
        .with_meta(object(
            json!({"role": "editor", "nested": {"level": 2, "tags": ["a", "b"]}}),
        ))
        .expiring_at(Some(now + SignedDuration::from_hours(240)))
        .connect()
        .await?;
    ada.invite_connection(&teams[1]).await?;
    ada.grant_through_connection(&teams[0], ["comments.delete", "posts.edit"])
        .await?;
    ada.revoke_through_connection(&teams[0], ["posts.*"]).await?;
    between(&ada, &teams[2]).connect().await?;
    between(&ada, &teams[2]).block().await?;
    between(&ada, &teams[2]).disconnect().await?;
    between(&ada, &teams[2])
        .with_permissions(["ignored.after.block"])
        .connect()
        .await?;
    between(&bob, &teams[0])
        .with_permissions(["*"])
        .with_meta(object(json!({"since": "now"})))
        .connect()
        .await?;
    between(&bob, &teams[0])
        .with_meta(object(json!({"extra": true})))
        .connect()
        .await?;
    between(&bob, &teams[1]).with_permissions(["x"]).connect().await?;
    between(&bob, &teams[1]).disconnect().await?;
    between(&bob, &teams[3]).with_permissions(["y"]).connect().await?;
    between(&bob, &teams[3]).disconnect().await?;
    between(&bob, &teams[3]).reconnect().await?;
    between(&bob, &teams[3])
        .extend(Some(now + SignedDuration::from_hours(5)))
        .await?;

    let stored = Connection::query().order_by(Connection::id).get().await?;
    let first = (stored.first().map_or(0, |row| row.id), ada.id, teams[0].id);
    let rows: Vec<Value> = stored.iter().map(|connection| row(connection, first)).collect();

    let sets: [&[&str]; 7] = [
        &["posts.comments.delete"],
        &["posts.*"],
        &["posts.comments.*"],
        &["*"],
        &["posts.*.delete"],
        &["comments.*"],
        &[],
    ];
    let mut targets = Vec::new();
    for set in sets {
        let team = create!(Team { name: "Scoped" }).await?;
        between(&scoped, &team)
            .with_permissions(set.iter().copied())
            .connect()
            .await?;
        targets.push((team.id, set));
    }
    let mut scope = Vec::new();
    for permission in ["posts.comments.delete", "posts.edit", "comments.x", "posts", "*"] {
        let query = ConnectionQuery::from_connector(&scoped.connection_ref()).with_permission(permission);
        let mut ids: Vec<i64> = connections()
            .await?
            .list(query)
            .await?
            .iter()
            .map(|connection| connection.connectable_id)
            .collect();
        ids.sort_unstable();
        let grants: Vec<Value> = ids
            .iter()
            .filter_map(|id| targets.iter().find(|(team, _)| team == id))
            .map(|(_, set)| json!(set))
            .collect();
        scope.push(json!({"permission": permission, "grants": grants}));
    }

    let golden = golden();
    assert_eq!(Value::Array(rows), golden["rows"]);
    assert_eq!(Value::Array(scope), golden["with_permission"]);
    assert_eq!(
        ada.connection_cache_key(&ModelRef::new("team", 1)),
        golden["cache_key"].as_str().unwrap_or_default()
    );
    Ok(())
}
