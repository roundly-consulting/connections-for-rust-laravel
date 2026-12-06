//! The README's usage example, run as written.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use common::{Team, User};
use connections_for_rust_laravel::{
    ConnectionsApi, ConnectionsFake, ConnectionsManager, Expiry, HasConnections, ModelRef, between, connections,
};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test(app = common::create)]
async fn the_readme_example_works(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = create!(User { name: "Ada" }).await?;
    let team = create!(Team { name: "Acme" }).await?;
    let other_team = create!(Team { name: "Globex" }).await?;

    between(&user, &team)
        .with_permissions(["posts.*", "billing.view"])
        .expires_in(Expiry::parse("30 days")?)
        .connect()
        .await?;

    assert!(
        user.has_permission_through_connection(&team, "posts.edit", false)
            .await?
    );
    assert!(
        !user
            .has_permission_through_connection(&team, "billing.edit", false)
            .await?
    );

    // Invitations: pending until the other side accepts.
    user.invite_connection(&other_team).await?;
    other_team.accept_connection_from(&user).await?;

    user.revoke_through_connection(&team, ["posts.*"]).await?;
    user.disconnect_from(&team).await?;

    assert!(user.is_connected_to(&other_team).await?);
    assert!(!user.is_connected_to(&team).await?);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_readme_fake_example_works(app: Application) -> laravel::Result<()> {
    let user = create!(User { name: "Ada" }).await?;
    let team = create!(Team { name: "Acme" }).await?;

    let fake = Arc::new(ConnectionsFake::default());
    app.swap_as(fake.clone() as Arc<dyn ConnectionsApi>);
    user.grant_through_connection(&team, ["posts.edit"]).await?;
    fake.assert_granted(&user, &team, Some("posts.edit"));
    Ok(())
}

#[tokio::test]
async fn outside_an_application_the_api_is_an_error_not_a_panic() {
    assert!(connections().await.is_err());
    let error = ConnectionsManager
        .find(&ModelRef::new("user", 1), &ModelRef::new("team", 2))
        .await
        .err()
        .unwrap_or_else(|| panic!("found"));
    assert!(
        error.to_string().contains("needs a running Laravel Rust application"),
        "{error}"
    );
}
