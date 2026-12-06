//! Host tables keyed by the build's key type: members connect to clubs.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for name in ["members", "clubs"] {
        tx.schema()
            .create(name, |table| {
                #[cfg(feature = "uuid-keys")]
                table.uuid("id").primary();
                #[cfg(feature = "ulid-keys")]
                table.ulid("id").primary();
                table.string("name").default("");
            })
            .await?;
    }
    Ok(())
}
