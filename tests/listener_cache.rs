//! A `ConnectionPermissionsChanged` listener reads the pair's permissions through the request
//! cache: it must see the change it is told about, not the cached answer from before it.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Mutex;

use connections_for_rust_laravel::data::{ConnectionData, PermissionCheck};
use connections_for_rust_laravel::events::ConnectionPermissionsChanged;
use connections_for_rust_laravel::{ModelRef, connections};
use laravel::event::Event;
use laravel::testing::prelude::*;

/// What each listener call read for permission `a`.
static SEEN: Mutex<Vec<bool>> = Mutex::new(Vec::new());

fn seen() -> Vec<bool> {
    SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

fn create() -> Application {
    common::configure()
        .with_events(|events, _config| {
            events.listen(async |event: Event<ConnectionPermissionsChanged>| {
                let connection = &event.connection;
                let granted = connections()
                    .await?
                    .check(
                        &connection.connector(),
                        &connection.connectable(),
                        PermissionCheck::one("a"),
                    )
                    .await?;
                SEEN.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(granted);
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}

#[laravel::test(app = create)]
async fn a_permissions_listener_sees_the_change_not_the_cached_answer(app: Application) -> laravel::Result<()> {
    let (user, team) = (common::user().await?, common::team().await?);
    let (connector, connectable) = (ModelRef::of(&user), ModelRef::of(&team));
    app.scope(async || {
        let api = connections().await?;
        api.connect(&connector, &connectable, ConnectionData::default()).await?;
        assert!(!api.check(&connector, &connectable, PermissionCheck::one("a")).await?);
        api.grant(&connector, &connectable, vec!["a".to_owned()]).await?;
        assert_eq!(seen(), vec![true], "grant");
        api.revoke(&connector, &connectable, vec!["a".to_owned()]).await?;
        assert_eq!(seen(), vec![true, false], "revoke");
        api.check(&connector, &connectable, PermissionCheck::one("a")).await?;
        api.sync_permissions(&connector, &connectable, vec!["a".to_owned()])
            .await?;
        assert_eq!(seen(), vec![true, false, true], "sync");
        api.clear_permissions(&connector, &connectable).await?;
        assert_eq!(seen(), vec![true, false, true, false], "clear");
        Ok::<_, laravel::Error>(())
    })
    .await
}
