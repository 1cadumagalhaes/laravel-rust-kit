# Phase 3 — `P3-React`: Native React 19 + Inertia v3 + Radix/shadcn Frontend Overlay

Status: completed (submitted for independent reviewer / Captain acceptance on `feat/p3-react`) | Date: 2026-12-20 | Branch: `feat/p3-react` | Base: `main` @ `ff085b7`

---

## 1. Executive Summary & Hygiene Compliance

`P3-React` delivers the pure frontend overlay under `templates/react-shell/` implementing the complete Laravel Rust SaaS Starter UI in **React 19 + `@inertiajs/react` v3 + Radix UI + shadcn/ui + Tailwind CSS v4**, with 1-to-1 contract, behavioral, and Single-Nav Inset Shell parity against `templates/vue-shell/` — leaving all 19 Rust crates, backend handlers, and generated TypeScript DTO contracts untouched.

### 1.1 Commit Log (`ff085b7..HEAD`)

| Commit | Workstream | Author Model | Summary |
|---|---|---|---|
| `d1b829e` | Wave 1 (Foundation) | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Pure frontend overlay config, `app.html`, `app.css`, `app.tsx`, 124 generated TS DTOs, 12 type modules, 4 `lib/` files, 3 React hooks (`useShell`, `useTheme`, `useI18n`), 20 Radix/shadcn UI primitives, 4 shell components, 3 layouts |
| `3c017ab` | Wave 2B (8 pages) | `pi / cproxy/ollama/deepseek-v4.1-flash` (`high`) | `Billing/{Overview,Plans,Subscription,Payments}`, `Projects/Index`, `Notifications/{Index,Preferences}`, `Storage/Index` |
| `a78609c` | Wave 2A (14 pages) | `pi / cproxy/ollama/deepseek-v4.1-flash` (`high`) | `Welcome`, `Dashboard`, `Error`, 8 `Auth/*` pages, 3 `Organizations/*` pages |
| `a83a386` | Wave 2D (8 pages) | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | 8 native Inertia Platform Admin pages (`Admin/{Dashboard,Users,UserDetail,Accounts,Billing,Flags,Audit,Jobs}`) |
| `9f150a1` | Wave 2C (6 pages) | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | 6 Settings pages (`Settings/{Profile,Security,Appearance,Privacy,Connections,ApiKeys}`) |
| `4c44de5` | Remediation R1 | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Remediated all 4 Majors + 8 actionable Minors from cross-family Review #1 (`useEffect` theme hydration/init, create-dialog `createError` alert, `Select` `aria-invalid`/`aria-describedby`, passkey/magic-link redirect hardening, prop-to-state sync effects, stable variant keys, `FlashBanner` object-identity dismissal, `AuthLayout` icon parity) |
| *(this commit)* | Docs | Coordinator | Add `docs/phase-3/01-react-adapter.md` evidence and Wave 3.2 CLI integration guide |

### 1.2 Hygiene & Scope Compliance

- **Strict closed scope:** Every changed file since `ff085b7` is under `templates/react-shell/**` or `docs/phase-3/01-react-adapter.md`. Zero edits to `templates/vue-shell/`, `templates/svelte-shell/`, `tools/kit-cli/`, `crates/`, `Cargo.toml`, `Cargo.lock`, or `ROADMAP.md`.
- **Pure frontend overlay:** Zero `.rs`, `Dockerfile`, `compose.yaml`, `Cargo.toml`, database migration, or `.env*` files inside `templates/react-shell/`.
- **Lockfile & build artifacts:** `templates/react-shell/package-lock.json` is committed alongside `.npmrc` (`ignore-scripts=true`, `audit=true`). `templates/react-shell/node_modules/` and `templates/react-shell/public/build/` were removed prior to commit.
- **Zero pushes:** No `git push` was executed. All 7 delegated child threads were settled (`t3_thread_organize(action: "settle")`).

---

## 2. Dependency Versions (`templates/react-shell/package.json` & `package-lock.json`)

### 2.1 Runtime Dependencies (`dependencies`)

| Package | Semver Range | Resolved (`package-lock.json`) | Purpose |
|---|---|---|---|
| `@inertiajs/react` | `^3.12.0` | `3.12.0` | Inertia v3 React adapter (`createInertiaApp`, `router`, `useForm`, `usePage`, `Link`, `Head`) |
| `react` | `^19.3.1` | `19.3.1` | React 19 core runtime (`useSyncExternalStore`, ref-as-prop) |
| `react-dom` | `^19.3.1` | `19.3.1` | React 19 DOM renderer (`createRoot`) |
| `@radix-ui/react-dialog` | `^1.3.6` | `1.3.6` | Accessible modals (`Dialog`) and mobile sidebar drawer (`AppSidebar`) |
| `@radix-ui/react-direction` | `^1.2.2` | `1.2.2` | RTL/LTR `DirectionProvider` synced from Inertia locale |
| `@radix-ui/react-dropdown-menu` | `^2.3.1` | `2.3.1` | Accessible workspace switcher and user menu dropdowns |
| `@radix-ui/react-label` | `^2.1.21` | `2.1.21` | Accessible form labels (`Label`) |
| `@radix-ui/react-radio-group` | `^1.5.6` | `1.5.6` | Theme mode & 5 WCAG AA preset selection (`Settings/Appearance`) |
| `@radix-ui/react-select` | `^2.5.1` | `2.5.1` | Accessible combobox/select with empty-value sentinel & `--radix-select-trigger-width` |
| `@radix-ui/react-separator` | `^1.2.4` | `1.2.4` | Accessible horizontal/vertical dividers (`Separator`) |
| `@radix-ui/react-slot` | `^1.5.4` | `1.5.4` | Polymorphic `asChild` support (`Button`) |
| `@radix-ui/react-switch` | `^1.4.6` | `1.4.6` | Accessible toggle switches (`Switch`, RTL-aware thumb) |
| `@radix-ui/react-tabs` | `^1.2.6` | `1.2.6` | Accessible tabbed panels (`Notifications/Index`, `Admin/Flags`, `Admin/Jobs`) |
| `lucide-react` | `^1.94.0` | `1.94.0` | Icon set matching `lucide-vue-next` |
| `class-variance-authority` | `^0.7.1` | `0.7.1` | Variant styling (`Alert`, `Badge`, `Button`) |
| `clsx` | `^2.1.1` | `2.1.1` | Conditional class concatenation |
| `tailwind-merge` | `^3.7.3` | `3.7.3` | Tailwind v4 utility conflict resolution (`cn`) |

### 2.2 Build & TypeScript Tooling (`devDependencies`)

| Package | Semver Range | Resolved (`package-lock.json`) | Purpose |
|---|---|---|---|
| `vite` | `^8.4.4` | `8.4.4` | Bundler (`vite build`, port `5174`) |
| `@vitejs/plugin-react` | `^6.3.1` | `6.3.1` | React JSX transform & Vite 8 integration |
| `laravel-vite-plugin` | `^3.2.1` | `3.2.1` | Manifest & asset integration with Laravel Rust `vite()` helper |
| `tailwindcss` | `^4.3.5` | `4.3.5` | Tailwind CSS v4 core |
| `@tailwindcss/vite` | `^4.3.5` | `4.3.5` | Vite plugin for Tailwind v4 |
| `typescript` | `~6.0.3` | `6.0.3` | Strict typechecking (`tsc --noEmit`, `noUncheckedIndexedAccess`) |
| `@types/react` | `^19.3.4` | `19.3.4` | React 19 TypeScript definitions |
| `@types/react-dom` | `^19.3.0` | `19.3.0` | React DOM 19 TypeScript definitions |
| `@types/node` | `^22.13.5` | `22.20.8` | Node.js types for `vite.config.ts` |

---

## 3. Pure Frontend Overlay Layout (`templates/react-shell/`)

```text
templates/react-shell/
├── .npmrc                                  # ignore-scripts=true, audit=true (byte-identical to vue-shell)
├── components.json                         # shadcn/ui React schema (new-york, tsx: true, hooks: @/hooks)
├── package.json                            # React 19 + Inertia v3 + Radix UI + Vite 8 + Tailwind v4
├── package-lock.json                       # Deterministic lockfile (99 packages, zero Vue/Svelte deps)
├── tsconfig.json                           # strict, noUncheckedIndexedAccess, jsx: react-jsx
├── vite.config.ts                          # @vitejs/plugin-react, input: ['resources/js/app.tsx']
└── resources/
    ├── css/app.css                         # Verbatim copy from vue-shell (5 WCAG AA presets, container queries)
    ├── views/app.html                      # {{ vite("resources/js/app.tsx") }}, {{ inertia_head }}, {{ inertia }}
    └── js/
        ├── app.tsx                         # Inertia v3 entry, ./pages/**/*.tsx glob, DirectionProvider RTL/lang sync
        ├── vite-env.d.ts                   # Shared ShellProps augmentation on @inertiajs/core
        ├── types/
        │   ├── generated/                  # 124 .ts files byte-identical to vue-shell (0 bigint)
        │   └── {admin,api,auth,billing,flags,notifications,oauth,pages,privacy,projects,storage,tenancy}.ts
        ├── lib/                            # Verbatim copies from vue-shell (937/937 i18n + WebAuthn/CSRF)
        │   ├── i18n.ts
        │   ├── i18n-admin.ts
        │   ├── utils.ts
        │   └── webauthn.ts
        ├── hooks/
        │   ├── useShell.ts                 # Typed usePage<ShellProps>(), sortedNavigation, adminNavigation, RBAC/module checks
        │   ├── useTheme.ts                 # useSyncExternalStore + 5 WCAG AA presets + hydrateThemeFromServer guard
        │   └── useI18n.ts                  # Locale-bound t(), formatDate(), formatNumber(), formatMoney()
        ├── components/
        │   ├── ui/                         # Alert*, Badge, Button, Card*, Dialog, DropdownMenu, Input, Label,
        │   │                               # RadioGroup, Select, Separator, Switch, Table, Tabs, types.ts, index.ts
        │   └── shell/                      # AppSidebar, AccountSwitcher, UserMenu, FlashBanner
        ├── layouts/                        # AppLayout, AuthLayout, SettingsLayout
        └── pages/                          # 36 logical Inertia pages (.tsx) matching vue-shell 1-to-1
```

### 3.1 Single-Nav Inset Shell & React-Specific Architecture Highlights

- **Single-Nav Inset Shell parity (`AppSidebar.tsx`, `AppLayout.tsx`):** Zero desktop topbar / double nav; Brand header + Light/Dark toggle (`Sun`/`Moon` consistent across `AppSidebar` and `AuthLayout`); `AccountSwitcher` below brand hidden in `personal_only`; merged primary nav + quiet Settings group inside `<nav aria-label={t('app.primaryNavigation')}>`; dedicated sibling `<nav aria-label={t('nav.platformAdmin')} data-testid="platform-admin-nav">` rendered **only** when `adminNavigation.length > 0` with `adminRootPath` exact-match active logic; `UserMenu` footer; accessible Radix Dialog mobile drawer (`aria-haspopup="dialog"`, `sr-only` `DialogTitle`/`DialogDescription`, Escape/overlay dismiss, `onCloseAutoFocus` focus restore to menu trigger, auto-close on `page.url` change).
- **Inertia v3 React Root (`app.tsx`):** Never calls `usePage()` outside `<App {...props} />`. Tracks active locale from `props.initialPage.props` and `router.on('navigate', ...)` (cleaned up on unmount), syncing `document.documentElement.lang`/`dir` and wrapping `<App {...props} />` in Radix `<DirectionProvider dir={dir}>`.
- **External Theme Store (`hooks/useTheme.ts`):** Uses React 19 `useSyncExternalStore` over an immutable module snapshot (storage keys `react-shell:theme` / `react-shell:theme-preset`). `initTheme()` runs once in `app.tsx` setup and lazily inside `useEffect(..., [])` in `useTheme()`; `Settings/Appearance.tsx` runs `hydrateThemeFromServer()` inside `useEffect`, preventing any render-phase store mutation.
- **Radix UI Hardening (`components/ui/`):** `Select.tsx` maps empty-string option values (`""`) to private sentinel `__kit_select_empty__` (preventing Radix Select's empty-value runtime error), sizes popper content via `--radix-select-trigger-width`, and forwards `aria-invalid` / `aria-describedby` onto `SelectPrimitive.Trigger`. `Dialog.tsx` supplies an `sr-only` description fallback whenever `description` is omitted.

---

## 4. Complete 36-Page Logical Contract Table

All 36 pages under `templates/react-shell/resources/js/pages/` match `templates/vue-shell/resources/js/pages/**/*.vue` 1-to-1 and resolve dynamically via `import.meta.glob('./pages/**/*.tsx')`:

| # | Logical Inertia Component | React Page (`templates/react-shell/resources/js/pages/`) | Props Contract & Source | Layout |
|---:|---|---|---|---|
| 1 | `Welcome` | `Welcome.tsx` | `WelcomePageProps` (`@/types/pages`) | `AuthLayout` |
| 2 | `Dashboard` | `Dashboard.tsx` | `DashboardPageProps` (`@/types/pages`) | `AppLayout` |
| 3 | `Error` | `Error.tsx` | `ErrorPageProps` (`@/types/pages`) | `AppLayout` (auth) / `AuthLayout` (guest) |
| 4 | `Auth/ForgotPassword` | `Auth/ForgotPassword.tsx` | `ForgotPasswordPageProps` (`@/types/auth`) | `AuthLayout` |
| 5 | `Auth/Login` | `Auth/Login.tsx` | `LoginPageProps` (`@/types/auth`, passkey `csrfHeaders()` + same-origin redirect) | `AuthLayout` |
| 6 | `Auth/MagicLink` | `Auth/MagicLink.tsx` | `MagicLinkPageProps` (`@/types/auth`, GET-safe POST confirm + `_token`) | `AuthLayout` |
| 7 | `Auth/MagicLinkConfirm` | `Auth/MagicLinkConfirm.tsx` | `MagicLinkPageProps` (`@/types/auth`, delegates to `Auth/MagicLink`) | `AuthLayout` (via `MagicLink`) |
| 8 | `Auth/MfaChallenge` | `Auth/MfaChallenge.tsx` | `MfaChallengePageProps` (`@/types/auth`) | `AuthLayout` |
| 9 | `Auth/Register` | `Auth/Register.tsx` | `RegisterPageProps` (`@/types/auth`) | `AuthLayout` |
| 10 | `Auth/ResetPassword` | `Auth/ResetPassword.tsx` | `ResetPasswordPageProps` (`@/types/auth`) | `AuthLayout` |
| 11 | `Auth/VerifyEmail` | `Auth/VerifyEmail.tsx` | `VerifyEmailPageProps` (`@/types/auth`) | `AuthLayout` |
| 12 | `Organizations/Settings` | `Organizations/Settings.tsx` | `AccountSettingsPageProps` (`@/types/tenancy`) | `AppLayout` |
| 13 | `Organizations/Members` | `Organizations/Members.tsx` | `MembersPageProps` (`@/types/tenancy`) | `AppLayout` |
| 14 | `Organizations/Invitations` | `Organizations/Invitations.tsx` | `MembersPageProps` (`@/types/tenancy`) | `AppLayout` |
| 15 | `Billing/Overview` | `Billing/Overview.tsx` | `BillingOverviewPageProps` (`@/types/billing`) | `AppLayout` |
| 16 | `Billing/Plans` | `Billing/Plans.tsx` | `BillingOverviewPageProps` (`@/types/billing`, 4 providers Stripe/Polar/AbacatePay/Woovi + `csrfHeaders()`) | `AppLayout` |
| 17 | `Billing/Subscription` | `Billing/Subscription.tsx` | `BillingOverviewPageProps` (`@/types/billing`, `csrfHeaders()` cancel/portal + safe redirects) | `AppLayout` |
| 18 | `Billing/Payments` | `Billing/Payments.tsx` | `BillingOverviewPageProps` (`@/types/billing`) | `AppLayout` |
| 19 | `Projects/Index` | `Projects/Index.tsx` | `ProjectsIndexPageProps` (`@/types/projects`) | `AppLayout` |
| 20 | `Notifications/Index` | `Notifications/Index.tsx` | `NotificationsIndexPageProps` (`@/types/notifications`, preserves filters on mark-read) | `AppLayout` |
| 21 | `Notifications/Preferences` | `Notifications/Preferences.tsx` | `NotificationsPreferencesPageProps` (`@/types/notifications`) | `AppLayout` |
| 22 | `Storage/Index` | `Storage/Index.tsx` | `StorageIndexPageProps` (`@/types/storage`, `csrfHeaders()` upload/signed-url/delete + prefix refetch) | `AppLayout` |
| 23 | `Settings/Profile` | `Settings/Profile.tsx` | `ProfileSettingsPageProps` (`@/types/pages`) | `SettingsLayout` |
| 24 | `Settings/Security` | `Settings/Security.tsx` | `SecuritySettingsPageProps` (`@/types/auth`, WebAuthn passkeys, TOTP MFA, sessions + `csrfHeaders()`) | `SettingsLayout` |
| 25 | `Settings/Appearance` | `Settings/Appearance.tsx` | `AppearanceSettingsPageProps` (`@/types/pages`, mode-first, 5 WCAG AA container-query previews, Radix RadioGroup, guarded hydration) | `SettingsLayout` |
| 26 | `Settings/Privacy` | `Settings/Privacy.tsx` | `PrivacySettingsPageProps` (`@/types/privacy`, `csrfHeaders()`, 409 sole-owner localization, export/deletion/consent) | `SettingsLayout` |
| 27 | `Settings/Connections` | `Settings/Connections.tsx` | `ConnectionsSettingsPageProps` (`@/types/oauth`, `csrfHeaders()`, strict `http(s)` authorize URL guard) | `SettingsLayout` |
| 28 | `Settings/ApiKeys` | `Settings/ApiKeys.tsx` | `ApiKeysPageProps` (`@/types/api`, `csrfHeaders()`, in-dialog `createError` alert, past-expiry rejection, one-time token reveal) | `SettingsLayout` |
| 29 | `Admin/Dashboard` | `Admin/Dashboard.tsx` | `AdminDashboardPageProps` (`@/types/admin`) | `AppLayout` |
| 30 | `Admin/Users` | `Admin/Users.tsx` | `AdminUsersPageProps` (`@/types/admin`) | `AppLayout` |
| 31 | `Admin/UserDetail` | `Admin/UserDetail.tsx` | `AdminUserDetailPageProps` (`@/types/admin`) | `AppLayout` |
| 32 | `Admin/Accounts` | `Admin/Accounts.tsx` | `AdminAccountsPageProps` (`@/types/admin`) | `AppLayout` |
| 33 | `Admin/Billing` | `Admin/Billing.tsx` | `AdminBillingPageProps` (`@/types/admin`) | `AppLayout` |
| 34 | `Admin/Flags` | `Admin/Flags.tsx` | `AdminFlagsPageProps` (`@/types/admin`, flags + A/B experiments tabs, rollout rules, variant results) | `AppLayout` |
| 35 | `Admin/Audit` | `Admin/Audit.tsx` | `AdminAuditPageProps` (`@/types/admin`) | `AppLayout` |
| 36 | `Admin/Jobs` | `Admin/Jobs.tsx` | `AdminJobsPageProps` (`@/types/admin`, queued/failed jobs tabs) | `AppLayout` |

---

## 5. Verification Evidence (`4c44de5`)

| Check | Command / Method | Result |
|---|---|---|
| Clean install & build | `cd templates/react-shell && npm ci --no-audit --no-fund && npm run check` | **exit `0`** (`added 99 packages in 2s`; `tsc --noEmit` clean; `vite v8.4.4` transformed **`2950` modules**, built `72` chunks in **`269ms`**; `manifest.json` `23.51 kB`, `app.css` `50.35 kB`, `app.js` `473.59 kB`) |
| 36/36 Page parity | `diff -u` of sorted relative paths (`vue-shell` `.vue` vs `react-shell` `.tsx`) | **`vue=36 react=36` (`PAGES_36_OK`, `0` diff)** |
| 124 Generated TS DTOs | `LC_ALL=C ls -1 *.ts \| xargs sha256sum \| sha256sum` in `resources/js/types/generated` | **`count=124`, `bigints=0`, SHA-256 `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`** |
| 937/937 `en`/`pt-BR` i18n | Byte-identical `diff -q` vs `vue-shell` + key extraction | **`baseEn=588`, `basePt=588`, `adminEn=349`, `adminPt=349`, `totalEn=937`, `totalPt=937`, `missingInPtBr=0`, `missingInEn=0`, `0` duplicates, `0` overlaps** |
| Zero `any` types | `grep -rnE '(:\s*any\b\|\bas\s+any\b\|<any>\|Array<any>)' templates/react-shell/resources/js/` | **`0` matches** |
| Zero cross-framework deps | `grep -iE 'vue\|reka-ui\|svelte\|bits-ui'` on `package.json`, `package-lock.json`, `resources/js/` | **`0` matches** |
| Safety hygiene | `grep` for `dangerouslySetInnerHTML`, `innerHTML`, `eval(`, `new Function`, `console.*`, `TODO`/`FIXME` | **`0` matches** |
| Artifact & scope hygiene | `git diff --name-only ff085b7` + `rm -rf node_modules public/build` | **`0` out-of-scope files, `0` `.env*`/Rust/Docker files, working tree clean** |

---

## 6. Cross-Family Review Ledger

All `templates/react-shell/**` source files were authored exclusively by DeepSeek Flash (`pi / cproxy/ocgo/deepseek-v4.1-flash` and `pi / cproxy/ollama/deepseek-v4.1-flash`) and reviewed independently by **`antigravity / gemini-helium` (`thought_level: xhigh`)**:

| Review | Reviewer | Commit | Verdict | Counts (B / M / m) | Resolution |
|---|---|---|---|---|---|
| Review #1 | `antigravity / gemini-helium` (`xhigh`) | `9f150a1` | `CHANGES_REQUIRED` | `0 / 4 / 9` | All 4 Majors + 8 actionable Minors fixed in Remediation R1 (`4c44de5`); Minor #8 (`.gitignore`) deferred by design |
| Re-Check #1 | `antigravity / gemini-helium` (`xhigh`) | `4c44de5` | **`PASS`** | **`0 / 0 / 2`** | All 4 Majors + 8 Minors confirmed resolved; 2 non-blocking notes logged below |

### 6.1 Non-Blocking Follow-Ups & Intentional Deferrals

1. **Minor #8 (Deferred by design — no `templates/react-shell/.gitignore`):** `templates/vue-shell/.gitignore` owns the generated project's shared Rust + Node ignore rules (`/target/`, `/node_modules/`, `/public/build/`, `/bootstrap/ssr/`, `.env`). Adding a partial `.gitignore` inside the `templates/react-shell/` overlay would overwrite the shared `.gitignore` during Wave 3.2 overlay generation. (Developers running `vite build` directly inside `templates/react-shell/` before committing must remove `public/build/`, or Wave 3.2 may add `templates/react-shell/public/build/` to the repository root `.gitignore`.)
2. **Re-Check Minor #14 (Defense-in-depth control-char guard in `Auth/Login.tsx` and `Auth/MagicLink.tsx`):** Relative redirect/confirmation paths check `startsWith('/') && !startsWith('//') && !includes('\\')`, which does not reject embedded ASCII control characters (`/\t/evil.com`, `/\n/evil.com`) that WHATWG `new URL` strips. Because these values originate from the same-origin Rust backend, this is defense-in-depth; Wave 3.2 (or a future hardening pass) can reject `/[\u0000-\u001f\u007f]/` or resolve via `new URL(trimmed, window.location.origin)` and assert `parsed.origin === window.location.origin`.
3. **Re-Check Minor #15 (Resolved here):** `docs/phase-3/01-react-adapter.md` created in this final docs commit.

---

## 7. Wave 3.2 CLI Integration Notes (`tools/kit-cli`)

When wiring `--frontend react` in `P3-Matrix-Integrate` (Wave 3.2):

1. **Embedding & Overlay Model (`tools/kit-cli/build.rs`, `tools/kit-cli/src/ops.rs`):**
   - Embed `templates/react-shell` as `REACT_SHELL_FILES` in `tools/kit-cli/build.rs` using the same deterministic sorting and skip rules (`node_modules`, `dist`, `target`, `.git`, `public/build`).
   - Start from the shared Rust backend base (`VUE_SHELL_FILES`), strip Vue-only frontend paths when `frontend == "react"` (`package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `components.json`, `resources/views/app.html`, `resources/js/app.ts`, `resources/js/composables/**`, `resources/js/**/*.vue`), and overlay `REACT_SHELL_FILES`.
   - **Preserve `templates/vue-shell/.gitignore`:** Because `templates/react-shell/` intentionally omits `.gitignore`, the shared Rust + Node `.gitignore` (covering `/target/`, `/node_modules/`, `/public/build/`, `.env`) remains intact automatically.
2. **Entry Point & Vite Config:**
   - `resources/views/app.html` loads `{{ vite("resources/js/app.tsx") }}` instead of `resources/js/app.ts`.
   - `vite.config.ts` declares `input: ['resources/js/app.tsx']` with `@vitejs/plugin-react` and `laravel-vite-plugin` (`detectTls: false`, port `5174`).
   - **Dev-mode note:** Production builds (`vite build`) emit `public/build/manifest.json` keyed by `resources/js/app.tsx` and work out of the box with Laravel Rust's `vite()` template helper and the existing multi-stage `Dockerfile`. For live Vite HMR in development (`npm run dev`), verify whether `laravel-rust`'s `vite()` helper injects the React Fast Refresh preamble (`@viteReactRefresh`); if not, either disable Fast Refresh in dev or inject the preamble script in `app.html` during Wave 3.2 matrix smoke testing.
3. **Module Page Filtering & Incremental `kit add`:**
   - Map module-owned logical page paths to `.tsx` instead of `.vue` whenever `manifest.frontend == "react"`.
   - All 124 `resources/js/types/generated/*.ts` files, all 12 `resources/js/types/*.ts` files, `resources/css/app.css`, and all 4 `resources/js/lib/*.ts` files have identical names and contracts across Vue and React, so `keep_type_files` and `ADMIN_OWNED_TYPE_FILES` / `module_scaffold_files` logic applies directly without DTO changes.
4. **Docker & CI Compatibility:**
   - `templates/react-shell/.npmrc` (`ignore-scripts=true`) + committed `package-lock.json` cleanly pass `npm ci --no-audit --no-fund && npm run build` inside the existing Node 22/24 asset build stage of `Dockerfile`.
