//! Creates the framework base tables used by the database cache, queue, and
//! batch drivers (`cache`, `cache_locks`, `jobs`, `failed_jobs`,
//! `job_batches`, and `job_batch_jobs`) with the exact `laravel-rust 0.4.0`
//! schema, then tightens privileges and grants runtime DML to `app_user` when
//! that role exists.

use laravel::db::Transaction;

/// Create the framework-owned tables and lock down their privileges.
///
/// The table definitions mirror `laravel::cache::tables!()` and
/// `laravel::queue::tables!()` from `laravel-rust 0.4.0`.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cache", |table| {
            table.string("key").primary();
            table.medium_text("value");
            table.timestamp("expiration").index();
        })
        .await?;

    tx.schema()
        .create("cache_locks", |table| {
            table.string("key").primary();
            table.string("owner");
            table.timestamp("expiration").index();
        })
        .await?;

    tx.schema()
        .create("jobs", |table| {
            table.id();
            table.string("queue");
            table.long_text("payload");
            table.integer("attempts").default(0);
            table.timestamp("reserved_at").nullable();
            table.timestamp("available_at");
            table.timestamp("created_at");

            table.index(["queue", "id"]);
        })
        .await?;

    tx.schema()
        .create("failed_jobs", |table| {
            table.id();
            table.string("job_id").length(36).unique();
            table.string("connection");
            table.string("queue");
            table.long_text("payload");
            table.long_text("error");
            table.timestamp("failed_at");

            table.index(["connection", "queue", "failed_at"]);
        })
        .await?;

    tx.schema()
        .create("job_batches", |table| {
            table.string("id").length(36).primary();
            table.string("name").nullable();
            table.integer("total_jobs");
            table.integer("pending_jobs");
            table.integer("failed_jobs");
            table.long_text("options");
            table.timestamp("created_at");
            table.timestamp("cancelled_at").nullable();
            table.timestamp("finished_at").nullable();
        })
        .await?;

    tx.schema()
        .create("job_batch_jobs", |table| {
            table.string("batch_id").length(36);
            table.string("job_id").length(36);
            table.string("status").length(16);

            table.primary(["batch_id", "job_id"]);
        })
        .await?;

    tx.query(
        "REVOKE ALL ON cache, cache_locks, jobs, job_batches, failed_jobs FROM PUBLIC;",
    )
    .statement()
    .await?;

    tx.query("REVOKE ALL ON job_batch_jobs FROM PUBLIC;")
        .statement()
        .await?;

    tx.query(
        "DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN GRANT SELECT, INSERT, UPDATE, DELETE ON cache, cache_locks, jobs, job_batches, failed_jobs TO app_user; GRANT USAGE, SELECT ON SEQUENCE jobs_id_seq, failed_jobs_id_seq TO app_user; END IF; END $$;",
    )
    .statement()
    .await?;

    tx.query(
        "DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN GRANT SELECT, INSERT, UPDATE, DELETE ON job_batch_jobs TO app_user; END IF; END $$;",
    )
    .statement()
    .await?;

    Ok(())
}
