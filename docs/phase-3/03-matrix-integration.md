# Phase 3 — Wave 3.2: `P3-Matrix-Integrate` Multi-Frontend CLI, Matrix E2E & Hardened Docker Smokes

Status: completed (submitted for independent reviewer / Captain acceptance on `feat/p3-matrix-integrate`) | Date: 2026-12-20 | Branch: `feat/p3-matrix-integrate` | Base: `main` @ `7cd0ea9`

Olorin stage: `stage_01a2935e-4f3c-75a6-8576-624b3f385b65` (`P3-Matrix-Integrate`, task `task_01a2935e-4f3c-75a6-8576-62480e5e8c1b`, attempt `att_01a293b6-18b1-72fd-af67-d6e4e6ec6114`, claim generation `2`)

---

## 1. Executive Summary, Commit Log & Hygiene Compliance

Wave 3.2 `P3-Matrix-Integrate` wires `tools/kit-cli` for all three frontends (**`vue` [default], `react`, `svelte`**) via clean pure-overlay assembly, extension-aware module filtering and additive `kit add`, a strict byte-for-byte Rust-to-TypeScript drift guard across all three shells (`124/124` DTOs, `0` `bigint`, `0` non-`.ts` entries), a frontend-agnostic CI workflow (`npm run typecheck`), React Fast Refresh dev support (`{{ vite_react_refresh() }}`) paired with a debug-only per-request CSP nonce (`laravel::view::use_csp_nonce`), and Wave 3.1 non-blocking polishes.

All **12 matrix variants** (`{vue, react, svelte} × {lean-personal, lean-orgs, incremental kit add, full SaaS}`) pass both `cargo check --all-targets` (`RUSTFLAGS="-D warnings"`) and `npm ci --no-audit --no-fund && npm run check`. Both **React** and **Svelte** hardened production multi-stage Docker images build cleanly (`209.82 MiB` / `209.89 MiB`, zero OpenSSL, `uid=10001(app)`), apply `26` migrations as `migrator_admin`, serve as `app_user` (`NOBYPASSRLS`), pass all HTTP/asset/MCP-origin probes, and stop with `ExitCode=0`. Cross-family review (`antigravity / gemini-helium`, `xhigh`) closed at **`PASS` (`0 / 0 / 3`)** after R1 (`5920270`).

### 1.1 Commit Log (`7cd0ea9..HEAD`)

| Commit | Workstream | Author Model | Summary |
|---|---|---|---|
| `22b389e` | Wave 3.1 polishes & CI | `pi / cproxy/ollama/deepseek-v4.1-flash` (`high`) | Root `.gitignore` entries for `react-shell`/`svelte-shell`; React `Auth/{Login,MagicLink}.tsx` control-char & same-origin URL guard; React `app.html` `{{ vite_react_refresh() }}`; Svelte `Settings/Connections.svelte` `.trim()`; `ci.yml` `npm run typecheck` (cherry-picked from `7c2ea7c`) |
| `4687611` | `kit-cli` multi-frontend | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Embed `REACT_SHELL_FILES`/`SVELTE_SHELL_FILES`, overlay assembly, `VALID_FRONTENDS`, extension-aware `is_module_page`/`omitted_asset`/`module_scaffold_files`, `Dockerfile` Svelte `svelte.config.js`, `package{,-lock}.json` slug substitution, TS drift guard, `smoke_6`–`smoke_8` (cherry-picked from `bb8ccc5`) |
| `5920270` | Remediation R1 | `pi / cproxy/ollama/deepseek-v4.1-flash` (`high`) | Debug-only per-request CSP nonce in `security_headers.rs` (`laravel::str::random(32)` + `laravel::view::use_csp_nonce(&nonce)`); expanded lockfile/override anti-contamination scans; `billing` in `add_flow`; strict non-`.ts` check in drift guard; doc updates (cherry-picked from `0bd70f7`) |
| *(this commit)* | Docs | Coordinator | Add `docs/phase-3/03-matrix-integration.md` |

Diffstat across code commits (`7cd0ea9..5920270`): **14 files changed, 1,492 insertions(+), 94 deletions(-)**.

### 1.2 Hygiene Compliance

- **Lockfiles committed:** `Cargo.lock` and all three `templates/{vue,react,svelte}-shell/package-lock.json` remain tracked and intact.
- **No build artifacts or secrets:** `find templates -type d \( -name node_modules -o -name build \)` is empty; zero `.env*` files tracked (only `.env.example`).
- **Docker & temp cleanup:** Zero `p3-smoke-*` or `p3-ws-pg17` containers, images, networks, or `/tmp/p3-docker-smoke-*` directories remain.
- **No pushes:** Zero `git push` executed; work remains on `feat/p3-matrix-integrate`.
- **Child threads settled:** All 6 delegated T3 child threads were settled (`t3_thread_organize(action: "settle")`).

---

## 2. Overlay Assembly Architecture & CLI Usage

### 2.1 Embedded Slices & Pure Overlay Model

`tools/kit-cli/build.rs` factors `emit_embedded_slice` over `TEMPLATE_SLICES` with deterministic sorted traversal, symlink rejection, canonical root-escape guard, `cargo:rerun-if-changed`, and skip rules (`node_modules`, `dist`, `target`, `.git`, `public/build`). `tools/kit-cli/src/lib.rs` re-exports:

- `VUE_SHELL_FILES` (`templates/vue-shell`) — shared backend/infra base + Vue frontend
- `REACT_SHELL_FILES` (`templates/react-shell`) — pure React 19 + Radix/shadcn overlay
- `SVELTE_SHELL_FILES` (`templates/svelte-shell`) — pure Svelte 5 + bits-ui/shadcn-svelte overlay

When generating `react` or `svelte`, `embedded_templates_for_frontend` (`tools/kit-cli/src/ops.rs`) drops Vue-only frontend paths via `is_vue_frontend_only_path`:

- **Stripped from `VUE_SHELL_FILES` when `frontend != "vue"`:** `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `components.json`, `.npmrc`, `resources/views/app.html`, `resources/css/app.css`, and `resources/js/**`.
- **Preserved from `VUE_SHELL_FILES` across all frontends:** `.gitignore`, `.dockerignore`, `.env.example`, `.github/**`, `Cargo.toml.tmpl`, `Dockerfile`, `build.rs`, `compose.yaml`, `database/**`, `public/**`, `src/**`, `vendor/**`.
- **Overlaid from the selected slice:** all files in `REACT_SHELL_FILES` or `SVELTE_SHELL_FILES` (zero cross-frontend fallback; empty overlay returns `KitError::MissingTemplate`).

Template substitutions performed in `new_with_templates`:

- `Cargo.toml.tmpl`: renders `{{APP_SLUG}}`, `{{KIT_CORE_DEP}}`, `{{EXTRA_DEPS}}`, `{{EXTRA_FEATURES}}`.
- `Dockerfile`: replaces binary placeholder `kit-app` with `app_slug`; when `frontend == "svelte"`, also patches `COPY tsconfig.json vite.config.ts components.json ./` -> `COPY tsconfig.json vite.config.ts components.json svelte.config.js ./` so `@sveltejs/vite-plugin-svelte` runs `vitePreprocess()` inside Docker's Node stage.
- `package.json` & `package-lock.json`: replaces `"name": "{shell_name}"` (`vue-shell` / `react-shell` / `svelte-shell`) with `"name": "{app_slug}"` (updates root `name` and lockfile `packages[""].name`; confirmed zero collisions across all 3 lockfiles).
- `.github/workflows/ci.yml`: invokes `npm run typecheck` instead of `npx vue-tsc --noEmit`, delegating cleanly to `vue-tsc --noEmit` (Vue), `tsc --noEmit` (React), or `svelte-check --tsconfig ./tsconfig.json` (Svelte).

### 2.2 CLI Usage (`--frontend vue|react|svelte`)

```bash
# Default (Vue)
kit-cli new my-vue-app --account-mode both --modules auth,tenancy,billing --billing-providers stripe,abacate_pay

# Lean internal tool (React, personal-only, no billing/org UI)
kit-cli new my-internal-tool --frontend react --account-mode personal --modules auth --mail-driver log

# Full Phase 2 SaaS (Svelte, all 11 modules, 4 billing providers, SMTP)
kit-cli new my-svelte-saas --frontend svelte --account-mode both \
  --modules auth,tenancy,billing,storage,privacy,notifications,oauth,api,mcp,flags,admin \
  --billing-providers stripe,abacate_pay,polar,woovi --mail-driver smtp

# Incremental additive module install (preserves customized files & respects manifest.frontend)
kit-cli add billing --app my-svelte-saas --billing-providers stripe,woovi
kit-cli add flags --app my-svelte-saas
kit-cli add admin --app my-svelte-saas   # requires flags; refuses with MissingDependencies(["flags"]) otherwise
```

`Manifest::parse` (`tools/kit-cli/src/manifest.rs`) enforces `VALID_FRONTENDS = &["vue", "react", "svelte"]`, returning `KitError::InvalidManifest` for unknown frontends; `parse_frontend` returns `KitError::InvalidOption` on invalid CLI flags.

### 2.3 Extension-Aware Filtering, Additive `kit add` & TS Drift Guard

- `is_module_page(rel, module_id, frontend)` maps the 9 page-owning modules (`admin`, `api`, `auth`, `billing`, `notifications`, `oauth`, `privacy`, `storage`, `tenancy`) to `.vue` (Vue), `.tsx` (React), or `.svelte` (Svelte), matching both directory prefixes (`Admin/`, `Auth/`, `Billing/`, `Notifications/`, `Organizations/`, `Storage/`) and single-file Settings pages (`Settings/{Security,Privacy,Connections,ApiKeys}{ext}`).
- `omitted_asset` in `new_with_templates` reuses `is_module_page` (omitting `Organizations/*` when `account_mode == "personal_only"` or `tenancy` is absent).
- `module_scaffold_files(module_id, frontend, account_mode)` iterates only the selected frontend's embedded slice, reads bytes via `embedded_frontend_bytes` (no cross-frontend fallback), and skips `Organizations/*` pages when `module_id == "tenancy" && account_mode == "personal_only"`.
- **TS Drift Guard (`export_types_matches_all_three_frontend_templates_byte_for_byte`):** runs `ops::export_types` and verifies every entry in `resources/js/types/generated/` is a regular `.ts` file (failing on any non-`.ts` entry or subdirectory), zero `bigint` occurrences, and byte-for-byte SHA-256 parity across all three shells:
  - `vue-shell`: `count=124`, `bigints=0`, SHA-256 `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`
  - `react-shell`: `count=124`, `bigints=0`, SHA-256 `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`
  - `svelte-shell`: `count=124`, `bigints=0`, SHA-256 `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`

### 2.4 React Vite Dev-Mode & CSP Nonce Findings (`01-react-adapter.md` §7.2)

- **Production (`public/hot` absent):** `laravel-vite-rust 0.1.1` resolves `public/build/manifest.json` keyed by `resources/js/app.tsx` (React) or `resources/js/app.ts` (Vue/Svelte). `{{ vite_react_refresh() }}` renders `""` (empty string), verified in the React Docker smoke (`@react-refresh=0` in `GET /` HTML).
- **Development (`APP_DEBUG=true` + `public/hot` present):** `templates/react-shell/resources/views/app.html` emits `{{ vite_react_refresh() }}` strictly before `{{ vite("resources/js/app.tsx") }}`. Cross-family Review #1 caught that `security_headers.rs` previously emitted `script-src 'self' http://127.0.0.1:5174` without a nonce, which would block the inline Fast Refresh preamble and framework reload script in browsers. Remediation R1 (`5920270`) updated `templates/vue-shell/src/http/middleware/security_headers.rs` (shared by all 3 frontends) to generate a CSPRNG per-request nonce (`laravel::str::random(32)`, `getrandom`-backed) and call `laravel::view::use_csp_nonce(&nonce)` before `next.run(request).await` **only when `is_debug` is true**; production remains strictly `script-src 'self'` (no nonce, no `'unsafe-inline'`).

### 2.5 Bundled Wave 3.1 Polishes (`22b389e`)

- `.gitignore`: added `templates/react-shell/{node_modules,public/build}/` and `templates/svelte-shell/{node_modules,public/build}/`.
- `templates/react-shell/resources/js/pages/Auth/{Login,MagicLink}.tsx`: added `CONTROL_CHAR_RE = /[\u0000-\u001f\u007f]/` plus same-origin `new URL(trimmed, window.location.origin)` check inside `try/catch` for relative paths when `typeof window !== 'undefined'` (Wave 3.1 Minor #14).
- `templates/react-shell/resources/views/app.html`: added `{{ vite_react_refresh() }}` above `{{ vite("resources/js/app.tsx") }}`.
- `templates/svelte-shell/resources/js/pages/Settings/Connections.svelte`: trimmed `data?.authorizationUrl` once into `authorizationUrl` before emptiness check, `isSafeHttpUrl`, and `window.location.assign` (Wave 3.1 Minor #1).
- `templates/vue-shell/.github/workflows/ci.yml`: replaced `npx vue-tsc --noEmit` with `npm run typecheck`.

---

## 3. Full 3-Frontend Matrix Verification (`5920270`)

Executed with `KIT_CLI_RUN_NPM=1 cargo test -p kit-cli --locked -- --nocapture` (exit `0`): **`4` lib + `31` `add_flow` + `8` `generate_and_smoke` = `43 passed; 0 failed; 0 ignored`** (`generate_and_smoke` completed in `72.13s`). Every matrix cell runs `cargo check --all-targets` (`RUSTFLAGS="-D warnings"`), `npm ci --no-audit --no-fund && npm run check`, `kit status` (`managedFilesClean: true`), and `assert_no_cross_frontend_contamination` (zero foreign `.vue`/`.tsx`/`.svelte` files, zero foreign packages across `dependencies`/`devDependencies`/`peerDependencies`/`optionalDependencies`/`overrides` and lockfile `packages` entries, exact `app.html` entry & `vite_react_refresh()` scoping, `security_headers.rs` nonce wiring, `.gitignore` present).

| Matrix Cell | Frontend | Account Mode & Modules | `cargo check` | `npm ci && npm run check` | Status |
|---|---|---|---:|---:|---|
| Lean (personal) | `vue` | `personal_only`, `auth`, `log` | `9.64s` | `7.21s` | PASS |
| Lean (orgs) | `vue` | `organizations_only`, `auth,tenancy`, `log` | `4.28s` | `7.16s` | PASS |
| Incremental `kit add` | `vue` | `both`, `auth` -> custom files + 10 `kit add` (`billing` `stripe,woovi`; `admin` after `flags`) | `9.04s` | `9.21s` | PASS |
| Full SaaS | `vue` | `both`, 11 modules, 4 providers, `smtp` (`36` pages, `124` DTOs) | `10.33s` | `8.97s` | PASS |
| Lean (personal) | `react` | `personal_only`, `auth`, `log` | `2.83s` | `5.27s` | PASS |
| Lean (orgs) | `react` | `organizations_only`, `auth,tenancy`, `log` | `1.30s` | `5.56s` | PASS |
| Incremental `kit add` | `react` | `both`, `auth` -> custom files + 10 `kit add` (`billing` `stripe,woovi`; `admin` after `flags`) | `3.37s` | `6.75s` | PASS |
| Full SaaS | `react` | `both`, 11 modules, 4 providers, `smtp` (`36` pages, `124` DTOs) | `3.15s` | `6.70s` | PASS |
| Lean (personal) | `svelte` | `personal_only`, `auth`, `log` | `5.54s` | `9.30s` | PASS |
| Lean (orgs) | `svelte` | `organizations_only`, `auth,tenancy`, `log` | `4.07s` | `9.33s` | PASS |
| Incremental `kit add` | `svelte` | `both`, `auth` -> custom files + 10 `kit add` (`billing` `stripe,woovi`; `admin` after `flags`) | `3.20s` | `12.81s` | PASS |
| Full SaaS | `svelte` | `both`, 11 modules, 4 providers, `smtp` (`36` pages, `124` DTOs) | `3.31s` | `12.65s` | PASS |

Legacy Vue smokes (`smoke_1`–`smoke_5`) also passed on the same run (`lean-app` `7.94s`, `saas-app` `8.50s`, `custom-app` `7.43s`, `full-phase2-app` `11.13s`, `incremental-phase2-app` `11.80s`).

---

## 4. Hardened Production Docker Smokes — React & Svelte (`4687611`)

Generated via `kit-cli new` with all 11 modules, all 4 billing providers (`stripe,abacate_pay,polar,woovi`), and `mail_driver=smtp`, vendored locally inside a temp dir (with synthesized `vendor/Cargo.toml` workspace root containing only `crates/kit-*`, `cargo generate-lockfile` resolving `513` packages, zero repo-path references remaining in `Cargo.toml`), built via the multi-stage `Dockerfile`, migrated against ephemeral `postgres:17-alpine` as `migrator_admin`, and served as least-privilege `app_user` (`NOBYPASSRLS`).

> **Note on R1 (`5920270`):** R1 changed only the `if is_debug` branch of `security_headers.rs` plus `tools/kit-cli` doc comments and tests; production `script-src 'self'`, `Dockerfile`, and frontend bundles are unchanged since `4687611`.

| Metric / Probe | React (`--frontend react`, port `18311`) | Svelte (`--frontend svelte`, port `18312`) |
|---|---|---|
| Static source check | `.vue=0`, `.svelte=0`, `.tsx=65` | `.vue=0`, `.tsx=0`, `.svelte=64` |
| Docker cold build wall time | **`149.17 s`** (exit `0`) | **`163.96 s`** (exit `0`) |
| Image SHA-256 | `sha256:fa7d109a4b20c67b62c75228c1e32cd7d972d541ebcab0d1c6a387bf2c9ea113` | `sha256:3b8bba54798dd8ff016e41bc42dc6eaca09060209cfd56362404e260ed42811a` |
| Image size | **`220,016,722 B` (`209.82 MiB`)** | **`220,086,138 B` (`209.89 MiB`)** |
| Binary size (pre-strip -> post-strip) | `74,566,792 B` -> **`54,289,520 B`** | `74,566,528 B` -> **`54,289,520 B`** |
| `ldd` linkage (`libssl`/`libcrypto`) | `linux-vdso.so.1`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `ld-linux-x86-64.so.2` (**`0` / `0`**) | Same 5 libs (**`0` / `0`**) |
| Container user (`id`) | `uid=10001(app) gid=10001(app) groups=10001(app)` | `uid=10001(app) gid=10001(app) groups=10001(app)` |
| Vite manifest (`public/build/manifest.json`) | `72` entries; **`resources/js/app.tsx`** -> `assets/app-D-HoCSlO.js` + `assets/app-Bxdh0i5I.css` (`isEntry:true`) | `87` entries; **`resources/js/app.ts`** -> `assets/app-BwwHNifu.js` + `assets/app-Cpukt-VM.css` (`isEntry:true`) |
| PG 17 schema & role | `26` migrations, `46` public tables (`21` RLS), `app_user` `rolsuper=f rolbypassrls=f` | `26` migrations, `46` public tables, `app_user` `rolsuper=f rolbypassrls=f` |
| `GET /up` | **`200`** | **`200`** |
| `GET /ready` | **`200`** (`{"status":"ready","database":"ok"}`) | **`200`** (`{"status":"ready","database":"ok"}`) |
| `GET /` (Inertia HTML + prod safety) | **`200`** (`data-page=1`, manifest error `0`, `@react-refresh=0`) | **`200`** (`data-page=1`, manifest error `0`, dev scripts `0`) |
| Built JS / CSS asset `GET` | **`200`** (`473,599 B`) / **`200`** (`50,357 B`) | **`200`** (`305,113 B`) / **`200`** (`49,353 B`) |
| `GET /login` | **`200`** (`Auth\/Login` present) | **`200`** (`Auth\/Login` present) |
| `GET /projects` (unauthenticated) | **`401`** (`{"error":"authentication required"}`) | **`401`** (`{"error":"authentication required"}`) |
| `POST /mcp` (`Origin: https://evil.example`) | **`403`** (`{"code":-32003,"message":"origin not allowed"}`) | **`403`** (`{"code":-32003,"message":"origin not allowed"}`) |
| Graceful stop (`docker stop -t 10`) | `ExitCode=0`, `OOMKilled=false`, `0` panics | `ExitCode=0`, `OOMKilled=false`, `0` panics |
| Cleanup (`p3-smoke-*` / `/tmp/p3-docker-smoke-*`) | Empty / `TMP_CLEAN` | Empty / `TMP_CLEAN` |

### 4.1 Real Production-Hardening Observations from Smoke Runs

1. **Non-localhost `APP_URL` enforced:** `TenancyServiceProvider` fails closed on `APP_ENV=production APP_URL=http://127.0.0.1:<port>` (`APP_URL must be configured to a non-localhost URL when APP_ENV=production`). Smokes configured `APP_URL=http://app.p3-smoke.test:<port>` and probed via `curl --resolve app.p3-smoke.test:<port>:127.0.0.1` (`Host: 127.0.0.1:<port>` returns `400`).
2. **`OAUTH_ENCRYPTION_KEY` enforced:** `AppOAuthProvider` fails closed without a 32-byte standard-base64 key when `APP_ENV=production`.
3. **Sample `/projects` auth gate returns `401` JSON (not `302`):** `projects.rs::require_context` returns `401 {"error":"authentication required"}` for unauthenticated requests on both frontends.
4. **Local `--kit-path` vendoring requires `vendor/Cargo.toml`:** Workspace-inherited crate manifests under `crates/kit-*` need a root workspace manifest (`vendor/Cargo.toml` excluding `tools/kit-cli`) when vendored into a standalone temp app for `cargo generate-lockfile` + Docker build.
5. **Vite manifest path:** `laravel-vite-plugin` writes `public/build/manifest.json` (no `.vite/` subdirectory), resolved natively by `laravel-vite-rust 0.1.1`.

---

## 5. Full Workspace Quality Gate

| Check | Commit | Result | Details |
|---|---|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings` | `5920270` | **exit `0`** | Zero warnings across all 19 workspace crates |
| Root `Cargo.toml` unused workspace deps scan | `5920270` | **exit `0`** | **`ZERO_UNUSED_WS_DEPS 32`** (all 32 `[workspace.dependencies]` entries referenced) |
| `cargo tree --workspace --locked \| grep -E '(^\| )(native-tls\|openssl-sys\|ring\|openssl) v'` | `5920270` | **clean** | **`ZERO_FORBIDDEN_DEPS`** |
| `KIT_PG_PORT=55470 cargo test --workspace --locked -- --test-threads=1` | `4687611` | **exit `0`** | **`815 passed; 0 failed; 0 ignored`** across 19 crates; `p3-ws-pg17` removed |
| `KIT_CLI_RUN_NPM=1 cargo test -p kit-cli --locked -- --nocapture` | `5920270` | **exit `0`** | **`43 passed; 0 failed; 0 ignored`** (12 matrix variants + 5 Vue smokes) |

> R1 (`5920270`) did not modify any of the 18 crates under `crates/`; only `templates/vue-shell/src/http/middleware/security_headers.rs` and `tools/kit-cli/**` changed, and `kit-cli` (which compiles the updated `security_headers.rs` in all generated apps with `-D warnings`) passed `43/43` on `5920270`.

### 5.1 Per-Crate Workspace Test Counts (PG 17, port `55470`, `4687611`)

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
| `kit-cli` | 43 | 0 | 0 | `4` lib + `31` `add_flow` + `8` `generate_and_smoke` (+7 vs Phase 2's 36) |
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
| **Total** | **815** | **0** | **0** | All doc-tests ok |

---

## 6. Cross-Family Review Ledger & Non-Blocking Follow-Ups

All code changes (`22b389e`, `4687611`, `5920270`) were authored by DeepSeek Flash (`pi / cproxy/ocgo/deepseek-v4.1-flash` and `pi / cproxy/ollama/deepseek-v4.1-flash`) and reviewed independently by **`antigravity / gemini-helium` (`thought_level: xhigh`)**:

| Review | Reviewer | Range / Commit | Verdict | Counts (B / M / m) | Resolution |
|---|---|---|---|---|---|
| Review #1 | `antigravity / gemini-helium` (`xhigh`) | `7cd0ea9..4687611` | `CHANGES_REQUIRED` | `0 / 1 / 4` | Major #1 (`security_headers.rs` debug CSP nonce for `vite_react_refresh()`) + Minors #2–#5 all fixed in R1 (`5920270`) |
| Re-Check #1 | `antigravity / gemini-helium` (`xhigh`) | `4687611..5920270` | **`PASS`** | **`0 / 0 / 3`** | All 5 Review #1 items verified `RESOLVED`; 3 non-blocking Minors logged below |

### 6.1 Non-Blocking Follow-Ups

1. **Re-Check #1 Minor #1 (`tools/kit-cli/src/ops.rs:1942-1944`):** Tighten the trailing doc clause on `new_with_templates` to describe filtering/patching/manifest stamping accurately (generated types depend on `installed_modules`, and overlay merging happens in `embedded_templates_for_frontend`).
2. **Re-Check #1 Minor #2 (`tools/kit-cli/tests/generate_and_smoke.rs:740-750`):** Recursively walk nested objects inside `overrides` (skipping `"."`) in `package_json_dependency_names`.
3. **Re-Check #1 Minor #3 (`tools/kit-cli/tests/generate_and_smoke.rs:919-928`):** Strengthen `security_headers.rs` checks beyond substring presence (verify `use_csp_nonce` stays inside `if is_debug` before `next.run(request).await` and `else` stays `"'self'"`, or add a middleware unit test).
4. **Review #1 out-of-scope notes:** `compose.yaml` and `ci.yml:91` keep the pre-existing `kit-app` placeholder; root `.gitignore` does not explicitly list `templates/vue-shell/public/build/`; Svelte `Settings/Connections.svelte` `isSafeHttpUrl` does not yet mirror the `CONTROL_CHAR_RE` check added to React `Login`/`MagicLink`.
5. **Phase 4 packaging note:** Generating with `--kit-path` requires synthesizing `vendor/Cargo.toml` when building standalone Docker images until published crates.io versions replace path dependencies (existing Phase 2 Wave 4A observation).

---

## 7. Explicitly Not Verified in This Wave

- Live browser/Playwright HMR execution with `APP_DEBUG=true` + `public/hot` to observe the generated CSP nonce header and React Fast Refresh script executing together in a real browser (debug nonce wiring is verified by upstream `laravel-rust 0.4.0` source audit, compilation under `-D warnings`, and source assertions; production empty-output behavior is verified in the React Docker smoke).
- `git push` (prohibited by branch workflow; Captain integrates `feat/p3-matrix-integrate` into `main`).
