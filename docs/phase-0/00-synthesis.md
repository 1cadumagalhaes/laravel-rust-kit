# Phase 0 — Captain Synthesis & Phase 1 Readiness Decisions

Date: 2026-12-19 | Branch: `main` | Status: **GO for Phase 1 (`v0.1` wave)** — all 4 operator decisions approved (2026-12-19).

All four parallel Phase 0 validation workstreams completed in isolated worktrees, passed cross-family reviews (DeepSeek Flash ↔ Gemini Helium), complied with `AGENTS.md` model governance, and were merged cleanly into local `main` via `--no-ff` with zero conflicts. No `.env` secrets are tracked (only `prototypes/skeleton/.env.example`); all five `Cargo.lock` files are committed.

---

## 1. Merged Phase 0 Artifacts

| Workstream | Commit / Merge | Report(s) | Key Verified Results |
|---|---|---|---|
| **P0-A** — Skeleton, PG & Docker | `472a4dd` → `09fde12` | [01-skeleton-docker.md](01-skeleton-docker.md) | `laravel-rust = "=0.4.0"` + Postgres 17 (`2/2` tests); Docker `cargo-chef` `181.11 s` cold → `21.15 s` cached (**−88.3%**); runtime image `193.36 MiB` (pure-Rust TLS/PG, zero `libssl`/`libpq`); upstream PRs `#1267`, `#1142`, `#631`, `#309` open/`dirty` (unshipped); OTel is traces-only; `reverb` is an optional Cargo feature |
| **P0-B** — `^0.4` Crates Audit | `a300d62` → `488b6c0` | [02-crates-audit.md](02-crates-audit.md) | `16/16` matrix cells check+test exit `0` (`41/41` `combined-postgres`, `5/5` `magic_link`, `5/5` `mail_drivers`), single `laravel-rust v0.4.0` graph; **CRITICAL** fail-open webhook in `laravel-cashier 0.6.0`; hard `i64` UUIDv7 blockers in `laravel-passkey`, `laravel-sanctum`, and `laravel-cashier`; no native SMTP mail driver in `0.4.0` |
| **P0-C** — Modules, `kit-cli`, Rust→TS & Vue UI | `483bad3` → `803ced9` | [03-module-contracts-ui.md](03-module-contracts-ui.md) | `kit-core` + `kit-mod-*` crates + source-owned scaffold + `kit-cli` (`.kit/manifest.json` SHA-256 + sorted `registered.rs`); `clippy -D warnings` exit `0`, `28/28` PG tests (`CUSTOM_FILES_BYTE_IDENTICAL_OK`); `ts-rs 12.0.1` negative drift proof fails `vue-tsc` (`TS2339`); Vue UI recommendation: `shadcn-vue@2.9.0` + `reka-ui@2.12.0` + Tailwind v4 (**29/30**, MIT) |
| **P0-D** — Unified Account, RLS, GCS & Billing Matrix | `baa0c0e` → `f4dbac7` | [04-tenancy-gcs.md](04-tenancy-gcs.md), [05-billing-matrix.md](05-billing-matrix.md) | Unified `Account` schema (UUIDv7) + PG 17 RLS pooling **`11/11`** (**Conditional-Go**, `zero_state_leak=true`, 48-task concurrent stress clean); `laravel-rust 0.4.0` `Disk` is closed → `StorageDriver` trait + GCS **`49/49`** (`20/29` Google V4 vectors byte-exact); 4-provider billing matrix verified (Polar.sh has **no Brazil payouts**) |

---

## 2. Cross-Thread Reconciliations (Captain Decisions)

1. **`spatie-laravel-package-tools 0.1.10`**
   - P0-B rated `Adopt` (MIT, compiles cleanly, useful `InstallCommand` ergonomics).
   - P0-C verified it lacks a `postgres` feature (enabling `database` alone hits `laravel-rust` `compile_error!` unless the app enables a driver) and adds minimal sugar over native `ServiceProvider`.
   - **Decision:** **Use native `laravel::foundation::ServiceProvider` directly** (nested under `AppModulesServiceProvider` → `RegisteredModulesProvider`, which deduplicates nested `TypeId` additions). Revisit `spatie-laravel-package-tools` only if it adds a `postgres` feature and we need shared `InstallCommand` helpers beyond `kit-cli`.

2. **Stripe & `laravel-cashier 0.6.0`**
   - P0-D recommended auditing `laravel-cashier 0.6.0` before adopting it directly behind `BillingProvider`.
   - P0-B proved `laravel-cashier 0.6.0` has a **CRITICAL fail-open webhook verifier** (skips signature check when `STRIPE_WEBHOOK_SECRET` is unset/empty at `webhook.rs:145-154`), zero `evt_*` deduplication (`:234-289`), `i64` PK/FK blockers incompatible with UUIDv7 `Account`, implicit subscription-as-entitlement coupling, and heavy `icu_experimental`/`printpdf`/Vue 2.6.10 CDN baggage.
   - **Decision:** **Build-in-House thin typed Stripe adapter** behind our provider-independent `BillingProvider` trait (fail-closed signature verification, order-tolerant reconciliation, and a separate `entitlements` projection). Note on webhook deduplication reconciling [02-crates-audit.md](02-crates-audit.md) vs. [05-billing-matrix.md](05-billing-matrix.md): `02-crates-audit.md:943` used `billing_events(provider, event_id)` as Stripe-specific shorthand, while `05-billing-matrix.md:104,266,299` proves `(provider, event_id)` uniqueness alone breaks on AbacatePay (manual redelivery emits a new `id`). **Locked multi-provider dedup schema:** `billing_webhook_events` with `UNIQUE (provider, environment, dedup_key)` (SHA-256 `dedup_key`) and nullable audit-only `provider_event_id`. Reuse only the five verified low-level patterns from Cashier: raw-body constant-time HMAC verification (multi-`v1=`), form-pair flattening, path-segment encoding, ISO-4217 minor-unit table, and API version pinning.

---

## 3. Locked Technical Baselines for Phase 1 (`v0.1` Wave)

- **Framework & Build:** `laravel-rust = "=0.4.0"`, Rust `1.99+` (edition `2024`), committed `Cargo.lock`, PostgreSQL `17+`, multi-stage `cargo-chef` Docker build. Phase 1 applies P0-A hardening: swap upstream React template for Vue/Inertia, move `npm ci` before `COPY resources public` and keep static assets out of the Rust `builder` stage, pin base images by `@sha256`, replace fallback `APP_KEY`/DB passwords with required env checks, and add `/ready` DB probe alongside kernel-level `/up` liveness.
- **Module Architecture & Installer:** Versioned crates (`kit-core`, `kit-mod-*`) + source-owned app shell, policies, and pages + `kit-cli` (`.kit/manifest.json` SHA-256 + sorted `src/modules/registered.rs`). Phase 1 adds kit-managed `src/policies/registered.rs` so `kit-cli add` needs no manual edits to `src/policies/mod.rs`.
- **Rust → TS Inertia Contracts:** **`ts-rs 12.0.1`** with deterministic `export_types` binary + `vue-tsc` CI drift check (`specta` rejected because `specta-serde` emits optional fields instead of always-present `null`). Standardize `jiff 1.0` UTC ISO-8601 `#[ts(type = "string")]` helpers. Keep `laravel-rust-wayfinder` / upstream `#631` on watchlist.
- **Audited Crate Matrix:**
  - **Wrap:** `laravel-fortify 0.7.0` (`Feature::Passkeys` disabled — note `laravel-passkey` stays a transitive Cargo dep while Fortify is wrapped), `spatie-laravel-permission 0.1.7` (custom UUIDv7 `RoleModel`/`PermissionModel`; app-side membership verification mandatory before passing `account_id` because `Subject.team_id` is caller-asserted and unverified by the crate), `spatie-laravel-activitylog 0.2.6` (Phase 2, `.without_migrations()` + project-owned `jsonb`/`account_id` migration, escalate to build-in-house if UUIDv7 PK/tamper-evident LGPD audit required), `spatie-laravel-query-builder 0.1.3` (Phase 2, clamped `IN`/`sort`/`include`/`per_page`), `laravel-mcp 0.5.0` (Phase 2, recheck `#1142`, strict origin + auth + rate limits).
  - **Build-in-House:** Passkeys (over `webauthn-rs` with UUIDv7 `Account`/`User`), Magic Links (`magic_link_tokens` + signed URL pre-filter + atomic `UPDATE … RETURNING`, GET confirmation writes nothing), `api_tokens` (Phase 2, `~200–350 LoC` SHA-256 + `ct_eq` + explicit scopes), and all 4 billing adapters (`Stripe`, `AbacatePay v2`, `Woovi`, `Polar.sh` via `reqwest` + `standardwebhooks 1.4.2`).
  - **Rejected / Dropped:** `laravel-rust-fortify 0.4.0` (`E0464` lib-name & duplicate migration collision with `laravel-fortify`), `laravel-cashier 0.6.0`, `laravel-sanctum 0.4.1`, `laravel-passkey 0.5.0` (runtime `i64` models), `polar-sh 0.1.2` (stale pre-`2026-09-08`), `abacatepay-rust-sdk 0.1.12` (pre-v2).
- **Tenancy & PostgreSQL RLS (`Conditional-Go`):** Unified `Account` schema (UUIDv7, `CHECK (kind IN ('personal', 'organization'))`, partial unique index for one personal account per user) plus 4 mandatory RLS invariants:
  1. App runtime pool always connects as `app_user` (`NOSUPERUSER NOBYPASSRLS NOINHERIT`, DML-only); migrations and platform-admin bypass use a separate `migrator_admin` connection.
  2. Every tenant-owned SQL operation runs through `with_tenant_tx` using transaction-local `set_config(..., true)`; session-scoped `SET` / `set_config(..., false)` is forbidden.
  3. Tenant middleware verifies membership via narrow `SECURITY DEFINER app_account_role` (or equivalent), never trusting client headers; background jobs carry explicit `account_id` defense-in-depth.
  4. `ENABLE` + `FORCE ROW LEVEL SECURITY` with fail-closed `NULLIF(current_setting('app.current_account_id', true), '')::uuid` policies on every tenant-owned table, enforced by regression tests.
- **Storage & GCS:** `laravel-rust 0.4.0`'s `Disk` struct is closed; define a pluggable `StorageDriver` trait. Phase 1 uses the hybrid strategy recommended in P0-D: keep `StorageDriver` as the app contract, wrap `object_store 0.14.3` (`ObjectStoreDriver`) for portable local/S3/GCS operations, and retain the direct `GOOG4-RSA-SHA256` V4 signer where needed.
- **Observability, Mail & Upstream Gaps:** `opentelemetry` is traces-only (add explicit `tracing::instrument(skip_all, fields(tenant.id = ...))`, separate metrics/logs pipeline; Reverb is uninstrumented). Auth mail uses an `AuthMailer` trait over `laravel::mail` (`resend`, `ses`, `log`, `failover`, `custom` — **no native SMTP driver** in `0.4.0`). Polar.sh payouts exclude Brazil (document prominently in generator prompts/docs).

---

## 4. Approved Operator Decisions for Phase 1 (`2026-12-19`)

| # | Decision | Approved Choice | Notes |
|---|---|---|---|
| 1 | **Project license** | **MIT** | Matches `laravel-rust` and all audited crates; add root `LICENSE` in `P1-Core` |
| 2 | **Vue UI stack** | **`shadcn-vue@2.9.0` + `reka-ui@2.12.0` + Tailwind v4** | 29/30 score, MIT, source-owned, React/Svelte parity |
| 3 | **Phase 1 billing providers** | **Stripe + AbacatePay v2** | Both implemented in Phase 1 (`v0.1`) via thin in-house adapters behind `BillingProvider`; Polar.sh and Woovi follow in Phase 2 (`v0.2`) |
| 4 | **Transactional auth mail & SMTP** | **`AuthMailer` (`log`, `resend`, `ses`) + `kit-mail-smtp` (`lettre` + rustls)** | Included in Phase 1 as a thin pure-Rust `Transport` crate (zero OpenSSL/native-tls) for local Mailpit and self-hosted SMTP |
