# Phase 2 — Wave 2.2: Integration, Unified Migrations, Vue Pages, E2E & Hardened Docker Smoke

Status: completed (submitted for Captain / independent reviewer acceptance on `feat/p2-integrate`) | Date: 2026-12-20 | Branch: `feat/p2-integrate` | Base: `main` @ `1430739` (19 workspace members)

---

## 1. Executive Summary & Hygiene Compliance

Wave 2.2 `P2-Integrate` integrates all Phase 1 and Phase 2 crates (`kit-auth`, `kit-tenancy`, `kit-billing`, `kit-billing-stripe`, `kit-billing-abacatepay`, `kit-billing-polar`, `kit-billing-woovi`, `kit-mail-smtp`, `kit-storage`, `kit-privacy`, `kit-notifications`, `kit-oauth`, `kit-api`, `kit-mcp`, `kit-flags`, `kit-admin`) into `tools/kit-cli`, `templates/vue-shell/`, and `crates/kit-integration-tests/` on PostgreSQL 17. It adds native Vue 3 Inertia pages for every Phase 2 module plus the replaceable tenant-scoped `Projects` sample module, verifies full-stack E2E and hardened Docker runtime behavior, resolves all cross-family review findings (`PASS 0/0/0` on both Re-Check 5A and Re-Check 5B), and passes the workspace quality gate (`808 passed; 0 failed; 0 ignored`).

### 1.1 Commit Log (`1430739..HEAD`)

| Commit | Workstream | Summary |
|---|---|---|
| `f9372de` | Wave 1B | Add 8 permission-based policy templates (`tools/kit-cli/templates/policies/`), replaceable sample `Projects` module + RLS migration (`2026_12_20_000080_create_projects_table.rs`), and `.env.example` Phase 2 placeholders |
| `e30cdda` | Wave 1A | Wire raw-body `/webhooks/billing/{polar,woovi}`, Woovi `PIX_AUTOMATIC_*` subscription routing, Phase 1 §7.2 `APP_URL` loopback checks, `ShellProps.admin_navigation`, and `kit-notifications` `active_account_id` guard |
| `4af473e` | Wave 2 (`kit-cli`) | Full Phase 2 catalog (11 sorted modules, topological deps), 4 billing providers, Phase 1 §7.2 CLI fixes, Wave 2.1 app wiring (`src/modules/registered.rs`), 11-crate `export-types` (124 `.ts` files, 0 `bigint`), and `Projects` demo wiring |
| `49b6536` | Wave 3A (`vue-shell`) | Native Vue 3 Inertia tenant pages (`Projects/Index`, `Notifications/{Index,Preferences}`, `Storage/Index`, `Settings/{Privacy,Connections,ApiKeys}`), 4-provider `Billing/*` polish (Woovi card fix), `AppSidebar.vue` Platform Admin section, `SettingsLayout.vue` |
| `5b15f24` | Wave 3B (`vue-shell`) | 8 native Vue 3 Inertia Platform Admin pages (`Admin/{Dashboard,Users,UserDetail,Accounts,Billing,Flags,Audit,Jobs}.vue`), `types/{admin,flags}.ts`, and `lib/i18n-admin.ts` |
| `6a77816` | Cleanup | Unify `adminEnMessages` / `adminPtBrMessages` directly into `lib/i18n.ts` without circular imports |
| `a250338` | Wave 3C (`kit-integration-tests`) | Add `tests/phase2_e2e.rs` (5 PG 17 E2E tests), update `e2e_integration.rs` RLS count (`10 -> 11` for `projects`), and wire all 14 test-only workspace crates in `[dev-dependencies]` (zero unused workspace dependency warnings) |
| `dc4e43d` | Remediation R2 (`vue-shell`) | Remediate Review 5A/5B Vue findings: `fetch()` + `csrfHeaders()` for billing mutations, notifications filter preservation on mark-read, remove dead `i18n-admin` imports in 8 `Admin/*.vue`, a11y (`sr-only`, `aria-haspopup="dialog"`, sibling Admin `<nav>`), localized enums/409, strict URL checks, past-expiry rejection, prefix refetch after upload |
| `1a468ac` | Remediation R1 (Rust/CLI/E2E) | Remediate Review 5A findings: remove `flags.read`/`flags.manage` from tenant `RoleCatalog` (attach only for DB-backed `is_platform_admin`), strict MCP origin quota assertions (`== 0`), hardened loopback parsing (`/` & `\`, `IpAddr`, mapped/unspecified, `127.1`), fail-closed partial billing env validation, qualified `projects.rs` ordering + `account_id` predicates, `add_flags_then_admin_has_no_type_conflict` test |
| *(this commit)* | Docs | Add `docs/phase-2/06-integration.md` evidence report |

### 1.2 Hygiene Compliance

- `git ls-files '*.env*' '**/.env*'` returned only `prototypes/skeleton/.env.example` and `templates/vue-shell/.env.example`.
- `Cargo.lock` and `templates/vue-shell/package-lock.json` are committed.
- `templates/vue-shell/node_modules/` and `templates/vue-shell/public/build/` are removed and untracked.
- Zero temporary Docker containers, images, or networks matching `p2-integrate*` remain.
- Zero `git push` commands executed.

---

## 2. Billing Multi-Provider Wiring & Phase 1 §7.2 Fixes

- **Polar & Woovi webhooks (`crates/kit-billing/src/http.rs`):** Added raw-body routes `/webhooks/billing/polar` and `/webhooks/billing/woovi` outside CSRF alongside `stripe` and `abacate-pay`, dispatching to `BillingProviderId::Polar` and `BillingProviderId::Woovi` (verified with dispatch unit test and PG 17 E2E).
- **Woovi Pix Automatic routing (`crates/kit-billing/src/service.rs`):** Updated `classify_webhook_event` so `event_lower.contains("pix_automatic")` routes `PIX_AUTOMATIC_*` events to `reconcile_subscription_by_id` instead of falling through to `ignored`. Covered by unit tests and PG 17 `PIX_AUTOMATIC_APPROVED` reconciliation + entitlement test (`status = processed`).
- **Production `APP_URL` loopback rejection (`crates/kit-tenancy/src/provider.rs`):** Extended `validate_provider_base_url` beyond `http://localhost` to reject `https://localhost`, `127.0.0.1`, `[::1]`, unspecified (`0.0.0.0`, `[::]`), IPv4-mapped loopback/unspecified (`[::ffff:127.0.0.1]`), shorthand `127.1`, and `\` authority splits (`['/', '\\']`).
- **`active_account_id` parity (`crates/kit-notifications/src/http.rs`):** Enforced `actor.active_account_id == Some(tenant.account_id)` matching `kit-oauth/src/http.rs`, with PG 17 regression test returning `403` when `active_account_id` is absent (`postgres_notifications.rs`).
- **Platform Admin shell prop separation (`crates/kit-core/src/inertia.rs`):** Added `#[serde(default)] pub admin_navigation: Vec<NavItemDto>` to `ShellProps`, keeping platform-admin navigation strictly separate from tenant `navigation`.

---

## 3. `tools/kit-cli` Phase 2 Catalog, Additive `add`, App Wiring & `export-types`

### 3.1 Catalog, Billing Providers & Policy Templates

- **11 sorted modules:** `admin`, `api`, `auth`, `billing`, `flags`, `mcp`, `notifications`, `oauth`, `privacy`, `storage`, `tenancy`, resolved in deterministic topological order (`topological_module_order`).
- **8 new permission-based policy templates** in `tools/kit-cli/templates/policies/`: `admin.rs`, `api.rs`, `flags.rs`, `mcp.rs`, `notifications.rs`, `oauth.rs`, `privacy.rs`, `storage.rs`.
- **4 individually selectable `--billing-providers`** (`kit new` and `kit add billing`): `stripe`, `abacate_pay`, `polar`, `woovi`. `AppBillingAdaptersProvider::config` fails closed in `boot()` if any provider webhook secret/key is configured without its primary credential (`STRIPE_API_KEY`, `ABACATEPAY_API_KEY`, `POLAR_ACCESS_TOKEN`, `WOOVI_APP_ID`).
- **Phase 1 §7.2 CLI follow-ups resolved:**
  1. `module_scaffold_files` backfills generated TypeScript files for `auth`, `tenancy`, and all Phase 2 modules (e.g., `ADMIN_OWNED_TYPE_FILES`), preventing missing TS imports during incremental `kit add` (verified by `add_flags_then_admin_has_no_type_conflict` in `tools/kit-cli/tests/add_flow.rs`).
  2. Fail-closed `SMTP_TLS` validation in generated apps even when `kit-auth` is absent (`AppSmtpConfigProvider`).
  3. Indentation aligned in `tools/kit-cli/src/ops.rs`.

### 3.2 Generated App Wiring (`src/modules/registered.rs`)

- **Storage + Privacy:** Shares one `SharedStorageDriver` between `StorageService` and manually bound `PrivacyService` (`PrivacyStorage::new(shared_driver.clone())`, `PostgresSoleOwnerGuard::new()` when tenancy is enabled else `NoopSoleOwnerGuard`, `PrivacyConfig::from_env(&env)?`). Signed download routes mount outside auth; web routes mount behind auth + CSRF + tenant.
- **Notifications + OAuth:** Binds `ChannelAuthorizerService` with `PostgresMembershipAuthorizer` and registers `register_broadcast_channels`. Binds `OAuthConnectionService` with `build_keyring_from_env` (`OAUTH_ENCRYPTION_KEY`, `OAUTH_ENCRYPTION_KEY_ID`, `OAUTH_ENCRYPTION_PREVIOUS_KEYS`) and explicit `allowed_redirect_origins`. Registers Phase 2 tenant permissions in `RoleCatalog`.
- **API + MCP:** Mounts `kit_api::register_web_routes` behind auth + CSRF + tenant; mounts `kit_api::register_api_routes` (`/api/openapi.json`); mounts `kit_mcp::register_mcp_routes_default` **outside CSRF** with `McpOriginMiddleware::from_container()` outermost (`403` before spending rate-limit quota) + `AuthenticateApiKey` + `PostgresRateLimiter` (never `InMemoryRateLimiter`) + `PostgresEntitlementChecker` into `McpServer::with_entitlements` when billing is enabled.
- **Admin + Flags:** Boots `FlagsServiceProvider` and `AdminServiceProvider` with `inertia::middleware(...)` and `ActorContext`. Passes `admin_navigation_for(&actor, prefix)` exclusively via `ShellProps.admin_navigation` — never into tenant `NavigationRegistry`. `flags.read` and `flags.manage` are **excluded** from tenant `RoleCatalog` and attached only inside `bridge_auth_middleware` when DB-backed `user.is_platform_admin == true` (verified by `403` assertions for non-admin org owners on cross-tenant experiment assign/exposures and explicit variant override).

### 3.3 Deterministic `export-types` (11 Crates)

- Wires all 11 crate exporters: `kit_core`, `kit_auth`, `kit_tenancy`, `kit_billing`, `kit_storage`, `kit_privacy`, `kit_notifications`, `kit_oauth`, `kit_api`, `kit_flags`, `kit_admin`.
- Regenerated `templates/vue-shell/resources/js/types/generated/`:
  - **File count:** `124` `.ts` files (including 11 extensionless barrels).
  - **`bigint` occurrences:** `0`.
  - **Combined SHA-256** (`LC_ALL=C ls -1 *.ts | xargs sha256sum | sha256sum`): `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`.

---

## 4. Unified Migrations & Shared Prefix Verification (PostgreSQL 17)

All enabled modules apply cleanly in one PostgreSQL 17 database (`26` migrations total, `21` FKs to `public.accounts(id)`, `21` `ENABLE + FORCE ROW LEVEL SECURITY` tables). Migrations execute strictly as `migrator_admin` (`BYPASSRLS`); all runtime HTTP traffic runs as `app_user` (`NOBYPASSRLS NOINHERIT`), verified to hit `SQLSTATE 42501` on `_migrations` and on `kit_audit_events` `UPDATE`/`DELETE`.

| # | Migration Name | Source |
|---:|---|---|
| 1 | `2026_12_19_000000_create_framework_tables` | `templates/vue-shell` |
| 2 | `2026_12_19_000001_create_auth_users_table` | `crates/kit-auth` |
| 3 | `2026_12_19_000002_create_auth_sessions_table` | `crates/kit-auth` |
| 4 | `2026_12_19_000003_create_social_identities_table` | `crates/kit-auth` |
| 5 | `2026_12_19_000004_create_user_passkeys_table` | `crates/kit-auth` |
| 6 | `2026_12_19_000005_create_magic_link_tokens_table` | `crates/kit-auth` |
| 7 | `2026_12_19_000006_grant_auth_app_user` | `crates/kit-auth` |
| 8 | `2026_12_19_000010_create_tenancy_tables` | `crates/kit-tenancy` |
| 9 | `2026_12_19_000011_create_tenancy_rbac_tables` | `crates/kit-tenancy` |
| 10 | `2026_12_19_000020_create_billing_tables` | `crates/kit-billing` |
| 11 | `2026_12_19_000021_create_billing_rls` | `crates/kit-billing` |
| 12 | `2026_12_19_000050_create_api_keys_tables` | `crates/kit-api` |
| 13 | `2026_12_19_000051_create_api_keys_rls` | `crates/kit-api` |
| 14 | `2026_12_20_000030_create_notifications_tables` | `crates/kit-notifications` |
| 15 | `2026_12_20_000030_create_storage_objects_table` | `crates/kit-storage` |
| 16 | `2026_12_20_000031_create_notifications_rls` | `crates/kit-notifications` |
| 17 | `2026_12_20_000031_create_storage_rls` | `crates/kit-storage` |
| 18 | `2026_12_20_000040_create_oauth_tables` | `crates/kit-oauth` |
| 19 | `2026_12_20_000040_create_privacy_tables` | `crates/kit-privacy` |
| 20 | `2026_12_20_000041_create_oauth_rls` | `crates/kit-oauth` |
| 21 | `2026_12_20_000041_create_privacy_rls` | `crates/kit-privacy` |
| 22 | `2026_12_20_000060_create_flags_tables` | `crates/kit-flags` |
| 23 | `2026_12_20_000061_grant_flags_app_user` | `crates/kit-flags` |
| 24 | `2026_12_20_000070_create_kit_audit_events_table` | `crates/kit-admin` |
| 25 | `2026_12_20_000071_create_admin_read_helpers` | `crates/kit-admin` |
| 26 | `2026_12_20_000080_create_projects_table` | `templates/vue-shell` (sample domain) |

### 4.1 Shared Timestamp Prefix Coexistence (`000030`/`000031`/`000040`/`000041`)

`laravel-rust-database 0.4.0` deduplicates and sorts migrations by **full migration name** (`BTreeMap<&'static str, &Migration>`). Consequently, the shared timestamp prefixes across `notifications`/`storage` (`2026_12_20_000030_*` and `000031_*`) and `oauth`/`privacy` (`2026_12_20_000040_*` and `000041_*`) do not collide and apply deterministically on one PG 17 database (`PROOF phase2_01_unified_migrations_and_rls_all_modules: ... migrations=26`).

---

## 5. Replaceable Sample Product Module (`Projects`)

Generated apps ship a lightweight, source-owned, **replaceable sample domain module** so a freshly booted SaaS demonstrates an end-to-end multi-tenant workflow instead of an empty shell:

- **Migration:** `templates/vue-shell/database/migrations/2026_12_20_000080_create_projects_table.rs` (`ENABLE + FORCE RLS`, `tenant_isolation`, `REVOKE ALL`, conditional `app_user` grants and conditional `accounts`/`users` FKs).
- **Backend:** `templates/vue-shell/src/modules/projects.rs` (`COMPONENT_INDEX = "Projects/Index"`, `GET/POST /projects`, `POST|PATCH /projects/{id}/toggle`, `DELETE /projects/{id}`, `with_tenant_tx`, qualified `ORDER BY projects.created_at DESC, projects.id DESC`, explicit `AND account_id =` predicates on `UPDATE`/`DELETE`, Inertia `303` vs JSON `201/200`).
- **Frontend & Types:** `templates/vue-shell/resources/js/types/projects.ts` and `templates/vue-shell/resources/js/pages/Projects/Index.vue`.

---

## 6. Native Vue 3 Inertia Component Contract Map & Frontend Verification

### 6.1 Component Contract Map (Phase 2 + Sample + Updated Billing)

| Backend `COMPONENT` Constant | Vue Page (`templates/vue-shell/resources/js/pages/`) | Props DTO / Source |
|---|---|---|
| `Projects/Index` | `Projects/Index.vue` | `ProjectsIndexPageProps` (`modules/projects.rs`) |
| `Notifications/Index` | `Notifications/Index.vue` | `NotificationsIndexPageProps` (`kit-notifications/src/dto.rs`) |
| `Notifications/Preferences` | `Notifications/Preferences.vue` | `NotificationsPreferencesPageProps` (`kit-notifications/src/dto.rs`) |
| `Storage/Index` | `Storage/Index.vue` | `StorageIndexPageProps` (`kit-storage/src/dto.rs`) |
| `Settings/Privacy` | `Settings/Privacy.vue` | `PrivacySettingsPageProps` (`kit-privacy/src/dto.rs`) |
| `Settings/Connections` | `Settings/Connections.vue` | `ConnectionsSettingsPageProps` (`kit-oauth/src/dto.rs`) |
| `Settings/ApiKeys` | `Settings/ApiKeys.vue` | `ApiKeysPageProps` (`kit-api/src/dto.rs`) |
| `Admin/Dashboard` | `Admin/Dashboard.vue` | `AdminDashboardPageProps` (`kit-admin/src/dto.rs`) |
| `Admin/Users` | `Admin/Users.vue` | `AdminUsersPageProps` (`kit-admin/src/dto.rs`) |
| `Admin/UserDetail` | `Admin/UserDetail.vue` | `AdminUserDetailPageProps` (`kit-admin/src/dto.rs`) |
| `Admin/Accounts` | `Admin/Accounts.vue` | `AdminAccountsPageProps` (`kit-admin/src/dto.rs`) |
| `Admin/Billing` | `Admin/Billing.vue` | `AdminBillingPageProps` (`kit-admin/src/dto.rs`) |
| `Admin/Flags` | `Admin/Flags.vue` | `AdminFlagsPageProps` (`kit-admin/src/dto.rs`) |
| `Admin/Audit` | `Admin/Audit.vue` | `AdminAuditPageProps` (`kit-admin/src/dto.rs`) |
| `Admin/Jobs` | `Admin/Jobs.vue` | `AdminJobsPageProps` (`kit-admin/src/dto.rs`) |
| `Billing/Overview` | `Billing/Overview.vue` | `BillingOverviewPageProps` (`kit-billing/src/dto.rs`) |
| `Billing/Plans` | `Billing/Plans.vue` | `kit-billing/src/http.rs` (4 providers, Woovi card bug fixed, `fetch()` + `csrfHeaders()`) |
| `Billing/Subscription` | `Billing/Subscription.vue` | `kit-billing/src/http.rs` (`fetch()` + `csrfHeaders()` cancel/portal, safe redirects) |
| `Billing/Payments` | `Billing/Payments.vue` | `kit-billing/src/http.rs` (provider column label formatting) |

- **Shell integration:** `composables/useShell.ts` exposes `adminNavigation` separately; `components/shell/AppSidebar.vue` renders a dedicated sibling `<nav :aria-label="t('nav.platformAdmin')">` **only** when `adminNavigation.length > 0`, with dynamic `adminRootPath` exact-match and `aria-haspopup="dialog"` on the mobile trigger. `layouts/SettingsLayout.vue` renders mobile pills for Privacy, Connections, and API Keys when present in navigation.
- **UI craft & hygiene:** Zero React runtime (`reactHits=0`), zero `any` (`anyHits=0`), semantic Tailwind v4 tokens supporting all 5 WCAG AA theme presets + light/dark modes.

### 6.2 Post-Remediation Frontend Build & i18n Parity (`1a468ac`)

- `cd templates/vue-shell && npm ci --no-audit --no-fund && npm run check`: exit **`0`** (`vue-tsc --noEmit` + `vite build`, `3097` modules built in **`735ms`**).
- **i18n parity (`lib/i18n.ts` + `lib/i18n-admin.ts`):** `totalEn=937`, `totalPt=937` (`baseEn=588`, `basePt=588`, `adminEn=349`, `adminPt=349`), `missingInPtBr=0`, `missingInEn=0`, `dupBaseEn=0`, `dupBasePt=0`, `dupAdminEn=0`, `dupAdminPt=0`, `overlapEn=0`, `overlapPt=0`.
- `templates/vue-shell/node_modules/` and `templates/vue-shell/public/build/` removed after verification.

---

## 7. Full-Stack PG 17 E2E Suite & Hardened Docker Smoke

### 7.1 `crates/kit-integration-tests` Verbatim `PROOF` Lines

From `phase2_e2e.rs` (`1a468ac`, `5 passed; 0 failed; 0 ignored`) and `e2e_integration.rs` (`4 passed; 0 failed; 0 ignored`):

```text
PROOF phase2_01_unified_migrations_and_rls_all_modules: pg_port=55466 migrations=26 fks_to_accounts=21 rls_tables=21 app_user_migrations_sqlstate=42501 unscoped_rows=0
PROOF phase2_02_four_provider_billing_and_polar_woovi_webhooks: providers=4 polar_status=processed woovi_event=PIX_AUTOMATIC_APPROVED woovi_status=processed woovi_subscription=active polar_subscription=active entitlements=4 bad_signature=401 duplicate_retries=idempotent
PROOF phase2_03_cross_tenant_rls_isolation_phase2_and_projects: projects_isolation=404 storage_isolation=404 signed_url_anonymous_bytes=match privacy_isolation=0 notifications_unread=a:1,b:0 channel_auth=a:200,b:403 oauth_isolation=404 api_key_isolation=404 flag_released=true experiment_variant=variant-a
PROOF phase2_04_platform_admin_gates_and_append_only_audit: owner_permissions=56 non_admin_pages=403 admin_navigation=[] promoted_pages=200 admin_nav_items=7 audit_action=admin.billing.note_recorded audit_rows=1 app_user_update=42501 app_user_delete=42501 trigger=append_only
PROOF phase2_05_mcp_outside_csrf_origin_rate_limit_entitlements: no_bearer=401 challenge="Bearer realm=\"mcp\"" bad_origin=403(-32003) origin_quota_buckets_unchanged=0 valid_calls=2 third=429 retry_after=Some("26") pg_rate_limit_rows=2 entitlement_missing=403(-32003) entitlement_granted=200
PROOF unified_migrations_and_rls: pg_port=55463 migrations=12 fks=5 rls_tables=11 app_user_migrations_sqlstate=42501 unscoped_rows=0
PROOF full_saas_e2e: auth=ok magic_link_smtp=ok totp=ok passkey_es256=ok rbac_403=ok rls_tables=11 stripe_dedup=true abacate_new_id_dedup=true refund_revoke=ok portal=ok
```

### 7.2 Hardened Docker Smoke (Full Phase 2 App, `a250338`)

Generated via `kit-cli new` with all 11 modules, 4 billing providers, and SMTP (`docker-smoke-app`). Note: Remediations R1 (`1a468ac`) and R2 (`dc4e43d`) did not touch `Dockerfile` or Cargo dependencies.

- **Build timings:** Cold `--no-cache`: **`149.9 s`** (`2.50 min`, exit `0`). Cached rebuild (1-line `welcome.rs` comment): **`11.6 s`** (**`-92.3%`**, **`12.9×` speedup**; `cargo chef cook --release --locked --recipe-path recipe.json`, `npm ci`, and `npm run build` all `CACHED`; release link `5.59 s`).
- **Image:** `sha256:48e9f6f85fdc92631a707e5af88a90ff616e22ef9b6444c6f9ae29bac2a548b5`, **`219,969,732 bytes` (`209.78 MiB`)**.
- **Binary & OpenSSL check:** Pre-strip `74,560,040 B` (`71.11 MiB`) -> post-strip `54,282,992 B` (`51.76 MiB`, `-27.2%`); `ldd` linked only `linux-vdso.so.1`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `ld-linux-x86-64.so.2` (**zero `libssl` / `libcrypto`**).
- **Runtime (PG 17.12-alpine):** `uid=10001(app) gid=10001(app)`, `26` migrations applied as `migrator_admin`, `46` public tables, `app_user` DML confirmed.
- **HTTP probes (7/7):** `GET /up` `200`, `GET /ready` `200` (`{"status":"ready","database":"ok"}`), `GET /` `200` (`data-page="app"`), `GET /api/openapi.json` `200` (`openapi: 3.1.0`, contains `"/mcp"`), `POST /mcp` `{}` no bearer `401` (outside CSRF), `POST /webhooks/billing/polar` `{}` `503` (outside CSRF), `POST /webhooks/billing/woovi` `{}` `503` (outside CSRF); contrast `POST /login` -> `403` (CSRF rejection).
- **Shutdown & cleanup:** `docker stop -t 10` -> `ExitCode=0`, `OOMKilled=false`, `0` panics. All temporary containers, images, networks, volumes, and `/tmp/p2-docker-smoke-*` removed and verified empty.

---

## 8. Post-Remediation Workspace Quality Gate (`1a468ac`)

| Check | Result | Details |
|---|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings` | **exit `0`** | **`ZERO_UNUSED_WS_DEPS`** (all 14 test-only crates in `crates/kit-integration-tests` `[dev-dependencies]`) |
| `cargo tree --workspace --locked \| grep -E '(^\| )(native-tls\|openssl-sys\|ring\|openssl) v'` | **clean** | **`ZERO_FORBIDDEN_DEPS`** |
| `KIT_PG_PORT=55467 cargo test --workspace --locked -- --test-threads=1` | **exit `0`** | **`808 passed; 0 failed; 0 ignored`** across 19 crates; container removed (`LEFTOVER_CONTAINERS=`) |
| `templates/vue-shell`: `npm ci --no-audit --no-fund && npm run check` | **exit `0`** | `3097` modules, `vite build` `735ms`, `937/937` i18n parity, cleaned |

### 8.1 Per-Crate Workspace Test Counts (PG 17, port `55467`)

| Crate | Passed | Failed | Ignored | Breakdown |
|---|---:|---:|---:|---|
| `kit-admin` | 62 | 0 | 0 | `38` lib + `24` `postgres_admin` |
| `kit-api` | 54 | 0 | 0 | `48` lib + `6` `postgres_api` |
| `kit-auth` | 97 | 0 | 0 | `40` lib + `10` `pg_auth_core` + `9` `pg_magic_links` + `9` `pg_passkeys` + `5` `pg_settings` + `8` `pg_social_and_mail` + `16` `unit_contracts` |
| `kit-billing` | 58 | 0 | 0 | `25` lib + `33` `postgres_billing` |
| `kit-billing-abacatepay` | 32 | 0 | 0 | `32` `contract` |
| `kit-billing-polar` | 27 | 0 | 0 | `27` `contract` |
| `kit-billing-stripe` | 33 | 0 | 0 | `33` `contract` |
| `kit-billing-woovi` | 47 | 0 | 0 | `3` lib + `8` `config_payer` + `13` `http_contract` + `7` `reconcile_errors` + `16` `webhook_contract` |
| `kit-cli` | 36 | 0 | 0 | `4` lib + `27` `add_flow` + `5` `generate_and_smoke` |
| `kit-core` | 53 | 0 | 0 | `53` lib |
| `kit-flags` | 24 | 0 | 0 | `12` lib + `12` `postgres_flags` |
| `kit-integration-tests` | 9 | 0 | 0 | `4` `e2e_integration` + `5` `phase2_e2e` |
| `kit-mail-smtp` | 28 | 0 | 0 | `14` lib + `4` `auth_mailer` + `1` `envelope` + `5` `failures` + `4` doc-tests |
| `kit-mcp` | 81 | 0 | 0 | `71` lib + `10` `postgres_mcp` |
| `kit-notifications` | 13 | 0 | 0 | `4` lib + `9` `postgres_notifications` |
| `kit-oauth` | 44 | 0 | 0 | `32` lib + `12` `postgres_oauth` |
| `kit-privacy` | 32 | 0 | 0 | `24` lib + `7` `postgres_privacy` + `1` `storage_privacy_e2e` |
| `kit-storage` | 16 | 0 | 0 | `11` lib + `1` `gcs_contract` + `1` `local_driver` + `2` `postgres_storage` + `1` `s3_contract` |
| `kit-tenancy` | 62 | 0 | 0 | `52` lib + `10` `postgres_integration` |
| **Total** | **808** | **0** | **0** | All doc-tests ok |

---

## 9. Cross-Family Review Ledger & Non-Blocking Follow-Ups

| Review | Reviewer | Scope | Verdict | Counts (B/M/m) | Resolution |
|---|---|---|---|---|---|
| Review 5A | `antigravity / gemini-helium` (`xhigh`) | DeepSeek slices (Rust/CLI/E2E) | `CHANGES_REQUIRED` | `0 / 1 / 7` | Fixed in R1 (`1a468ac`) & R2 (`dc4e43d`); Minor #2 deferred |
| Review 5B | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Wave 3A Vue slice + shell/billing | `CHANGES_REQUIRED` | `0 / 2 / 11` | Fixed in R2 (`dc4e43d`); Minors #2, #9, #10 deferred |
| Re-Check 5A | `antigravity / gemini-helium` (`xhigh`) | R1 (`1a468ac`) + R2 Admin cleanup (`dc4e43d`) | **`PASS`** | **`0 / 0 / 0`** | Settled |
| Re-Check 5B | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | R2 (`dc4e43d`) | **`PASS`** | **`0 / 0 / 0`** | Settled |

### 9.1 Non-Blocking Deferred Follow-Ups

1. **Review 5A Minor #2:** Standalone `ApiKeyService` constructed for `/mcp` in `register_public_routes` uses default `ApiConfig` / `RateLimitConfig` and no `AuditRegistry` (it still uses `PostgresRateLimiter`).
2. **Re-Check 5A out-of-scope note:** `is_loopback_authority` in `crates/kit-tenancy/src/provider.rs` does not parse non-standard IPv4 encodings (`0x7f.0.0.1`, octal `0177.0.0.1`, decimal `2130706433`, bare `0`).
3. **Review 5B Minor #2:** `lib/i18n.ts` unconditionally imports `i18n-admin.ts`, so lean apps generated without `admin` still bundle 349 admin strings.
4. **Review 5B Minor #9:** Some legacy hardcoded English strings remain in `Billing/Plans.vue` and `Billing/Subscription.vue`.
5. **Review 5B Minor #10:** `Notifications/Index.vue` cursor pagination provides Next-page only (no cursor stack / Previous button).
6. **Wave 4A observation (a):** Template `Dockerfile` `COPY vendor ./vendor` requires vendoring workspace crates when generated via `--kit-path` (same behavior as Phase 1 W3B; `vendor/` ships only `.gitkeep`).
7. **Wave 4A observation (b):** `cargo chef cook` logs a harmless synthetic-stub `warning: unused dependency kit-billing-stripe` (the crate is used directly in `src/modules/registered.rs`).
8. **Upstream npm deprecation notice:** `lucide-vue-next@1.0.0` emits a deprecation warning suggesting migration to `@lucide/vue`.
