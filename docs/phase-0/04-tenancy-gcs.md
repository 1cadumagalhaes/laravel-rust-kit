# Unified Account Tenancy (UUIDv7), PostgreSQL 17 RLS Pooling & Custom GCS Storage

Status: Phase 0 research artifact (`P0-D`, Slices 1A + 1B) | Verification date: `2026-12-19`  
Related specs: [PRODUCT.md](../../PRODUCT.md) · [ARCHITECTURE.md](../../ARCHITECTURE.md) · [ROADMAP.md](../../ROADMAP.md)  
Prototypes: [`prototypes/tenancy-gcs/tenancy-rls/`](../../prototypes/tenancy-gcs/tenancy-rls/README.md) · [`prototypes/tenancy-gcs/gcs-storage/`](../../prototypes/tenancy-gcs/gcs-storage/COMPARISON.md)  
Framework under test: `laravel-rust = "=0.4.0"` (`edition = "2024"`, `rust-version = "1.99"`, built on `rustc 1.100.0`).

> **Accuracy note.** Every claim in this document is backed either by a file/line in the prototypes in this worktree, by `COMPARISON.md`, or by verbatim `PROOF` output from the two test suites run on 2026-12-19 against real Docker services (`postgres:17-alpine` on `127.0.0.1:55435`, `fsouza/fake-gcs-server` on `127.0.0.1:14443`). No numbers are extrapolated. Where an upstream behaviour was not tested live, it says so.

---

## 1. Executive Summary & Verdicts

| Workstream | Verdict | Basis |
|---|---|---|
| Unified `Account` schema with UUIDv7 IDs and three account modes | **Ready** | `10/10` integration tests (+1 unit test) pass on PostgreSQL 17.12 (`128`-bit UUIDv7 ordering agrees between Rust and PostgreSQL; direct `uuid::Uuid` bind/decode works). See §2 and §4. |
| PostgreSQL 17 Row Level Security with connection pooling | **Conditional-Go** | Works fail-closed with pooling (`pg_backend_pid=113` reuse across 7 steps, 0 rows leaked), concurrent stress (2 connections, 48 tasks, 0 cross-tenant leaks) and `FORCE ROW LEVEL SECURITY`; conditional on 4 mandatory invariants that are operational/discipline-based. See §4. |
| Custom GCS storage driver & V4 signed URLs | **Option C implemented; Phase 1 recommendation is a hybrid** | `laravel-rust 0.4.0` has **no storage extension point** (`Disk` is a closed struct, no public driver trait). The prototype implements **Option C** (direct GCS JSON API REST + own `GOOG4-RSA-SHA256` V4 signer) behind a pluggable `StorageDriver` trait. Per `COMPARISON.md` §3, the **recommended next step (Phase 1)** is to keep `StorageDriver` as the application-facing contract and add a second backend, `ObjectStoreDriver`, wrapping `object_store 0.14.3` behind it; Option B (`google-cloud-storage 1.23.0`) is the fallback if a Google-maintained signed-URL implementation is a hard requirement (+57 normal dependencies, +147 s per cold release build). See §5. |

### Headline numbers (both suites green)

| Suite | Command | Exit | Duration | Result |
|---|---|---|---|---|
| `tenancy-rls` (PostgreSQL 17) | `cargo test --manifest-path prototypes/tenancy-gcs/tenancy-rls/Cargo.toml -- --nocapture --test-threads=1` | `0` | `4s` (incremental compile + run; test execution `2.45s`) | `1 unit + 10 integration passed; 0 failed; 0 ignored` |
| `gcs-storage` (fake-gcs-server) | `cargo test --manifest-path prototypes/tenancy-gcs/gcs-storage/Cargo.toml` | `0` | `1s` (incremental compile + run) | `49 passed; 0 failed; 0 ignored` |

Both runs left no temporary container behind (`LEFTOVER=` empty in both runs).

---

## 2. Unified `Account` Schema (UUIDv7) & Three Account Modes

### 2.1 Schema (single schema for all three modes)

Source of truth: [`prototypes/tenancy-gcs/tenancy-rls/migrations/0001_unified_accounts.sql`](../../prototypes/tenancy-gcs/tenancy-rls/migrations/0001_unified_accounts.sql). Each DDL statement is delimited by `-- @statement` so the test migration runner can execute one statement at a time through `laravel::db` without parsing dollar-quoted function bodies (file lines 4-7; runner in `tests/tenancy_rls.rs:43,152-166`).

| Table | Definition location | Columns | Constraints / indexes |
|---|---|---|---|
| `users` | `migrations/0001_unified_accounts.sql:10-15` | `id UUID PK`, `email TEXT UNIQUE NOT NULL`, `name TEXT`, `created_at TIMESTAMPTZ DEFAULT now()` | PK on `id`; unique `email` |
| `accounts` | `:18-25` | `id UUID PK`, `kind TEXT`, `name TEXT`, `slug TEXT UNIQUE`, `owner_user_id UUID REFERENCES users(id)`, `created_at` | `CHECK (kind IN ('personal', 'organization'))` (`:20`); unique `slug` (`:22`) |
| partial unique index | `:28-30` | — | `CREATE UNIQUE INDEX uq_accounts_one_personal_per_user ON accounts (owner_user_id) WHERE kind = 'personal'` |
| `account_memberships` | `:33-40` | `id UUID PK`, `account_id UUID REFERENCES accounts(id) ON DELETE CASCADE`, `user_id UUID REFERENCES users(id) ON DELETE CASCADE`, `role TEXT`, `created_at` | `UNIQUE (account_id, user_id)` (`:39`) |
| `account_invitations` | `:43-53` | `id UUID PK`, `account_id`, `email`, `role`, `token_hash`, `expires_at`, `accepted_at`, `created_at` | FKs to `accounts(id) ON DELETE CASCADE` (`:45`); `UNIQUE (account_id, token_hash)` (`:52`) |
| `projects` | `:56-61` | `id UUID PK`, `account_id UUID REFERENCES accounts(id) ON DELETE CASCADE`, `name TEXT`, `created_at` | FK to `accounts(id)` (`:58`) |

> **Non-RLS global tables (intentional).** `users` and `accounts` are deliberately **not** protected by RLS: unscoped `app_user` has `SELECT, INSERT, UPDATE, DELETE` on both, and access is enforced at the application/authz layer (an unscoped read can see identity/account rows). The tenant-owned tables `projects`, `account_invitations` and `account_memberships` are the ones that enforce both `ENABLE ROW LEVEL SECURITY` and `FORCE ROW LEVEL SECURITY` with the fail-closed tenant policy (§4.2-§4.3). **Phase 1 follow-up:** add a `CHECK` constraint or a validated role list for `account_memberships.role` and `account_invitations.role` (both are plain `TEXT NOT NULL` today; role values are only constrained in application code).

```mermaid
erDiagram
    USERS ||--o{ ACCOUNTS : "owns (owner_user_id)"
    USERS ||--o{ ACCOUNT_MEMBERSHIPS : "has role in"
    ACCOUNTS ||--o{ ACCOUNT_MEMBERSHIPS : "has members"
    ACCOUNTS ||--o{ ACCOUNT_INVITATIONS : "issues"
    ACCOUNTS ||--o{ PROJECTS : "owns"

    USERS {
        uuid id PK
        text email UK
        text name
        timestamptz created_at
    }
    ACCOUNTS {
        uuid id PK
        text kind "CHECK personal|organization"
        text name
        text slug UK
        uuid owner_user_id FK
        timestamptz created_at
    }
    ACCOUNT_MEMBERSHIPS {
        uuid id PK
        uuid account_id FK
        uuid user_id FK
        text role
        timestamptz created_at
    }
    ACCOUNT_INVITATIONS {
        uuid id PK
        uuid account_id FK
        text email
        text role
        text token_hash
        timestamptz expires_at
        timestamptz accepted_at
        timestamptz created_at
    }
    PROJECTS {
        uuid id PK
        uuid account_id FK
        text name
        timestamptz created_at
    }
```

> The partial unique index `uq_accounts_one_personal_per_user` is what makes "at most one personal account per user" a database guarantee rather than an application convention. Verified by `PROOF account_modes`: `one_personal_unique_constraint=Some("uq_accounts_one_personal_per_user")`, and the `kind` CHECK violation surfaces as PostgreSQL SQLSTATE `23514` (`check_constraint_sqlstate=Some("23514")`). See `test_01_uuidv7_schema_and_account_modes` at `tests/tenancy_rls.rs:276`.

### 2.2 Three Account Modes on One Schema

`AccountMode` is defined in [`src/domain.rs:13-20`](../../prototypes/tenancy-gcs/tenancy-rls/src/domain.rs): `PersonalOnly`, `OrganizationsOnly`, `Both`. Its capability predicates are `creates_personal_account()` (`:24-26`), `allows_organizations()` (`:29-31`) and `allows_invitations()` (`:34-36`):

| Mode | `creates_personal_account` | `allows_organizations` | `allows_invitations` | Behaviour |
|---|---|---|---|---|
| `PersonalOnly` | yes | no | no | `signup` (`src/domain.rs:133-200`) creates one personal account + owner membership; `create_organization` (`:207`) and `create_invitation` (`:249`) return `DomainError::OrganizationsNotAllowed` / `InvitationsNotAllowed` before any SQL runs (`:213-215`, `:257-259`). |
| `OrganizationsOnly` | no | yes | yes | `signup` skips the personal account and only inserts the user (`:181-199`); organization creation, email-bound invitations (`accept_invitation`, `:298`) and memberships work. |
| `Both` | yes | yes | yes | Signup creates a personal account, and users can create/join multiple organizations and switch the active tenant; `projects` are isolated per account. |

No conditional schema or migration branching is needed: the same tables, constraints and RLS policies serve all three modes, matching `ARCHITECTURE.md` §4 ("Use a unified underlying `Account`/ownership schema across all three modes"). Presentation hides the organization switcher / invitation UI in `PersonalOnly` mode, but enforcement is server-side in the domain guards.

### 2.3 UUIDv7 identifiers with `laravel-rust 0.4.0`

- IDs are generated with `uuid::Uuid::now_v7()` (`src/domain.rs:138, 143-144, 217-218, 261, 369, 385`; crate dep `uuid = { version = "1", features = ["v7", "serde"] }` in `Cargo.toml:11`).
- Rust ordering `id_1 < id_2` across at least a 1 ms tick agrees with PostgreSQL `ORDER BY id`, and `uuid::Uuid` is bound/decoded directly on PostgreSQL `UUID` columns with no `String` cast (`laravel::str::Uuid` re-exports `uuid::Uuid`; `src/domain.rs:5`). `PG` reports `pg_typeof(id) = 'uuid'`.
- Verbatim proof from `test_01_uuidv7_schema_and_account_modes`:
  ```
  PROOF uuidv7: rust_ordered=01a29020-23a6-732a-9f31-3e56ee534f26 < 01a29020-23aa-70d7-83b7-0a1b9c2c8751=true; version=7; pg_order_by_matches=true; pg_type=Some("uuid"); direct_uuid_bind_decode=true
  PROOF account_modes: personal_only=ok organizations_only=ok both=ok; one_personal_unique_constraint=Some("uq_accounts_one_personal_per_user"); check_constraint_sqlstate=Some("23514")
  ```

---

## 3. Tenant Context Propagation Patterns

`TenantContext { account_id, user_id, role }` and `AuthenticatedUser { user_id }` are defined in [`src/tenant.rs:14-24`](../../prototypes/tenancy-gcs/tenancy-rls/src/tenant.rs); accessors `current_tenant()` and `current_account_id()` read `laravel::context` (`src/tenant.rs:27-34`). The crate stores both a typed `tenant` value and a plain `account_id` string so logs and queued jobs can read it without depending on crate types (`src/tenant.rs:3-4`).

### 3.1 HTTP middleware (`RequireTenant`)

`RequireTenant` lives in [`src/http.rs:18-64`](../../prototypes/tenancy-gcs/tenancy-rls/src/http.rs) and enforces, in order:

1. `AuthenticatedUser` request extension present — else `401` (`http.rs:22-27`).
2. `x-account-id` header present — else `400` (`:29-34`); parseable UUID — else `400` (`:36-41`).
3. Membership verified against the database via `membership_role(account_id, user_id)` — else `403` (`:43-50`). **The header is only a requested tenant; it is never trusted alone.** The user identity comes solely from the auth layer's extension (`TestAuthenticate` seam in `tests/tenancy_rls.rs:48-60`), never from a client header.
4. On success, attaches `TenantContext` to request extensions and adds `account_id` (string) + `tenant` to `laravel::context` (`http.rs:52-62`).

Handlers read the typed context and run tenant-scoped SQL through `with_tenant_tx` (`tenant_projects_handler`, `http.rs:68-86`).

Verbatim proof (`test_02_http_tenant_middleware_and_active_tenant_switch`):

```
PROOF http_middleware: authorized=200 active_tenant_switch=200 spoof_cross_tenant_header=403 nonmember=403 unauthenticated=401 missing_or_invalid_header=400; context_account_id_matches=true
```

### 3.2 Pre-GUC membership lookup: `SECURITY DEFINER app_account_role`

`account_memberships` is itself fail-closed under RLS, so an unscoped `app_user` cannot read it to authenticate a request or authorize a channel. The migration installs a narrow `SECURITY DEFINER` function (`migrations/0001_unified_accounts.sql:67-79`):

- Owned by `migrator_admin` (which has `BYPASSRLS`), pins `SET search_path = pg_catalog, public`, `STABLE`, returns only the single role string for an exact `(user_id, account_id)` pair, `LIMIT 1`.
- `REVOKE ALL ... FROM PUBLIC` (`:82`) and `GRANT EXECUTE ... TO app_user` (`:85`).
- Called from `membership_role()` in [`src/db.rs:38-45`](../../prototypes/tenancy-gcs/tenancy-rls/src/db.rs): `SELECT COALESCE(app_account_role({user_id}, {account_id}), '') AS role`.

Empirical proof: unscoped `app_user` reads on `account_memberships` return `0` rows while `membership_role(A, member) = Some("owner")` and `membership_role(A, nonmember) = None` (`PROOF rls_tx: ... unscoped_memberships=0; membership_lookup=Some(owner)/None`, §4.5).

### 3.3 Background jobs (`#[laravel::queue::job]`)

`TenantAuditJob` ([`src/jobs.rs:40-112`](../../prototypes/tenancy-gcs/tenancy-rls/src/jobs.rs)) derives `Queueable`, declares `#[job] async fn handle(self)`, and uses **two independent mechanisms**:

1. **`laravel::context` propagation** — `laravel::context::add("account_id", ...)` in the middleware/dispatch context is visible inside the job as `laravel::context::get("account_id")` (`src/jobs.rs:53-55`; observed matching the dispatch account id).
2. **Explicit payload `account_id: Uuid`** as defense-in-depth — the job scopes all SQL with `with_tenant_tx(payload_account_id, ...)` (`src/jobs.rs:63-110`), never trusting context alone. A job dispatched under context A with payload B sees only B's rows.

Verbatim proof (`test_03_background_job_context_and_isolation`):

```
PROOF queue_job: #[laravel::queue::job] TenantAuditJob dispatched_on_sync; context_propagates=true; job_a_context=Some("01a29020-25ce-75c0-b7d9-8e104b3aff2f") visible_a_only=true; job_b_context=Some("01a29020-2607-72e8-a230-6e8c45ac2ce9") visible_b_only=true; payload_defense_mismatch_context=Some("01a29020-25ce-75c0-b7d9-8e104b3aff2f") payload_tenant_b_only=true; foreign_reads=0 foreign_updates=0 backend_pids=101,101,101
```

Note: RLS still requires the explicit `with_tenant_tx` GUC; context propagation alone does not set `app.current_account_id`. **Sync-only caveat:** the prototype runs `config.queue.default = "sync"` (`tests/tenancy_rls.rs:68`), so `laravel::context` propagation is verified within the same process; a database/Redis queue worker would have to rehydrate tenant context on dequeue (the explicit payload `account_id` remains the defense-in-depth there).

### 3.4 Tenant-prefixed cache keys

[`src/cache.rs:9-34`](../../prototypes/tenancy-gcs/tenancy-rls/src/cache.rs) wraps `laravel::cache` (memory store configured via `config.cache.default = "memory"`, `tests/tenancy_rls.rs:67`) with `tenant_cache_key(account_id, key) -> "acct:{account_id}:{key}"`. Prefix isolation is application-level, not provided by the cache store.

Verbatim proof (`test_04_cache_tenant_prefix_isolation`):

```
PROOF cache_isolation: logical_key=stats; key_a=acct:01a29020-261b-7264-8feb-8e022b31de43:stats; key_b=acct:01a29020-261d-7531-bf23-0fecf2babe66:stats; tenant_a_count=1; tenant_b_count=2; collision=false; forget_a_isolated=true
```

### 3.5 Reverb / private broadcast channels

[`src/broadcast.rs`](../../prototypes/tenancy-gcs/tenancy-rls/src/broadcast.rs) names the channel `account.{account_id}.notifications` (`:10-12`) and builds a `ChannelKind::Private` channel via `Channel::private` (`:15-17`). `account_channels()` (`:21-28`) registers it on `laravel::broadcast::Channels`, whose authorization callback `authorize_account_notifications` ([`src/http.rs:93-106`](../../prototypes/tenancy-gcs/tenancy-rls/src/http.rs)) resolves membership through the same `app_account_role` lookup used by HTTP middleware, after parsing the route `account_id` and reading `AuthenticatedUser`; invalid UUID or missing user → `false`.

Verbatim proof (`test_05_broadcast_channel_authorization`, `POST /broadcasting/auth` with Reverb configured at `tests/tenancy_rls.rs:81-83`):

```
PROOF broadcast: channel=account.01a29020-26c9-76ec-87a9-c0908d09d67f.notifications kind=private; member_authorized=200; org_member_authorized=200; nonmember_cross_tenant=403; unauthenticated=403; auth_signature_present=true
```

---

## 4. PostgreSQL 17 RLS Pooling Evaluation

### 4.1 `laravel-rust 0.4.0` findings that shape the design

Verified from the pinned crate sources and runtime observations (detailed in the prototype README §"`laravel-rust 0.4.0` API findings"):

- **Pin & features:** `laravel-rust = { version = "=0.4.0", default-features = false, features = ["database-postgres"] }` (`prototypes/tenancy-gcs/tenancy-rls/Cargo.toml:10`). That single feature exposes `laravel::db`, `context`, `cache`, `queue`, `broadcast`, `http`, `testing`.
- **Connections:** `config.database.add_connection(name, ConnectionConfig::new(url).max_connections(n))`; default via `config.database.default = "app"`. The tests wire three named connections: `app` (`app_user`), `admin` (`migrator_admin`), `superuser` (bootstrap only) (`tests/tenancy_rls.rs:40-42, 69-79`).
- **Transactions:** `laravel::db::transaction(async move |tx| ...)` gives `&mut Transaction<'_>`.
- **`db::query!`:** raw query macro; `db::query!(sql)` runs on the default connection and **joins the active transaction on that connection** inside `db::transaction`; `db::query!(tx, sql)` accepts an explicit executor. Dynamic SQL requires `db::AssertSqlSafe(String)` (`tests/tenancy_rls.rs:162-165`); untrusted values must stay bound parameters.
- **`db::table("projects")` and `#[model]`** have **no transaction parameter** (only `.connection(name)`) and bind to the default connection; inside `db::transaction` they automatically join the active transaction's connection. Runtime proof: `explicit_tx_pid == plain_db_query_pid == pid0` (the pool's single backend); `db::table`/`Model` proved tx-join by **returning Tenant A's 2 rows inside the Tenant A transaction under an empty session GUC** (never by reading a PID from them), while the same connection returned 0 rows outside the transaction (`PROOF orm_tx_join`).
  - Consequence: they fail **closed** (0 rows) outside `with_tenant_tx`, never leaking — but callers must use the tenant transaction helper for tenant queries.
- **Models / rows:** `#[model(table = "projects")]` on a plain struct with `Uuid`, `String`, `laravel::time::Timestamp` (`src/domain.rs:114-120`); `#[derive(db::FromRow)]` + `.select_as::<T>()`; `.scalar::<Uuid>()` returns `Option<Uuid>`. UUID bind/decode is direct.
- **Test plumbing:** HTTP tests use `MakesHttpRequests` methods with `.middleware((TestAuthenticate, RequireTenant))`; queue uses `#[derive(Queueable)] + #[job]` with `config.queue.default = "sync"`; Reverb configured via `Reverb::new(app_id, key, secret)`.

### 4.2 Role separation: `migrator_admin` vs `app_user`

Bootstrap is done by a superuser connection in tests (`tests/tenancy_rls.rs:98-169`) and proves two roles with disjoint powers:

| Role | Attributes | Grants | Used for |
|---|---|---|---|
| `migrator_admin` | `LOGIN NOSUPERUSER BYPASSRLS` (create/alter branch `tests/tenancy_rls.rs:106-118`); owns schema `public` (`:146`) and every table/function | `USAGE, CREATE` on `public` (`migrations/0001_unified_accounts.sql:94`) | Migrations, and a separate audited `admin` connection for platform-admin bypass |
| `app_user` | `LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT` (`tests/tenancy_rls.rs:125-137`); no membership in `migrator_admin` — `REVOKE migrator_admin FROM app_user` (`:139`) | `USAGE` on `public` (`:91`), DML only: `SELECT, INSERT, UPDATE, DELETE` on all tables (`:100`), `EXECUTE` on `app_account_role` (`:85`); no `CREATE` on schema, no `PUBLIC` table grants (`:88, :97`) | Normal `app` pool traffic |

Verbatim proof (`test_10_migration_roles_and_platform_admin_bypass`):

```
PROOF migration_admin_bypass: migrations_run_as=migrator_admin; app_user=LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT; migrator_admin=BYPASSRLS; tableowner=migrator_admin; rls_enabled=true force_rls=true tables=["account_invitations:rls=true,force=true", "account_memberships:rls=true,force=true", "projects:rls=true,force=true"]; admin_sees_projects=2 admin_sees_memberships=2 admin_sees_invitations=1; app_unscoped_projects=0 invitations=0 memberships=0; set_role_migrator_admin_sqlstate=Some("42501"); ddl_as_app_sqlstate=Some("42501"); grant_only_dml=true
```

Notable: `ENABLE` + `FORCE ROW LEVEL SECURITY` is applied to all three tenant tables (`projects`, `account_invitations`, `account_memberships` — migration lines `102-118` in pairs), and `app_user` cannot escalate via `SET ROLE migrator_admin` (`42501`) nor run DDL (`42501`). The test also verifies the full table-privilege matrix for `app_user` across all five tables (`users`, `accounts`, `account_memberships`, `account_invitations`, `projects`): `SELECT`, `INSERT`, `UPDATE`, `DELETE` are granted; `TRUNCATE`, `TRIGGER`, `REFERENCES` are denied (`grant_only_dml=true`).

**Non-RLS tables (intentional):** `users` and `accounts` are deliberately global tables without RLS — `app_user` has DML on them, so unscoped reads can see identity/account rows; access control for those two tables lives at the application/authz layer. Only the three tenant-owned tables (`projects`, `account_invitations`, `account_memberships`) carry `ENABLE` + `FORCE ROW LEVEL SECURITY`; `account_memberships.role` and `account_invitations.role` are plain `TEXT NOT NULL` today and should gain a `CHECK` constraint or validated role list in Phase 1.

### 4.3 Fail-closed policies and the GUC expression

Identical policy on all three tenant tables (`migrations/0001_unified_accounts.sql:120-133`):

```sql
CREATE POLICY tenant_isolation ON <table>
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);
```

- `current_setting('app.current_account_id', true)` returns NULL instead of raising when never set; PostgreSQL can return `''` for a reset/newly-created custom GUC. `NULLIF(..., '')::uuid` makes both unset and empty evaluate to NULL, so equality fails closed (0 rows / `42501` for cross-tenant writes).
- The application sets the GUC through [`with_tenant_tx`](../../prototypes/tenancy-gcs/tenancy-rls/src/db.rs#L15-L29):

```rust
db::transaction(async move |tx| {
    db::query!(tx, "SELECT set_config('app.current_account_id', {tenant}, true)")
        .scalar::<String>()
        .await?;
    callback(tx).await
})
```

**Why `set_config(..., true)` and not `SET LOCAL`:** PostgreSQL does not accept bind parameters in `SET` statements (`$1` is a syntax error), so `SET LOCAL` would require unsafe string interpolation. `set_config(key, value, true)` is transaction-local and accepts `{tenant}` as a bound parameter; `db.rs:11-14` documents this rationale inline.

### 4.4 Transactional RLS reads/writes and forbidden operations

Verbatim proof (`test_06_transactional_rls_reads_writes_and_forbidden_ops`):

```
PROOF rls_tx: tenant_a_projects=[01a29020-27ec-76bd-ac05-0100365b2804, 01a29020-27ee-7679-9c3c-91c7d744bb31]; tenant_b_projects=[01a29020-27f0-72c5-a2f2-0c80ceea01a9, 01a29020-27f2-700a-a34a-efd5876cf62a]; cross_insert_sqlstates=42501,42501,42501; cross_update_rows=0,0; cross_delete_rows=0,0; own_invitation_update_delete=1,1; tenant_b_untouched=true; unscoped_projects=0 unscoped_invitations=0 unscoped_memberships=0; membership_lookup=Some(owner)/None
```

What it proves: per-tenant reads return only that tenant's rows; cross-tenant `INSERT` into `projects`, `account_invitations` and `account_memberships` fails with SQLSTATE `42501` (`new row violates row-level security policy`); cross-tenant `UPDATE`/`DELETE` affect `0` rows; own-tenant invitation `UPDATE` and `DELETE` affect `1` row each; the other tenant is untouched; unscoped `app_user` sees 0 rows on all three tables.

### 4.5 Non-transactional GUC failure modes & ORM query-builder join

`test_07_nontransactional_guc_and_query_builder_model_tx_join` proves the exact failure modes that make session-scoped tenant settings unsafe on pooled connections (`max_connections=1` in this test):

```
PROOF nontransactional_local: pg_backend_pid=110 set_config_local_returned=Some("01a29020-28be-7487-91f8-fac41992e9eb") next_query_rows=0 next_setting=Some("") persistent=false
PROOF nontransactional_session: pg_backend_pid=110 next_query_rows_after_session_set=2 leaked_tenant=A persistent=true
PROOF nontransactional_reset: pg_backend_pid=110 rows_after_reset=0 reset_setting=Some("") rows_with_empty_guc=0 fail_closed=true
PROOF orm_tx_join: explicit_tx_pid=110 plain_db_query_pid=110 plain_db_query_rows=2; db_table_count=2 model_count=2 all_joined_same_tx=true; db_query_accepts_tx=true db_table_and_model_accept_tx_param=false (auto-join default tx); db_table_rows_a=2 unscoped_after_tx=0
```

Interpretation:
- **`set_config(..., true)` outside a transaction** returns the value but does **not** persist: the next standalone query sees `0` rows and `next_setting=Some("")`. So a non-transactional tenant call is safe (fails closed) but **useless** — it must run inside `db::transaction`.
- **Session-scoped `SET` / `set_config(..., false)`** leaks Tenant A's 2 rows to the next query on the same backend (`persistent=true`). This is the proven reason session-scoped tenant GUCs are **forbidden**.
- **`RESET` and the empty-string GUC** both fail closed (`rows_with_empty_guc=0`, `fail_closed=true`).
- **ORM join:** `db::query!(tx, ...)` and plain `db::query!` both report the pool's single backend (`explicit_tx_pid == plain_db_query_pid == pid0 == 110`). `db::table` and `#[model]` `Project::query()` do **not** accept a transaction parameter; they proved tx-join by **returning Tenant A's 2 rows inside the Tenant A transaction under an empty session GUC** (no PID is read from them), and outside the transaction the same connection returns 0 rows.

### 4.6 Pooled connection reuse with zero state leak

`test_08_pooled_connection_reuse_max1_zero_state_leak` pins the pool to 1 connection so all 7 steps must reuse the same backend:

```
PROOF pg_backend_pid step=tenant_A pid=113 rows=2
PROOF pg_backend_pid step=tenant_B pid=113 rows=2
PROOF pg_backend_pid step=unscoped_1 pid=113 rows=0
PROOF pg_backend_pid step=rolled_back_tenant_A pid=113 rows_after=0
PROOF pg_backend_pid step=unscoped_2 pid=113 rows=0
PROOF pg_backend_pid step=tenant_B_2 pid=113 rows=2
PROOF pg_backend_pid step=tenant_A_2 pid=113 rows=2
PROOF pooled_reuse_max1: pg_backend_pid=113 identical_across_steps=true steps=[tenant_A,tenant_B,unscoped,rolled_back_tenant_A,unscoped,tenant_B,tenant_A] rows=[2,2,0,0,0,2,2] zero_state_leak=true
```

The same `pg_backend_pid=113` serves every step, including the unscoped and rolled-back checks, with `rows=0` whenever no tenant transaction is open (`zero_state_leak=true`). Steps 6–7 capture `pg_backend_pid()` **inside** each tenant transaction, proving the reuse on the tenant branch too.

### 4.7 Concurrent pool stress

`test_09_concurrent_pool_stress_max2_zero_cross_tenant_leaks` runs 48 interleaved tasks on a pool capped at 2 connections:

```
PROOF pool_stress: max_connections=2 tasks=48 distinct_backend_pids=2 pids={116, 117} tenant_a_projects=29 tenant_b_projects=29 admin_total=58 unscoped_after_stress=0 cross_tenant_name_leaks=0
```

`29 + 29 = 58` equals `admin_total=58` (platform admin view via `migrator_admin`); no task saw another tenant's rows or names (`cross_tenant_name_leaks=0`), and unscoped reads after the stress run still return `0`.

### 4.8 Test coverage map (all 10)

| Test (`tests/tenancy_rls.rs`) | Line | Proves |
|---|---|---|
| `test_01_uuidv7_schema_and_account_modes` | `276` | UUIDv7 Rust+PG ordering, direct `Uuid` bind/decode, all 3 account modes, partial unique personal index, `kind` check, invitations, org membership, invitation `UNIQUE (account_id, token_hash)`, `accept_invitation` invalid/already-accepted error path and rollback-error mapping |
| `test_02_http_tenant_middleware_and_active_tenant_switch` | `580` | HTTP middleware auth, membership check, context propagation, active tenant switch, 403 spoof/non-member, 401/400 cases |
| `test_03_background_job_context_and_isolation` | `709` | Real `#[laravel::queue::job]`, context propagation, payload defense-in-depth, RLS read/write isolation |
| `test_04_cache_tenant_prefix_isolation` | `822` | `acct:{id}:{key}` keys, memory cache isolation across tenants |
| `test_05_broadcast_channel_authorization` | `891` | Private channel naming/kind, Reverb auth endpoint, member 200 vs non-member/unauth 403 |
| `test_06_transactional_rls_reads_writes_and_forbidden_ops` | `987` | Tenant reads A/B, invitations/memberships RLS, unscoped 0 rows, `42501` cross-tenant INSERT, 0-row UPDATE/DELETE, membership lookup |
| `test_07_nontransactional_guc_and_query_builder_model_tx_join` | `1266` | Local vs session GUC leak, reset/empty GUC fail-closed, `db::query!` tx PID vs `db::table`/`Model` row-return tx join |
| `test_08_pooled_connection_reuse_max1_zero_state_leak` | `1425` | Same `pg_backend_pid` across A → B → unscoped → rolled-back A → unscoped → B → A (PIDs captured inside transactions in steps 6–7), 0 leaks |
| `test_09_concurrent_pool_stress_max2_zero_cross_tenant_leaks` | `1532` | 48 interleaved tasks, 2 connections, zero cross-tenant rows/updates/leaks, unscoped 0 after stress |
| `test_10_migration_roles_and_platform_admin_bypass` | `1671` | Role attributes, table owner, RLS+FORCE RLS metadata, `migrator_admin` sees all tenants, `app_user` no DDL / no `SET ROLE`, full privilege matrix over all 5 tables (DML true; `TRUNCATE`/`TRIGGER`/`REFERENCES` false) |

### 4.9 Conditional-Go: mandatory invariants

RLS is viable as the tenant isolation boundary with `laravel-rust 0.4.0`, **conditional on**:

1. The `app` runtime pool always connects as `app_user` (`NOSUPERUSER NOBYPASSRLS NOINHERIT`) with DML-only grants; migrations and platform-admin bypass use a separate `migrator_admin` connection.
2. Every tenant-owned SQL operation runs through `with_tenant_tx` with transaction-local `set_config(..., true)`; session-scoped `SET` / `set_config(..., false)` is forbidden (proven leak in §4.5).
3. Tenant middleware always verifies membership via the narrow `SECURITY DEFINER app_account_role` function (or equivalent), never trusting a client header; background job payloads carry explicit `account_id` defense-in-depth.
4. `ENABLE` + `FORCE ROW LEVEL SECURITY` and fail-closed `NULLIF(current_setting('app.current_account_id', true), '')::uuid` policies remain mandatory on every tenant-owned table, with the regression suite kept as the gate.

Known operational caveats (not blockers): `db::table`/`Model` have no explicit transaction argument and join only the active transaction — outside `with_tenant_tx` they fail closed (0 rows) rather than leak, so callers must use the helper; platform-admin bypass is a plain `BYPASSRLS` role and must stay confined to audited admin connections.

---

## 5. Custom GCS Storage Driver & V4 Signed URLs

### 5.1 What `laravel-rust 0.4.0` actually offers (and why GCS cannot be a `Disk`)

From [`prototypes/tenancy-gcs/gcs-storage/COMPARISON.md`](../../prototypes/tenancy-gcs/gcs-storage/COMPARISON.md) §1 (evidence read out of the pinned `laravel-rust 0.4.0` crate sources):

- **No extension point:** `StorageManager` public methods are `new`, `disk`, `default_disk`, `build`, `fake` (`laravel-rust-http-0.4.0/src/storage.rs:42-232`) — no `extend`. The only public trait in the storage module is `Contents` (`disk.rs:1065`).
- **`Disk` is closed:** `pub struct Disk(pub(crate) Arc<Backend>)` (`disk.rs:70`); `Backend`/`Store` enum variants are crate-private (`disk.rs:72-84`), so nothing outside `laravel_http` can construct a new backend. `DiskConfig` is a closed enum `Local | S3 | LaravelCloud | ReadThrough` (`laravel_core/src/config/filesystems.rs:103-114`), matched exhaustively in `StorageManager::open` (`storage.rs:138-176`).
- **`InvalidPath` cannot be constructed externally:** private fields, only `path()`/`reason()` accessors (`laravel-rust-http-0.4.0/src/storage/error.rs:46-63`); the only constructor is `pub(crate) fn invalid_path` (`error.rs:110`).

Consequence: a GCS driver is a **container service, not a named disk**. Application code calls it directly (`Inject<GcsDriver>`) and builds a per-request `TenantScopedDisk` from the authenticated account id — never from a request parameter (`COMPARISON.md` §5; `src/provider.rs:63-70`). Errors align with Laravel by **wording and status**, not by type: `GcsError`'s `Display` for `InvalidPath` is byte-identical to `laravel::storage::InvalidPath`'s sentence (`src/error.rs:90-95`), and `#[derive(laravel::errors::Status)]` maps `NotFound` → `404` and everything else → `500` so the blanket `From<E> for laravel::Error` keeps the status (`src/error.rs:16-53`; `provider.rs:67-69`).

### 5.2 `s3` feature interop limits

`laravel-rust/Cargo.toml:147-152` enables `aws-sdk-s3 1` and `aws-smithy-http-client 1.5`. Against GCS's XML Interop API (`COMPARISON.md` §1.2):

| Capability | Status | Evidence |
|---|---|---|
| Object CRUD over `https://storage.googleapis.com` (list/read/write/copy/delete, multipart) | **Works** via `S3Disk::endpoint(..)` + `.path_style()` | `filesystems.rs:210-215, 278-290`; `s3.rs:44-70` |
| Credentials: HMAC interoperability keys only | **Works** (only this mode exists) | `filesystems.rs:175-185, 236-255` |
| Service-account JSON key, ADC, Workload Identity Federation, impersonation, keyless `signBlob` | **None of these exist** (AWS-only default chain) | `filesystems.rs:170-185` |
| V4 **signed URLs** usable by GCS | **No** — `presign` builds `AWS4-HMAC-SHA256` presigned URLs; GCS requires `GOOG4-RSA-SHA256` (service account) or `GOOG4-HMAC-SHA256` (HMAC) | `s3.rs:143-183`; Google V4 signing docs (not tested live) |
| Uniform Bucket-Level Access (UBLA) | **Not an obstacle** — the driver sends no ACLs | `filesystems.rs:198` |
| Region | Required non-empty; GCS ignores the value | `storage.rs:150-153` |
| Largest streamed upload | ~78 GiB (8 MiB parts × 10 000) | `storage.rs:37-38` |

Verdict on the S3 route (`COMPARISON.md` §1.2, §5): usable for CRUD against GCS with long-lived HMAC keys, unusable for GCS signed URLs, and leaves keyless authentication (the usual GKE/Cloud Run reason to pick GCS) unaddressed. Do not plan a "reuse the S3 disk for GCS" migration.

### 5.3 Three-way comparison (measured 2026-12-19)

From `COMPARISON.md` §2; numbers measured from standalone crates in `comparison-probe/` (`bench.sh` reproduces): dependency counts are `cargo tree -e normal --prefix none | sed 's/ v.*//' | sort -u | wc -l`; build times are a cold `cargo build --release` in an empty `CARGO_TARGET_DIR` on this machine.

| | **A. `object_store`** | **B. `google-cloud-storage`** | **C. direct REST + own V4 signer** (implemented here) |
|---|---|---|---|
| Version checked (crates.io, 2026-12-19) | `object_store 0.14.3` (Apache Arrow) | `google-cloud-storage 1.23.0` (official Google Cloud Rust SDK) | this crate: `reqwest` + `rsa` + `sha2` + `chrono` + `serde` |
| Normal dependency count | **122** | **177** | **120** |
| Cold `--release` build | **56.9 s** | **186.2 s** | **39.1 s** |
| Native crypto in tree | `aws-lc-sys` | `aws-lc-sys` | `ring` in the probe; `aws-lc-sys` once `laravel-rust` is in the build, so **not a differentiator in this app** |
| Service-account JSON key | `with_service_account_path` / `with_service_account_key` (`gcp/builder.rs:458-475`) | `google-cloud-auth` signer | `ServiceAccountRsaSigner` |
| ADC / Workload Identity | `with_application_credentials` (`builder.rs:476`) | yes, via `google-cloud-auth` | **not implemented** — `AccessTokenSource` seam (`src/auth.rs:14-17`) |
| Keyless IAM `signBlob` | yes (`gcp/credential.rs:91-105`) | yes | yes — `IamSignBlobSigner` (`src/signer.rs:180-261`) |
| V4 signed URL support | `impl Signer for GoogleCloudStorage` (`gcp/mod.rs:362`) | `SignedUrlBuilder` | `v4::prepare` + `UrlSigner` (`src/v4.rs:212-326`) |
| Expiration bounds | rejects `> 604800` (`gcp/mod.rs:381`); **`0` is accepted** | no local bound check found (doc comment only) | rejects `0` and `604801`; accepts `1..=604800` (`src/v4.rs:25, 221-223`) |
| `Content-Type` bound into signature | yes via `signed_headers` | yes via `with_header` | yes, `SignedUrlRequest::put` (`src/v4.rs:142-154`) |
| URL styles | path-style and virtual-hosted | `PathStyle`, `BucketBoundHostname`, `VirtualHostedStyle` | path, virtual-hosted, custom endpoint (`src/v4.rs:58-103`) |
| Custom endpoint for `fake-gcs-server` | `with_url(...)` | `with_endpoint(..)` | `UrlStyle::CustomEndpoint`, `GcsConfig::endpoint` (`src/driver.rs:173-178`) |
| Streaming | yes | yes (`unstable-stream`) | yes (`ByteStream` over `bytes_stream`, `src/driver.rs:337-348`) |
| Coupling | signer, transport, credential chain, retry in one SDK object | whole SDK + `google-cloud-auth` | signing and transport are separate traits — either can be swapped or mocked |

### 5.4 Decision (matches `COMPARISON.md` §3)

**Option C is implemented here**, because:

1. Nothing in A or B can be adopted without also adopting their transport and credential chain; this driver must post to the JSON API (`uploadType=media`, `alt=media`, `prefix=`) and sign independently.
2. Measured size and build cost: C is the smallest tree (120 deps) and fastest cold release build (39.1 s), vs A (122 / 56.9 s) and B (177 / 186.2 s — ~4.8× C's build time).
3. The expiry lower bound is a real gap in both A and B; the driver enforces `1..=604800` locally.
4. Correctness is not taken on faith: verified byte for byte against 20 of Google's 29 published conformance vectors (§5.7), which caught two real bugs (`x-goog-content-sha256` payload rule; GCS signs the **bare host** while the URL keeps the port).
5. What C gives up: SDK retry/backoff, multipart, resumable uploads, credential refresh, metadata caching.

**Recommended next step (Phase 1), not done here:** keep `StorageDriver` as the application-facing contract and add a second backend, `ObjectStoreDriver`, wrapping `object_store 0.14.3` behind it — buying A's battle-tested transport, retry and keyless signing while the trait keeps tenant scoping, error wording and the framework boundary. **Option B is the fallback** if a Google-maintained signed-URL implementation is a hard requirement; its cost is +57 normal dependencies and +147 s per cold build (relative to C). Note: both A and B expose keyless `signBlob` as of 2026-12.

### 5.5 Architecture of the prototype

Sources under [`prototypes/tenancy-gcs/gcs-storage/src/`](../../prototypes/tenancy-gcs/gcs-storage/src/lib.rs):

| Component | File / lines | Role |
|---|---|---|
| `StorageDriver` trait | `src/driver.rs:40-75` | Object-store contract: `put`, `get`, `get_stream`, `exists`, `metadata`, `list`, `delete`, `size` (default), `signed_url` (default `Unsupported`). Mirrors `laravel::storage::Disk`'s public surface closely enough to swap mechanically. `Arc<T>` delegation at `:526-564`. |
| `GcsDriver` | `src/driver.rs:196-429` | Driver over the GCS JSON API: `put` (`uploadType=media`, `:297-321`), `get`/`get_stream` (`alt=media`, `:323-348`), `exists` (`:350-356`), `metadata` (`:358-369`), paginated `list` (`maxResults=1000`, `:371-404`), `delete` (404 tolerated, matching `laravel::storage`, `:406-413`), `signed_url` (`:415-428`; applies `GcsConfig::url_style` when `SignedUrlRequest::url_style` is `None`, explicit `with_url_style` overrides). `GcsConfig { bucket, endpoint, auth, signer, url_style }` (`:111-194`); `GcsAuth::{Anonymous, Bearer, TokenSource}` (`:79-107`). HTTP error mapping: 404 → `NotFound`, 401/403 → `Unauthorized`, else `Http` (`:282-292`). |
| `TenantScopedDisk<D>` | `src/tenant.rs:27-114` | Decorator binding every key under `tenants/{account_id}/` (`src/path.rs:84-97`). `key(path)` normalizes then prefixes; `list(prefix)` scopes the prefix, **fail-closed** drops any object missing the tenant prefix, and strips it from returned keys (`tenant.rs:88-105`); `signed_url(key, ..)` also prefixes (`:111-113`). `validate_account_id` (`path.rs:23-43`) rejects empty, `.`/`..`, segments with `/` or `\`, or control chars. |
| Path rules | `src/path.rs:53-81` | Same rules as `laravel_http::storage::disk::normalize`: rejects absolute paths, backslashes, control chars (incl. NUL), `..` segments, `.laravel-storage-` reserved prefix; collapses empty and `.` segments. `percent_encode` (`:103-117`) follows RFC 3986 (unreserved pass through; others uppercase `%XX`). |
| `GcsError` | `src/error.rs:17-114` | `InvalidPath` (Laravel-identical Display sentence `:90-95`), `NotFound` (404), `ExpirationOutOfRange`, `Unauthorized` (403), `Config`, `Signing`, `Http`, `Unsupported`. Derives `laravel::errors::Status`. |
| `AccessTokenSource` / `StaticToken` | `src/auth.rs:14-38` | Seam for OAuth tokens; prototype does not implement ADC — the app supplies it (`auth.rs:7-12`). |
| `GcsStorageServiceProvider` + `tenant_disk` | `src/provider.rs:32-71` | `ServiceProvider::register` binds a singleton `GcsDriver` (`:44-52`) next to the framework's own disks; `tenant_disk(app, account_id)` builds the per-request `TenantScopedDisk<Arc<GcsDriver>>` from a resolved driver (`:63-70`). Coexists with `laravel::storage::disk("local")` and the `s3` feature. |
| `UrlSigner` | `src/signer.rs:22-29` | Trait: `client_email()` + `sign_string_to_sign(&[u8]) -> Vec<u8>`. |
| `ServiceAccountRsaSigner` | `src/signer.rs:36-88` | Parses PKCS#8 or PKCS#1 PEM (`from_pem`, `:56-63`); RSA PKCS#1 v1.5 over SHA-256, deterministic (`:83-87`). |
| `IamSignBlobSigner` + transport | `src/signer.rs:92-261` | Keyless path: POSTs to `https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts/{email}:signBlob` (`IamSignBlobSigner::sign_blob_url`, `:225-227`; free helper `:232-238`), base64 payload, decodes `signedBlob` (`:246-260`). `with_base_url` (`:211-214`) points the signer at a test double/private endpoint and drives the URL. Transport is a trait (`SignBlobTransport`, `:104-107`) with a `ReqwestSignBlobTransport` default (`:110-160`). |

### 5.6 V4 signing (`GOOG4-RSA-SHA256`)

`v4::prepare` ([`src/v4.rs:212-326`](../../prototypes/tenancy-gcs/gcs-storage/src/v4.rs)) builds:

- **Credential scope:** `{YYYYMMDD}/auto/storage/goog4_request` (`:28-32, 225-228`) with `signer.client_email()` as the credential prefix.
- **Canonical request:** method, canonical URI, sorted canonical query string (`canonical_query_string`, `:339-350`, which sorts percent-encoded `(name, value)` pairs by encoded name then encoded value), sorted canonical headers, signed headers list, payload. `host` is always signed (`:236-237`) using `host_without_port` (`:354-361`) — **GCS signs the bare host while the URL keeps the port**. Header values are trimmed and internal whitespace runs collapsed (`canonical_header_value`, `:364-366`).
- **Payload rule:** `UNSIGNED-PAYLOAD` by default (`:34`), replaced by the actual value of a signed `x-goog-content-sha256` header (`:298`) — one of the two bugs the conformance suite caught.
- **Query parameters:** `X-Goog-Algorithm=GOOG4-RSA-SHA256`, `X-Goog-Credential`, `X-Goog-Date`, `X-Goog-Expires`, `X-Goog-SignedHeaders` (`:278-283`), with support for extra query params (`response-content-disposition`) and extra signed headers (`:107-175`). Reserved inputs are rejected with `GcsError::Config` before insertion: `host` and duplicate `content-type` in `extra_headers` (`:246-263`), and `X-Goog-*` keys in `extra_query` (`:284-292`).
- **Expiry bounds:** `1..=604_800` seconds enforced before signing, rejecting `0` and `604801` (`:25, 221-223`).
- **URL styles:** `PathStyle` (`https://storage.googleapis.com/<bucket>/<object>`), `VirtualHostedStyle` (`https://<bucket>.storage.googleapis.com/<object>`), `CustomEndpoint` (bucket stays in the path) (`:58-103`). Precedence: `GcsConfig::url_style` is the default applied by `GcsDriver::signed_url` (`src/driver.rs:415-428`); `SignedUrlRequest::with_url_style` overrides it per request (`src/v4.rs:156-161`), covered by `driver::tests::signed_url_uses_config_url_style_unless_the_request_overrides_it` (`src/driver.rs:495-523`).
- **Signature:** `GOOG4-RSA-SHA256\n{time}\n{scope}\n{hex(sha256(canonical_request))}` (`:310-315`); `V4Prepared::sign` appends `&X-Goog-Signature={hex}` (`:200-202`).

### 5.7 Test results — `49 passed; 0 failed; 0 ignored`

Command: `cargo test --manifest-path prototypes/tenancy-gcs/gcs-storage/Cargo.toml` — exit `0`, duration `1s` (incremental compile + run). Below is the observed breakdown:

| Suite / file | Passed | Time | What it proves (named tests) |
|---|---|---|---|
| Unit (`src/{path,signer,v4,driver}.rs`) | `20` (`path` 8, `signer` 3, `v4` 8, `driver` 1) | `0.00s` | Path rules, account-id single-segment, RFC 3986 encoding, canonical query ordering, header canonicalization, expiry bounds, URL styles, reserved header/query rejection, IAM base URL wiring, config `url_style` precedence (`driver.rs:495`) |
| `tests/fake_gcs_integration.rs` | `3` | `0.08s` | `put_get_exists_metadata_list_delete_round_trip` (`:124`), `tenants_are_isolated_on_real_objects` (`:186`), `signed_url_points_at_the_emulator_bucket_and_object` (`:239`) — against `fsouza/fake-gcs-server` on `127.0.0.1:14443` |
| `tests/laravel_interop.rs` | `2` | `0.01s` | `gcs_driver_registers_through_a_service_provider` (`:15`), `laravel_rejects_the_same_paths_and_reports_the_same_message` (`:49`) — provider registers in a real `laravel::Application`, `laravel::storage::disk("local")` keeps writing alongside it, `InvalidPath` wording matches byte for byte |
| `tests/tenant_isolation.rs` | `9` | `0.00s` | Traversal/absolute/backslash/NUL rejection before the driver sees a key, percent-encoded traversal (`%2e%2e`, `..%2f`) encoded literally as `%252e%252e` and never resolving across tenants, shared-driver Tenant A vs Tenant B, scoped listing, status mapping, invalid account ids, Laravel error conversion (`:28,42,58,81,92,116,136,184,192`) |
| `tests/v4_conformance.rs` | `2` | `0.62s` | `google_conformance_vectors_pass` (`:81`): **20 of Google's 29 published `v4_signatures.json` vectors match byte for byte** (URL, canonical request, string-to-sign, signature); `9` are out of scope per `is_in_scope` (`:66-78`) — resumable `POST`, bucket-bound hostname, custom `hostname`, universe domain, emulator host without client endpoint; `signed_method_strings_are_uppercase` (`:160`). Fixtures vendored from `googleapis/google-cloud-rust` (`v4_conformance.rs:1-9`) |
| `tests/v4_signed_urls.rs` | `10` | `0.04s` | Byte-exact canonical request/string-to-sign for `GET`/`PUT`, RSA signature verified with `rsa::pkcs1v15::VerifyingKey`, `content-type;host` binding, expiry `0`/`604801`/`1`/`604800`, `utf8_and_reserved_characters_are_percent_encoded_per_segment`, virtual-hosted and custom-endpoint bare-host signing, extra headers, keyless `signBlob` producing the same signature as the local key, IAM failure surfacing (`:55,96,136,145,167,183,200,213,232,275`) |
| Doc-tests (`src/{provider,lib,tenant}.rs`) | `3` | `0.07s` | Examples compile |

> **Emulator caveat (`COMPARISON.md` §4):** `fake-gcs-server` does **not** verify RSA signatures on V4 signed URLs and does not enforce the OAuth token. The integration suite proves the data path and URL shape; signature soundness is proven cryptographically in `v4_signed_urls` and against Google's vectors in `v4_conformance`. The three integration tests **fail** rather than silently passing when no emulator answers on `127.0.0.1:14443`; `P0D_ALLOW_SKIP_GCS=1` opts out explicitly (`fake_gcs_integration.rs:105-121`).

---

## 6. Phase 1 Integration Checklist & Open Risks

### 6.1 Integration checklist

**Tenant & RLS (from `ARCHITECTURE.md` §4, `ROADMAP.md` Phase 1, and §4.9 invariants):**

- [ ] Ship the unified `Account` schema migration (users, accounts with `uq_accounts_one_personal_per_user`, memberships, invitations, tenant tables) with UUIDv7 generated through `uuid::Uuid::now_v7()` everywhere, including models and generators. Add a `CHECK` constraint or validated role list for `account_memberships.role` and `account_invitations.role` in Phase 1 (today they are plain `TEXT NOT NULL`).
- [ ] Implement the three `AccountMode` variants in the generator/config so `PersonalOnly` hides organization/invitation UI while the same schema serves all modes; enforce `DomainError` guards server-side.
- [ ] Create separate `app_user` (`NOSUPERUSER NOBYPASSRLS NOINHERIT`, DML-only grants) and `migrator_admin` (`BYPASSRLS`, owner) roles; run migrations as `migrator_admin`; keep admin bypass on a distinct, audited connection.
- [ ] Register every tenant-owned table with `ENABLE` + `FORCE ROW LEVEL SECURITY` and the `NULLIF(current_setting('app.current_account_id', true), '')::uuid` policy; add a schema-level test asserting RLS/force metadata for every new tenant table.
- [ ] Keep `users` and `accounts` intentionally **non-RLS** global tables (`app_user` has unscoped DML on them; enforce access at the application/authz layer), while the tenant-owned `projects`, `account_invitations` and `account_memberships` tables enforce `ENABLE` + `FORCE ROW LEVEL SECURITY`.
- [ ] Provide `with_tenant_tx` using transaction-local `set_config('app.current_account_id', $1, true)` as the only tenant DB entry point; forbid session `SET` / `set_config(..., false)` in review and lint.
- [ ] Install the narrow `SECURITY DEFINER app_account_role` (or equivalent) with pinned `search_path`, revoked `PUBLIC` execute, granted only to `app_user`; back HTTP tenant middleware, queue payload verification and broadcast channel authorization with it.
- [ ] Propagate tenant context through `laravel::context` (`account_id` string + typed `TenantContext`), and also carry explicit `account_id` in every job payload; scope cache keys as `acct:{account_id}:{key}` and broadcast channels as `account.{account_id}.notifications`.
- [ ] Port the 10 `tenancy-rls` integration tests (or their invariants) into the Phase 1 test gate against real PostgreSQL 17, including pool reuse (`max_connections=1`), concurrent stress, and platform-admin bypass checks.

**Storage (from `COMPARISON.md` §§3-5 and `ROADMAP.md` Phase 2 storage item):**

- [ ] Keep `StorageDriver` as the application-facing contract; expose `GcsDriver` as a container singleton via a service provider, and build a per-request `TenantScopedDisk` from the authenticated account id (never a request parameter).
- [ ] Implement the Phase 1 hybrid recommended in `COMPARISON.md` §3: add `ObjectStoreDriver` wrapping `object_store 0.14.3` behind `StorageDriver`; keep the direct-REST `GcsDriver` for JSON-API needs and as the reference implementation; fall back to `google-cloud-storage 1.23.0` only if a Google-maintained signed-URL implementation is mandatory.
- [ ] Supply a production `AccessTokenSource` (ADC metadata server / impersonated service account) with refresh-before-expiry and pick the signing mode per deployment: `ServiceAccountRsaSigner` (key file) or `IamSignBlobSigner` (keyless Workload Identity). Do not implement a homegrown credential chain beyond this seam.
- [ ] Match storage errors by wording and status through `laravel::errors::Status` (`InvalidPath` sentence, `404` for `NotFound`); do not attempt to produce `laravel::storage::InvalidPath`.
- [ ] Keep `P0D_ALLOW_SKIP_GCS=1` opt-out semantics in CI but require the emulator in the gated job so a green suite never means "nothing ran"; add a live-bucket smoke test for signature acceptance (emulator does not verify RSA signatures or OAuth tokens).
- [ ] Do not plan a "reuse the S3 disk for GCS" migration: with the `s3` feature, GCS CRUD works only with long-lived HMAC keys and signed URLs do not work.

### 6.2 Open risks

| Risk | Impact | Mitigation / status |
|---|---|---|
| `users` and `accounts` are non-RLS global tables | Unscoped `app_user` has DML on both and can read identity/account rows; isolation for these two is enforced at the application/authz layer, unlike the three tenant tables that use `ENABLE` + `FORCE ROW LEVEL SECURITY` | Keep global-table access behind authz-scoped repositories; revisit RLS for these tables only if the global identity model changes |
| Discipline around `with_tenant_tx` | A tenant query executed outside the helper returns 0 rows (fail closed) rather than leaking, but breaks functionality; session `set_config(false)` leaks Tenant A rows to the next pooled query (proven) | Keep helper as the only DB entry point; regression tests; forbid session-scoped GUCs in review |
| `db::table`/`Model` lack transaction parameters | They join only the active default-connection transaction | Document and wrap in repository helpers that own the tenant transaction |
| `laravel-rust` is pre-1.0 (`0.4.0`) | Storage internals are closed and may change; API drift across releases | Pin `=0.4.0`, commit `Cargo.lock`, re-test upgrades against this suite |
| Option C lacks SDK retry/backoff, multipart, resumable uploads, credential refresh, metadata caching | Production robustness gaps for large objects/flaky networks | Phase 1 `ObjectStoreDriver` behind `StorageDriver` (recommended); Option B fallback |
| `fake-gcs-server` does not verify signatures or OAuth | Integration suite cannot prove live GCS acceptance | Signature proven cryptographically + against Google's 20/29 conformance vectors; plan a live-bucket smoke test |
| Keyless auth not wired to a real ADC source in the prototype | Deployment on GKE/Cloud Run needs an app-provided token source | `AccessTokenSource` seam; wire ADC in Phase 1 |
| Platform-admin bypass relies on a `BYPASSRLS` role | Any query on the admin connection is unscoped | Keep admin connection out of request path; audit and restrict to explicit admin operations (`migrator_admin` is `NOSUPERUSER` with `BYPASSRLS` only) |
| Conformance coverage is 20/29 vectors | 9 vectors out of scope (resumable POST, bucket-bound hostname, custom hostname, universe domain, emulator host) | Track the 9 as known gaps; revisit if those URL styles/features are needed |
