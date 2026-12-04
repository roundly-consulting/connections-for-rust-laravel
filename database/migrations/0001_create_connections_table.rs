//! The `connections` table, column for column the PHP twin's `create_connections_table.php`
//! (bigint keys).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("connections", |table| {
            table.id();
            table.morphs("connector");
            table.morphs("connectable");
            // jsonb, not json: PostgreSQL can compare and index it (the permission scope's
            // containment), as in the PHP twin. SQLite and MySQL store the same as json.
            table.jsonb("permissions");
            table.string("status").default("accepted").index();
            table.jsonb("meta").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamps();
            table.soft_deletes();
            table
                .unique(["connector_type", "connector_id", "connectable_type", "connectable_id"])
                .name("connections_morph_unique");
        })
        .await
}
