# Phase 2 — Feature Flags, Experiments & Platform Administration Reference (Wave 2.1: P2-Admin-Flags)

Source of truth: branch `feat/p2-admin-flags` (base `39db89f`), crates `crates/kit-flags/**`
and `crates/kit-admin/**`. Every symbol, table, column, constraint, permission, route,
DTO, and export count below was verified directly against the workspace source.

This document is the authoritative reference for `kit-flags` and `kit-admin` and the
handoff contract for Wave 2.2 integration (`P2-Admin-Flags` → host app / `kit-cli` /
frontend pages).

---

## 1. Overview & Crate Layout

Wave 2.1 adds two workspace crates on top of `kit-core`:

| Crate | Path | Default Features | Role |
|---|---|---|---|
| `kit-flags` | `crates/kit-flags` | `default = ["postgres"]` (`postgres = ["kit-core/postgres", "laravel-rust/database-postgres"]`) | Deterministic feature flags, release gates, experiments, exposure/outcome tracking, results aggregation, authenticated HTTP API, embedded PostgreSQL 17 migrations, and `ts-rs` DTO exports. Implements `kit_core::controls::ReleaseGate` and `kit_core::controls::ExperimentAssigner`. |
| `kit-admin` | `crates/kit-admin` | `default = ["postgres"]` (`postgres = ["kit-core/postgres", "kit-flags/postgres", "laravel-rust/database-postgres"]`) | Native Inertia platform administration (8 `/admin/*` pages), dual-gate platform-admin authorization, append-only PostgreSQL 17 `kit_audit_events` store + redaction, 8 narrow `SECURITY DEFINER` cross-tenant read helpers, `AdminService`, and `ts-rs` DTO exports. |

Workspace and dependency invariants:

- Root `Cargo.toml` workspace members include `crates/kit-flags` and `crates/kit-admin`
  (`edition = "2024"`, `rust-version = "1.99"`, `resolver = "3"`, `license = "MIT"`,
  `publish = false`). Both crates opt into `[lints] workspace = true`.
- Both crates depend on `laravel-rust = "=0.4.0"` (via workspace) and share the single
  `kit-core` graph. `kit-admin` composes `kit-flags` (dependency + provider nesting).
- Both crates carry `#![forbid(unsafe_code)]`: `crates/kit-flags/src/lib.rs:13` and
  `crates/kit-admin/src/lib.rs:16`. No other `unsafe` token appears under either `src/`.
- **Pure-Rust dependency stack, zero forbidden deps:** `cargo tree` contains no
  `native-tls`, `openssl-sys`, `ring`, or `openssl`. `kit-flags` depends on `sha2` +
  `hex` for deterministic bucketing; both crates use `uuid` (v7), `jiff`, `serde`,
  `serde_json`, `thiserror`, `async-trait`, `tracing`, `http`, and `ts-rs 12.0.1`.
  There is no `spatie-laravel-activitylog`, no `laravel-cashier`, and no separate
  React runtime.
- **Frontend is native Inertia, not a bundled React SPA.** `kit-admin` renders logical
  pages through `kit_core::inertia::render_page` / `InertiaPage`; the generated project
  chooses Vue (default), Svelte, or React implementations for the 8 `Admin/*` components
  (see §6 and §8).
- `kit-flags/src/provider.rs` registers `FlagsServiceProvider`:
  - `providers`: adds `KitCoreServiceProvider`.
  - `config`: sets `FlagsConfig::default()` (`route_prefix = "/api"`).
  - `register`: adds embedded migrations unless `.ignore_migrations()`, registers module
    descriptor `flags`, permissions `flags.read` and `flags.manage`, binds `FlagsConfig`,
    and binds singleton `FlagsService::new()`.
- `kit-admin/src/provider.rs` registers `AdminServiceProvider`:
  - `providers`: adds `KitCoreServiceProvider` and `FlagsServiceProvider::new()`;
    `Providers::expand` deduplicates by `TypeId`, so a host registering both providers
    boots `KitCoreServiceProvider` and `FlagsServiceProvider` exactly once.
  - `config`: sets `AdminConfig::default()` (`route_prefix = "/admin"`).
  - `register`: adds embedded migrations unless `.ignore_migrations()`, registers module
    descriptor `admin` with `depends_on = ["flags"]`, registers the 10 `admin.*`
    permissions, 8 page contracts, `PostgresAuditHook` in `AuditRegistry`, `AdminConfig`,
    and a lazy singleton `AdminService` that resolves the final `AuditRegistry` after all
    providers have registered. It deliberately registers **no** entries in the shared
    `NavigationRegistry` (see §5).

---

## 2. Distinct Control-Plane Invariants (`PRODUCT.md` §4)

`PRODUCT.md` §4 requires four independent controls. Each has its own trait in
`crates/kit-core/src/controls.rs` and its own backing data source:

| Control | Trait | Owning crate / backend | Question answered | Tables read | Never reads |
|---|---|---|---|---|---|
| Entitlements | `kit_core::controls::EntitlementChecker` | `kit-billing` → `PostgresEntitlementChecker` | Is an account entitled to feature `X`? | `account_entitlements` (inside `with_tenant_tx`) | roles/permissions, flags, experiment exposures |
| Authorization | `kit_core::controls::Authorizer` | `kit-tenancy` → `KitRbacAuthorizer` (default `ActorPermissionAuthorizer` over `ActorContext::has_permission`) | May this actor perform permission `P`? | `roles`, `permissions`, pivots (RBAC) | billing entitlements, flags, experiments |
| Release gate | `kit_core::controls::ReleaseGate` | `kit-flags` → `FlagsService::is_released` | Is functionality released to this scope? | `feature_flags`, `flag_rules` | roles, permissions, billing/account tables, exposure tables |
| Experiment assignment | `kit_core::controls::ExperimentAssigner` | `kit-flags` → `FlagsService::{assign, record_exposure, record_outcome}` | Which variant does this subject get, and what happened? | `experiments`, `experiment_exposures`, `experiment_outcomes` | roles, permissions, billing/account tables |

`kit-flags` enforces **zero RBAC/billing table access**: its service SQL touches only the
five flags/experiments tables, and its Cargo manifest depends only on `kit-core` (no
`kit-auth`, `kit-tenancy`, or `kit-billing`). RBAC is not a substitute for flags or
entitlements; all four controls remain independently evaluable and testable.

### 2.1 Deterministic Bucketing (`crates/kit-flags/src/bucketing.rs`)

- `sha256_u64(domain, salt, key, subject)` hashes **four length-prefixed UTF-8 segments**:
  for each segment it writes `u64::to_be_bytes(len)` then the segment bytes into
  SHA-256, takes the first 8 digest bytes as a big-endian `u64`.
- `sha256_bucket_10_000(...) = value % 10_000` returns a bucket in `0..10_000`.
- Domain separators are distinct per decision: `"flag_rollout"` for release flags,
  `"exp_traffic"` for experiment traffic admission, and `"exp_variant"` for weighted
  variant selection. Changing domain, salt, key, or subject changes the bucket.
- `is_in_rollout(bucket_10_000, percentage)` is strictly monotonic non-decreasing in
  `percentage` and matches the boundaries:
  - `0` → always `false`;
  - `100..=u8::MAX` → always `true`;
  - otherwise `bucket_10_000 < percentage * 100`.
  Tests exhaustively verify monotonicity for every bucket `0..10_000` across
  `percentage` `0..=100`, and assert `0% = 0/1000`, `100% = 1000/1000`, `50%` near half.
- `pick_weighted_variant(variants, salt, experiment_key, subject_canonical, traffic_percentage)`:
  1. Rejects empty variants; computes `traffic_bucket` in domain `"exp_traffic"` and
     returns `None` when `!is_in_rollout(traffic_bucket, traffic_percentage)`.
  2. Sums weights with overflow checks; returns `None` when total weight is `0`.
  3. Draws `sha256_u64("exp_variant", ...) % total_weight` and returns the first variant
     whose cumulative weight exceeds the draw. Zero-weight variants are never selected.
- `is_valid_slug`/`validate_slug` enforce `^[a-z][a-z0-9._-]{0,127}$` (max 128 bytes),
  matching the database `CHECK` constraints.
- `validate_variants` requires a non-empty list, unique valid slug keys, non-blank labels,
  and positive total weight.
- `canonical_subject` maps `ExperimentSubject` to `(type, key, canonical_string)`:
  `account:{uuid}`, `user:{uuid}`, or `anonymous:{trimmed_key}`. Anonymous keys are
  trimmed, rejected if blank, containing NUL, or exceeding 256 bytes.

### 2.2 Flag Evaluation Precedence & Defaults

`FlagsService::evaluate_for_context(flag_key, user_id, account_id)`:

1. Validates the flag key slug; a missing flag fails closed (`Ok(false)`).
2. Builds the bucketing subject as `user:{u}` when `user_id` is present, else
   `account:{a}`, else literal `"global"`.
3. Loads only matching rules for the flag and resolves precedence strictly as:
   **`User` rule > `Account` rule > `Global` rule > flag baseline**.
4. `evaluate_rule` returns `rule.enabled` when `rollout_percentage IS NULL`; otherwise
   returns `rule.enabled && is_in_rollout(bucket, percentage)`.
5. `evaluate_baseline` returns `flag.enabled && is_in_rollout(bucket, flag.rollout_percentage)`.
6. `is_released` (the `ReleaseGate` impl) uses the same model per `ReleaseScope`
   (`Global` / `Account(id)` / `User(id)`) with a single scoped rule falling back to the
   `Global` rule then the baseline. `ReleaseScope::User` does not consider account rules,
   and `ReleaseScope::Account` does not consider user rules; scope precedence is explicit.

### 2.3 Experiment Lifecycle, Sticky Assignment, Exposures & Outcomes

- Experiment status enum (`ExperimentStatus`): `draft`, `running`, `paused`, `completed`.
  New experiments default to `Draft` unless the input specifies a status. Creating or
  transitioning to `Running` sets `started_at = COALESCE(existing, now())`; entering
  `Completed` sets `ended_at = COALESCE(existing, now())`; returning to `Running` clears
  `ended_at`. `update_experiment_in_tx` locks the experiment row with `FOR UPDATE` and
  rejects removing any variant that already has recorded exposures or outcomes with
  `FlagsError::Conflict`.
- **`Running` gate for assignment and exposure:**
  - `assign_inner` returns `Ok(None)` when the experiment is missing or its status is not
    `running`.
  - `record_exposure_inner` returns `Conflict` when the experiment is not `running`.
- **Sticky assignment:** `assign_inner` first reads any existing
  `experiment_exposures` row for `(experiment, subject_type, subject_key)`. If a stored
  variant still exists in the experiment's configured variants, that variant is returned
  even if the user's deterministic hash would now differ (e.g. after weight/traffic
  changes). Otherwise it draws via `pick_weighted_variant`.
- **Deduped exposures:** the table has `UNIQUE (experiment_id, subject_type, subject_key)`.
  `record_exposure_inner` validates that the experiment is `Running`, the variant exists,
  and the recorded variant equals the deterministic assignment when no exposure exists;
  a conflicting variant for an already-exposed subject is `Conflict`. Insert uses
  `ON CONFLICT (experiment_id, subject_type, subject_key) DO UPDATE` setting
  `last_exposed_at = EXCLUDED.last_exposed_at` and
  `exposure_count = experiment_exposures.exposure_count + 1`. Thus unique exposures are
  row counts and total exposures are the `exposure_count` sum.
- **`Draft` gate for outcomes:** `record_outcome_idempotent` rejects `Draft` experiments
  with `Conflict` (non-draft paused/completed experiments can still receive outcomes),
  validates variant membership, and **requires a matching recorded exposure row for the
  same experiment, subject, and variant**; otherwise it returns `Conflict`.
- **Exposure-before-outcome invariant / conversion bounds:** because every outcome must
  reference an existing exposure for the same variant and subject, for each
  `(variant, outcome_key)` cell `unique_converted_subjects` is a distinct-subject subset
  of that variant's exposed subjects. `experiment_results` computes
  `conversion_rate = unique_converted_subjects / unique_exposures` when
  `unique_exposures > 0`, else `0.0`, so `conversion_rate ∈ [0.0, 1.0]`. Results run in a
  `REPEATABLE READ, READ ONLY` transaction and return variants in configured order with
  outcome cells ordered by `outcome_key`.
- **Idempotent outcomes:** `idempotency_key` is trimmed; blank/`None` becomes SQL `NULL`.
  A partial unique index
  `uq_experiment_outcomes_idempotency (experiment_id, outcome_key, subject_type,
  subject_key, idempotency_key) WHERE idempotency_key IS NOT NULL` makes
  `record_outcome_idempotent` return `Ok(true)` on insert and `Ok(false)` when an existing
  row caused `ON CONFLICT ... DO NOTHING`. `NULL` keys allow repeated conversions.
- **Numeric bounds and normalization:** outcome values must be finite and within
  `[-1e15, 1e15]` (`MAX_OUTCOME_VALUE = 1e15`, enforced in both `FlagsService` and the
  HTTP parser). `-0.0` is normalized to `0.0` before persistence. The database column also
  has a `CHECK` rejecting `NaN`, `Infinity`, and `-Infinity`.

---

## 3. `spatie-laravel-activitylog 0.2.6` Evaluation & Native Audit Store Rationale

Phase 0 audited `spatie-laravel-activitylog 0.2.6` and rejected it for the platform audit
store. Exact findings from `docs/phase-0/02-crates-audit.md`:

- **§3.1 (migration/table matrix):** the shipped migration creates `activity_log` with
  `id bigserial` (incrementing `i64`), so the **PK cannot be UUIDv7**
  (`activity.rs:126`, `logger.rs:18,57`). Polymorphic `subject_id`/`causer_id` are
  `varchar(255)` and would accept UUIDv7, but the primary key remains `i64`.
- **§3.1 / §3.6 (schema divergence):** `attribute_changes` and `properties` are `json`,
  **not `jsonb`**; timestamps are nullable `timestamp without time zone` while the model
  fields are non-`Option` (schema/model nullability mismatch). The Rust DDL also diverges
  from the PHP stub (`varchar(255)` vs `bigint`/`nullableMorphs`, non-null vs nullable
  `json`), breaking PHP-schema tooling expectations.
- **§4.5 (tenancy):** there is **no `account_id`/tenant column**; the only extension point
  is `ActivityDraft.extra`. Multi-tenant audit requires a schema override or a parallel
  table.
- **§4.5 (immutability):** no append-only/immutability guarantee; deletion is hard
  `DELETE` only (`clean_after_days=365`, no pseudonymisation), which is incompatible with
  LGPD erasure handling as shipped, and the optional buffer can silently drop entries.
- **§4.5 (hooks silently unreachable):** the logger binding is transient and each event
  injects a fresh logger instance, so provider-configured `before_logging` /
  `default_causer` hooks never reach provider-registered observers — operators who think
  redaction/causer defaults are configured are not actually running them.
- **§4.5 (PII over-collection):** `log_all()` / `"*"` expands `META.columns` while
  **bypassing `#[serde(skip)]`**; default `log_attributes` and
  `default_except_attributes` are empty, so a single `log_all()` persists hashed
  passwords, tokens, TOTP secrets, and every model column into `attribute_changes`.
  `:subject.x` / `:causer.x` / `:properties.x` placeholders also bake plaintext values
  into the persisted `description`, defeating column-level redaction.

Phase 0 explicitly said to escalate to **Build-in-House** in Phase 2 when UUIDv7 PKs,
tenant scoping, immutability, or LGPD pseudonymisation become requirements (§4.5
conditions to adopt). `kit-admin` therefore ships a lean native append-only PostgreSQL 17
`kit_audit_events` store wired into `kit_core::extensions::AuditRegistry`:

- **Schema:** UUIDv7 `id` PK, nullable `account_id` and `actor_id`, non-blank `action`,
  optional `target_type`/`target_id`, `metadata JSONB NOT NULL DEFAULT '{}'::jsonb`,
  `occurred_at TIMESTAMPTZ NOT NULL`, `recorded_at TIMESTAMPTZ NOT NULL DEFAULT now()`.
- **Write path:** `PostgresAuditHook` (hook name `"kit-admin-postgres"`) inserts through
  `redact_audit_metadata`; `ON CONFLICT (id) DO NOTHING` keeps retries idempotent.
  `insert_audit_event_tx(tx, &event)` writes a byte-identical redacted row inside a
  caller's transaction, making mutation + audit row all-or-nothing.
- **Atomic admin mutations:** `set_platform_admin` and all 8 flag/experiment mutations
  (`create_flag_in_tx`, `update_flag_in_tx`, `delete_flag_in_tx`,
  `upsert_flag_rule_in_tx`, `delete_flag_rule_in_tx`, `create_experiment_in_tx`,
  `update_experiment_in_tx`, `delete_experiment_in_tx`) commit the domain change and its
  `insert_audit_event_tx` row in the same transaction. Only **after** commit does
  `dispatch_secondary_hooks(registry, &event)` fan the event out to every non-PostgreSQL
  registered `AuditHook`; secondary failures are logged and never roll back an already
  committed, already-audited mutation.
- **Billing note:** `record_billing_audit_note` has no domain row change; it emits through
  `emit_admin_audit`, which dispatches via the `AuditRegistry` when bound, or falls back
  to `PostgresAuditHook` directly so an admin action is never silently unaudited.
- **Audit actions emitted:** `admin.user.platform_admin_updated`,
  `admin.flag.created`, `admin.flag.updated`, `admin.flag.deleted`,
  `admin.flag.rule_upserted`, `admin.flag.rule_deleted`, `admin.experiment.created`,
  `admin.experiment.updated`, `admin.experiment.deleted`, `admin.billing.note_recorded`.
- **Immutability:** row triggers reject `UPDATE`/`DELETE` and a statement trigger rejects
  `TRUNCATE` for every role, including the table owner (see §4.2).

---

## 4. PostgreSQL 17 Dual-Role Schema & Security Model

### 4.1 Migration Inventory

Embedded migrations use `laravel::db::migrations!`:

| Migration | Crate | Contents |
|---|---|---|
| `2026_12_20_000060_create_flags_tables.rs` | `kit-flags` | Creates `feature_flags`, `flag_rules`, `experiments`, `experiment_exposures`, `experiment_outcomes` + indexes. |
| `2026_12_20_000061_grant_flags_app_user.rs` | `kit-flags` | `REVOKE ALL ... FROM PUBLIC`; conditional `GRANT SELECT, INSERT, UPDATE, DELETE` on all five flags tables to `app_user`. |
| `2026_12_20_000070_create_kit_audit_events_table.rs` | `kit-admin` | Creates `kit_audit_events` + 5 indexes, append-only/truncate triggers, `REVOKE ALL`/`REVOKE TRUNCATE` from `PUBLIC`, conditional `GRANT SELECT, INSERT` to `app_user`. |
| `2026_12_20_000071_create_admin_read_helpers.rs` | `kit-admin` | Creates the 8 read-only `SECURITY DEFINER` helpers; each revokes `PUBLIC` and conditionally grants `EXECUTE` to `app_user`. |

### 4.2 Flags Schema (`000060` / `000061`)

All primary keys are `UUID` populated by `Uuid::now_v7()` in the service layer. All
timestamps are `TIMESTAMPTZ NOT NULL DEFAULT now()`.

| Table | Key columns & constraints | Indexes |
|---|---|---|
| `feature_flags` | `id UUID PK`, `flag_key TEXT NOT NULL UNIQUE CHECK (flag_key ~ '^[a-z][a-z0-9._-]{0,127}$')`, `name TEXT NOT NULL`, `description TEXT`, `enabled BOOLEAN NOT NULL DEFAULT false`, `rollout_percentage SMALLINT NOT NULL DEFAULT 0 CHECK (0..100)`, `salt TEXT NOT NULL`, `created_at`, `updated_at`. | PK, unique `flag_key`. |
| `flag_rules` | `id UUID PK`, `flag_id UUID NOT NULL REFERENCES feature_flags(id) ON DELETE CASCADE`, `scope_type TEXT NOT NULL CHECK (scope_type IN ('global','account','user'))`, `scope_id UUID`, `enabled BOOLEAN NOT NULL`, `rollout_percentage SMALLINT CHECK (NULL OR 0..100)`, `created_at`, `updated_at`; shape `CHECK ((scope_type='global' AND scope_id IS NULL) OR (scope_type IN ('account','user') AND scope_id IS NOT NULL))`; **`UNIQUE NULLS NOT DISTINCT (flag_id, scope_type, scope_id)`**. | PK, unique rule slot. |
| `experiments` | `id UUID PK`, `experiment_key TEXT NOT NULL UNIQUE CHECK (same slug regex)`, `name TEXT NOT NULL`, `description TEXT`, `status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','running','paused','completed'))`, `salt TEXT NOT NULL`, `variants JSONB NOT NULL CHECK (jsonb_typeof(variants) = 'array' AND jsonb_array_length(variants) > 0)`, `traffic_percentage SMALLINT NOT NULL DEFAULT 100 CHECK (0..100)`, `started_at`, `ended_at`, `created_at`, `updated_at`. | PK, unique `experiment_key`. |
| `experiment_exposures` | `id UUID PK`, `experiment_id UUID NOT NULL REFERENCES experiments(id) ON DELETE CASCADE`, `variant_key TEXT NOT NULL`, `subject_type TEXT NOT NULL CHECK (subject_type IN ('account','user','anonymous'))`, `subject_key TEXT NOT NULL CHECK (btrim(subject_key) <> '')`, `first_exposed_at`, `last_exposed_at`, `exposure_count BIGINT NOT NULL DEFAULT 1 CHECK (exposure_count >= 1)`; **`UNIQUE (experiment_id, subject_type, subject_key)`** (one sticky exposure row per subject per experiment; dedupe/increment). | PK, unique exposure, `idx_experiment_exposures_exp_variant (experiment_id, variant_key)`. |
| `experiment_outcomes` | `id UUID PK`, `experiment_id UUID NOT NULL REFERENCES experiments(id) ON DELETE CASCADE`, `variant_key TEXT NOT NULL`, `subject_type TEXT NOT NULL CHECK (...)`, `subject_key TEXT NOT NULL CHECK (btrim(subject_key) <> '')`, `outcome_key TEXT NOT NULL CHECK (slug regex)`, **`value DOUBLE PRECISION CHECK (value IS NULL OR (value <> 'NaN'::double precision AND value <> 'Infinity'::double precision AND value <> '-Infinity'::double precision))`**, `idempotency_key TEXT`, `recorded_at TIMESTAMPTZ NOT NULL DEFAULT now()`. | PK; **partial unique index** `uq_experiment_outcomes_idempotency ON (experiment_id, outcome_key, subject_type, subject_key, idempotency_key) WHERE idempotency_key IS NOT NULL`; `idx_experiment_outcomes_exp_variant_key (experiment_id, variant_key, outcome_key)`; `idx_experiment_outcomes_exp_subject (experiment_id, subject_type, subject_key, outcome_key)`. |

`000061` revokes all privileges from `PUBLIC` and conditionally grants only
`SELECT, INSERT, UPDATE, DELETE` on the five flags tables to `app_user` (guarded by a
`pg_roles` existence check so the migration works before/without the runtime role). Flags
tables have no RLS; access control is module-level authorization (`admin.flags.manage`,
`flags.manage`) plus these grants.

### 4.3 Audit Schema (`000070`)

`kit_audit_events` columns:

- `id UUID PRIMARY KEY`
- `account_id UUID` (nullable; tenant association when known)
- `actor_id UUID` (nullable)
- `action TEXT NOT NULL CHECK (btrim(action) <> '')`
- `target_type TEXT`, `target_id TEXT`
- `metadata JSONB NOT NULL DEFAULT '{}'::jsonb`
- `occurred_at TIMESTAMPTZ NOT NULL`, `recorded_at TIMESTAMPTZ NOT NULL DEFAULT now()`

Indexes: `(occurred_at DESC, id DESC)`, `(action, occurred_at DESC)`,
`(actor_id, occurred_at DESC) WHERE actor_id IS NOT NULL`,
`(account_id, occurred_at DESC) WHERE account_id IS NOT NULL`, and
`(target_type, target_id) WHERE target_type IS NOT NULL`.

Append-only enforcement: function `kit_audit_events_prevent_mutation()` (`plpgsql`,
`SET search_path = pg_catalog, public, pg_temp`) raises SQLSTATE **`42501`** for every
call; triggers `kit_audit_events_append_only` (`BEFORE UPDATE OR DELETE FOR EACH ROW`)
and `kit_audit_events_no_truncate` (`BEFORE TRUNCATE FOR EACH STATEMENT`) call it. The
truncate trigger is separate because row triggers do not fire for `TRUNCATE`.

Privileges: `REVOKE ALL ON kit_audit_events FROM PUBLIC`, `REVOKE TRUNCATE ... FROM
PUBLIC`, and conditional **`GRANT SELECT, INSERT ON kit_audit_events TO app_user`** only
(no `UPDATE`, `DELETE`, or `TRUNCATE`). Application reads are additionally gated by
`require_platform_admin(..., admin.audit.read)`.

### 4.4 Dual-Role Model

- **`migrator_admin`** (`NOSUPERUSER BYPASSRLS`, test schema owner) runs DDL migrations
  (`migrate --database admin --force`) and owns the `SECURITY DEFINER` helpers.
- **`app_user`** (`NOSUPERUSER NOBYPASSRLS NOINHERIT`) is the only runtime role. It receives
  DML-only grants on `feature_flags` tables, `SELECT, INSERT` only on `kit_audit_events`,
  and `EXECUTE` only on the 8 admin read helpers. It cannot mutate audit rows or truncate
  the audit table, and cannot bypass RLS on tenant tables.

### 4.5 `SECURITY DEFINER` Cross-Tenant Read Helpers (`000071`)

All 8 helpers share the same hardening:

- **Fail-closed platform-admin guard:** every function body begins with
  `IF current_setting('app.platform_admin', true) IS DISTINCT FROM 'true' THEN RAISE
  EXCEPTION 'platform_admin_context_required' USING ERRCODE = '42501'; END IF;`
  Without the transaction-local GUC set by `with_platform_admin_tx`, calls fail with
  SQLSTATE `42501`.
- `LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = pg_catalog, public, pg_temp`.
- `REVOKE ALL ON FUNCTION ... FROM PUBLIC`; conditional `GRANT EXECUTE ... TO app_user`.
- **Static `$1..$n` binds:** dynamic SQL reads only fixed schema/column fragments from
  `to_regclass` / `information_schema.columns` probes and binds every caller value with
  positional parameters (`USING ...`), never string interpolation.
- **`ILIKE` wildcard escaping:** search terms escape `\`, `%`, and `_` (`replace` chain)
  and use `ILIKE $2 ESCAPE '\'`.
- **Pagination clamps:** every listing helper clamps
  `v_limit := LEAST(GREATEST(COALESCE(p_limit, 25), 1), 100)` and
  `v_offset := GREATEST(COALESCE(p_offset, 0), 0)`.
- **Type/cast normalization:** `currency::text` in `kit_admin_list_subscriptions` and
  `kit_admin_list_payments`; `jobs`/`failed_jobs` timestamp columns are cast with
  `AT TIME ZONE 'UTC'`; enum-like columns are cast `::text`.
- **Graceful absence handling:** optional tables are checked with `to_regclass(...)` and
  optional columns with `information_schema.columns`; missing tables yield zero rows or
  `0` counts/flags rather than errors.
- **No raw payload exposure:** `kit_admin_list_jobs` never selects `jobs.payload`;
  `kit_admin_list_failed_jobs` never selects `failed_jobs.payload` and exposes only
  `left(f.error, 500) AS error_summary` in addition to `job_id::text`, `connection::text`,
  `queue::text`, and `failed_at AT TIME ZONE 'UTC'`.
- **Tenant-transaction elevation guard:** `with_platform_admin_tx(actor, callback)` checks
  `actor.is_authenticated()` then `actor.is_platform_admin`, opens `db::transaction`, reads
  `COALESCE(NULLIF(current_setting('app.current_account_id', true), ''), '')`, and
  **refuses elevation if a tenant scope is present** (before any `set_config`, raising
  `AdminError::Database("cannot elevate to platform admin inside a tenant transaction")`).
  It then runs `SELECT set_config('app.platform_admin', 'true', true)` (transaction-local)
  and verifies the returned value is exactly `"true"`.

The 8 functions:

| Function signature | Returns / behavior |
|---|---|
| `kit_admin_dashboard_counts()` | One row of `BIGINT` counts: `users_count`, `accounts_count`, `active_subscriptions_count` (`status = 'active'`), `pending_jobs_count`, `failed_jobs_count`, `audit_events_count`, `flags_count`, `experiments_count`, plus booleans `billing_available`, `jobs_available`, `failed_jobs_available` derived from `to_regclass`. Missing tables yield `0`. |
| `kit_admin_list_users(p_search TEXT, p_admin_only BOOLEAN, p_limit INTEGER, p_offset INTEGER)` | Users with optional name/email `ILIKE` search, optional `is_platform_admin = TRUE` filter, `account_count` from `account_memberships` when present, `total_count` window count; ordered `created_at DESC, id DESC`; clamps limit/offset. |
| `kit_admin_get_user(p_user_id UUID)` | One user detail row (`id`, `name`, `email`, verified/admin/anonymized/locale/timezone/updated columns when present, `account_count`); returns no rows for `NULL` or missing `users`. |
| `kit_admin_list_accounts(p_search TEXT, p_kind TEXT, p_limit INTEGER, p_offset INTEGER)` | Accounts with `ILIKE` search over name/slug, optional `kind` equality, owner email when `users` exists, `member_count` when `account_memberships` exists, `total_count`; ordered `created_at DESC, id DESC`. |
| `kit_admin_list_subscriptions(p_status TEXT, p_provider TEXT, p_limit INTEGER, p_offset INTEGER)` | Billing subscriptions with optional status/provider filters, `currency::text`, `total_count`; ordered `created_at DESC, id DESC`. |
| `kit_admin_list_payments(p_status TEXT, p_provider TEXT, p_limit INTEGER, p_offset INTEGER)` | Billing payments with optional status/provider filters, `currency::text`, `total_count`; ordered `created_at DESC, id DESC`. |
| `kit_admin_list_jobs(p_queue TEXT, p_limit INTEGER, p_offset INTEGER)` | Queue jobs (`id`, `queue::text`, `attempts`, UTC-cast `reserved_at`/`available_at`/`created_at`, `total_count`); optional queue equality; ordered `id DESC`; no `payload`. |
| `kit_admin_list_failed_jobs(p_queue TEXT, p_limit INTEGER, p_offset INTEGER)` | Failed jobs (`id`, `job_id::text`, `connection::text`, `queue::text`, `left(error, 500) AS error_summary`, UTC-cast `failed_at`, `total_count`); optional queue equality; ordered `failed_at DESC, id DESC`; no `payload`. |

---

## 5. Native Inertia Platform Administration, Dual-Gate Authz & Secret Redaction

### 5.1 Dual-Gate `require_platform_admin`

`crates/kit-admin/src/authz.rs::require_platform_admin(actor, permission)` returns
`Result<UserId, AdminError>` in this strict order:

1. `actor.user_id` is `None` → `AdminError::Unauthenticated` (**HTTP 401**).
2. `!actor.is_authenticated()` → `AdminError::Unauthenticated` (**401**).
3. `!actor.is_platform_admin` → `AdminError::Forbidden(...)` (**403**). This check runs
   **before** the permission check, so an organization owner holding `"*"` (or explicit
   `admin.*` names) but `is_platform_admin == false` ALWAYS receives **403**; tenant roles
   never grant platform administration.
4. `!actor.has_permission(permission)` → `AdminError::Forbidden(...)` (**403**) naming the
   missing permission.
5. Success returns the actor's `UserId`.

Every `AdminService` public method starts with this guard (or delegates to one that does),
so HTTP routing/middleware mistakes cannot widen access.

### 5.2 Separate Admin Navigation

`admin_navigation_for(actor, prefix)` is strictly separate from
`kit_core::registries::NavigationRegistry`:

- `NavigationRegistry::visible_for` filters by permission alone, so an organization owner
  holding `"*"` would see anything registered there.
- `AdminServiceProvider` registers **no** admin entries in `NavigationRegistry` (tests
  assert the shared registry contains no `admin.*` IDs and is empty even for a full
  platform admin).
- `admin_navigation_for` returns `Vec::new()` unless the actor is authenticated **and**
  `is_platform_admin`; then filters entries by each entry's `admin.*` permission.
- Canonical nav IDs (`ADMIN_NAV_IDS`, length 7): `admin.dashboard`,
  `admin.users`, `admin.accounts`, `admin.billing`, `admin.flags`, `admin.audit`,
  `admin.jobs`; ordered priorities `100..=106`; hrefs are `{normalize_prefix(prefix)}`,
  `/users`, `/accounts`, `/billing`, `/flags`, `/audit`, `/jobs` with icons `gauge`,
  `users`, `building`, `credit-card`, `flag`, `scroll-text`, `list-checks`.
- `normalize_prefix(prefix)` trims whitespace, strips leading `/` and `\`, strips trailing
  `/`, maps empty to `/admin`, and prefixes a single `/`. Protocol-relative inputs such as
  `//evil.com` or `/\evil.com` normalize to `/evil.com`, so navigation hrefs and `303
  Location` headers always stay local absolute paths.

### 5.3 Permissions

`kit-admin` registers 10 permissions (all prefixed `admin.`, module `admin`):

| Permission | Description | Used by |
|---|---|---|
| `admin.access` | Open the platform administration area | `GET {base}` dashboard, admin nav |
| `admin.users.read` | List and read platform users | `GET {base}/users`, `GET {base}/users/{id}` |
| `admin.users.manage` | Change user-level platform state | `POST {base}/users/{id}/platform-admin` |
| `admin.accounts.read` | List and read accounts across tenants | `GET {base}/accounts` |
| `admin.billing.read` | Read subscription and payment overviews | `GET {base}/billing` |
| `admin.billing.manage` | Record platform-administrator billing notes | `POST {base}/billing/audit-note` (separate from read so a read-only billing auditor can never append to any table, including audit) |
| `admin.flags.read` | Read feature flags and experiment results | `GET {base}/flags`, `GET {base}/experiments/{key}/results` |
| `admin.flags.manage` | Create, update, and delete flags, rules, and experiments | all flag/experiment mutations |
| `admin.audit.read` | Read the append-only platform audit log | `GET {base}/audit` |
| `admin.jobs.read` | Read queued and failed jobs | `GET {base}/jobs` |

`kit-flags` separately registers `flags.read` ("Evaluate feature flags and experiment
assignments") and `flags.manage` ("Manage feature flags, experiments, exposures, and
outcomes") in module `flags`. These are distinct from `admin.flags.*`: the admin UI uses
`admin.flags.*`; runtime evaluation/experiment HTTP APIs use `flags.read`/`flags.manage`.

### 5.4 Route Tables

#### 5.4.1 `kit-flags` API routes (`register_api_routes` / `register_api_routes_with_prefix`)

`register_api_routes` calls `register_api_routes_with_prefix(route, "/api")`.
`register_api_routes_with_prefix` trims whitespace, strips trailing `/`, adds a leading
`/` when missing, and uses `""` when the prefix is empty. All handlers require an
authenticated `ActorContext` with `user_id` (`401` otherwise).

| Method | Default path | Auth / permission | Request & response |
|---|---|---|---|
| `GET` | `/api/flags/evaluate/{key}` | authenticated; evaluates for the actor (`user_id`, `active_account_id`) | `200 {"flagKey": ..., "released": bool}` |
| `POST` | `/api/experiments/{key}/assign` | authenticated; explicit subject other than self requires `flags.read` | Optional JSON object body `{subjectType, subjectKey}` (or empty/absent = self user); `200 {"assignment": {experimentKey, variant, subjectType, subjectKey} | null}` |
| `POST` | `/api/experiments/{key}/exposures` | authenticated; explicit subject other than self, or any `account` subject, requires `flags.manage` (self user allowed without it); explicit `variant` requires `flags.manage` | JSON `{subjectType?, subjectKey?, variant?}`; records assignment-derived or explicit exposure; `200 {"ok": true}`; `409` when not assigning / outside traffic / variant conflict |
| `POST` | `/api/experiments/{key}/outcomes` | same write authorization as exposures; explicit `variant` requires `flags.manage` | JSON `{subjectType?, subjectKey?, variant?, outcomeKey (required), value?, idempotencyKey?}`; without `variant`, looks up the subject's recorded exposure (`409` when none); `200 {"ok": true, "recorded": bool}` |

Strict parsing: unknown body shapes are `400`; `value` must be a finite JSON number within
`[-1e15, 1e15]` (normalized `-0.0 → 0.0`); aliases accept camelCase and snake_case for
`subjectType`/`subjectKey`/`outcomeKey`/`idempotencyKey`; invalid subject type or UUID
key is `400`; `subjectType` and `subjectKey` must be supplied together.

#### 5.4.2 `kit-admin` Inertia + JSON routes (`register_admin_routes` / `register_admin_routes_with_prefix`)

`register_admin_routes` calls `register_admin_routes_with_prefix(route, "/admin")`. The
prefix is normalized once by `normalize_prefix`; mutation handlers receive that base and
build `303` `Location` headers from it. All `GET` page handlers render through
`render_page(props)` (`InertiaPage::COMPONENT`), returning an Inertia page; mutation
handlers return `303 See Other` to `{base}{path}` when `X-Inertia: true` (case-insensitive
literal `"true"`) and JSON (`200`) otherwise.

| # | Method | Path (`{base}` default `/admin`) | Permission | Response / component |
|---|---|---|---|---|
| 1 | `GET` | `{base}` | `admin.access` | Inertia `Admin/Dashboard` (`AdminDashboardPageProps`) |
| 2 | `GET` | `{base}/users` | `admin.users.read` | Inertia `Admin/Users` (`AdminUsersPageProps`) |
| 3 | `GET` | `{base}/users/{id}` | `admin.users.read` | Inertia `Admin/UserDetail` (`AdminUserDetailPageProps`); invalid user UUID → `400` |
| 4 | `POST` | `{base}/users/{id}/platform-admin` | `admin.users.manage` | JSON `{ok, user}` or `303` to `{base}/users/{id}`; body `{isPlatformAdmin}` |
| 5 | `GET` | `{base}/accounts` | `admin.accounts.read` | Inertia `Admin/Accounts` (`AdminAccountsPageProps`) |
| 6 | `GET` | `{base}/billing` | `admin.billing.read` | Inertia `Admin/Billing` (`AdminBillingPageProps`) |
| 7 | `POST` | `{base}/billing/audit-note` | `admin.billing.manage` | JSON `{ok, action: "admin.billing.note_recorded"}` or `303` to `{base}/billing`; body `{accountId, subject, note}` |
| 8 | `GET` | `{base}/flags` | `admin.flags.read` | Inertia `Admin/Flags` (`AdminFlagsPageProps`) |
| 9 | `POST` | `{base}/flags` | `admin.flags.manage` | JSON `{ok, flag}` or `303` to `{base}/flags`; `CreateFlagInput` |
| 10 | `PUT` | `{base}/flags/{key}` | `admin.flags.manage` | JSON `{ok, flag}` or `303` to `{base}/flags`; `UpdateFlagInput` |
| 11 | `DELETE` | `{base}/flags/{key}` | `admin.flags.manage` | JSON `{ok, deleted}` or `303` to `{base}/flags` |
| 12 | `POST` | `{base}/flags/{key}/rules` | `admin.flags.manage` | JSON `{ok, flagKey}` or `303` to `{base}/flags`; `UpsertFlagRuleInput` |
| 13 | `DELETE` | `{base}/flags/{key}/rules/{rule_id}` | `admin.flags.manage` | JSON `{ok, flagKey, ruleId}` or `303` to `{base}/flags`; invalid rule UUID → `400` |
| 14 | `POST` | `{base}/experiments` | `admin.flags.manage` | JSON `{ok, experiment}` or `303` to `{base}/flags`; `CreateExperimentInput` |
| 15 | `PUT` | `{base}/experiments/{key}` | `admin.flags.manage` | JSON `{ok, experiment}` or `303` to `{base}/flags`; `UpdateExperimentInput` |
| 16 | `DELETE` | `{base}/experiments/{key}` | `admin.flags.manage` | JSON `{ok, deleted}` or `303` to `{base}/flags` |
| 17 | `GET` | `{base}/experiments/{key}/results` | `admin.flags.read` | JSON `ExperimentResultsDto` |
| 18 | `GET` | `{base}/audit` | `admin.audit.read` | Inertia `Admin/Audit` (`AdminAuditPageProps`) |
| 19 | `GET` | `{base}/jobs` | `admin.jobs.read` | Inertia `Admin/Jobs` (`AdminJobsPageProps`) |

Request parsing:

- **Strict JSON bodies:** `body_map`/`parse_object_body` require a loaded UTF-8 body,
  reject blank/empty, syntactically invalid JSON, and any non-object JSON (`[1,2]`, `null`,
  string, number) with `400`. `parse_body<T>` then deserializes the whole object and
  rejects wrong-shape payloads with `400` naming the invalid payload.
- **Authorization before validation in mutation handlers:** every mutation calls
  `require_admin(request, permission)` (401/403) before reading path parameters or the
  body, so unauthorized callers see `401`/`403` rather than a `400` that could leak UUID
  or payload validity (verified for non-object JSON bodies, malformed user UUIDs, malformed
  rule UUIDs).
- **Strict query parsing:** query strings are percent/`+` decoded; unknown/malformed
  values are rejected with `400` instead of dropped. `page`/`perPage` must be positive
  integers; `adminOnly` accepts `true|1|on` / `false|0|off`; `actorId`/`accountId` must be
  UUIDs; `from`/`to` must be RFC 3339 and `from <= to`; `kind` must be `personal` or
  `organization`. Alias keys (`adminOnly`/`admin_only`, etc.) only fall back when the
  primary key is absent/blank; a present-but-invalid primary parameter never falls back.
  Pagination clamps page `>= 1` and `per_page` to `1..=100` (default `25`).

### 5.5 Secret Redaction (`crates/kit-admin/src/audit.rs`)

All audit metadata and failed-job error summaries pass through recursive redaction:

- `SECRET_MARKERS: [&str; 33]` = `password`, `passwd`, `secret`, `token`, `apikey`,
  `privatekey`, `accesskey`, `clientsecret`, `authorization`, `cookie`, `credential`,
  `recoverycode`, `totp`, `passphrase`, `signature`, `webhooksecret`, `hashkey`, `piikey`,
  `ssn`, `taxid`, `cpf`, `cnpj`, `creditcard`, `cardnumber`, `sessionid`, `jwt`, `bearer`,
  `otp`, `signingkey`, `encryptionkey`, `dsn`, `connectionstring`, `pixkey`; plus separate
  `SECRET_MARKERS_EXTRA = ["cvv", "cvc"]` (35 total markers).
- Keys normalize via lowercase + strip non-ASCII-alphanumerics (`clientSecret`,
  `client_secret`, `Client-Secret` → `clientsecret`); if the normalized key equals or
  contains any marker, the entire value becomes `"[redacted]"`.
- `redact_audit_metadata` preserves arrays' order/length and scalar values, but replaces
  containers at depth `>= MAX_REDACTION_DEPTH` (**16**) with `"[truncated]"`.
- Every remaining string also goes through `scrub_secret_string`, which runs in order:
  1. `scrub_pem_blocks`: replaces `-----BEGIN ...-----END-----` blocks with
     `"[redacted-pem]"` (consumes through the closing dashes; unterminated block redacts to
     end of string).
  2. `scrub_uri_credentials`: for any `scheme://user:pass@host` authority containing `:`
     before `@`, replaces the userinfo with `[redacted]@`; bare `user@host` and `@` in
     paths stay untouched.
  3. `scrub_bearer_tokens`: case-insensitive `Bearer <token>` (word boundary before
     `bearer`, whitespace then token until next whitespace) becomes `Bearer [redacted]`.
- `AdminFailedJobDto.errorSummary` is additionally scrubbed with `scrub_secret_string`
  when mapping rows, because `failed_jobs.error` can contain DSNs or bearer tokens even
  though only `left(error, 500)` is exposed.

### 5.6 `AdminService` Surface

`AdminService::new(flags: FlagsService, audit: Option<AuditRegistry>)` exposes:
`flags()`, `dashboard`, `list_users`, `get_user`, `set_platform_admin`, `list_accounts`,
`billing_overview`, `record_billing_audit_note`, `list_flags`, `list_experiments`,
`experiment_results`, `flags_page`, `create_flag`, `update_flag`, `delete_flag`,
`upsert_flag_rule`, `delete_flag_rule`, `create_experiment`, `update_experiment`,
`delete_experiment`, `audit_page`, `jobs_page`. Module-level helpers include
`empty_pagination`, `MAX_AUDIT_SUBJECT_LEN = 200`, and note length limit 2,000 characters.

`set_platform_admin` refuses promotion of an anonymized user (`Conflict`), refuses
demoting the last remaining active platform administrator (`Conflict`), acquires `FOR
UPDATE` on the target user and on the active-admin set, and requires the host
`users.is_platform_admin` column (`InvalidInput` when absent). `FailedJobRow` mapping
scrubs `error_summary` as noted above.

`AdminError` status mapping: `Unauthenticated` → `401`, `Forbidden` → `403`,
`InvalidInput` → `400`, `NotFound` → `404`, `Conflict` → `409`, `Flags` delegates to
`FlagsError::status_code()`, `Audit`/`Database` → `500`; `public_message()` never leaks
raw SQL text.

---

## 6. `ts-rs` Inertia Page Contracts & Deterministic Exports

`kit-flags::exports`:

- `FLAGS_TYPE_FILES: [&str; 15]` (alphabetical):
  `CreateExperimentInput.ts`, `CreateFlagInput.ts`, `ExperimentDto.ts`,
  `ExperimentResultsDto.ts`, `ExperimentStatus.ts`, `ExperimentSubjectType.ts`,
  `ExperimentVariant.ts`, `FeatureFlagDto.ts`, `FlagRuleDto.ts`, `FlagScopeType.ts`,
  `OutcomeMetricsDto.ts`, `UpdateExperimentInput.ts`, `UpdateFlagInput.ts`,
  `UpsertFlagRuleInput.ts`, `VariantResultsDto.ts`.
- `export_flags_types(out_dir)` exports those 15 files via `ts_rs::Config`, then writes
  **`flags.ts`** (header `// @generated by kit-flags — DO NOT EDIT MANUALLY.` plus 15
  sorted, extensionless `export type { Name } from './Name';` lines) and returns the sorted
  list of 16 filenames. Deterministic, `bigint`-free, and never writes `index.ts`.

`kit-admin::exports`:

- `ADMIN_OWNED_TYPE_FILES: [&str; 24]` (alphabetical):
  `AccountsFilter.ts`, `AdminAccountDto.ts`, `AdminAccountsPageProps.ts`,
  `AdminAuditPageProps.ts`, `AdminBillingPageProps.ts`, `AdminDashboardPageProps.ts`,
  `AdminFailedJobDto.ts`, `AdminFlagsPageProps.ts`, `AdminJobDto.ts`,
  `AdminJobsPageProps.ts`, `AdminPaymentDto.ts`, `AdminSubscriptionDto.ts`,
  `AdminUserDetailDto.ts`, `AdminUserDetailPageProps.ts`, `AdminUserDto.ts`,
  `AdminUsersPageProps.ts`, `AuditEventDto.ts`, `AuditFilter.ts`, `AuditFilterDto.ts`,
  `BillingFilter.ts`, `JobsFilter.ts`, `PaginationMeta.ts`, `PaginationParams.ts`,
  `UsersFilter.ts`.
- `ADMIN_TYPE_FILES: [&str; 33]` = the 24 owned files plus the 9 `kit-flags` types
  referenced by `AdminFlagsPageProps`: `ExperimentDto.ts`, `ExperimentResultsDto.ts`,
  `ExperimentStatus.ts`, `ExperimentVariant.ts`, `FeatureFlagDto.ts`, `FlagRuleDto.ts`,
  `FlagScopeType.ts`, `OutcomeMetricsDto.ts`, `VariantResultsDto.ts` (exported with
  identical bytes to `export_flags_types`).
- `export_admin_types(out_dir)` exports all 33 `.ts` files and writes **`admin.ts`**
  (header `// @generated by kit-admin — DO NOT EDIT MANUALLY.`, only the 24 owned types
  sorted alphabetically with extensionless imports), returning the 34 sorted filenames.

Coexistence & determinism:

- `export_core_types` owns `index.ts`; `kit-flags` owns `flags.ts`; `kit-admin` owns
  `admin.ts`. None overwrite one another when called in sequence into one directory.
- Tests assert byte-for-byte identical output across repeated runs, alphabetical file and
  barrel ordering, every `import type` resolving to an exported file, and **zero `bigint`**
  in any generated file.
- All 8 `Admin/*` `InertiaPage` components (`impl InertiaPage for ...`) and their props:

| Component (`COMPONENT`) | Props type | `.ts` file |
|---|---|---|
| `Admin/Dashboard` | `AdminDashboardPageProps` | `AdminDashboardPageProps.ts` |
| `Admin/Users` | `AdminUsersPageProps` | `AdminUsersPageProps.ts` |
| `Admin/UserDetail` | `AdminUserDetailPageProps` | `AdminUserDetailPageProps.ts` |
| `Admin/Accounts` | `AdminAccountsPageProps` | `AdminAccountsPageProps.ts` |
| `Admin/Billing` | `AdminBillingPageProps` | `AdminBillingPageProps.ts` |
| `Admin/Flags` | `AdminFlagsPageProps` | `AdminFlagsPageProps.ts` |
| `Admin/Audit` | `AdminAuditPageProps` | `AdminAuditPageProps.ts` |
| `Admin/Jobs` | `AdminJobsPageProps` | `AdminJobsPageProps.ts` |

- **`#[ts(type = "number")]` instead of `bigint`:** `crates/kit-admin/src/dto.rs` has 17
  occurrences (all `i64` counters/IDs, e.g. `PaginationMeta.total`, dashboard counts,
  `accountCount`, `memberCount`, `amountMinor`, `refundedMinor`, `AdminJobDto.id`,
  `AdminFailedJobDto.id`); `crates/kit-flags/src/dto.rs` has 6 (`total_outcomes`,
  `unique_converted_subjects`, `unique_exposures`, `total_exposures`,
  `total_unique_exposures`, and related result counters). `AuditEventDto.metadata` uses
  `#[ts(type = "Record<string, unknown>")]`. Serialization is `camelCase` throughout.

---

## 7. Cross-Family Review Ledger & Exact Verification Results

### 7.1 Review Ledger

| Review | Reviewer | Outcome | Findings & resolution |
|---|---|---|---|
| `W2B` (`kit-flags`) | `gemini-helium xhigh` | `CHANGES_REQUIRED` | 0 Blockers, 6 Majors, 10 Minors. Majors 1–6 and Minors 7–15 remediated in `W3B`; Minor 16 was resolved when `kit-admin` consumed `kit-flags` (transactional `*_in_tx` surface). |
| `W3A` (`kit-admin`) | `gemini-helium xhigh` | `CHANGES_REQUIRED` | 1 Blocker, 5 Majors, 8 Minors → all 14 remediated in `W3C` (including the `*_in_tx` helpers added to `kit-flags/src/service.rs`). |
| `W3D` (combined re-check) | `gemini-helium high` | **`APPROVE`** | 0 Blockers, 0 Majors, 4 non-blocking Minors. Two one-line polishes applied immediately: `scrub_pem_blocks` closing offset (`after_end + END.len()`) and `first_param` `.filter` inside `find_map`. Remaining 2 minors recorded as optional follow-ups in §8. |

### 7.2 Exact Verification Results

Environment: branch `feat/p2-admin-flags`, base `39db89f`; fresh `postgres:17-alpine`
container `p2-admin-flags-verify-55473` bound to `127.0.0.1:55473`, removed after the run.

- `cargo clippy -p kit-flags -p kit-admin --all-targets -- -D warnings` → **exit `0`**
  (`CLIPPY_EXIT=0`), with 1 workspace manifest notice: `warning: unused workspace
  dependency kit-admin` at `Cargo.toml:32` (clears once `kit-cli`/app wires `kit-admin`).
- `cargo tree -p kit-flags -p kit-admin --locked | grep -E '(^| )(native-tls|openssl-sys|ring|openssl) v'`
  → **`ZERO_FORBIDDEN_DEPS`**.
- `grep -rn 'unsafe' crates/kit-flags/src crates/kit-admin/src` → only:
  - `crates/kit-flags/src/lib.rs:13:#![forbid(unsafe_code)]`
  - `crates/kit-admin/src/lib.rs:16:#![forbid(unsafe_code)]`
- `git diff --stat 39db89f -- tools/kit-cli templates/vue-shell crates/kit-core crates/kit-auth crates/kit-tenancy crates/kit-billing`
  → **empty** (no changes to these areas; `kit-cli`/Vue pages explicitly out of scope).
- `KIT_PG_PORT=55473 cargo test -p kit-flags -p kit-admin --locked -- --test-threads=1`
  → **exit `0`** (`TEST_EXIT=0`), **86 passed; 0 failed; 0 ignored**:

  ```text
  kit-admin unittests src/lib.rs:          38 passed; 0 failed; 0 ignored (0.04s)
  kit-admin tests/postgres_admin.rs:       24 passed; 0 failed; 0 ignored (2.45s)
  kit-flags unittests src/lib.rs:          12 passed; 0 failed; 0 ignored (0.04s)
  kit-flags tests/postgres_flags.rs:       12 passed; 0 failed; 0 ignored (1.11s)
  Doc-tests kit_admin:                      0 passed; 0 failed (0.00s)
  Doc-tests kit_flags:                      0 passed; 0 failed (0.00s)
  ```

---

## 8. Wave 2.2 Integration Guide & Known Caveats

### 8.1 Integration Steps

1. **Register providers:** add `FlagsServiceProvider::new()` (runtime flags API/service)
   and/or `AdminServiceProvider::new()` (admin pages + audit + flags). Registering
   `AdminServiceProvider` alone already nests `KitCoreServiceProvider` and
   `FlagsServiceProvider`; `Providers::expand` deduplicates by `TypeId`, so booting all
   three still runs each once (`KitCoreBootState::count() == 1`).
2. **Run migrations as `migrator_admin`:** apply `2026_12_20_000060`,
   `2026_12_20_000061`, `2026_12_20_000070`, `2026_12_20_000071` in order
   (`migrate --database admin --force`). Serve **all runtime traffic strictly as
   `app_user`** (`NOSUPERUSER NOBYPASSRLS NOINHERIT`); never connect the app pool as the
   schema owner or a `BYPASSRLS` role.
3. **Bridge authentication + platform-admin flags:** host middleware must insert a
   `kit_core::tenancy::ActorContext` extension carrying `user_id`, `is_authenticated()`,
   `is_platform_admin`, and the actor's permission set (including `admin.*` and
   `flags.read`/`flags.manage`) into every request. Mount Inertia middleware
   (`inertia::middleware(...)`) so `render_page` responses satisfy Inertia protocol
   requirements (asset version, shared props, `X-Inertia` handling).
4. **Render admin navigation separately:** call `admin_navigation_for(&actor, prefix)`
   (or mount in your shell layout props) alongside tenant
   `NavigationRegistry::visible_for(&actor)`. Never copy `admin.*` items into the shared
   navigation registry, or wildcard organization owners would see platform admin links.
5. **Wire deterministic type exports:** call `export_flags_types(out_dir)` and
   `export_admin_types(out_dir)` from the `export-types` CLI command into the same
   generated types directory as `kit_core::exports::export_core_types` (`index.ts`,
   `flags.ts`, and `admin.ts` coexist). Keep the generated files checked/regenerated in CI
   (byte-for-byte deterministic, zero `bigint`).
6. **Author native frontend pages:** implement the 8 `Admin/*` Inertia components
   (`Admin/Dashboard`, `Admin/Users`, `Admin/UserDetail`, `Admin/Accounts`,
   `Admin/Billing`, `Admin/Flags`, `Admin/Audit`, `Admin/Jobs`) in the project's chosen
   frontend (Vue default, Svelte or React) against the exported props contracts; reuse the
   existing shell/components. No separate React runtime is introduced by these crates.

### 8.2 Known Caveats & Follow-Ups

- **Framework JSON pre-parse ordering:** `laravel-rust-http` pre-parses bodies sent with
  `content-type: application/json`, returning `400` on syntactically malformed JSON (e.g.
  `{bad`) before reaching handlers — no mutation runs and no audit row is written. Handler
  level `403`-before-`400` still holds for valid-but-wrong-shape JSON (`[1,2]`, `null`,
  `{}`) and malformed UUID path parameters on mutation routes (authorization is checked
  before body/path parsing).
- **Optional W3D follow-up — deadlock elimination:** `set_platform_admin` locks the target
  user row `FOR UPDATE`, then locks the active-admin set `ORDER BY id FOR UPDATE`. A
  bidirectional lock ordering (`ORDER BY id FOR UPDATE` across the combined target+
  admin set) would eliminate the theoretical `40P01` deadlock between two concurrent
  promotions/demotions.
- **Optional W3D follow-up — exposure/variant race:** `update_experiment_in_tx` locks the
  experiment row `FOR UPDATE`, while `record_exposure_inner` reads the experiment and
  inserts exposures without `FOR SHARE`; adding `SELECT ... FOR SHARE` on the experiment
  row in `record_exposure_inner` closes the narrow concurrent variant-removal race.
- **Workspace manifest warning:** `unused workspace dependency kit-admin` at
  `Cargo.toml:32` is expected until Wave 2.2 wires `kit-admin` into `kit-cli`, the app
  crate, or `kit-integration-tests`. It clears automatically once a member consumes it.
- **Out-of-scope frontend/CLI work:** `tools/kit-cli` and `templates/vue-shell` (including
  adding `Admin/*` routes/pages and wiring the export commands) were intentionally not
  modified in Wave 2.1; any resulting `unused` note or type-export wiring is part of the
  Wave 2.2 integration follow-up, not a regression in these crates.
