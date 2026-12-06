//! `authorize`: the PHP Gate hook's answer, for a host policy to call.

#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use connections_for_rust_laravel::{HasConnections, between, connections};
use laravel::testing::prelude::*;

#[laravel::test(app = common::create)]
async fn a_connection_grant_answers_yes_otherwise_nothing(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = (common::user().await?, common::team().await?);
    let api = connections().await?;
    let (user_ref, team_ref) = (user.connection_ref(), team.connection_ref());
    assert_eq!(api.authorize(&user_ref, "posts.edit", &team_ref).await?, None);
    between(&user, &team).with_permissions(["posts.*"]).connect().await?;
    assert_eq!(api.authorize(&user_ref, "posts.edit", &team_ref).await?, Some(true));
    assert_eq!(api.authorize(&user_ref, "billing.view", &team_ref).await?, None);
    // An inactive connection answers nothing.
    team.block_connection_from(&user).await?;
    assert_eq!(api.authorize(&user_ref, "posts.edit", &team_ref).await?, None);
    Ok(())
}

fn exact_only() -> Application {
    common::configure()
        .with_env("CONNECTIONS_GATE_WILDCARDS", "false")
        .create()
}

#[laravel::test(app = exact_only)]
async fn without_gate_wildcards_only_an_exact_grant_answers(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (user, team) = (common::user().await?, common::team().await?);
    let api = connections().await?;
    let (user_ref, team_ref) = (user.connection_ref(), team.connection_ref());
    between(&user, &team)
        .with_permissions(["posts.*", "billing.view"])
        .connect()
        .await?;
    assert_eq!(api.authorize(&user_ref, "posts.edit", &team_ref).await?, None);
    assert_eq!(api.authorize(&user_ref, "posts.*", &team_ref).await?, None);
    assert_eq!(api.authorize(&user_ref, "billing.view", &team_ref).await?, Some(true));
    // The direct checks still honour wildcards.
    assert!(
        user.has_permission_through_connection(&team, "posts.edit", false)
            .await?
    );
    // An exact grant on an inactive connection still answers nothing.
    team.block_connection_from(&user).await?;
    assert_eq!(api.authorize(&user_ref, "billing.view", &team_ref).await?, None);
    Ok(())
}
