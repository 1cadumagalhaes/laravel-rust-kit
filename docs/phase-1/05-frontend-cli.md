# Phase 1 — Wave 1.2: Frontend Shell, `kit-cli`, Contracts & Hardened Deployment

Status: completed (pending Captain acceptance on `phase1/frontend-cli`) | Date: 2026-12-19 | Branch: `phase1/frontend-cli`

---

## 1. Executive Summary & Scope Compliance

Wave 1.2 `P1-Frontend-CLI` delivers:

1. **`tools/kit-cli`** — promoted and hardened Rust workspace crate providing `new`, `add`, `status`, and `export-types` with `.kit/manifest.json` (schema v1, SHA-256), dual kit-managed registries (`src/modules/registered.rs` and `src/policies/registered.rs`, requiring zero manual edits to `src/policies/mod.rs`), advisory exclusive locking (`.kit/.lock`), parent-directory `fsync`, reverse rollback, traversal rejection, and hardened `toml_edit` dependency/alias/section conflict checks.
2. **`templates/vue-shell/`** — source-owned Vue 3 + Inertia v3 + TypeScript + `shadcn-vue@2.9.0` + `reka-ui@2.12.0` + Tailwind v4 starter shell with `@theme inline` light/dark tokens, `<ConfigProvider :dir="dir">`, 20 source-owned MIT UI primitives, 3 layouts, 4 shell components, English-first multi-locale `i18n.ts` helper (ISO-4217 minor-unit formatting, timezone-aware dates, RTL detection), 16 deterministic `ts-rs` contract files exported from `kit-core`, and 19 typed Vue pages (zero TypeScript `any`, zero `*.vue` wildcard shim).
3. **Hardened Deployment, CI & App Bootstrap** — all P0-A §8 fixes applied inside `templates/vue-shell/` (`Dockerfile` with pinned `@sha256` digests, `npm ci` before `COPY resources public`, static assets excluded from Rust `builder`, non-root `app` `uid/gid 10001`, stripped binary, `/up` healthcheck; `compose.yaml` with Postgres 17, profiled Mailpit `dev`, profiled `worker`/`scheduler` with `healthcheck: { disable: true }`, and fail-closed `${APP_KEY:?...}` / `${DATABASE_URL:?...}` / `${POSTGRES_PASSWORD:?...}`; `.github/workflows/ci.yml`; `/ready` DB probe; `http.tenant` tracing span middleware; Inertia CSRF + CSP headers).

**Closed-scope compliance:** only `Cargo.toml` (adding `"tools/kit-cli"` to `[workspace] members` only), `Cargo.lock`, `tools/kit-cli/**`, `templates/vue-shell/**`, and `docs/phase-1/05-frontend-cli.md` were modified. No edits were made to `crates/kit-core/**`, `crates/kit-mail-smtp/**`, `docs/phase-1/01-core-contracts.md`, `LICENSE`, `PRODUCT.md`, `ARCHITECTURE.md`, `ROADMAP.md`, `AGENTS.md`, `prototypes/**`, or `docs/phase-0/**`. No `git push` was executed; `Cargo.lock` and `templates/vue-shell/package-lock.json` are committed; no `.env` files, `node_modules/`, or `public/build/` artifacts are tracked.

---

## 2. `tools/kit-cli` Reference

### 2.1 Workspace & Manifest Hygiene
- Root `Cargo.toml`: adds `"tools/kit-cli"` to `[workspace] members` (`[workspace.package]`, `[workspace.dependencies]`, `[workspace.lints]`, and `exclude` untouched).
- `tools/kit-cli/Cargo.toml`: inherits `version`, `edition`, `rust-version`, `license`, `publish`, and `[lints] workspace = true`; reuses workspace deps (`kit-core`, `serde`, `serde_json`, `sha2`, `hex`, `thiserror`, dev `tempfile`); keeps crate-specific deps local (`clap = { version = "4", features = ["derive"] }`, `toml_edit = "0.22"`).
- `tools/kit-cli/build.rs`: embeds `../../templates/vue-shell` as sorted `VUE_SHELL_FILES: &[(&str, &[u8])]`, skipping `node_modules`, `dist`, `target`, `.git`, and `public/build`; rejects symlinks via `entry.file_type()`, verifies canonical paths stay under the template root, and requires valid UTF-8 filenames/paths.

### 2.2 Subcommands

| Command | Flags | Behavior |
|---|---|---|
| `kit-cli new <dir>` | `--name`, `--account-mode <personal\|organizations\|both>`, `--modules <CSV>`, `--billing-providers <CSV>`, `--mail-driver <log\|smtp\|resend\|ses>`, `--frontend <vue>`, `--kit-path <PATH>`, `--dry-run`, `--json` | Scaffolds a source-owned app from embedded `VUE_SHELL_FILES`. Rejects non-empty/file targets even on `--dry-run` (`TargetNotEmpty`). Filters `resources/js/pages/Organizations/**` when `account_mode == personal_only` without `tenancy`, and `resources/js/pages/Billing/**` when `billing` is omitted. Rejects `--billing-providers` without `billing`, rejects `polar`/`woovi` as Phase 2 (explicitly noting Polar.sh payouts exclude Brazil), and rejects `react`/`svelte` as Phase 3. Renders `Cargo.toml.tmpl` line-by-line (skipping `#` comments), replaces `kit-app` slug in `Dockerfile`, renders `src/config/kit.rs`, activates SMTP markers in `src/app.rs` (`SMTP_TLS` trimmed/lowercased match, `SMTP_USERNAME`/`SMTP_PASSWORD`, `SMTP_EHLO_NAME`, `KitMailSmtpServiceProvider`, `smtp.apply_default_from`), writes sorted `src/modules/registered.rs` (using `_providers` when empty to compile cleanly under `-D warnings`) and `src/policies/registered.rs`, and writes `.kit/manifest.json`. |
| `kit-cli add <module>` | `--app <dir>`, `--dry-run`, `--json` | Acquires exclusive advisory lock on `.kit/.lock` via `std::fs::File::try_lock()` (skipped on `--dry-run` and when `.kit` is missing). Pre-flight validates manifest schema v1, strict relative paths (no empty/absolute/`.`, `..`, prefixes, backslashes), module existence, duplicate install, dependencies, SHA-256 of every entry in `managedFiles`, all scaffold conflicts, and `Cargo.toml` dependency conflicts across `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]`, `[target.<cfg>.dependencies]`, inline tables, and `package = "<crate_name>"` aliases. Resolves sibling crate paths from `kit-core` (handling version shorthand, trailing slashes, aliases, and rejecting `git`/`workspace` sources with `CargoToml` error instead of guessing). Commits atomically with temp file + `sync_all` + rename/hard-link + parent-directory `fsync` + reverse rollback (including partial-file cleanup in the `create_new` fallback); writes `.kit/manifest.json` last. |
| `kit-cli status` | `--app <dir>`, `--json` | Read-only integrity report returning `schemaVersion`, `kitVersion`, `appName`, `appSlug`, `frontend`, `accountMode`, `mailDriver`, `billingProviders`, `installedModules`, `managedFilesClean`, `managedFiles`, and `availableModules`. |
| `kit-cli export-types` | `--out <dir>`, `--json` | Invokes `kit_core::export_core_types(out)` and reports all 16 written filenames (`15` DTO `.ts` files + alphabetical extensionless `index.ts` barrel). |

### 2.3 `.kit/manifest.json` Schema v1 & Dual Managed Files
- Deterministic `BTreeMap`-backed camelCase JSON: `schemaVersion` (`1`), `kitVersion`, `appName`, `appSlug`, `frontend`, `accountMode` (`personal_only` / `organizations_only` / `both`), `mailDriver` (`log` / `smtp` / `resend` / `ses`), `billingProviders` (normalized `abacate_pay` / `stripe`), `installedModules` (sorted), `managedFiles` (both `src/modules/registered.rs` and `src/policies/registered.rs` SHA-256 hex), `scaffoldFiles`.
- **Empirical Rust 2024 `#[path]` verification (`rustc 1.100.0`):** because `src/policies/mod.rs` declares `pub mod registered;`, `src/policies/registered.rs` emits `#[path = "<mod>.rs"]\npub mod <mod>;`, which resolves directly to `src/policies/<mod>.rs` (exit `0`, verified by `rustc_compiles_policies_registered_with_real_templates`; `../<mod>.rs` and `registered/../<mod>.rs` both exit `1`). Zero manual edits to `src/policies/mod.rs` are required.
- Policy templates (`tools/kit-cli/templates/policies/{auth,billing,tenancy}.rs`) strictly call `actor.has_permission(...)` — never role-label checks.

### 2.4 Wave 1.3 Module Integration Contracts
| Module ID | Crate | Service Provider | Dependencies | Policy Scaffold |
|---|---|---|---|---|
| `auth` | `kit-auth` | `kit_auth::AuthServiceProvider` | `[]` | `src/policies/auth.rs` |
| `tenancy` | `kit-tenancy` | `kit_tenancy::TenancyServiceProvider` | `["auth"]` | `src/policies/tenancy.rs` |
| `billing` | `kit-billing` | `kit_billing::BillingServiceProvider` | `["tenancy"]` | `src/policies/billing.rs` |

### 2.5 Error Code Matrix (`tools/kit-cli/src/errors.rs`)
`ManifestNotFound`, `InvalidManifest`, `UnsupportedSchemaVersion`, `UnknownModule`, `AlreadyInstalled`, `MissingDependencies`, `CustomizedManagedFile`, `FileConflict`, `CargoDependencyConflict`, `CargoToml`, `MissingManagedFile`, `MissingTemplate`, `TargetNotEmpty`, `InvalidOption`, `LockContended`, `ExportError`, `Io`.

---

## 3. `templates/vue-shell/` Architecture

### 3.1 Stack & Pinned Versions (`package-lock.json`, lockfileVersion 3)
| Package | Version | Notes |
|---|---|---|
| `vue` | `3.5.48` | Composition API, `<script setup lang="ts">` |
| `@inertiajs/vue3` | `3.12.0` | Inertia v3 SPA adapter |
| `reka-ui` | `2.12.0` | Accessible headless primitives, `<ConfigProvider :dir="dir">` |
| `shadcn-vue` (`components.json`) | `2.9.0` schema | Source-owned copy-in components (`new-york`, Tailwind CSS variables) |
| `tailwindcss` / `@tailwindcss/vite` | `4.3.5` | CSS-first `@theme inline`, explicit `@source` scanning |
| `vite` / `@vitejs/plugin-vue` / `laravel-vite-plugin` | `8.4.4` / `6.1.2` / `3.2.1` | No `vite-plus`, dev port `5174` |
| `vue-tsc` / `typescript` | `3.4.3` / `6.0.3` | Pinned `~6.0.3` (`vue-tsc@3.4.3` fails on TS 7.x) |
| `lucide-vue-next` / `clsx` / `tailwind-merge` / `class-variance-authority` | `1.0.0` / `2.1.1` / `3.7.3` / `0.7.1` | Note: npm emits deprecation notice for `lucide-vue-next@1.0.0` recommending `@lucide/vue` (tracked as non-blocking) |

### 3.2 Shell Foundations, UI Primitives & i18n
- **Tokens (`resources/css/app.css`):** `@import 'tailwindcss' source(none);` + `@source '../js'; @source '../views';`, `@theme inline` semantic tokens for light (`:root`) and dark (`.dark` and `:root:not(.light)` `prefers-color-scheme: dark`), WCAG 2.2 `:focus-visible` rings, `tabular-nums`, `@media (hover: hover)` hover gating, `@media (prefers-reduced-motion: reduce)`.
- **RTL & root wrapper (`resources/js/app.ts`):** wraps Inertia `<App>` in Reka UI `<ConfigProvider :dir="dir">`, switching `dir` (`'rtl'` for `ar`/`he`/`fa`/`ur`, else `'ltr'`) and keeping `document.documentElement.{lang,dir}` synced. Page glob uses `./pages/**/*.{vue}` (no `*.vue` wildcard shim).
- **UI primitives (20 `.vue` files in `resources/js/components/ui/`):** `Alert`, `AlertDescription`, `AlertTitle`, `Badge`, `Button`, `Card`, `CardContent`, `CardDescription`, `CardFooter`, `CardHeader`, `CardTitle`, `Dialog`, `DropdownMenu`, `Input`, `Label`, `Select`, `Separator`, `Switch`, `Table`, `Tabs` (plus `index.ts` and `types.ts`).
- **Shell components (`resources/js/components/shell/`):** `FlashBanner.vue`, `AppSidebar.vue` (dynamic from `ShellProps.navigation`, logical `start-0`/`rtl:translate-x-full` drawer), `AccountSwitcher.vue` (hidden via `v-if="showAccountSwitcher"` when `accountMode === 'personal_only'`), `UserMenu.vue`.
- **Layouts (`resources/js/layouts/`):** `AppLayout.vue`, `AuthLayout.vue`, `SettingsLayout.vue`.
- **Localization (`resources/js/lib/i18n.ts`):** English default catalog (135 keys), `registerMessages(locale, catalog)` extensibility, `isRtlLocale`, timezone-aware `formatDate`, `formatNumber`, and `formatMoney(money, localeDto)` implementing exact ISO-4217 minor-unit exponents matching `crates/kit-core/src/billing.rs` (0/2/3 decimals).
- **Generated contracts (`resources/js/types/generated/`):** 16 deterministic files (`15` DTOs + `index.ts`), combined SHA-256 `316a0670feded2ed75ba05efb71bfaf891e1770a45c95addb8bf01cc7a280922` (`LC_ALL=C ls -1 *.ts | xargs sha256sum | sha256sum`).
- **Page contracts (`resources/js/types/pages.ts`):** strict zero-`any` interfaces for all 19 pages; all 6 billing string-literal unions match `crates/kit-core/src/billing.rs` verbatim.

### 3.3 19 Typed Vue Pages (`resources/js/pages/`)
- **Core (3):** `Welcome.vue`, `Dashboard.vue` (links to `/organizations/settings` when permitted and not `personal_only`), `Error.vue`.
- **Auth (7):** `Login.vue` (email+password, social providers, passkey, magic-link request), `Register.vue`, `ForgotPassword.vue`, `ResetPassword.vue`, `VerifyEmail.vue`, `MfaChallenge.vue` (TOTP + recovery code), `MagicLinkConfirm.vue` (**GET-safe** — zero mutations on mount/GET, explicit POST submitting `{ token }` to `confirmAction`).
- **Settings (3):** `Profile.vue`, `Security.vue` (password, TOTP setup/confirm/disable + recovery codes, passkeys, active sessions), `Appearance.vue` (theme light/dark/system, locale, timezone, live localized preview).
- **Organizations (3):** `Settings.vue`, `Members.vue` (role draft sync via `watch`, `encodeURIComponent` IDs), `Invitations.vue` (`encodeURIComponent` IDs, permission-gated invite/revoke).
- **Billing (3):** `Plans.vue` (**100% capability-driven** via `ProviderCapabilities` and `TaxIdPolicy` — zero hardcoded provider IDs; conditional BR CPF/CNPJ `taxId` + `taxIdType` + `phone` + `country` fields shown when `taxIdPolicy !== 'prohibited'` and `required` when `'required'`), `Subscription.vue` (cancel-at-period-end & portal gated by `providerCapabilities`, separate Entitlements table), `Payments.vue` (`formatMoney`, `tabular-nums`, icon+text badges, pagination).

---

## 4. Hardened Deployment, CI & App Bootstrap (P0-A §8 Alignment)

| P0-A §8 Requirement | Implementation |
|---|---|
| Pinned `@sha256` base images | `Dockerfile`: `node:24-slim@sha256:57701ab7c5e907b8a28c043c4ae5dad66156fc2016bc05602f07d688cf2c0202`, `lukemathwalker/cargo-chef:latest-rust-1-slim-trixie@sha256:180306e1fe8da9ccc36de463beaf969e4f6d7bd84602fe6741b8f3bfc21c0fa6`, `debian:trixie-slim@sha256:353279db7fe205451ab3aaf24621c31ce51c344b72fc8a1e9e8003dc03833747` |
| `npm ci` before `COPY resources public` | `Dockerfile` copies `package.json package-lock.json .npmrc` → `RUN npm ci` → then copies configs/`resources`/`public` → `RUN npm run build` |
| No static assets in Rust `builder` | `planner`/`builder` copy only `Cargo.toml Cargo.lock build.rs src database`; `runtime` copies `resources/views` and `public` directly from build context and `public/build` from `frontend` |
| Non-root, stripped binary, `/up` healthcheck | User `app` (`uid/gid 10001`), `strip`, `/app/storage/{app,logs}` owned by `app:app`, `HEALTHCHECK` on `http://127.0.0.1:8000/up` |
| Fail-closed `compose.yaml` | Postgres 17 (`55444` default), Mailpit pinned to `axllent/mailpit:v1.24` (`profiles: ["dev"]`), `worker`/`scheduler` (`profiles: ["workers"]`, `healthcheck: { disable: true }`), mandatory `${APP_KEY:?...}`, `${DATABASE_URL:?...}`, `${POSTGRES_PASSWORD:?...}` |
| Separate `/ready` probe | `src/http/handlers/health.rs`: `SELECT 1` probe returning `200` `{"status":"ready","database":"ok"}` or `503` `{"status":"degraded","database":"unavailable"}` |
| Tenant span middleware | `src/http/middleware/tenant_span.rs`: `tracing::info_span!("http.tenant", tenant.id = %tenant_id, http.path = %path)` with `.instrument(span)` reading `kit_core::current_account_id()` |
| Inertia CSRF + CSP headers | Default `PreventRequestForgery` preserved; `src/http/middleware/security_headers.rs` emits CSP (`https://fonts.bunny.net` allowed; Vite dev origin `http://127.0.0.1:5174` / `ws://127.0.0.1:5174` allowed in `script-src`/`style-src`/`connect-src` only when `APP_DEBUG` is true), `Referrer-Policy`, `Permissions-Policy` alongside framework `X-Frame-Options`/`X-Content-Type-Options` |
| No untrusted headers / weak `APP_KEY` | `HandleInertiaRequests` uses `ActorContext::default()` (never reads `x-actor-*`); no hardcoded `APP_KEY` fallback |
| CI workflow | `.github/workflows/ci.yml`: Rust `fmt` + `clippy` + `test` (PG 17), `export_types` + `git diff --exit-code`, `npm ci` + `vue-tsc` + `npm run build`, `docker compose --profile dev --profile workers config -q` + `docker build --target runtime` |
| No literal `Cargo.toml` / `.env` in template | Stored as `Cargo.toml.tmpl` and `.env.example`; `.kit/.lock` added to `.gitignore` |

---

## 5. Verification Evidence

### 5.1 Automated Verification (Post-Remediation)

| Check / Command | Exit | Result |
|---|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings` | `0` | Clean across `kit-core`, `kit-mail-smtp`, `kit-cli` (only pre-existing `Cargo.toml:21` `unused workspace dependency kit-mail-smtp`) |
| `cargo test --workspace` | `0` | **110 passed, 0 failed, 0 ignored**: `kit-cli` lib `3/3`, `kit-cli` `add_flow` `23/23` (`0.11s`), `kit-cli` `generate_and_smoke` `3/3` (`55.77s`, compiled with **`RUSTFLAGS="-D warnings"`**: `lean-app` `40.17s`, `saas-app` `54.26s`, `custom-app` `55.75s`, proving `CUSTOM_FILES_BYTE_IDENTICAL`), `kit-core` lib `53/53`, `kit-mail-smtp` lib `14/14` + `auth_mailer` `4/4` + `envelope` `1/1` + `failures` `5/5`, doctests `kit_mail_smtp` `4/4` |
| `kit-cli export-types` determinism (2 runs) | `0` | 16 files; `git diff --exit-code` clean; combined SHA-256 `316a0670feded2ed75ba05efb71bfaf891e1770a45c95addb8bf01cc7a280922` |
| `templates/vue-shell`: `npm ci --no-audit --no-fund` | `0` | 99 packages (`3s` warm cache; `13s` initial) |
| `templates/vue-shell`: `npx vue-tsc --noEmit` | `0` | Clean across all 19 pages, 20 UI primitives, 3 layouts, 4 shell components, composables, and 16 generated `.ts` files |
| `templates/vue-shell`: `npm run build` (`vite v8.4.4`) | `0` | `3057` modules in `895ms`; `public/build/manifest.json` `15.88 kB` (`1.82 kB` gzip), `app-B9li_Pnn.css` `34.64 kB` (`7.10 kB` gzip), `app-BB2ek93e.js` `220.64 kB` (`74.83 kB` gzip) |
| Negative drift proof (`ShellProps.ts` `accountMode:` → `accountModeDrifted:`) | `2` → `0` | Failed `npx vue-tsc --noEmit` with `error TS2339: Property 'accountMode' does not exist on type 'ShellProps'.` in `useShell.ts`, `Dashboard.vue`, `Welcome.vue`; restored via `kit-cli export-types` → exit `0` |
| Hygiene greps (`templates/vue-shell/resources/js/`) | `0` | `\bany\b` excluding `generated/`: `0` (sole match in `generated/Money.ts:12` is English prose `"far above any real charge"`); `*.vue`: `0`; hardcoded billing IDs (`abacate_pay\|stripe\|polar\|woovi`) in `pages/Billing/`: `0` |
| `compose.yaml` positive (`--profile dev --profile workers config -q`) | `0` | Clean with `APP_KEY`, `DATABASE_URL`, `POSTGRES_PASSWORD` |
| `compose.yaml` negative (`env -u APP_KEY ... config -q`) | `1` | Fails closed on `app`, `worker`, `scheduler` naming `APP_KEY must be set` |

### 5.2 Live Postgres 17 Smoke (`127.0.0.1:55444` / `127.0.0.1:18014`)
- Verified against a real `kit-cli new` lean app (`personal_only`, `log` mail) and `postgres:17-alpine` container (`p1-fc-pg55444`, removed after run):
  - Initial smoke (pre-remediation): `/up` → `200`, `/ready` → `200` `{"status":"ready","database":"ok"}` (PG up) and `503` `{"status":"degraded","database":"unavailable"}` in `0.6ms` (PG stopped, `/up` remained `200`), `/api/version` → `200` `{"laravel":"0.4.0"}`, `GET /` emitted `content-security-policy`, `referrer-policy`, `permissions-policy`, `x-frame-options: SAMEORIGIN`, `x-content-type-options: nosniff`, `XSRF-TOKEN` + `laravel_session` cookies, and tracing span `http.tenant{tenant.id=anonymous http.path=/}`.
  - Note on `laravel-vite-rust 0.1.1` manifest log: initial live smoke ran without running `npm run build` in the temp app directory; Wave 3A confirmed in `laravel-vite-rust-0.1.1/src/lib.rs:141-155` that it supports both `public/build/.vite/manifest.json` and `public/build/manifest.json` and only logs `.vite/manifest.json` when neither file exists.
  - Post-remediation smoke (`RUSTFLAGS="-D warnings" cargo build`, `36.05s`, zero warnings, exit `0`): `/up` → `200`, `/ready` → `200` `{"status":"ready","database":"ok"}` (`40.9ms`), `/api/version` → `200` `{"laravel":"0.4.0"}`, `GET /` emitted CSP with `style-src 'self' 'unsafe-inline' https://fonts.bunny.net` and `font-src 'self' data: https://fonts.bunny.net` plus `referrer-policy`, `permissions-policy`, `x-frame-options: SAMEORIGIN`, `x-content-type-options: nosniff`, `XSRF-TOKEN` and `laravel_session` cookies, and `http.tenant{tenant.id=anonymous http.path=/}`; after `docker stop p1-fc-pg55444`, `/up` remained `200` while `/ready` returned `503` `{"status":"degraded","database":"unavailable"}` (`0.6ms`). Container `p1-fc-pg55444` and temp dir removed.

### 5.3 Not Verified in This Wave
- Real browser/Playwright rendering and axe-core accessibility walk at `375px` and `1280px`.
- Full cold `docker build --target runtime` of a generated app image (image digests and `cargo-chef` caching were validated in P0-A; generated template compile was verified natively via `cargo check` and `cargo build` with `RUSTFLAGS="-D warnings"`).
- Live backend route/controller handlers for auth/org/billing mutations (provided by parallel Wave 1.2 threads `P1-Auth`, `P1-Tenancy`, `P1-Billing` and wired in `P1-Integrate`).
- End-to-end STARTTLS/implicit-TLS SMTP relay handshake (covered by `kit-mail-smtp` plan).

---

## 6. Cross-Family Reviews & Remediation Log

1. **Wave 3A — Gemini Helium reviewing DeepSeek Flash's `templates/vue-shell/**`** (`CHANGES_REQUIRED`):
   - **Major 1 (fixed):** `security_headers.rs` CSP now includes `http://127.0.0.1:5174` in `script-src`/`style-src`/`connect-src` when `APP_DEBUG=true`, and `https://fonts.bunny.net` in `style-src`/`font-src` matching `app.html`.
   - **Major 2 (fixed):** `Dashboard.vue:152` org settings link corrected from `/settings/organization` to `/organizations/settings`.
   - **Minors (fixed):** `aria-describedby` + `role="alert"` wired on `Billing/Plans.vue` and `Organizations/{Settings,Invitations}.vue`; `encodeURIComponent` on IDs in `Organizations/{Members,Invitations}.vue`; `watch` sync for `roleDrafts` in `Members.vue`; redundant `aria-label` removed in `Invitations.vue`; `welcome.rs` passes `canLogin`/`canRegister`; RTL logical utilities in `AppSidebar.vue`/`Switch.vue`; capitalized `Revoked`/`Expired` in `Billing/Subscription.vue`; removed unused `CardTitle` imports (`Login`, `MagicLinkConfirm`, `Welcome`, `Error`); Mailpit pinned to `axllent/mailpit:v1.24`; `ci.yml` validates `--profile dev --profile workers`; `.kit/.lock` added to `.gitignore`; `src/config/kit.rs` comment aligned.
   - Deferred cosmetic note: `Settings/Appearance.vue` keeps native `<select>` (accessible; migrating to `Select.vue` is optional polish).
2. **Wave 3B — DeepSeek Flash reviewing Gemini Helium's `tools/kit-cli/**` + `Cargo.toml`** (`CHANGES_REQUIRED`):
   - **Major 1 (fixed):** `render_modules_registered` emits `_providers` when empty (zero warnings verified under `RUSTFLAGS="-D warnings"` in all 3 `generate_and_smoke` tests + unit test).
   - **Major 2 (fixed):** `resolve_module_dep_from_cargo` now handles version string shorthand, trailing slashes, `package = "kit-core"` aliases, and rejects `git`/`workspace` sources with explicit `CargoToml` error instead of guessing (covered by new regression test).
   - **Minors (fixed):** `create_new_atomic` removes partial files + syncs parent on fallback write failure; `build.rs` rejects symlinks, verifies canonical root containment, and enforces UTF-8 paths; `new_with_templates` validates target emptiness even on `--dry-run` (regression test added); `activate_smtp_markers` trims/lowercases `SMTP_TLS` and wires `SMTP_USERNAME`/`SMTP_PASSWORD`/`SMTP_EHLO_NAME`; `render_kit_config` comment matches `templates/vue-shell/src/config/kit.rs`.
   - Deferred note: `add` creates `.kit/.lock` before preflight on failed runs inside an existing `.kit/` directory (`.kit/.lock` is now gitignored).
