//! A real `#[laravel::queue::job]` proving context propagation and explicit
//! tenant scoping inside a background job.

use std::sync::{LazyLock, Mutex};

use laravel::db;
use laravel::queue::{Queueable, job};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::with_tenant_tx;
use crate::domain::ProjectSnapshot;

/// What a job observed while running under tenant RLS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobObservation {
    pub label: String,
    pub payload_account_id: Uuid,
    pub context_account_id: Option<String>,
    pub visible_project_ids: Vec<Uuid>,
    pub visible_account_ids: Vec<Uuid>,
    pub foreign_read_count: i64,
    pub foreign_update_rows: u64,
    pub backend_pid: i32,
}

static OBSERVATIONS: LazyLock<Mutex<Vec<JobObservation>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

/// Clear recorded observations between tests.
pub fn clear_job_observations() {
    OBSERVATIONS.lock().unwrap().clear();
}

/// Return a copy of all observations recorded by finished jobs.
pub fn job_observations() -> Vec<JobObservation> {
    OBSERVATIONS.lock().unwrap().clone()
}

/// A queueable job carrying the tenant explicitly in its payload as
/// defense-in-depth, alongside the `account_id` value propagated by
/// `laravel::context`.
#[derive(Debug, Clone, Serialize, Deserialize, Queueable)]
pub struct TenantAuditJob {
    pub account_id: Uuid,
    pub foreign_project_id: Uuid,
    pub label: String,
}

#[job]
impl TenantAuditJob {
    async fn handle(self) -> laravel::Result<()> {
        // How laravel::context propagates: sync/database queue workers start
        // the job in a fresh context seeded with the dispatching context values.
        let context_account_id: Option<String> = laravel::context::get("account_id");

        // Defense-in-depth: scope SQL with the explicit payload id rather than
        // trusting context alone.
        let payload_account_id = self.account_id;
        let foreign_project_id = self.foreign_project_id;
        let label = self.label;

        with_tenant_tx(payload_account_id, async move |tx| {
            let backend_pid = db::query!(tx, "SELECT pg_backend_pid()")
                .scalar::<i32>()
                .await?
                .unwrap_or_default();

            let projects = db::query!(
                tx,
                "SELECT id, account_id, name FROM projects ORDER BY id"
            )
            .select_as::<ProjectSnapshot>()
            .await?;

            let visible_project_ids = projects.iter().map(|row| row.id).collect();
            let mut visible_account_ids: Vec<Uuid> =
                projects.iter().map(|row| row.account_id).collect();
            visible_account_ids.sort();
            visible_account_ids.dedup();

            let foreign_read_count = db::query!(
                tx,
                "SELECT count(*) FROM projects WHERE id = {foreign_project_id}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);

            let foreign_update_rows = db::query!(
                tx,
                "UPDATE projects SET name = 'job-cross-tenant-attempt'
                 WHERE id = {foreign_project_id}"
            )
            .update()
            .await?;

            OBSERVATIONS.lock().unwrap().push(JobObservation {
                label,
                payload_account_id,
                context_account_id,
                visible_project_ids,
                visible_account_ids,
                foreign_read_count,
                foreign_update_rows,
                backend_pid,
            });

            Ok(())
        })
        .await
    }
}
