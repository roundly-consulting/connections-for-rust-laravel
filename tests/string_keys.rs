//! Connectors and connectables keyed by UUID or ULID (`CONNECTIONS_KEY_TYPE=uuid|ulid`), built
//! with the `uuid-keys` / `ulid-keys` feature:
//! `cargo test --features sqlite,uuid-keys --test string_keys`. The PHP twin's string-keyed
//! `connections.key_type` (`morphKey('connector' | 'connectable', …)`).

#![cfg(any(feature = "uuid-keys", feature = "ulid-keys"))]
#![allow(missing_docs)]

use connections_for_rust_laravel::data::SyncTarget;
use connections_for_rust_laravel::{
    Connection, ConnectionsError, ConnectionsServiceProvider, HasConnections, HostKey, ModelRef, cache_key,
    connections, from, host_key_type,
};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;

laravel::db::migrations!(fn string_migrations = "tests/string_migrations");

#[model(table = "members", morph = "member")]
pub struct Member {
    pub id: HostKey,
    #[default]
    pub name: String,
}

impl HasConnections for Member {}

#[model(table = "clubs", morph = "club")]
pub struct Club {
    pub id: HostKey,
    #[default]
    pub name: String,
}

impl HasConnections for Club {}

fn new_key() -> HostKey {
    #[cfg(feature = "uuid-keys")]
    {
        laravel::str::uuid7()
    }
    #[cfg(feature = "ulid-keys")]
    {
        HostKey::from(laravel::str::ulid())
    }
}

fn configure(key_type: &str) -> ApplicationBuilder {
    let connection = std::env::var("DB_CONNECTION").unwrap_or_else(|_| "sqlite".to_owned());
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());
    testing_for_rust_laravel::app::configure(env!("CARGO_MANIFEST_DIR"), ConnectionsServiceProvider)
        .with_envs([
            ("DB_CONNECTION".to_owned(), connection),
            ("DATABASE_URL".to_owned(), url),
            ("QUEUE_CONNECTION".to_owned(), "sync".to_owned()),
            ("CONNECTIONS_KEY_TYPE".to_owned(), key_type.to_owned()),
        ])
        .with_migrations(string_migrations())
        .refresh_database()
}

fn keyed() -> Application {
    configure(host_key_type()).create()
}

async fn member() -> laravel::Result<Member> {
    create!(Member { id: new_key() }).await
}

async fn club() -> laravel::Result<Club> {
    create!(Club { id: new_key() }).await
}

#[laravel::test(app = keyed)]
async fn string_keyed_models_connect_check_and_sync(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let ada = member().await?;
    let clubs = [club().await?, club().await?, club().await?];
    let made = ada
        .connect_to(&clubs[0], Some(vec!["posts.*".into()]), None, None)
        .await?;
    assert_eq!((made.connector_id, made.connectable_id), (ada.id, clubs[0].id));
    assert_eq!(made.connector(), ModelRef::of(&ada));
    assert_eq!(made.connectable(), ModelRef::of(&clubs[0]));
    assert!(ada.is_connected_to(&clubs[0]).await?);
    assert!(clubs[0].has_connector(&ada).await?);
    assert!(!ada.is_connected_to(&clubs[1]).await?);
    assert!(
        ada.has_permission_through_connection(&clubs[0], "posts.edit", false)
            .await?
    );
    assert_eq!(ada.connectables_of_type("club").await?, [ModelRef::of(&clubs[0])]);
    assert_eq!(clubs[0].connectors_of_type("member").await?, [ModelRef::of(&ada)]);

    from(&ada).to(&clubs[1]).connect().await?;
    let result = ada
        .sync_connections([
            SyncTarget::new(clubs[0].connection_ref()),
            SyncTarget::new(clubs[2].connection_ref()),
        ])
        .await?;
    assert_eq!(result.attached, [clubs[2].id]);
    assert_eq!(result.updated, [clubs[0].id]);
    assert_eq!(result.detached, [clubs[1].id]);
    let wire = serde_json::to_value(&result)?;
    assert_eq!(wire["attached"], serde_json::json!([clubs[2].id.to_string()]));

    ada.disconnect_from(&clubs[0]).await?;
    assert!(!ada.is_connected_to(&clubs[0]).await?);
    assert_eq!(ada.connections().await?.len(), 1);
    Ok(())
}

#[laravel::test(app = keyed)]
async fn keys_this_build_does_not_store_are_refused(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, chess) = (member().await?, club().await?);
    ada.connect_to(&chess, None, None, None).await?;
    let canonical = ada.id.to_string();
    let mut others = vec![
        ModelRef::new("member", 5_i64),
        ModelRef::new("member", "5"),
        ModelRef::new("member", format!(" {canonical}")),
        ModelRef::new("member", format!("{{{canonical}}}")),
    ];
    if host_key_type() == "uuid" {
        others.push(ModelRef::new("member", canonical.to_uppercase()));
        others.push(ModelRef::new("member", canonical.replace('-', "")));
    } else {
        // Mixed case: lower case but for the first letter.
        let mut mixed = canonical.to_lowercase();
        if let Some(at) = mixed.find(|c: char| c.is_ascii_alphabetic()) {
            mixed.replace_range(at..=at, &mixed[at..=at].to_uppercase());
        }
        others.push(ModelRef::new("member", mixed));
    }
    let described = if host_key_type() == "uuid" { "UUID" } else { "ULID" };
    let api = connections().await?;
    for other in others {
        let found = api.find(&other, &ModelRef::of(&chess)).await;
        assert!(
            matches!(found, Err(ConnectionsError::UnsupportedKey(_))),
            "{other:?}: {found:?}"
        );
        let message = found.err().map_or_default(|error| error.to_string());
        assert!(message.contains(&format!("only {described} keys")), "{message}");
        let made = from(&other).to(&chess).connect().await;
        assert!(matches!(made, Err(ConnectionsError::UnsupportedKey(_))), "{made:?}");
    }

    // A ULID reads in PHP's lower case too: the same row and the same cache entry.
    if host_key_type() == "ulid" {
        let lower = ModelRef::new("member", canonical.to_lowercase());
        let found = api.find(&lower, &ModelRef::of(&chess)).await?;
        assert_eq!(found.map(|connection| connection.connector_id), Some(ada.id));
        assert_eq!(
            cache_key(&lower, &ModelRef::of(&chess)),
            cache_key(&ModelRef::of(&ada), &ModelRef::of(&chess))
        );
    }

    // The factory makes keys of the build's type.
    let random = Connection::factory().create().await?;
    assert_eq!(random.connector().id.to_string(), random.connector_id.to_string());
    assert!(matches!(
        random.connector().id,
        connections_for_rust_laravel::RefKey::String(_)
    ));
    Ok(())
}

#[laravel::test]
async fn a_key_type_other_than_the_build_stores_stops_the_boot() {
    for key_type in ["bigint", "", if host_key_type() == "uuid" { "ulid" } else { "uuid" }] {
        let error = configure(key_type)
            .create()
            .boot()
            .await
            .err()
            .map_or_default(|error| error.to_string());
        assert!(error.contains("CONNECTIONS_KEY_TYPE"), "{key_type}: {error}");
        assert!(error.contains(&format!("expected {}", host_key_type())), "{error}");
    }
    let unknown = configure("string")
        .create()
        .boot()
        .await
        .err()
        .map_or_default(|error| error.to_string());
    assert!(unknown.contains("bigint, uuid, ulid"), "{unknown}");
    let upper = configure(&format!(" {} ", host_key_type().to_uppercase()))
        .create()
        .boot()
        .await;
    assert!(upper.is_ok(), "the build's key type in any case boots");
}

/// The fake matches models as the real API reads them: a ULID in PHP's lower case is the same
/// model as its upper-case spelling.
#[cfg(feature = "ulid-keys")]
#[test]
fn the_fake_matches_a_ulid_in_either_case() {
    use connections_for_rust_laravel::{RecordedOperation, Verb};

    let key = new_key().to_string();
    let upper = ModelRef::new("club", key.to_uppercase());
    let lower = ModelRef::new("club", key.to_lowercase());
    let operation = RecordedOperation {
        verb: Verb::Sync,
        connector: Some(upper.clone()),
        connectable: Some(upper.clone()),
        permissions: Vec::new(),
        targets: vec![upper],
    };
    assert!(operation.matches(Verb::Sync, Some(&lower), Some(&lower)));
    assert!(operation.targets_are(std::slice::from_ref(&lower)));
}

/// Q28: ULID keys are bound and stored lower case, as PHP's `HasUlids` writes them, so rows the PHP
/// twin wrote match.
#[cfg(feature = "ulid-keys")]
#[laravel::test(app = keyed)]
async fn ulid_keys_are_stored_lower_case(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (ada, chess) = (member().await?, club().await?);
    ada.connect_to(&chess, None, None, None).await?;
    let lower = |rows: &[String]| !rows.is_empty() && rows.iter().all(|row| *row == row.to_lowercase());
    for (table, column) in [
        ("members", "id"),
        ("connections", "connector_id"),
        ("connections", "connectable_id"),
    ] {
        let rows: Vec<String> = laravel::db::table(table).select([column]).pluck(column).await?;
        assert!(lower(&rows), "{table}.{column}: {rows:?}");
    }
    assert!(ada.is_connected_to(&chess).await?);
    Ok(())
}
