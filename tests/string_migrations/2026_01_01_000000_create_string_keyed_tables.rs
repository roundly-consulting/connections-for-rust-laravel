//! Host tables keyed by the build's key type: members connect to clubs.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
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
