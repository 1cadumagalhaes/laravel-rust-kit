# tenancy-rls (`Phase 0 / P0-D / Slice 1A`)

Standalone Rust prototype proving, against real PostgreSQL 17 via
`laravel-rust 0.4.0`:

1. Unified `Account` schema with UUIDv7 keys and three account modes
   (`PersonalOnly`, `OrganizationsOnly`, `Both`) on one schema.
2. Tenant context propagation across HTTP middleware, background jobs,
   tenant-prefixed cache keys, and Reverb private broadcast channels.
3. Fail-closed PostgreSQL row level security with two non-superuser roles
   (`migrator_admin` and `app_user`), transactional `set_config(..., true)`
   scoping, pooled connection reuse with zero state leak, concurrent stress,
   background job isolation, and audited platform-admin bypass.

## Layout

- `migrations/0001_unified_accounts.sql` — schema, `app_account_role`
  membership lookup function, DML-only grants, `ENABLE` + `FORCE ROW LEVEL
  SECURITY`, and identical fail-closed policies on `projects`,
  `account_invitations`, and `account_memberships`.
- `src/domain.rs` — UUIDv7 domain operations and `AccountMode` rules.
- `src/db.rs` — `with_tenant_tx` and `membership_role` helpers.
- `src/tenant.rs` — typed `TenantContext` and `laravel::context` accessors.
- `src/http.rs` — `RequireTenant` middleware and channel auth callback.
- `src/jobs.rs` — real `#[laravel::queue::job]` `TenantAuditJob`.
- `src/cache.rs` — `acct:{account_id}:{key}` cache helper.
- `src/broadcast.rs` — `account.{account_id}.notifications` Reverb channel.
- `tests/tenancy_rls.rs` — 10 integration tests against `127.0.0.1:55435`.

## Running the suite

The tests expect a dedicated temporary PostgreSQL 17 container on port `55435`:

```bash
docker run -d --name p0d-postgres-55435 \
  -e POSTGRES_PASSWORD=postgres \
  -e POSTGRES_DB=laravel_rls_test \
  -p 127.0.0.1:55435:5432 \
  postgres:17-alpine

cd prototypes/tenancy-gcs/tenancy-rls
cargo test -- --nocapture --test-threads=1
echo $?   # 0, all 10 tests pass

docker rm -f p0d-postgres-55435
```

`tests/tenancy_rls.rs` bootstraps `migrator_admin` and `app_user` through the
superuser connection, drops/recreates `public` owned by `migrator_admin`, applies
the migration as `migrator_admin`, and runs runtime traffic on the named `app`
connection as `app_user`. The container must be removed after the run.

Observed result: `test result: ok. 10 passed; 0 failed; 0 ignored` on
PostgreSQL 17.12 with `cargo test -- --nocapture --test-threads=1`.

## Schema and account modes

Tables from `migrations/0001_unified_accounts.sql`:

- `users (id UUID PK, email UNIQUE, name, created_at)`
- `accounts (id UUID PK, kind CHECK('personal','organization'), name, slug UNIQUE, owner_user_id, created_at)`
  plus partial unique index `uq_accounts_one_personal_per_user ON accounts(owner_user_id) WHERE kind = 'personal'`
- `account_memberships (id UUID PK, account_id, user_id, role, created_at, UNIQUE(account_id, user_id))`
- `account_invitations (id UUID PK, account_id, email, role, token_hash, expires_at, accepted_at, created_at)`
- `projects (id UUID PK, account_id, name, created_at)`

`AccountMode` behavior on the same schema:

- `PersonalOnly`: signup creates one personal account and owner membership;
  organization creation and invitations return
  `DomainError::{OrganizationsNotAllowed, InvitationsNotAllowed}`.
- `OrganizationsOnly`: signup creates no personal account; organization
  creation, invitations (email-bound), and memberships work.
- `Both`: signup creates a personal account and allows creating/joining
  multiple organizations and switching active tenant (`projects` isolated per
  account).

UUIDv7 is generated with `uuid::Uuid::now_v7()`. Rust ordering `id_1 < id_2`
(across at least a 1 ms tick) and PostgreSQL `ORDER BY id` agree. `uuid::Uuid`
is bound/decoded directly with `laravel::db` on PostgreSQL UUID columns
(`pg_typeof(id) = 'uuid'`, canonical UUID text stored, no String cast needed).

## PostgreSQL RLS design

Roles (created via superuser bootstrap in the tests):

- `migrator_admin`: `LOGIN NOSUPERUSER BYPASSRLS`; owns all tables and the
  `SECURITY DEFINER` function. Used for migrations and a separate audited
  `admin` connection. `FORCE ROW LEVEL SECURITY` is enabled on all three
  tenant tables; `BYPASSRLS` still lets `migrator_admin` see every tenant.
- `app_user`: `LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT`, DML only
  (`SELECT, INSERT, UPDATE, DELETE` on tables, `USAGE` on schema, no `CREATE`
  schema privilege, no role membership). Used by the normal `app` pool.

Fail-closed policy on `projects`, `account_invitations`, `account_memberships`:

```sql
USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
```

`tenant_isolation` is applied after `ENABLE ROW LEVEL SECURITY` and `FORCE ROW
LEVEL SECURITY` on all three tables.

### Membership lookup before tenant context is set

`account_memberships` itself is fail-closed RLS, so unscoped `app_user` cannot
`SELECT` memberships to authenticate a request or resolve a tenant. The
migration installs a narrow `SECURITY DEFINER` function owned by
`migrator_admin` (which has `BYPASSRLS`), pins `search_path = pg_catalog,
public`, revokes `PUBLIC` execute, grants execute to `app_user`, and returns
only the single role string for an exact `(user_id, account_id)` pair:

```sql
CREATE FUNCTION app_account_role(p_user_id uuid, p_account_id uuid)
RETURNS text ... SECURITY DEFINER ... SELECT role FROM public.account_memberships
WHERE user_id = p_user_id AND account_id = p_account_id LIMIT 1;
```

This preserves fail-closed RLS on direct membership table reads while allowing
the HTTP tenant middleware, job defense-in-depth, and broadcast channel auth to
perform membership checks before any tenant GUC is set. Empirical proof: an
unscoped `app_user` query on `account_memberships` returns 0 rows, while
`membership_role(A, member)` returns `Some("owner")` and `membership_role(A,
nonmember)` returns `None`.

### `set_config(..., true)` vs `SET LOCAL`

`with_tenant_tx` uses `db::transaction` plus a parameterized query:

```sql
SELECT set_config('app.current_account_id', $1, true)
```

`SET LOCAL app.current_account_id = ...` cannot accept bind parameters in
PostgreSQL (`$1` is a syntax error), so it would require unsafe string
interpolation. `set_config(key, value, true)` is transaction-local and always
clears on commit/rollback, including when a tenant transaction returns an error.
PostgreSQL can expose a never-persisted/reset custom GUC as `''` rather than
`NULL`; `NULLIF(..., '')::uuid` makes both unset and empty/whitespace-empty GUC
conditions evaluate fail-closed (0 rows / `42501` for cross-tenant writes).

Observed GUC behavior in `test_07` (single pooled connection, `max_connections=1`):

- `set_config(..., true)` in a standalone statement returned the tenant UUID,
  but the next standalone query saw `0` rows (`next_setting=Some("")`).
- `set_config(..., false)` in a standalone statement leaked Tenant A's rows to
  the next standalone query (`2` rows on the same `pg_backend_pid`). Hence
  session-scoped `SET`/`set_config(false)` is forbidden for tenant scoping.
- `RESET` and empty-string GUC both returned `0` rows fail-closed.

## Tenant context propagation

### HTTP middleware (`src/http.rs`)

`RequireTenant` requires `AuthenticatedUser` (401 if missing), parses
`x-account-id` UUID (400 if missing/malformed), verifies a real membership row
via `membership_role(account_id, user_id)` (403 if absent — never trusting the
header), inserts typed `TenantContext { account_id, user_id, role }` into
request extensions, and stores both `account_id` string and typed tenant in
`laravel::context`. Handler reads typed context and runs tenant-scoped SQL.
Tests prove 200 for member, active tenant switching to an organization, 403 for
a spoofed cross-tenant header and non-member, 401 unauthenticated, 400
missing/invalid header.

### Background jobs (`src/jobs.rs`)

`TenantAuditJob` uses `#[laravel::queue::job]` and `Queueable` derive; dispatch
on the `sync` driver. `laravel::context::add("account_id", ...)` propagates the
dispatching context into the job (observed `context_account_id =
Some(dispatch_account_id)`). Defense-in-depth: the job payload also carries
explicit `account_id: Uuid` and scopes SQL with `with_tenant_tx(self.account_id,
...)`. Tests prove a job scoped to Tenant A sees only A's projects and cannot
read/update B's project; a mismatch job (context A, payload B) sees only B, and
admin verifies B's row is unchanged.

### Cache keys (`src/cache.rs`)

`tenant_cache_key(account_id, key)` returns `acct:{account_id}:{key}` and wraps
`laravel::cache` (memory store). Tenant A and Tenant B both write logical key
`stats` with different values; reads return their own values, forgetting A's
`stats` leaves B's intact, and raw key lookup confirms the tenant prefix.

### Reverb / broadcast (`src/broadcast.rs`, `src/http.rs`)

Private channel `account.{account_id}.notifications` built with
`laravel::broadcast::Channel` (`ChannelKind::Private`); `/broadcasting/auth`
uses `laravel::broadcast::Channels` backed by `MembershipAuthorizer` ->
`user_has_account_role(user_id, account_id)`. Tests prove member and org member
get 200 with Reverb `auth` signature; non-member/cross-tenant and
unauthenticated get 403.

## `laravel-rust 0.4.0` API findings (verified from crate sources + runtime)

- Pin: `laravel-rust = { version = "=0.4.0", default-features = false,
  features = ["database-postgres"] }`. With only `database-postgres`, the
  facade exposes `laravel::db`, `laravel::context`, `laravel::cache`,
  `laravel::queue`, `laravel::broadcast`, `laravel::http`, and
  `laravel::testing` as used by this crate; no extra features were needed.
  `edition = "2024"`, `rust-version = "1.99"`; built on `rustc 1.100.0`.
- DB config/connection: `Application::configure().replace_env(...).with_config(...)`
  plus `config.database.default = "app"` and
  `config.database.add_connection(name, ConnectionConfig::new(url).max_connections(n))`.
  Named connections available via `laravel::db::connection("name")?`;
  default via `db::default_connection()?`.
- Transactions: `laravel::db::transaction(async move |tx| ...)`; callback
  receives `&mut laravel::db::Transaction<'_>`. `with_tenant_tx` uses
  `db::query!(tx, "SELECT set_config('app.current_account_id', {tenant}, true)")`
  with direct UUID-to-string binding.
- Raw queries: `db::query!(sql)` runs on the default connection and joins the
  active transaction on that connection inside `db::transaction`/`Transaction::scope`;
  `db::query!(executor, sql)` accepts an explicit connection handle or
  `&mut Transaction` as first argument. Raw dynamic SQL requires
  `db::AssertSqlSafe(String)` (or a `'static str`); untrusted input must still
  be bound as parameters. `connection.query(sql)` requires `'static str` /
  `SqlStr` too.
- `db::table("projects")` and `Project::query()` (generated by
  `#[model(table = "projects")]`) have **no** transaction parameter (only
  `.connection(name)`), and bind to the default connection; while inside
  `db::transaction`, they automatically join the active transaction's
  connection. Runtime proof: `explicit_tx_pid == plain_db_query_pid == pid0`
  (the pool's single backend); `db::table`/`Model` proved tx-join by returning
  Tenant A's 2 rows inside the Tenant A transaction under an empty session GUC
  (not by reading a PID from them); outside the tx the same pooled connection
  returned 0 rows.
- Models/rows: `#[model(table = "projects")]` on a plain struct with `id:
  Uuid`, `account_id: Uuid`, `name: String`, `created_at:
  laravel::time::Timestamp`; selects use `Project::query().get().await?`.
  `laravel::str::Uuid` re-exports the `uuid::Uuid` type used for direct
  bind/decode. Row decoding with `select_as::<T>()` works for
  `#[derive(db::FromRow)]` structs with `Uuid`, `String`, `bool`, etc.
  `db::query!(...).scalar::<Uuid>()` returns `Option<Uuid>`. UUID bind/decode is
  direct; `String` conversion is unnecessary on PostgreSQL.
- HTTP testing: `Application::configure()...with_routing(...).create()`;
  tests use `MakesHttpRequests::get/post` with `.header(...)`, `.json(...)`,
  `.await`; response assertions `assert_ok`, `assert_forbidden`,
  `assert_unauthorized`, `assert_bad_request`; middleware can be attached via
  `.middleware((TestAuthenticate, RequireTenant))`; request extensions use
  `request.extensions_mut().insert(...)` / `request.extension::<T>()`.
- Queue: `#[derive(Queueable)]` + `#[job] impl Job { async fn handle(self) -> laravel::Result<()> }`;
  dispatch via `Job { ... }.dispatch().await?`. With `config.queue.default =
  "sync"`, the job runs synchronously; `laravel::context::add` values propagate
  into the job's fresh context (confirmed `context::get("account_id")` matches
  dispatch context). RLS still requires explicit tenant GUC scoping with
  `with_tenant_tx` using the payload `account_id`.
- Cache: `laravel::cache::{get, put, forget}` work with memory store configured
  via `config.cache.default = "memory"`. `put(key, value, Duration::from_secs(n))`
  and typed `get::<T>` work; tenant prefix isolation is application-level.
- Broadcast: `ChannelKind`, `Channel::private`/`kind()`/`name()`, and
  `Channels` route callback; `Reverb::new(app_id, key, secret)` configured
  under `config.broadcasting.add_connection("reverb", ...)` +
  `config.broadcasting.default = "reverb"`; `app.post("/broadcasting/auth",
  channels).json({"socket_id": ..., "channel_name": "private-..."})` returns
  `{"auth": ...}` on success, 403 on denial.
- Context: `laravel::context::{add, get}` is a task-local context; middleware
  sets typed and string account values before the handler, queue dispatch
  propagates raw context values into job execution.

## Test coverage map

| Test | Proves |
|---|---|
| `test_01_uuidv7_schema_and_account_modes` | UUIDv7 Rust+PG ordering, direct Uuid binding/decoding, all 3 account modes, partial unique personal index, `kind` check, invitations, org membership |
| `test_02_http_tenant_middleware_and_active_tenant_switch` | HTTP middleware auth, membership check, context propagation, active tenant switch, 403 spoof/non-member, 401/400 cases |
| `test_03_background_job_context_and_isolation` | Real `#[laravel::queue::job]`, context propagation, payload defense-in-depth, RLS read/write isolation |
| `test_04_cache_tenant_prefix_isolation` | `acct:{id}:{key}` keys, memory cache isolation across tenants |
| `test_05_broadcast_channel_authorization` | Private channel naming/kind, Reverb auth endpoint, member 200 vs non-member/unauth 403 |
| `test_06_transactional_rls_reads_writes_and_forbidden_ops` | Tenant reads A/B, invitations/memberships RLS, unscoped 0 rows, `42501` cross-tenant INSERT, 0-row UPDATE/DELETE, membership lookup |
| `test_07_nontransactional_guc_and_query_builder_model_tx_join` | Local vs session GUC leak, reset/empty GUC fail-closed, `db::query!`/`db::table`/`Model` tx join behavior |
| `test_08_pooled_connection_reuse_max1_zero_state_leak` | Same `pg_backend_pid` across A -> B -> unscoped -> rolled-back A -> unscoped -> B -> A, 0 leaks |
| `test_09_concurrent_pool_stress_max2_zero_cross_tenant_leaks` | 48 interleaved tasks, 2 connections, zero cross-tenant rows/updates/leaks, unscoped 0 after stress |
| `test_10_migration_roles_and_platform_admin_bypass` | Role attributes, table owner, RLS+FORCE RLS metadata, `migrator_admin` sees all tenants, `app_user` no DDL / no `SET ROLE`, restricted grants |

## Verification evidence and recommendation

Run result (real PostgreSQL 17.12, `cargo test -- --nocapture --test-threads=1`):
`10 passed; 0 failed; 0 ignored`.

Key proof lines from the passing run:

- `PROOF uuidv7: rust_ordered=...=true; version=7; pg_order_by_matches=true; pg_type=Some("uuid"); direct_uuid_bind_decode=true`
- `PROOF rls_tx: ... cross_insert_sqlstates=42501,42501,42501; cross_update_rows=0,0; cross_delete_rows=0,0; ... unscoped_projects=0 unscoped_invitations=0 unscoped_memberships=0`
- `PROOF pooled_reuse_max1: pg_backend_pid=<id> identical_across_steps=true steps=[tenant_A,tenant_B,unscoped,rolled_back_tenant_A,unscoped,tenant_B,tenant_A] rows=[2,2,0,0,0,2,2] zero_state_leak=true`
- `PROOF pool_stress: max_connections=2 tasks=48 distinct_backend_pids=2 ... unscoped_after_stress=0 cross_tenant_name_leaks=0`
- `PROOF migration_admin_bypass: migrations_run_as=migrator_admin; app_user=LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT; migrator_admin=BYPASSRLS; ... rls_enabled=true force_rls=true ... set_role_migrator_admin_sqlstate=Some("42501"); ddl_as_app_sqlstate=Some("42501")`

Recommendation: **Conditional-Go** for PostgreSQL RLS as the tenant isolation
boundary with `laravel-rust 0.4.0`, conditional on keeping these invariants:

1. `app` runtime always connects as `app_user` (`NOSUPERUSER NOBYPASSRLS
   NOINHERIT`), with DML-only grants; migrations/admin operations use a
   separate `migrator_admin` connection.
2. Every tenant-owned SQL operation runs through `with_tenant_tx` using
   transaction-local `set_config(..., true)`; session-scoped `SET` /
   `set_config(..., false)` is forbidden (proven leak).
3. Tenant middleware always verifies `account_memberships` via the narrow
   `SECURITY DEFINER` `app_account_role` function (or equivalent), never
   trusting a client header; background job payloads carry explicit
   `account_id` defense-in-depth.
4. `ENABLE` + `FORCE ROW LEVEL SECURITY` and fail-closed `NULLIF(...,
   '')::uuid` policies remain mandatory on all tenant tables, with regression
   tests kept as the gate.

No-Go concerns are operational/discipline-based, not functional blockers:
`db::table`/`Model` have no explicit transaction argument and join only the
active transaction; outside `with_tenant_tx` they fail closed (0 rows) rather
than leaking, but callers must use the tenant transaction helper for tenant
queries.
