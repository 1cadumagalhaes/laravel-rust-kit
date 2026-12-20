# Phase 3 — Wave 3.1: `P3-Svelte` Svelte 5 Adapter & 36-Page Parity Report

Status: completed (submitted for Captain / independent reviewer acceptance on `feat/p3-svelte`) | Date: 2026-12-20 | Branch: `feat/p3-svelte` | Base: `main` @ `ff085b7`

Olorin stage: `stage_01a2935e-4f3c-75a6-8576-624a5b700189` (`P3-Svelte`, task `task_01a2935e-4f3c-75a6-8576-62480e5e8c1b`)

---

## 1. Executive Summary, Commit Log & Hygiene Compliance

Wave 3.1 `P3-Svelte` adds the native **Svelte 5** Inertia v3 frontend adapter as a pure frontend overlay at `templates/svelte-shell/` (`220` files), porting the full logical page contract of `templates/vue-shell/`: **36/36** `.svelte` pages, the single-nav inset shell, 20 UI primitives + 4 shell components + 3 layouts, and byte-identical generated TypeScript DTOs (`124` files, `0` `bigint`) and i18n catalogs. No Rust crate, migration, driver, or deployment file is duplicated in the overlay. Cross-family review (`antigravity / gemini-helium`, `xhigh`) closed at **`PASS` `0 / 0 / 1`** after remediation `b6d8629`; Wave 3.2 `kit-cli` wiring and browser/E2E verification are explicitly deferred to `P3-Matrix-Integrate`.

### 1.1 Commit Log (`ff085b7..HEAD`)

| Commit | Workstream | Summary |
|---|---|---|
| `18428c4` | Foundation | Add Svelte 5 + Inertia v3 + bits-ui foundation, `ShellRoot.svelte`, shell components, 20 UI primitives, 3 layouts, `lib/i18n*`, `lib/theme.svelte.ts`, `lib/shell.svelte.ts`, `lib/webauthn.ts`, generated types, and core pages |
| `3299635` | Auth pages | Port 8 Auth pages (`Login`, `Register`, `ForgotPassword`, `ResetPassword`, `VerifyEmail`, `MfaChallenge`, `MagicLink`, `MagicLinkConfirm`) |
| `80600be` | Billing & Projects | Port Billing (4) and Projects (1) pages |
| `43edaba` | Organizations, Notifications, Storage | Port Organizations (3), Notifications (2), and Storage (1) pages |
| `0e9be9a` | Settings (Profile, Appearance, Security) | Port Settings Profile, Appearance, and Security pages |
| `1591fe5` | Settings (ApiKeys, Connections, Privacy) | Port Settings ApiKeys, Connections, and Privacy pages |
| `22eac92` | Admin operations | Port 7 Admin operations pages (`Dashboard`, `Users`, `UserDetail`, `Accounts`, `Billing`, `Audit`, `Jobs`) |
| `43bd5a5` | Admin Flags & Experiments | Port `Admin/Flags.svelte` |
| `6774d14` | Fix (Svelte 5.62 const) | Migrate foundation `{@const}` tags to Svelte 5.62 `{const x = $derived(...)}` declarations across 4 files (`+9/-9`) |
| `b6d8629` | Remediation R1 | Remediate Review 3A/3B findings (`Select` a11y, `Alert`/`Badge` rest props, URL guards, const migration) across 12 files (`+82/-27`) |
| *(this commit)* | Docs | Add `docs/phase-3/02-svelte-adapter.md` |

### 1.2 Hygiene Compliance

- `templates/svelte-shell/package-lock.json` is committed; `node_modules/` and `public/build/` are removed and untracked.
- `templates/svelte-shell/` is a **pure frontend overlay**: `0` `.rs`, `Dockerfile`, `compose.yaml`, `vendor/`, `migrations/`, or `.env*` files (`find templates/svelte-shell \( -name '*.rs' -o -name 'Dockerfile' -o -name 'compose.yaml' -o -name '.env*' \) | wc -l` -> `0`).
- `.npmrc` pins `ignore-scripts=true` and `audit=true`.
- Zero `git push` executed; strict closed scope (`templates/svelte-shell/**` and `docs/phase-3/02-svelte-adapter.md` only).

---

## 2. Stack & Resolved Dependency Versions

Resolved versions from `templates/svelte-shell/package-lock.json` (`package.json` ranges -> lock resolution):

| Dependency | Range | Resolved | Notes |
|---|---|---|---|
| `@inertiajs/svelte` | `^3.12.0` | `3.12.0` | Inertia v3 Svelte adapter (transitive `@inertiajs/core` `3.12.0`) |
| `@internationalized/date` | `^3.12.4` | `3.12.4` | Peer dependency required by `bits-ui` |
| `@lucide/svelte` | `^1.94.0` | `1.94.0` | Replaces deprecated `lucide-svelte` (and Vue's `lucide-vue-next`) |
| `bits-ui` | `^2.24.3` | `2.24.3` | Accessible headless primitives (`BitsConfig`, `Dialog`, `DropdownMenu`, `Select`, `Switch`, `Tabs`) |
| `class-variance-authority` | `^0.7.1` | `0.7.1` | Variant API for `Button`, `Alert`, `Badge` |
| `clsx` / `tailwind-merge` | `^2.1.1` / `^3.7.3` | `2.1.1` / `3.7.3` | `cn()` class composition |
| `svelte` | `^5.62.0` | `5.62.0` | Runes mode (`$props`, `$state`, `$derived`, `$effect`, `$bindable`) |
| `@sveltejs/vite-plugin-svelte` | `^7.3.3` | `7.3.3` | `svelte()` Vite plugin + `vitePreprocess()` |
| `@tailwindcss/vite` | `^4.3.5` | `4.3.5` | Tailwind CSS v4 CSS-first pipeline |
| `tailwindcss` | `^4.3.5` | `4.3.5` | Same semantic token stylesheet parity as `vue-shell` |
| `laravel-vite-plugin` | `^3.2.1` | `3.2.1` | `input: ['resources/js/app.ts']`, dev port `5174` |
| `@types/node` | `^22.13.5` | `22.20.8` | `node:url` typings for Vite config |
| `svelte-check` | `^4.8.1` | `4.8.1` | `typecheck` script (`svelte-check --tsconfig ./tsconfig.json`) |
| `typescript` | `~6.0.3` | `6.0.3` | Pinned `~6.0.3` to match `vue-shell` |
| `vite` | `^8.4.4` | `8.4.4` | Same Vite major as `vue-shell` |

`package.json` scripts: `dev` (`vite --port 5174`), `build` (`vite build`), `typecheck` (`svelte-check --tsconfig ./tsconfig.json`), `check` (`npm run typecheck && npm run build`). Zero React/Vue runtime packages (`react`, `react-dom`, `vue`, `@vitejs/plugin-vue`, `@inertiajs/vue3`, `reka-ui`, `lucide-vue-next` are all absent).

---

## 3. Pure Frontend Overlay Layout (`templates/svelte-shell/`)

`220` files total = `213` under `resources/` + `7` root files.

| Path | Files | Contents |
|---|---:|---|
| `resources/views/app.html` | 1 | Root Inertia document with `{{ vite("resources/js/app.ts") }}`, `{{ inertia_head }}`, `{{ inertia }}` (byte-identical to `templates/vue-shell/resources/views/app.html`) |
| `resources/css/app.css` | 1 | Tailwind v4 tokens, dark/light theme presets, focus rings, container-query rules (`.preset-preview-container`) |
| `resources/js/app.ts` | 1 | Inertia app bootstrap (`createInertiaApp`, `import.meta.glob('./pages/**/*.svelte')`, `mount(ShellRoot, ...)`) |
| `resources/js/ShellRoot.svelte` | 1 | Root wrapper: `usePage()` locale/direction derivation + `<BitsConfig>` + Inertia `<App>` |
| `resources/js/pages/` | 36 | All 36 logical pages (`.svelte`) |
| `resources/js/components/ui/` | 22 | 20 `.svelte` primitives + `index.ts` + `types.ts` |
| `resources/js/components/shell/` | 4 | `AppSidebar.svelte`, `AccountSwitcher.svelte`, `UserMenu.svelte`, `FlashBanner.svelte` |
| `resources/js/layouts/` | 3 | `AppLayout.svelte`, `AuthLayout.svelte`, `SettingsLayout.svelte` |
| `resources/js/lib/` | 7 | `i18n.ts` (matches Vue byte-for-byte), `i18n-admin.ts` (matches Vue byte-for-byte), `i18n.svelte.ts`, `shell.svelte.ts`, `theme.svelte.ts`, `utils.ts`, `webauthn.ts` |
| `resources/js/types/generated/` | 124 | Generated DTOs (`0` `bigint`, SHA-256 `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`) |
| `resources/js/types/*.ts` | 12 | Hand-written contracts (`admin`, `api`, `auth`, `billing`, `flags`, `notifications`, `oauth`, `pages`, `privacy`, `projects`, `storage`, `tenancy`) |
| `resources/js/vite-env.d.ts` | 1 | Vite client types |
| Root config files | 7 | `package.json`, `package-lock.json`, `vite.config.ts`, `svelte.config.js`, `tsconfig.json`, `components.json`, `.npmrc` |

Non-overlay exclusions (all verified absent): `src/**`, `database/**`, `Cargo.toml*`, `Dockerfile`, `compose.yaml`, `.env*`, `vendor/**`, `.github/**`.

---

## 4. Complete 36-Page Logical Contract Table

Logical paths match `templates/vue-shell/resources/js/pages/` with `diff -u` of `.vue` -> `.svelte` stems producing **empty output** (`36/36`). `Optional module` is the `kit-cli` module flag that conditionally omits the page/type barrel in a lean generated app (columns mirror `tools/kit-cli/src/ops.rs` module filtering, extended to `.svelte` in Wave 3.2).

| # | `COMPONENT` | `.svelte` path (`resources/js/pages/`) | Props DTO / source | Optional module |
|---:|---|---|---|---|
| 1 | `Welcome` | `Welcome.svelte` | `WelcomePageProps` (`templates/vue-shell/src/http/handlers/welcome.rs`; local `types/pages.ts`) | core (always) |
| 2 | `Dashboard` | `Dashboard.svelte` | `DashboardPageProps` (`templates/vue-shell/src/http/handlers/welcome.rs`; local `types/pages.ts`) | core (always) |
| 3 | `Error` | `Error.svelte` | `ErrorPageProps` (`templates/vue-shell/src/http/middleware/handle_inertia_requests.rs`; local `types/pages.ts`) | core (always) |
| 4 | `Auth/Login` | `Auth/Login.svelte` | `LoginPageProps` (`crates/kit-auth/src/dto.rs`) | `auth` |
| 5 | `Auth/Register` | `Auth/Register.svelte` | `RegisterPageProps` (`crates/kit-auth/src/dto.rs`) | `auth` |
| 6 | `Auth/ForgotPassword` | `Auth/ForgotPassword.svelte` | `ForgotPasswordPageProps` (local `types/auth.ts`) | `auth` |
| 7 | `Auth/ResetPassword` | `Auth/ResetPassword.svelte` | `ResetPasswordPageProps` (local `types/auth.ts`) | `auth` |
| 8 | `Auth/VerifyEmail` | `Auth/VerifyEmail.svelte` | `VerifyEmailPageProps` (local `types/auth.ts`) | `auth` |
| 9 | `Auth/MfaChallenge` | `Auth/MfaChallenge.svelte` | `MfaChallengePageProps` (`crates/kit-auth/src/dto.rs`) | `auth` |
| 10 | `Auth/MagicLink` | `Auth/MagicLink.svelte` | `MagicLinkPageProps` (`crates/kit-auth/src/dto.rs`) | `auth` |
| 11 | `Auth/MagicLinkConfirm` | `Auth/MagicLinkConfirm.svelte` | `MagicLinkPageProps` (wrapper delegating to `MagicLink.svelte`, `crates/kit-auth/src/dto.rs`) | `auth` |
| 12 | `Settings/Profile` | `Settings/Profile.svelte` | `ProfileSettingsPageProps` (`crates/kit-auth/src/provider.rs`; local `types/pages.ts`) | core (always) |
| 13 | `Settings/Appearance` | `Settings/Appearance.svelte` | `AppearanceSettingsPageProps` (`crates/kit-auth/src/provider.rs`; local `types/pages.ts`) | core (always) |
| 14 | `Settings/Security` | `Settings/Security.svelte` | `SecuritySettingsPageProps` (`crates/kit-auth/src/dto.rs`) | `auth` |
| 15 | `Settings/ApiKeys` | `Settings/ApiKeys.svelte` | `ApiKeysPageProps` (`crates/kit-api/src/dto.rs`) | `api` |
| 16 | `Settings/Connections` | `Settings/Connections.svelte` | `ConnectionsSettingsPageProps` (`crates/kit-oauth/src/dto.rs`) | `oauth` |
| 17 | `Settings/Privacy` | `Settings/Privacy.svelte` | `PrivacySettingsPageProps` (`crates/kit-privacy/src/dto.rs`) | `privacy` |
| 18 | `Organizations/Settings` | `Organizations/Settings.svelte` | `AccountSettingsPageProps` (`crates/kit-tenancy/src/dto.rs`) | `tenancy` (omitted when `account_mode == personal_only`) |
| 19 | `Organizations/Members` | `Organizations/Members.svelte` | `MembersPageProps` (`crates/kit-tenancy/src/dto.rs`) | `tenancy` |
| 20 | `Organizations/Invitations` | `Organizations/Invitations.svelte` | `MembersPageProps` (`crates/kit-tenancy/src/dto.rs`) | `tenancy` |
| 21 | `Billing/Overview` | `Billing/Overview.svelte` | `BillingOverviewPageProps` (`crates/kit-billing/src/dto.rs`) | `billing` |
| 22 | `Billing/Plans` | `Billing/Plans.svelte` | `BillingOverviewPageProps` (`crates/kit-billing/src/http.rs`, `render_overview_page(..., Some("Billing/Plans"))`) | `billing` |
| 23 | `Billing/Subscription` | `Billing/Subscription.svelte` | `BillingOverviewPageProps` (`crates/kit-billing/src/http.rs`, `Some("Billing/Subscription")`) | `billing` |
| 24 | `Billing/Payments` | `Billing/Payments.svelte` | `BillingOverviewPageProps` (`crates/kit-billing/src/http.rs`, `Some("Billing/Payments")`) | `billing` |
| 25 | `Notifications/Index` | `Notifications/Index.svelte` | `NotificationsIndexPageProps` (`crates/kit-notifications/src/dto.rs`) | `notifications` |
| 26 | `Notifications/Preferences` | `Notifications/Preferences.svelte` | `NotificationsPreferencesPageProps` (`crates/kit-notifications/src/dto.rs`) | `notifications` |
| 27 | `Storage/Index` | `Storage/Index.svelte` | `StorageIndexPageProps` (`crates/kit-storage/src/dto.rs`) | `storage` |
| 28 | `Projects/Index` | `Projects/Index.svelte` | `ProjectsIndexPageProps` (`templates/vue-shell/src/modules/projects.rs`; `ProjectDto` local in `types/projects.ts`) | sample module (always shipped) |
| 29 | `Admin/Dashboard` | `Admin/Dashboard.svelte` | `AdminDashboardPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |
| 30 | `Admin/Users` | `Admin/Users.svelte` | `AdminUsersPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |
| 31 | `Admin/UserDetail` | `Admin/UserDetail.svelte` | `AdminUserDetailPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |
| 32 | `Admin/Accounts` | `Admin/Accounts.svelte` | `AdminAccountsPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |
| 33 | `Admin/Billing` | `Admin/Billing.svelte` | `AdminBillingPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |
| 34 | `Admin/Flags` | `Admin/Flags.svelte` | `AdminFlagsPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |
| 35 | `Admin/Audit` | `Admin/Audit.svelte` | `AdminAuditPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |
| 36 | `Admin/Jobs` | `Admin/Jobs.svelte` | `AdminJobsPageProps` (`crates/kit-admin/src/dto.rs`) | `admin` |

Page breakdown: core `3` + Auth `8` + Settings `6` + Organizations `3` + Billing `4` + Notifications `2` + Storage `1` + Projects `1` + Admin `8` = **36**. Each page declares typed props via `let { ... }: <Props> = $props();` (no `any`).

---

## 5. Single-Nav Inset Shell & Architecture Parity Notes

- **Single-nav inset shell (`layouts/AppLayout.svelte`, `components/shell/AppSidebar.svelte`):** one sidebar rendered by the layout; desktop uses an inset frame (`md:flex-row`, `md:p-2 md:ps-0`, inner `md:rounded-xl md:border md:shadow-2xs`), with `skip-link`, `FlashBanner`, and `#main-content`. `AppSidebar.svelte` builds `primaryNav`, `settingsNav`, and a separate `adminNavItems` section (`nav.admin.*`) with `adminRootPath` exact-match; `AccountSwitcher.svelte` hides via `showAccountSwitcher = $derived(shell.showAccountSwitcher)` when `accountMode === 'personal_only'`. `SettingsLayout.svelte` and `AuthLayout.svelte` mirror Vue's structure.
- **Svelte 5 runes:** all components use `lang="ts"` + `$props()`, `$state`, `$derived`/`$derived.by`, `$effect`, and `$bindable` (e.g. `Select.svelte` `value = $bindable('')`). Reactive singletons (`lib/shell.svelte.ts`, `lib/theme.svelte.ts`) use `.svelte.ts` module runes (`preference = $state<ThemePreference>('system')`, `presetState = $state<ThemePreset>('default')`).
- **Svelte 5.62 `{const x = $derived(...)}`:** `6774d14` migrated legacy `{@const}` tags (which cannot hold runes) to in-block `{const active = $derived(isActive(item.href))}` / `{const Icon = $derived(item.icon)}` in `AppSidebar.svelte`, `FlashBanner.svelte`, `SettingsLayout.svelte`, and `Dashboard.svelte`; `b6d8629` completed the migration in `Settings/Appearance.svelte` (zero `{@const}` tags remain across `templates/svelte-shell/`).
- **Inertia v3 rune bindings:** `app.ts` calls `createInertiaApp({ resolve, setup })` and `mount(ShellRoot, { target: el, props })`; `ShellRoot.svelte` wraps Inertia `<App>` in `<BitsConfig dir={dir} defaultLocale={localeTag}>` and derives `localeTag`/`dir` from `usePage().props` (falling back to `initialPage.props`, then `'en'`) while syncing `document.documentElement.{lang,dir}` inside `$effect`. Pages use `usePage()` (through `useShell()`/`useI18n()`) and `useForm()` (`Auth/Login.svelte` maintains `form` and `magicForm` via `useForm`).
- **UI primitives with `bits-ui@2.24.3`:** 20 primitives under `resources/js/components/ui/` (`Alert`, `AlertDescription`, `AlertTitle`, `Badge`, `Button`, `Card`, `CardContent`, `CardDescription`, `CardFooter`, `CardHeader`, `CardTitle`, `Dialog`, `DropdownMenu`, `Input`, `Label`, `Select`, `Separator`, `Switch`, `Table`, `Tabs`). `Dialog.svelte` and `DropdownMenu.svelte` use bits-ui's `{#snippet child({ props })}` composition; shell menus use `{#snippet trigger({ props })}` / `{#snippet item(action)}` / `{#snippet header()}`. `BitsConfig` at `ShellRoot.svelte` drives RTL `dir` and `defaultLocale` for all bits-ui portals.
- **`Select` / `Alert` / `Badge` rest & a11y forwarding (R1 `b6d8629`):** `Select.svelte` accepts `aria-invalid` and `aria-describedby` props and forwards them to `Select.Trigger` (fixing Review 3A Major #1); `Alert.svelte` and `Badge.svelte` destructure `{ variant, class: className, children, ...rest }` and spread `{...rest}` onto their root `<div>`/`<span>` so `role`, `aria-*`, and data attributes pass through.
- **Appearance container-query previews & hydration:** `resources/css/app.css` defines `.preset-preview-container { container-type: inline-size; }` and `.preset-preview-grid` breakpoints at `360px` (2 cols), `552px` (3 cols), and `912px` (5 cols). `Settings/Appearance.svelte` hydrates server theme via `hydrateThemeFromServer(currentTheme, currentThemePreset)` inside guarded initialization (`svelte-ignore state_referenced_locally`), while `lib/theme.svelte.ts` guards localStorage access via `hasStoredTheme()`/`hasStoredPreset()` and `initTheme()` only in `app.ts` `setup` on the client.
- **Billing 4-provider mutations (`Billing/Plans.svelte`, `Billing/Subscription.svelte`):** checkout, cancel, and portal mutations use raw `fetch()` with `csrfHeaders()` (`lib/webauthn.ts`) and `extractErrorMessage()` instead of Inertia forms (3 `fetch()` call sites: `POST /billing/checkout`, `POST /billing/subscription/cancel`, `POST /billing/portal`). Provider redirects are validated by `safeRedirectUrl(raw)` before `window.location.assign(...)`. All provider specifics remain capability-driven (`ProviderCapabilities`, `TaxIdPolicy`, 4 providers).
- **Auth/Login open-redirect guard:** `safeRedirectTarget(raw)` (line 61) defaults to `'/dashboard'` and rejects non-strings, empty values, `//` protocol-relative paths, non-`/` starts, and backslashes, then confirms `new URL(trimmed, window.location.origin).origin === window.location.origin`.
- **Storage prefix refetch & trimmed signed URL (`Storage/Index.svelte`):** upload/list requests rebuild `?prefix=` from `prefixFilter.trim()` (URL-encoded) and re-run `applyPrefixFilter()` after upload when a prefix is active; signed-download responses validate `isSafeUrl(signed.url)` and open `signed.url.trim()` with `noopener,noreferrer`; external URLs are rejected unless `trimmed.startsWith('/')` or same-origin and free of `\\`/`//`.

---

## 6. Build, Typecheck & Parity Verification Evidence

Evidence recorded on `b6d8629`:

| Check | Command | Exit | Result |
|---|---|---:|---|
| Install + typecheck + build | `cd templates/svelte-shell && npm ci --no-audit --no-fund && npm run check` | **`0`** | `added 83 packages in 2s`; `svelte-check found 0 errors and 0 warnings`; `6070 modules transformed`; `✓ built in 3.69s` |
| Page coverage | `diff -u` of logical stems `templates/vue-shell/resources/js/pages/**/*.vue` vs `templates/svelte-shell/resources/js/pages/**/*.svelte` | **`0`** | `36/36` pages, empty diff |
| Generated DTO parity | `diff -rq` + `LC_ALL=C ls -1 *.ts \| xargs sha256sum \| sha256sum` in both `types/generated/` | **`0`** | `124` files, `0` `bigint`, SHA-256 `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`, byte-for-byte match with `vue-shell` |
| i18n parity | `cmp` on `lib/i18n.ts` + `lib/i18n-admin.ts` | **`0`** | Byte-for-byte match with `vue-shell` (`totalEn=937 totalPt=937 baseEn=588 basePt=588 adminEn=349 adminPt=349 missingInPtBr=0 missingInEn=0 dupBaseEn=0 dupBasePt=0 dupAdminEn=0 dupAdminPt=0 overlapEn=0 overlapPt=0`) |
| Static rules | `ZERO_ANY`, `ZERO_REACT_VUE_DEPS`, `ZERO_REACT_VUE_IMPORTS`, `ZERO_DEAD_ADMIN_I18N`, `LEAN_BOUNDARY_OK` | pass | Zero `any` outside `generated/`, zero React/Vue deps or imports, zero dead admin i18n keys, lean module boundary preserved |
| Hygiene | `find` for `.rs`/`Dockerfile`/`compose.yaml`/`.env*`; `node_modules/` and `public/build/` removal | pass | `0` forbidden files; `node_modules/` and `public/build/` absent |

Docs-pass re-verification performed while writing this report (read-only): `git status --short` clean before the doc write; `diff -rq` generated types and `cmp` on both i18n files exited `0`; page-stem diff exited `0`; `grep -rnE '\bany\b' resources/js --exclude-dir=generated` -> `0`; forbidden-file `find` -> `0`.

Browser/E2E rendering verification (Playwright/axe-core at `375px` and `1280px`, mount of generated Svelte app) is **not** performed in this wave; it is deferred to `P3-Matrix-Integrate` (Wave 3.2) once `kit-cli` wires `--frontend svelte`.

---

## 7. Cross-Family Review Ledger & Non-Blocking Deferred Items

Cross-family reviewer: `antigravity / gemini-helium` (`thought_level: "xhigh"`) against DeepSeek Flash authors.

| Review | Scope | Verdict | Counts (B/M/m) | Resolution |
|---|---|---|---|---|
| Review 3A | Foundation + Core + Auth + Settings | `CHANGES_REQUIRED` | `0 / 1 / 5` | Major: `Select.svelte` missing `aria-invalid`/`aria-describedby`; fixed in `b6d8629` |
| Review 3B | Billing + Projects + Organizations + Notifications + Storage + Admin | `CHANGES_REQUIRED` | `0 / 1 / 7` | Major: `Organizations/Invitations.svelte` dropped `aria-invalid`/`aria-describedby` on `#invitation-role`; fixed in `b6d8629` |
| Remediation R1 (`b6d8629`) | 3A #1–#6 + 3B #1, #2, #4, #5, #7 | — | 12 files, `+82/-27` | `Select` a11y, `Alert`/`Badge` rest props, URL guards, const migration |
| Unified Re-Check R1 | Fresh `antigravity / gemini-helium` (`xhigh`) over `b6d8629` | **`PASS`** | **`0 / 0 / 1`** (plus 3 previously deferred Minors) | Settled |

### 7.1 Non-Blocking Minors

1. **New Minor (Re-Check R1):** `templates/svelte-shell/resources/js/pages/Settings/Connections.svelte:124` — pass `data.authorizationUrl.trim()` to `window.location.assign(...)` (currently un-trimmed after `isSafeHttpUrl`; non-blocking).
2. **Deferred 3B #3:** one-time initial snapshots use `untrack` in 7 pages (`Organizations/Settings`, `Storage/Index`, `Admin/{Users,Accounts,Billing,Audit,Jobs}`) to match Vue's non-reactive `ref()`/`useForm()` initial capture semantics; not functionally blocking.
3. **Deferred 3B #6:** `Notifications/Index.svelte` performs a double round-trip on mark-read; cross-cutting with backend/Vue and intentionally left for a later unified slice.
4. **Deferred 3B #8:** `Billing/Plans.svelte` passes redundant `value` + `oninput` on 4 checkout payer fields; harmless parity with Vue behavior.

---

## 8. Wave 3.2 `kit-cli` Integration Notes

`kit-cli` still targets `vue-shell` only at `b6d8629`. `P3-Matrix-Integrate` must wire the Svelte overlay with these exact contracts:

- **Entry document & view contract:** `templates/svelte-shell/resources/views/app.html` is identical to `vue-shell`'s, using `{{ vite("resources/js/app.ts") }}`, `{{ inertia_head }}`, and `{{ inertia }}`; no backend view changes are needed.
- **Vite config:** `templates/svelte-shell/vite.config.ts` uses `laravel({ input: ['resources/js/app.ts'], refresh: ['resources/views/**'], detectTls: false })`, `svelte()` (`@sveltejs/vite-plugin-svelte`), `tailwindcss()` (`@tailwindcss/vite`), alias `@` -> `./resources/js`, dev host `127.0.0.1:5174`, and ignores `**/storage/**` / `**/target/**`. Build produces the same `public/build` manifest consumed by `laravel-vite-rust`.
- **Extra root files to emit for Svelte:** `svelte.config.js` (`vitePreprocess()`), `components.json` (`shadcn-svelte` new-york schema, Tailwind CSS variables, `@/` aliases), `.npmrc` (`ignore-scripts=true`, `audit=true`), `package-lock.json` (committed lockfile), plus `package.json`, `tsconfig.json`, `vite.config.ts`. `Dockerfile`'s existing `COPY package.json package-lock.json .npmrc` -> `npm ci` -> `npm run build` flow already covers these once the frontend is selected.
- **Template embedding:** `tools/kit-cli/build.rs:85` generates `VUE_SHELL_FILES`; a parallel embedded slice (e.g. `SVELTE_SHELL_FILES` generated from `templates/svelte-shell`) is required, with frontend selection replacing the hardcoded `crate::VUE_SHELL_FILES` uses at `tools/kit-cli/src/ops.rs:1750`, `:1768`, and `:1795`.
- **Frontend validation:** `parse_frontend` (`tools/kit-cli/src/ops.rs:73-86`) currently returns `InvalidOption` for `"svelte"` ("planned for Phase 3"). Wave 3.2 must accept `"svelte"` and route to the Svelte overlay while keeping `"vue"` as the default.
- **Exact `.vue` -> `.svelte` module-filtering lines in `tools/kit-cli/src/ops.rs`:**
  - `is_module_page` (`lines 1708-1724`) maps module ids to page paths using `.vue` literals: `resources/js/pages/Settings/ApiKeys.vue` (1711), `Settings/Security.vue` (1714), `Settings/Connections.vue` (1718), `Settings/Privacy.vue` (1719), plus directory prefixes `Admin/`, `Auth/`, `Billing/`, `Notifications/`, `Storage/`, `Organizations/`. For Svelte these must resolve `.svelte` equivalents (normalize extension or branch on selected frontend).
  - `omitted_asset` (`lines 1898-1930`) mirrors the same `.vue` literals in the page-omission match: `Settings/Security.vue` (1901), `Settings/Privacy.vue` (1907), `Settings/Connections.vue` (1909), `Settings/ApiKeys.vue` (1910), alongside directory prefixes `Auth/` (1900), `Organizations/` (1902, also `account_mode == "personal_only"`), `Billing/` (1905), `Storage/` (1906), `Notifications/` (1908), `Admin/` (1911), then module type barrels `types/{auth,tenancy,billing,storage,privacy,notifications,oauth,api,flags,admin}.ts` (1918-1927). Svelte must use `.svelte` page paths with the same omission rules (plus `module_scaffold_files` at `lines 1760-1786` and `generated_type_files_for` at `:1727-1747`).
- **`ShellRoot.svelte` & app bootstrap:** generated apps mount `ShellRoot` from `resources/js/app.ts`; Wave 3.2 only needs to copy the overlay and substitute `package.json` name/markers as it does for Vue. `ShellRoot.svelte` must remain the sole `<BitsConfig>` root wrapper.
- **Lean-app type import guarantee:** module type barrels in `types/*.ts` re-export only generated files present for installed modules (`types/auth.ts` -> `generated/auth`, etc.), and `types/pages.ts` imports only `./generated` core types; once `omitted_asset` filters Svelte page paths and `module_scaffold_files` backfills module generated files, a lean app generated with `--frontend svelte` compiles without importing missing module pages or DTOs. This guarantee mirrors `vue-shell` and must be proven in Wave 3.2 by `kit-cli` `generate_and_smoke` + `svelte-check`.

---

## 9. Explicitly Not Verified in This Wave

- Browser/Playwright rendering, console-error checks, overflow, Tab focus walk, and axe-core at `375px` and `1280px` (deferred to `P3-Matrix-Integrate` / `frontend-verify`).
- Generated-app scaffold and `--frontend svelte` CLI flag (deferred to `P3-Matrix-Integrate`, Wave 3.2).
- Full Docker build/runtime of a generated Svelte app (depends on Wave 3.2 CLI selection; existing `Dockerfile`/`compose.yaml` contracts are unchanged).
