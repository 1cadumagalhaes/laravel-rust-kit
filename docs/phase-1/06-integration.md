# Phase 1 — Wave 1.3: Integration, Unified Migrations, E2E & Hardened Docker Smoke

Status: completed (submitted for Captain acceptance on `phase1/integrate`) | Date: 2026-12-20 | Branch: `phase1/integrate` | Base: `7b1251c`

---

## 1. Executive Summary & Scope Compliance

Wave 1.3 `P1-Integrate` reconciles and wires all Phase 1 modules (`kit-auth`, `kit-tenancy`, `kit-billing`, `kit-billing-stripe`, `kit-billing-abacatepay`, and `kit-mail-smtp`) through `tools/kit-cli` and `templates/vue-shell/` against PostgreSQL 17, verifies end-to-end runtime and hardened Docker behavior, remediates all cross-family review findings, and records full workspace green verification (`383 passed; 0 failed; 0 ignored`).

### 1.1 Commit Log (`7b1251c..HEAD`)

| Commit | Workstream | Summary |
|---|---|---|
| `90cabf0` | W1C (`kit-billing`) | Reorder migrations (`000020..000021`), revoke `PUBLIC` + conditional `accounts(id)` FKs, add `http.rs` (env cipher, RBAC routes, raw-body webhooks), configurable `KIT_PG_PORT` |
| `ef41b5d` | W1A (`kit-auth`) | Add `000006_grant_auth_app_user.rs`, `AuthServiceProvider::from_env()`, move `export_auth_types` barrel to `auth.ts` with coexistence test, configurable `KIT_PG_PORT` |
| `b2a9264` | W1B (`kit-tenancy`) | Reconcile `users` DDL and grants, register `000010..000011` in `TenancyServiceProvider`, add `ensure_personal_account` and `http.rs`, configurable `KIT_PG_PORT` |
| `a6a204c` | W2A (`kit-cli` + `vue-shell`) | Add `000000_create_framework_tables.rs`, 4-crate `export-types` (47 files), real `src/modules/registered.rs` wiring, `--billing-providers` on `add`, remove mock kit from `generate_and_smoke.rs` |
| `1b615ac` | Docker hardening | Move `COPY vendor ./vendor` before `RUN cargo chef cook --release --locked --recipe-path recipe.json` in `templates/vue-shell/Dockerfile` |
| `e339cd0` | W2B (`vue-shell` TS/Vue) | Split `types/pages.ts` (core only) + `types/{auth,tenancy,billing}.ts`, add `lib/webauthn.ts`, `Auth/MagicLink.vue`, `Billing/Overview.vue`, align all pages/routes to `ts-rs` DTOs |
| `1ca8167` | Test sync | Include `Billing/Overview.vue` and `types/billing.ts` in `tools/kit-cli/tests/add_flow.rs` |
| `f780fe2` | W3A-v2 (`kit-integration-tests`) | Add workspace member `crates/kit-integration-tests` (4 full-stack E2E tests) and register optional `DATABASE_ADMIN_URL` as named connection `admin` in `templates/vue-shell/src/config/database.rs` |
| `9a4b58e` | Pre-review polish | Server-side `provider_customer_id` lookup for `POST /billing/portal` when omitted and document `DATABASE_ADMIN_URL=` in `templates/vue-shell/.env.example` |
| `aa9c4c2` | Review remediation | Remediate all Review A Majors (1–4) + Minors 2–5 and Review B Major 1 + Minors 2–4; add `/billing/portal` E2E coverage (`portal=ok`) |
| *(this commit)* | Docs | Add `docs/phase-1/06-integration.md` evidence report |

### 1.2 Closed-Scope Compliance

- `git diff --stat 7b1251c..HEAD -- crates/kit-core crates/kit-mail-smtp PRODUCT.md ARCHITECTURE.md ROADMAP.md AGENTS.md LICENSE prototypes docs/phase-0` exited `0` with empty output (`0` files changed, `0` insertions, `0` deletions).
- `git ls-files '*.env*' '**/.env*'` returned only `prototypes/skeleton/.env.example` and `templates/vue-shell/.env.example`.
- `Cargo.lock` and `templates/vue-shell/package-lock.json` are committed; zero `node_modules/` or `public/build/` artifacts are tracked or left behind; no `git push` was executed.

---

## 2. Unified Migrations & Shared Schema Reconciliation (PostgreSQL 17)

Full SaaS applications execute **11 ordered migrations** onto an empty PostgreSQL 17 database with zero duplicate names and zero DDL conflicts:

| Order | Migration | Source | Key DDL, Grants & RLS |
|---|---|---|---|
| 1 | `2026_12_19_000000_create_framework_tables` | `templates/vue-shell` | Creates `cache`, `cache_locks`, `jobs`, `failed_jobs`, `job_batches`, `job_batch_jobs`; `REVOKE ALL FROM PUBLIC`; conditional DML to `app_user` + explicit `GRANT USAGE, SELECT ON SEQUENCE jobs_id_seq, failed_jobs_id_seq TO app_user` |
| 2–6 | `2026_12_19_000001..000005` | `kit-auth` | Creates `users` (`CREATE TABLE IF NOT EXISTS users` + `ADD COLUMN IF NOT EXISTS updated_at`) and auth tables |
| 7 | `2026_12_19_000006_grant_auth_app_user` | `kit-auth` | Revokes `PUBLIC` on the 7 auth tables and conditionally grants `SELECT, INSERT, UPDATE, DELETE` to `app_user` |
| 8 | `2026_12_19_000010_create_tenancy_tables` | `kit-tenancy` | Registered in `TenancyServiceProvider`; `CREATE TABLE IF NOT EXISTS users` + `ADD COLUMN IF NOT EXISTS updated_at`; conditional `app_user`/`migrator_admin` grants; `ENABLE + FORCE RLS` |
| 9 | `2026_12_19_000011_create_tenancy_rbac_tables` | `kit-tenancy` | Creates RBAC tables with conditional grants and `ENABLE + FORCE RLS` |
| 10 | `2026_12_19_000020_create_billing_tables` | `kit-billing` | Creates billing tables (`billing_plans`, `billing_plan_prices`, `billing_customers`, `billing_subscriptions`, `billing_payments`, `billing_webhook_events`, `account_entitlements`) |
| 11 | `2026_12_19_000021_create_billing_rls` | `kit-billing` | `ENABLE + FORCE RLS` on 4 tenant tables, `SECURITY DEFINER` `billing_resolve_account_id` (`SET search_path = pg_catalog, public`, revoked from `PUBLIC`), `REVOKE ALL FROM PUBLIC`, conditional `app_user` grants, and **5 conditional idempotent FKs** to `public.accounts(id)` inside `IF to_regclass('public.accounts') IS NOT NULL` (`ON DELETE RESTRICT` on `billing_customers`, `billing_subscriptions`, `billing_payments`, `account_entitlements`; `ON DELETE SET NULL` on nullable `billing_webhook_events.account_id`) |

### 2.1 Dual-Role Separation & RLS Verification

- `templates/vue-shell/src/config/database.rs` registers optional `DATABASE_ADMIN_URL` as the named `admin` connection (for `migrate --database admin --force` as `migrator_admin` `BYPASSRLS`), while keeping `DATABASE_URL` fail-closed as the default runtime connection (`app_user` `NOBYPASSRLS NOINHERIT`).
- Verified in `test_01_unified_migrations_and_rls` and `test_03_full_saas_e2e` on PostgreSQL 17:
  - `app_user` attempting to read/write `_migrations` fails with **`SQLSTATE 42501`**.
  - Unscoped queries under `app_user` return **`0`** rows across all **`10`** RLS-enforced tables.
  - Cross-tenant queries scoped to Tenant A see **`0`** Tenant B rows across all **`10`** RLS-enforced tables.

---

## 3. Real Module Wiring (`tools/kit-cli` + `templates/vue-shell`) & `ts-rs` Alignment

### 3.1 Source-Owned Modular Delegation

- `src/app.rs` and `src/bin/export_types.rs` delegate exclusively to kit-managed `src/modules/registered.rs`, so `kit-cli add billing` never patches `src/app.rs`.
- Generated `src/modules/registered.rs` wires:
  - Real `ServiceProvider`s (`kit_auth::AuthServiceProvider::from_env()`, `kit_billing::BillingServiceProvider`, `AppBillingAdaptersProvider`, `kit_tenancy::TenancyServiceProvider::new(tenancy_config())`, `kit_mail_smtp::KitMailSmtpServiceProvider` when `--mail-driver smtp`).
  - Cross-module `RoleCatalog` (`member` excluded from `billing.manage`, `account.update`, `members.invite`).
  - Fail-closed env validation inside `AppBillingAdaptersProvider::config` (`BILLING_ENVIRONMENT`, `BILLING_MERCHANT_COUNTRY`, `kit_billing::http::build_cipher_from_env`) recording errors for `boot()`.
  - `bridge_auth_middleware` bridging `kit_auth::AuthUser` -> `kit_tenancy::http::attach_tenant_context` with `crate::config::kit::DEFAULT_LOCALE` (zero trust in `x-actor-*` headers; malformed/blank `x-account-id` returns `400 Bad Request`).
  - `register_web_routes` inside `web` (session + CSRF) and `register_public_routes` outside CSRF for raw-body billing webhooks (`/webhooks/billing/stripe`, `/webhooks/billing/abacate-pay`).
  - `export_module_types` combining all 4 crates deterministically.
- `kit-cli add billing --billing-providers stripe,abacatepay` backfills Billing Vue pages (`Overview.vue`, `Payments.vue`, `Plans.vue`, `Subscription.vue`), `types/billing.ts`, billing-only generated TS files, and `src/policies/billing.rs` while leaving customized files byte-identical (`CUSTOM_FILES_BYTE_IDENTICAL=6`, `managedFilesClean=true`).

### 3.2 Deterministic `ts-rs` Export & Vue/TypeScript Verification

- **4 coexisting barrels** (`index.ts`, `auth.ts`, `tenancy.ts`, `billing.ts`) — **`47` `.ts` files** in `templates/vue-shell/resources/js/types/generated/`.
- Combined SHA-256 (`LC_ALL=C ls -1 *.ts | xargs sha256sum | sha256sum`): `2259abfa6a395d95a3cec1829555e261796ba2440a326910b04d63abefe27295`.
- Type split: `types/pages.ts` (core only, importing `./generated`), `types/auth.ts`, `types/tenancy.ts`, `types/billing.ts` (no duplicated DTOs, no `any`, no `*.vue` wildcard shim, no hardcoded billing provider IDs).
- New helpers/pages: `lib/webauthn.ts`, `pages/Auth/MagicLink.vue` (GET-safe POST confirm form, `auth.magicLinkConfirmDescription`), `pages/Billing/Overview.vue`.
- Frontend checks:
  - Post-remediation `templates/vue-shell`: `npm ci --no-audit --no-fund` (`99` packages), `npx vue-tsc --noEmit` exit `0`, `npm run build` exit `0` (**`743ms`**), `node_modules/` and `public/build/` removed cleanly.
  - W2B initial alignment: `vue-tsc --noEmit` exit `0`, `npm run build` exit `0` (`737ms`); generated lean app passed `vue-tsc --noEmit` + `npm run build` (`447ms`).
  - Negative contract-drift proof (W2B): mutating `LoginPageProps.canMagicLink` and `BillingOverviewPageProps.merchantCountry` produced `DRIFT_EXIT=2` with **`6`** `TS2339` errors across `Login.vue`, `Billing/Overview.vue`, `Billing/Payments.vue`, and `Billing/Plans.vue`; restored cleanly via `kit-cli export-types` (empty diff, `vue-tsc` exit `0`).

---

## 4. Full-Stack E2E Integration Suite (`crates/kit-integration-tests`)

Isolated ports: PostgreSQL `55445`, App HTTP `18015`, SMTP stub `11027`, plus ephemeral localhost Axum mocks for Stripe and AbacatePay v2.

Verbatim post-remediation `PROOF` lines (`KIT_PG_PORT=55445 cargo test -p kit-integration-tests -- --nocapture --test-threads=1`, **`4 passed; 0 failed; 0 ignored`**, exit `0`; `21.12s` inside full workspace run / `32.60s` standalone `--nocapture`):

```text
PROOF unified_migrations_and_rls: pg_port=55445 migrations=11 fks=5 rls_tables=10 app_user_migrations_sqlstate=42501 unscoped_rows=0
PROOF lean_internal_tool_e2e: up=200 ready=200 account_mode=personal_only org_create=403 billing_get=404 stripe_webhook=404 billing_tables=0
PROOF full_saas_e2e: auth=ok magic_link_smtp=ok totp=ok passkey_es256=ok rbac_403=ok rls_tables=10 stripe_dedup=true abacate_new_id_dedup=true refund_revoke=ok portal=ok
PROOF customized_lean_add_billing_e2e: CUSTOM_FILES_BYTE_IDENTICAL=6 managed_clean=true check_warnings_denied=ok export_types=billing.ts
```

### 4.1 `/billing/portal` End-to-End Coverage (`portal=ok`)

Verified in `test_03_full_saas_e2e` against mocked `POST /v1/billing_portal/sessions`:
1. Before checkout (no `billing_customers` row): `404 Not Found`, **`0`** Stripe portal calls.
2. Immediately after checkout (row holds `pending_customer:*` placeholder): `404 Not Found`, **`0`** Stripe portal calls.
3. After Stripe `customer.subscription.created` webhook reconciles `cus_e2e_alpha`, omitting `provider_customer_id`: `200 OK`, mock received **`1`** call with `customer=cus_e2e_alpha`.
4. With mismatched client-supplied `provider_customer_id: "cus_other_tenant"`: `404 Not Found`, mock call count remained **`1`** (provider not called).

---

## 5. Hardened Docker E2E Smoke Test (W3B)

Isolated ports: PostgreSQL `55446`, App HTTP `18016`. Staging used vendored path deps (`./vendor/kit`, 7 crates, `Cargo.lock` 503 packages) with pre-built frontend assets removed before Docker build context copy.

- **`Dockerfile` hardening (`1b615ac`):** all 3 base images pinned with `@sha256` digests; `COPY vendor ./vendor` precedes `RUN cargo chef cook --release --locked --recipe-path recipe.json`; `resources/` and `public/` absent from `builder`; stripped binary; runtime user `uid=10001(app) gid=10001(app)`.
- **Build & image metrics:**
  - Cold build (`--no-cache`): exit `0`, **`186.83 s`**.
  - Cached rebuild (comment edit in `welcome.rs`): exit `0`, **`13.57 s`** (**`-92.7%`**; `#19 [builder 3/8] RUN cargo chef cook --release --locked --recipe-path recipe.json` confirmed `CACHED`).
  - Final image size: **`204,730,360 bytes` (`195.25 MiB`)** (`sha256:9039642ab4c3c69dca21742217f95ea760c333c21b1c7465491b4b011bab3e6e`).
  - Runtime identity: `uid=10001(app) gid=10001(app) groups=10001(app)`.
- **Live container probes** (11 migrations as `migrator_admin`, runtime as `app_user` `NOBYPASSRLS`):
  - `/up`: `200`
  - `/ready`: `200` (`{"status":"ready","database":"ok"}`) -> PG stopped: `/up` `200`, `/ready` **`503`** (`{"status":"degraded","database":"unavailable"}`) -> PG restarted: `/ready` `200` in `1s`
  - `/api/version`: `200` (`{"laravel":"0.4.0"}`)
  - `/build/manifest.json`: `200`; `assets/AppLayout-BOwNRgFH.js` `200` (`102,252 B`); `assets/app-BCmt0clt.css` `200` (`34,704 B`)
  - `docker stop -t 10 p1-integrate-docker-app`: exit code **`0`** (`STATUS=exited`, `OOM=false`), graceful shutdown log observed.
- **Additive/lean checks (W3B):** lean app (`personal`/`auth,tenancy`) passed `RUSTFLAGS="-D warnings" cargo check --all-targets` (`46.97s`), `vue-tsc --noEmit`, `npm run build` (`2.02s`); `kit-cli add billing --billing-providers stripe,abacatepay` preserved custom markers in `src/app.rs` and `resources/css/app.css` (`managedFilesClean: true`).
- **Cleanup proof:** all `p1-integrate*` containers, images, networks, volumes, and `/tmp/w3b-*` removed and verified empty.

---

## 6. Post-Remediation Workspace Verification Matrix (`aa9c4c2`)

| Check | Result | Duration / Details |
|---|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings` | **exit `0`** | `16.87s`, zero warnings |
| `cargo tree --locked` forbidden-dependency scan (`openssl-sys\|native-tls\|boring\|laravel-cashier\|laravel-fortify\|laravel-passkey\|icu_experimental`) | **exit `0`** | `ZERO_FORBIDDEN_DEPS` |
| `KIT_PG_PORT=55445 cargo test --workspace --locked -- --test-threads=1` | **exit `0`** | **`383 passed; 0 failed; 0 ignored`** |
| `templates/vue-shell`: `npm ci && npx vue-tsc --noEmit && npm run build` | **exit `0`** | `99` packages, `743ms` build, cleaned |
| Docker cleanup (`ps -a`, `images`, `network ls`, `volume ls` filtered `p1-integrate*`) | **empty** | `p1-integrate-final-pg-55445` removed |

### 6.1 Per-Crate Workspace Test Counts

| Crate | Passed | Failed | Ignored | Breakdown |
|---|---:|---:|---:|---|
| `kit-auth` | 92 | 0 | 0 | `40` lib + `10` `pg_auth_core` + `9` `pg_magic_links` + `9` `pg_passkeys` + `8` `pg_social_and_mail` + `16` `unit_contracts` |
| `kit-billing` | 55 | 0 | 0 | `23` lib + `32` `postgres_billing` |
| `kit-billing-abacatepay` | 32 | 0 | 0 | `32` `contract` |
| `kit-billing-stripe` | 33 | 0 | 0 | `33` `contract` |
| `kit-cli` | 29 | 0 | 0 | `3` lib + `23` `add_flow` + `3` `generate_and_smoke` |
| `kit-core` | 53 | 0 | 0 | `53` lib |
| `kit-integration-tests` | 4 | 0 | 0 | `4` `e2e_integration` |
| `kit-mail-smtp` | 28 | 0 | 0 | `14` lib + `4` `auth_mailer` + `1` `envelope` + `5` `failures` + `4` doc-tests |
| `kit-tenancy` | 57 | 0 | 0 | `47` lib + `10` `postgres_integration` |
| **Total** | **383** | **0** | **0** | All doc-tests ok |

---

## 7. Cross-Family Review Ledger & Phase 2 Follow-Ups

| Review | Reviewer | Scope | Initial Verdict | Resolution |
|---|---|---|---|---|
| Review A | `antigravity / gemini-helium` (`xhigh`) | DeepSeek Flash slices (`kit-auth`, `kit-tenancy`, `kit-cli`, Docker) | `CHANGES_REQUIRED` (0 Blockers, 4 Majors, 5 Minors) | All 4 Majors + Minors 2–5 fixed in `aa9c4c2` |
| Review B | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`high`) | Helium slices (`kit-billing`, `vue-shell` alignment, `kit-integration-tests`) | `APPROVE` (0 Blockers, 1 Major test gap, 3 Minors) | Major 1 + all 3 Minors fixed in `aa9c4c2` |
| Re-Check | `antigravity / gemini-helium` (`high`) | `git diff 9a4b58e..HEAD` (`aa9c4c2`) | **`APPROVE`** (`8/8 PASS`, 0 Blockers, 0 Majors) | Settled |

### 7.1 Remediations Applied in `aa9c4c2`

- **Review A Major 1:** `crates/kit-tenancy/src/http.rs` rejects blank/malformed `x-account-id` with `400 Bad Request` (`parse_account_header` + unit test).
- **Review A Major 2:** `crates/kit-auth/src/provider.rs` fails closed on unknown `MAIL_MAILER`, unknown `SMTP_TLS`, and invalid auth booleans (`env_config_error` / `mail_config_error` checked in `boot()`, + 3 unit tests).
- **Review A Major 3:** `tools/kit-cli/src/ops.rs` parses `BILLING_ENVIRONMENT` and `BILLING_MERCHANT_COUNTRY` strictly inside `AppBillingAdaptersProvider::config` with `self.record_error(...)` and removes the duplicate `configure_app` billing block (`add_flow.rs` and `generate_and_smoke.rs` updated).
- **Review A Major 4:** `crates/kit-tenancy/src/provider.rs` rejects invalid non-empty `APP_URL` always and rejects missing or `http://localhost` `APP_URL` when `APP_ENV=production` (+ 3 unit tests; `Env::default()` dev/test compatibility preserved).
- **Review A Minors 2–5:** Strict `SMTP_TLS` match and unified sender defaults (`auth@example.test` / `APP_NAME` / `Laravel Rust Kit`) in `tools/kit-cli/src/ops.rs`; dead `"tenancy.manage"` check removed in `tools/kit-cli/templates/policies/tenancy.rs`; explicit `jobs_id_seq, failed_jobs_id_seq` grant in `2026_12_19_000000_create_framework_tables.rs`; `crate::config::kit::DEFAULT_LOCALE` in `bridge_auth_middleware`.
- **Review B Major 1:** Full `/billing/portal` E2E coverage in `crates/kit-integration-tests/tests/e2e_integration.rs` (4 states + `portal=ok`).
- **Review B Minors 2–4:** Excluded `pending_customer:%` in `crates/kit-billing/src/service.rs` and derived/validated customer server-side in `crates/kit-billing/src/http.rs`; switched `ServerGuard::spawn` stdout/stderr to `Stdio::null()`; replaced `auth.magicLinkDescription` fallback with `auth.magicLinkConfirmDescription` in `Auth/MagicLink.vue` and `lib/i18n.ts`.

### 7.2 Non-Blocking Phase 2 Follow-Ups

1. **Review A Minor 1:** Backfill generated TS types for `auth`/`tenancy` in `module_scaffold_files` (matching `billing`) or omit their barrels when installing `tenancy` incrementally onto an `auth`-only scaffold (`tools/kit-cli/src/ops.rs`).
2. **Re-check Minor 1:** Extend production loopback check in `crates/kit-tenancy/src/provider.rs` beyond `http://localhost` to also reject `https://localhost` and `127.0.0.1`.
3. **Re-check Minor 2:** Fail closed for invalid `SMTP_TLS` in synchronous `configure_app` even for apps without `kit-auth` (`tools/kit-cli/src/ops.rs:550-553`; auth-enabled apps already fail closed in `AuthServiceProvider::boot`).
4. **Re-check Minor 3 (cosmetic):** Align indentation of `tools/kit-cli/src/ops.rs:351-389` from 4 spaces to 8 spaces (generated code unaffected).
