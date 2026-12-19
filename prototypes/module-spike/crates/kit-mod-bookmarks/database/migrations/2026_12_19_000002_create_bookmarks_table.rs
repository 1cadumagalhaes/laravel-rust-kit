//! Creates the `bookmarks` table.
//!
//! `created_at` is stored as an ISO-8601 UTC string so the DTO can carry it to TypeScript
//! unchanged: `ts-rs` targets `jiff 0.2` while `laravel-rust 0.4` uses `jiff 1.0`.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bookmarks", |table| {
            table.uuid("id").primary();
            table.string("title");
            table.string("url");
            table.string("tag").nullable();
            table.string("created_at");
        })
        .await
}
