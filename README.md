# laravel-rust-kit

A source-owned, modular-monolith SaaS starter kit for **Laravel Rust** (`laravel-rust = "=0.7.0"`), built for Rust edition `2024` (`rust-version = "1.99"`), `mimalloc 3`, and PostgreSQL `17+` with Row-Level Security.

Generate a complete, editable application with the account model, modules, billing providers, optional landing page, and frontend you choose, then own the source from day one. The starter is self-hostable and Docker-first: there is no vendor lock-in and no Laravel Cloud or Vercel requirement.

| | |
|---|---|
| **Backend** | Laravel Rust `=0.7.0`, `mimalloc 3`, PostgreSQL `17+` with `ENABLE + FORCE` Row-Level Security (`26` tables in full SaaS), pure-Rust TLS (`rustls` + `aws-lc-rs`) |
| **Frontend** | Inertia v3 (`@inertiajs/* ^3.12.0`) with Vue 3.5 (default, TS `~6.0.3`), React 19 (TS `~7.1.2`), or Svelte 5 (TS `~7.1.2`); ECharts `^6.1.0`; Theme Studio (6 style packs, 8 token axes) |
| **Contracts** | Deterministic Rust → TypeScript DTO generation with `ts-rs 12.0.1` (`136` `.ts` files, `0` `bigint`) |
| **Product Launch** | Standalone `--landing` (`precision`/`editorial`/`playful` × `waitlist`/`lead`/`sale`/`pwyw`), Guest PWYW (`/checkout/public`), 5 mail drivers (incl. `postmark`), `/admin/mail` templates, `/admin/leads` CSV, `/admin/jobs` retry, `/terms`, `/privacy`, `/contact`, `/status`, `/sitemap.xml`, `/robots.txt`, LGPD telemetry consent gate |
| **License** | MIT — see [LICENSE](LICENSE) |

## Quickstart

Prerequisites: Rust `1.99+` (edition `2024`), Node.js + npm (lockfiles are committed; CI and Docker use Node 24), and Docker with Compose for the optional local stack.

`kit-cli` lives in this repository. Run it with `cargo run -p kit-cli -- ...`:

```bash
# Minimal app: authentication + organizations/billing-ready account model.
cargo run -p kit-cli -- new my-app \
  --account-mode both \
  --modules auth,tenancy,billing \
  --billing-providers stripe,abacate_pay \
  --frontend vue \
  --kit-path "$PWD"
```

Full SaaS configuration (all 11 modules, all 4 billing providers, SMTP mail, Svelte):

```bash
cargo run -p kit-cli -- new my-saas \
  --name "My SaaS" \
  --account-mode both \
  --modules auth,tenancy,billing,storage,privacy,notifications,oauth,api,mcp,flags,admin \
  --billing-providers stripe,abacate_pay,polar,woovi \
  --mail-driver smtp \
  --frontend svelte \
  --kit-path "$PWD"
```

`--kit-path "$PWD"` points the generated `Cargo.toml` at the local workspace crates. It is required today because the crates are `publish = false`; without it, dependencies are emitted as `version = "0.1.0"`. See [Post-v1.0 packaging notes](docs/guides/supported-vs-deferred.md).

### `kit-cli new` flags

| Flag | Values / default | Notes |
|---|---|---|
| `<DIR>` | positional, required | Target directory; must not exist or be empty. |
| `--name <NAME>` | defaults to directory basename | Display name; the app slug is derived (starts with a lowercase ASCII letter, `a-z0-9-_`). |
| `--account-mode <MODE>` | `personal`, `organizations`, `both` (default `both`); also accepts `personal_only`, `organizations_only` | Normalized to `personal_only` / `organizations_only` / `both` in `.kit/manifest.json`. |
| `--modules <LIST>` | comma-separated; default none | Ids: `admin,api,auth,billing,flags,mcp,notifications,oauth,privacy,storage,tenancy`. Dependencies must be listed too (e.g. `mcp` requires `api`, which requires `tenancy`). |
| `--billing-providers <LIST>` | comma-separated `stripe,abacate_pay,polar,woovi` (also accepts `abacatepay`) | Requires the `billing` module. |
| `--mail-driver <DRIVER>` | `log` (default), `smtp`, `resend`, `ses`, `postmark` | Transactional auth mail driver. |
| `--frontend <FRONTEND>` | `vue` (default), `react`, `svelte` | Selects the embedded shell overlay. |
| `--landing` | flag | Embeds `templates/landing` and serves compiled SEO HTML at `/`. |
| `--landing-mode <MODE>` | `waitlist`, `lead`, `sale`, `pwyw` | Optional conversion mode passed to `landing/build.mjs --mode` when `--landing` is enabled. |
| `--kit-path <PATH>` | optional path | Emits path dependencies into a local checkout of this repository. |
| `--dry-run` | flag | Print the plan without writing files. |
| `--json` | flag | Emit machine-readable JSON. |

The other five subcommands (`kit-cli --help` lists all six):

```bash
kit-cli add <MODULE> --app <DIR> [--billing-providers ...] [--dry-run] [--json]  # additive module install
kit-cli status --app <DIR> [--json]                                              # installed modules + managed-file integrity
kit-cli upgrade --app <DIR> [--dry-run] [--json] [--overwrite-conflicts]         # re-render kit-managed files and DTOs
kit-cli doctor --app <DIR> [--json]                                              # read-only 6-check health report
kit-cli export-types --out <DIR> [--json]                                        # regenerate TypeScript DTOs
```

`upgrade` is non-destructive: when a managed file no longer matches its recorded SHA-256 it fails atomically with `UpgradeConflict` (exit `1`, zero writes) unless you pass `--overwrite-conflicts`, which backs the modified files up under `.kit/backups/<timestamp>-v<version>/` before overwriting. A non-dry-run `upgrade` acquires `.kit/.lock`; `--dry-run` and `doctor` never create `.kit/` or `.kit/.lock`, never write. `doctor` prints its checklist (or `--json` report) to stdout and exits `0` only when `errorCount == 0`. Full reference: [Phase 4 upgrade CLI](docs/phase-4/01-upgrade-cli.md).

### Run a generated app locally

```bash
cd my-app
cp .env.example .env

# 1. Generate an APP_KEY and put the printed base64:... value in APP_KEY.
cargo run -- key:generate --show

# 2. Start the local stack: PostgreSQL 17 (+ Mailpit with the dev profile).
#    Set APP_KEY, DATABASE_URL and POSTGRES_PASSWORD in .env first; compose
#    fails closed when any of them is missing.
docker compose --profile dev up -d

# 3. Apply migrations and start the app + Vite dev server.
cargo run -- migrate --force
npm ci && npm run dev          # Vite on 127.0.0.1:5174
cargo run -- serve             # HTTP server (127.0.0.1:8000; --host/--port available)
```

For least-privilege runtime separation, run migrations as `migrator_admin` via `DATABASE_ADMIN_URL` with `cargo run -- migrate --database admin --force`, and keep `DATABASE_URL` connected as `app_user` (`NOBYPASSRLS NOINHERIT`). `docker compose --profile dev up -d postgres mailpit` starts only the local dependencies when you run the app with `cargo run -- serve`.

## Architecture Overview

The kit separates **versioned reusable crates** from **source-owned scaffold files**:

- **Workspace members (19):** `18` crates under `crates/` (`kit-core`, the 11 module crates, 4 billing adapter crates, `kit-mail-smtp`, `kit-integration-tests`) plus `tools/kit-cli`.
- **Source-owned scaffold files:** `src/modules/{mod,product,projects}.rs`, `src/policies/{mod,<module>}.rs`, `src/routes/{web,api}.rs`, `resources/js/pages/**`, `resources/css/app.css` and `database/migrations/**`. The generated application owns these files and can edit them freely.
- **`.kit/manifest.json` (`schemaVersion: 1`):** records app configuration, installed modules, billing providers and per-module scaffold files, plus SHA-256 digests of every kit-managed file in `managedFiles`: `src/modules/registered.rs`, `src/policies/registered.rs`, and every generated `resources/js/types/generated/*.ts` DTO (including `index.ts` and the module barrels emitted for the installed modules). `kit-cli status` and `kit-cli doctor` report drift, and `kit-cli add`/`kit-cli upgrade` stay additive without patching customized files.
- **Rust → TypeScript contracts:** `kit-cli export-types` generates DTOs with `ts-rs 12.0.1`: `136` `.ts` files, `0` `bigint`, byte-for-byte identical across Vue, React and Svelte (combined SHA-256 `15f595a52fbfe2f9788a46c63424cb1947eb6ca494c7ee49e732b1dc6680213e`).
- **Unified `Account` schema & RLS:** UUIDv7 identifiers across `personal_only`, `organizations_only` and `both` modes. Migrations run as `migrator_admin` (`BYPASSRLS`); the runtime pool connects as `app_user` (`NOSUPERUSER NOBYPASSRLS NOINHERIT`). Full SaaS enforces `ENABLE + FORCE ROW LEVEL SECURITY` on **`26`** tables (`23` tenant-scoped via `with_tenant_tx` + `3` platform/public: `billing_public_leads`, `contact_submissions`, `kit_email_templates`). See [docs/PATTERNS.md](docs/PATTERNS.md).
- **Four independent controls** ([PRODUCT.md](PRODUCT.md) §4): entitlements (what an account may use), authorization (what an actor may do), release gates (what is released to a scope), and experiment assignment (which variant a subject receives, with separate exposure and outcome tracking).

## 11-Module Matrix

Modules are selected with `--modules` and resolved in deterministic dependency-first order.

| Module id | Crate | Depends on | Role |
|---|---|---|---|
| `admin` | `kit-admin` | `auth`, `flags` | Native Inertia Platform Admin area (`15` permissions, `9` nav entries: dashboard, users, accounts, billing, flags, audit, jobs retry, leads + formula-safe CSV, mail templates editor/preview) and append-only `kit_audit_events`. |
| `api` | `kit-api` | `tenancy` | Scoped API keys, rate limiting, and an OpenAPI 3.1 document at `/api/openapi.json`. |
| `auth` | `kit-auth` | — | Email/password, social login, magic links, passkeys, TOTP MFA, verification, password reset, sessions, and transactional mail drivers. |
| `billing` | `kit-billing` | `tenancy` | Provider-independent plans, subscriptions, payments, entitlements, webhook deduplication/reconciliation, and adapter registry. |
| `flags` | `kit-flags` | `auth` | Feature flags, release gates, percentage rollouts, and A/B experiments with exposure and outcome tracking. |
| `mcp` | `kit-mcp` | `api` | Streamable HTTP MCP server (`POST /mcp`) over scoped API keys with strict origin checks and PostgreSQL rate limiting. |
| `notifications` | `kit-notifications` | `tenancy` | In-app notification center, preferences, Reverb broadcast authorization, and an external-channel extension point. |
| `oauth` | `kit-oauth` | `tenancy` | External account connection flows with encrypted tokens, key rotation, scope validation, refresh and revocation. |
| `privacy` | `kit-privacy` | `storage` | Personal data export, deletion/anonymization hooks, consent lifecycle, and configurable retention. |
| `storage` | `kit-storage` | `auth` | Private object storage with `local`, `s3`, `gcs` drivers and a `StorageDriver` trait for custom backends. |
| `tenancy` | `kit-tenancy` | `auth` | Personal and organization accounts, memberships, invitations, permissions, and PostgreSQL RLS tenant context. |

## 4-Billing-Provider Matrix

All adapters implement `kit_core::billing::BillingProvider` with explicit, per-provider capability declarations. Any combination may coexist in one app.

| CLI id | Crate | Highlights | Merchant of Record | Webhook timestamp |
|---|---|---|---|---|
| `stripe` | `kit-billing-stripe` | Card, Pix, Pix Automático, customer portal, partial refunds | No | Yes |
| `polar` | `kit-billing-polar` | Card (Pix rejected before HTTP), customer portal, partial refunds, trials, coupons, seat/usage billing | Yes | Yes |
| `abacate_pay` | `kit-billing-abacatepay` | Pix one-time, Pix Automático, card; no customer portal | No | No |
| `woovi` | `kit-billing-woovi` | Pix one-time, Pix Automático (BRL centavos only), manual rebilling, partial refunds; no card, no portal | No | No |

> **Polar.sh does NOT pay out sellers registered in Brazil.** Use `abacate_pay` or `woovi` for Brazilian entities. Polar is a Merchant-of-Record option only for entities in supported payout countries; see the full 20-field capability table in [supported vs deferred](docs/guides/supported-vs-deferred.md).

Incoming provider webhooks share one idempotency schema: `billing_webhook_events` with `UNIQUE (provider, environment, dedup_key)` (SHA-256 `dedup_key`, plus a nullable audit-only `provider_event_id`), so retries and providers that mint a new event id on redelivery still deduplicate. Webhook routes are mounted outside CSRF and verify signatures fail-closed. Details: [docs/phase-2/01-billing-providers.md](docs/phase-2/01-billing-providers.md).

## 3-Frontend Parity

| Frontend | Framework | Inertia client | UI primitives | Styling | Typecheck (`npm run typecheck`) | Hardened Docker image |
|---|---|---|---|---|---|---|
| `vue` (default) | Vue `^3.5.48` | `@inertiajs/vue3 ^3.12.0` | `shadcn-vue` + `reka-ui 2.12.0` | Tailwind v4 (`tailwindcss ^4.3.5`) | `vue-tsc --noEmit` (TS `~6.0.3`) | `209.78 MiB` (`v1.0` benchmark) |
| `react` | React `^19.3.1` | `@inertiajs/react ^3.12.0` | Radix UI primitives + shadcn patterns | Tailwind v4 (`tailwindcss ^4.3.5`) | `tsc --noEmit` (TS `~7.1.2`) | `209.82 MiB` (`v1.0` benchmark) |
| `svelte` | Svelte `^5.62.0` | `@inertiajs/svelte ^3.12.0` | `bits-ui ^2.24.3` / shadcn-svelte | Tailwind v4 (`tailwindcss ^4.3.5`) | `svelte-check --tsconfig ./tsconfig.json` (TS `~7.1.2`) | `209.89 MiB` (`v1.0` benchmark) |

Parity across all three shells (`v1.3` on `feat/v1.3-integrate`):

- `46/46` Inertia pages in each shell template (including `Analytics/Index`, `Onboarding/Index`, `Chat/Index`, `10` `Admin/*` pages including `Admin/Leads` and `Admin/Mail`, and `5` `Public/*` pages: `Checkout`, `Terms`, `Privacy`, `Contact`, and `Status`).
- `136/136` generated TypeScript DTOs (`0` `bigint`; combined SHA-256 `15f595a52fbfe2f9788a46c63424cb1947eb6ca494c7ee49e732b1dc6680213e`).
- ECharts `^6.1.0` chart suite, Dual-Mode SSE Chat + opt-in `LaravelAiChatResponder` (`--features ai`, `AI_CHAT_ENABLED=false` default), `ConsentBanner` LGPD opt-in UI across Vue, React, and Svelte, and Theme Studio (`6` style packs, `8` CSS token axes, LP `lrk-landing:scheme` bridge).

## Verified Quality Baseline (`v1.0`, Phase 4 integrated)

| Check | Result |
|---|---|
| Workspace tests on PostgreSQL 17 (`CARGO_NET_OFFLINE=true KIT_CLI_RUN_NPM=1 cargo test --workspace --locked -- --test-threads=1`) | **`838/838` passed** across 19 workspace crates (`0` failed, `0` ignored), including the 12-cell 3-frontend matrix, customized Vue/React/Svelte upgrades, and adversarial PG 17 production-readiness suites |
| 3-frontend matrix (`{vue,react,svelte}` × `{lean-personal, lean-orgs, incremental kit add, full SaaS}`) | **12/12 cells** pass `cargo check --all-targets` (`-D warnings`) and `npm ci && npm run check` |
| `cargo clippy --workspace --all-targets -- -D warnings` | **`0` warnings** |
| Workspace dependencies | **`0` unused** workspace deps; **`0`** `native-tls` / `openssl-sys` / `ring` / `openssl` dependencies |
| `unsafe_code` | **`19/19`** workspace members forbid it: `unsafe_code = "forbid"` under root `[workspace.lints.rust]`, plus `#![forbid(unsafe_code)]` in all `18` `crates/*/src/lib.rs` and `tools/kit-cli/src/{lib,main}.rs`; **`0`** real `unsafe` blocks repo-wide |
| TLS / crypto | Pure-Rust `rustls` + `aws-lc-rs`; Docker binaries link zero `libssl` / `libcrypto` |
| Docker hardening | Multi-stage `cargo-chef` build, pinned base images, non-root `uid=10001(app)`, `/up` liveness and `/ready` readiness probes |

## Documentation

**Guides & Playbooks**

- [Engineering patterns (`docs/PATTERNS.md`)](docs/PATTERNS.md)
- [Customization and upgrades](docs/guides/customization-and-upgrades.md)
- [Self-hosting and deployment](docs/guides/self-hosting-and-deployment.md)
- [Deploy on a VPS with Docker Compose](docs/guides/deploy-docker-vps.md)
- [Deploy on Fly.io & GCP Cloud Run](docs/guides/deploy-fly-and-cloud-run.md)
- [Supported vs deferred capabilities](docs/guides/supported-vs-deferred.md)

**Examples**

- [Lean internal tool](docs/examples/lean-internal-tool.md)
- [Full SaaS with multiple billing providers](docs/examples/full-saas-multi-billing.md)
- [Upgrading a customized app](docs/examples/upgrading-customized-app.md)

**Specs and roadmap**

- [PRODUCT.md](PRODUCT.md) — product specification and scope
- [ARCHITECTURE.md](ARCHITECTURE.md) — architecture decisions
- [ROADMAP.md](ROADMAP.md) — delivery phases and status

**Phase reports**

- [Phase 0 synthesis](docs/phase-0/00-synthesis.md)
- [Phase 1 integration](docs/phase-1/06-integration.md)
- [Phase 2 integration](docs/phase-2/06-integration.md)
- [Phase 3 matrix integration](docs/phase-3/03-matrix-integration.md)
- [Phase 4 upgrade CLI (`kit-cli upgrade` & `kit-cli doctor`)](docs/phase-4/01-upgrade-cli.md)
- [Phase 4 production readiness scorecard](docs/phase-4/02-production-readiness.md)
- [Phase 4 docs and examples](docs/phase-4/03-docs-examples.md)
- [Phase 4 v1.0 final integration release report](docs/phase-4/04-v1-release-report.md)

**License**

- [MIT](LICENSE)
