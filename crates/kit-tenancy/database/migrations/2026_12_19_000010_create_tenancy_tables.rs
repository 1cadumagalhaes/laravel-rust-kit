//! Applies the embedded tenancy accounts, memberships, and invitations migration.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    crate::migrations::apply_embedded_migration(tx, &crate::migrations::TENANCY_MIGRATIONS[0]).await
}
