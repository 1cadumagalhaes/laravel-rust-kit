# SaaS Starter — Implementation roadmap

Date: 2026-12-27 | Status: Phases 0–6 complete on `main`; Phase 7 (`v1.3`) full 3-shell parity integrated on `feat/v1.3-integrate`

See PRODUCT.md and ARCHITECTURE.md. These are dependency-ordered continuous delivery waves (`v0.1` → `v0.2` → `v1.0`) toward a full reusable starter kit, not release dates. Stabilize serial core contracts first so independent modules, billing adapters and frontends can be built in parallel without rework, rather than stopping at a minimal `v0.1`. Sequencing may change based on upstream support and implementation evidence.

## Phase 0 — Validate foundation

- [x] Pin the current Laravel Rust version (`0.4.0` at snapshot); check release notes and relevant upstream PRs.
- [x] Build the official skeleton with PostgreSQL; run native tests and verify Docker deployability with Rust dependency caching (e.g., `cargo-chef`).
- [x] Evaluate the Vue community starter, shadcn/UI SDK choices and official PHP template conventions.
- [x] Define the boundary between versioned reusable crates and source-owned scaffold files; prototype two modules with separate migrations, routes, services, page contracts and navigation in one application, plus additive post-generation installation.
- [x] Audit verified `^0.4` crates for security, Postgres support and migration ownership: `laravel-fortify 0.7.0` + `laravel-passkey 0.5.0`, `spatie-laravel-permission`, `spatie-laravel-activitylog`, `laravel-cashier`, `laravel-sanctum` and `laravel-mcp`.
- [x] Validate Rust-to-TypeScript Inertia prop contract generation (and Wayfinder status if applicable).
- [x] Validate the unified `Account` schema with UUIDv7 IDs and test whether PostgreSQL RLS (`SET LOCAL`) works reliably with connection pooling and non-transactional ORM reads.
- [x] Prototype a custom GCS storage driver approach (V4 signed URLs and private access) and recheck localization, API/OpenAPI and MCP gaps upstream.
- [x] Record decisions (including project license) and measured cold/cached build times, test runtime and runtime image size.

Exit: completed and merged to `main` (`docs/phase-0/00-synthesis.md` — GO for Phase 1).

## Phase 1 — Core application (v0.1 wave)

- [x] Source-owned generator and Vue/Inertia shell (`shadcn-vue@2.9.0` + `reka-ui@2.12.0` + Tailwind v4) with layout, settings, navigation, design tokens and typed Rust→TS (`ts-rs 12.0.1`) page contracts.
- [x] Module dependency registration, application-level configuration and core extension hooks/traits (navigation, audit and privacy) using native `ServiceProvider`.
- [x] Unified `Account` schema supporting personal, organizations or both (hiding org UI in personal-only mode) with UUIDv7 IDs, tenant context propagation and Conditional-Go PostgreSQL RLS invariants.
- [x] Full configurable Authentication: email/password, social login (native), magic links, passkeys (`webauthn-rs`, UUIDv7), TOTP MFA, verification, password reset and session management, plus `AuthMailer` supporting `log`/`resend`/`ses` and `kit-mail-smtp` (`lettre` pure-Rust TLS).
- [x] Membership/invitations, default and code-defined roles and module permissions (`spatie-laravel-permission` with custom UUIDv7 models and app-side membership checks).
- [x] Billing domain with independent entitlements, `billing_webhook_events` (`UNIQUE (provider, environment, dedup_key)`), provider-specific payer/tax metadata support and **Stripe + AbacatePay v2** thin in-house adapters validated end-to-end.
- [x] Localization and locale/time-zone preferences, baseline observability (`tracing`/`opentelemetry`) and Inertia/Reverb security hygiene (CSRF/CSP).
- [x] Integration tests proving tenant isolation, authorization and Stripe/AbacatePay billing flows; basic dev docs, CI checks and hardened cached container deployment (`/ready`).

Exit: completed and merged to `main` (`docs/phase-1/01-core-contracts.md` through `docs/phase-1/06-integration.md` — 383/383 workspace tests on PG 17, 0 clippy warnings, 0 forbidden deps, hardened Docker 195.25 MiB).

## Phase 2 — SaaS capabilities (v0.2 wave — parallelizable modules)

- [x] Remaining 2 payment providers (**Polar.sh** and **Woovi**, bringing Stripe, Polar.sh, AbacatePay and Woovi to individually selectable status, with provider-specific payer/tax metadata, webhook verification/deduplication/reconciliation and multi-provider coexistence).
- [x] External OAuth account connection infrastructure with key-rotation-safe token encryption and connection adapters (no generic business API clients).
- [x] Separate native Inertia Platform Administration area and admin-restricted audit events (append-only UUIDv7 `kit_audit_events` after `spatie-laravel-activitylog 0.2.6` audit).
- [x] In-app notification center, preferences, real-time Reverb delivery and external channel extension point; no required external delivery adapter.
- [x] Storage options: local, S3 compatible and custom GCS driver; validate private access, signed links and deletion.
- [x] Privacy foundation with module export/deletion hooks and feasible consent handling.
- [x] Release gates and A/B experimentation on native flags: consistent assignment, exposure tracking and product-defined outcomes.
- [x] Optional public API and MCP exposure with scoped authentication and rate limits (in-house `kit-api` / `kit-mcp` after rechecking upstream `laravel-sanctum` / `laravel-mcp`).

Exit: completed and merged to `main` (`docs/phase-2/01-billing-providers.md` through `docs/phase-2/06-integration.md` — 808/808 workspace tests on PG 17 across 19 crates, 0 clippy warnings, 0 unused/forbidden deps, 11 CLI modules + 4 billing providers, 937/937 en/pt-BR i18n, hardened Docker 209.78 MiB).

## Phase 3 — Additional frontends and matrix verification (v1.0 wave)

- [x] Implement Svelte and React page/layout adapters in parallel once the Vue shell and Rust→TS contracts freeze; keep backend and logical page contracts unchanged.
- [x] Verify optional modules (including native Inertia Platform Admin) install into each supported frontend and contribute cleanly to the shell.
- [x] Validate a lean internal-tool configuration and representative module + billing adapter combinations across Vue (default), React and Svelte.

Exit: completed and merged to `main` (`docs/phase-3/01-react-adapter.md` through `docs/phase-3/03-matrix-integration.md` — 815/815 workspace + 12-cell 3-frontend matrix tests on PG 17 across 19 crates, 0 clippy warnings, 0 unused/forbidden deps, 36/36 pages + 124/124 TS DTOs + 937/937 en/pt-BR i18n across Vue/React/Svelte, hardened Docker Vue 209.78 MiB / React 209.82 MiB / Svelte 209.89 MiB).

## Phase 4 — Stabilize generation and upgrades (v1.0 wave)

- [x] Add CLI support for generation and installation after generation with conflict detection and non-destructive changes.
- [x] Document customization boundaries, dependency upgrades, breaking changes and migration procedures.
- [x] Test upgrade paths from generated projects containing customized UI and business logic.
- [x] Complete production readiness checks: security and isolation, webhook replay, retry behavior, storage privacy, audit access, deployment health and test quality.
- [x] Publish usage examples and clear documentation of supported versus deferred capabilities.

Exit: completed and merged to `main` (`docs/phase-4/01-upgrade-cli.md` through `docs/phase-4/04-v1-release-report.md` — 838/838 workspace + 12-cell 3-frontend matrix + 11 upgrade_flow + PG 17 adversarial readiness tests across 19 crates/76 targets, 0 clippy warnings, 0 unused/forbidden deps, 19/19 workspace members forbid `unsafe_code`, 0 `unsafe` blocks, 106/106 doc links, 11/11 modules, 6/6 CLI subcommands, 0 unknown env vars, P4-F1/F2/F3 resolved).

## Phase 5 — v1.1 UX & Live Telemetry

- [x] Upgraded Vue, React 19, and Svelte 5 shells with `Analytics/Index` and `Onboarding/Index` (`36` → `38` pages), accessible `PasswordInput`, `Select`, `Dialog`, `SocialProviderIcon`, inline SVG charts, live notification polling/toasts, and live form validation.
- [x] Added backend Inertia auth validation, live notifications/flags evaluation endpoints, dashboard/analytics/onboarding handlers, and `is_some()` subject-scope guard in `kit-admin`.
- [x] Zero new npm or Cargo dependencies across the `v1.1` UX wave.

Exit: completed and merged to `main` (`docs/phase-5/01-v1.1-ux-release-report.md` — 849/849 workspace tests on PG 17 across 19 crates/76 targets, `38/38` pages, `982/982` + `372/372` `en`/`pt-BR` i18n keys across all 3 shells, 0 clippy warnings).

## Phase 6 — v1.2 (Multi-Frontend ECharts, Chat + AI, PWYW & Theme Studio)

- [x] Upgraded workspace to `laravel-rust = "=0.7.0"` with `mimalloc 3`, native `laravel::lang::get!` + `lang/pt_BR.json` localization middleware (`localize.rs`), `TRUSTED_PROXIES` / `TRUSTED_FORWARDED_HEADERS` / `SERVER_IDLE_TIMEOUT` / `ASSET_URL`, S3 SSE/KMS/StorageClass (`STORAGE_S3_*`) + batched `delete_many`, and TypeScript `~7.1.2` on React & Svelte.
- [x] Replaced baseline SVG charts with **ECharts `^6.1.0`** wrappers across Vue, React, and Svelte.
- [x] Shipped dual-mode (`assistant` / `support`) SSE **Chat** (`Chat/Index`, `39` pages) backed by `chat_conversations` / `chat_messages` (`FORCE ROW LEVEL SECURITY`), pluggable `ChatResponderRegistry`, zero-key `WorkspaceChatResponder`, and opt-in `LaravelAiChatResponder` (`--features ai`, `AI_CHAT_ENABLED=false` default).
- [x] Added authenticated one-time & Pay What You Want (`$0` instant grant `pwyw_zero:*`) checkout across all 4 PSPs.
- [x] Shipped **Theme Studio** (`6` personality style packs × `8` `<html data-*>` CSS token axes) and standalone `templates/landing` (`precision`/`editorial`/`playful`, `lrk-landing:scheme` bridge, and 10 `pt-BR` originals in the showcase gallery).

Exit: completed and merged to `main` (`ea4df48`, `9a80c6a` — `23` `ENABLE + FORCE` RLS tables, ECharts `6.1.0`, Dual-Mode SSE Chat + opt-in AI, PWYW, and Theme Studio across Vue, React, and Svelte).

## Phase 7 — v1.3 (Brand-Agnostic Product Launch Capabilities)

- [x] **Guest PWYW & leads:** `/checkout/public`, `POST /checkout/public` (rate-limited), `/checkout/public/thanks/{token}`, `billing_public_leads` with `FORCE ROW LEVEL SECURITY` (`app.public_lead_token_hash`), webhook isolation (stripping spoofed `public_lead_id` metadata), and `billing_find_public_lead_for_webhook` `SECURITY DEFINER`.
- [x] **Platform Admin operations:** `/admin/leads` & formula-safe `/admin/leads/export.csv` (`admin.leads.{read,export}`), `/admin/jobs` failed-job retry (`admin.jobs.manage`), and `AUTH_REGISTRATION_ENABLED` toggle (`AuthConfig::public_config()` / `registrationEnabled`).
- [x] **Mail & templates:** pure-Rust `postmark` HTTP driver (`kit_core::mail_postmark`, `--mail-driver postmark`) and `kit_email_templates` (`FORCE ROW LEVEL SECURITY`, 5 keys × 2 locales = 10 defaults, XSS-proof markdown renderer, `/admin/mail*` routes & audit).
- [x] **Landing, legal, status, SEO & telemetry:** LP `--mode pwyw` + billing interval toggle (`kit-cli --landing-mode`), parameterized `/terms` and `/privacy` (`LEGAL_*`), `/contact` (`contact_submissions` `FORCE ROW LEVEL SECURITY`, honeypot, salted IP hash), `/status` (Inertia/JSON always HTTP `200`), `/sitemap.xml` & `/robots.txt` (XML/CRLF-safe from `APP_URL`), and opt-in LGPD consent-gated `telemetry.rs` (`SENTRY_*`, `ANALYTICS_*`, `CONSENT_POLICY_VERSION`).
- [x] **3-shell UI parity (`46` Inertia pages):** Vue, React, and Svelte shells ship all `46` pages (`10` `Admin/*` incl. `Admin/Leads` and `Admin/Mail`, plus `5` `Public/*`: `Checkout`, `Terms`, `Privacy`, `Contact`, and `Status`) and `ConsentBanner` LGPD opt-in UI (`AppLayout`, `AuthLayout`, `PublicLayout`).
- [x] **Contracts & RLS gate:** `136` deterministic `ts-rs` `.ts` DTOs (`0` `bigint`, byte-for-byte identical across Vue/React/Svelte), `26` `ENABLE + FORCE` RLS tables (`23` tenant + `3` platform/public; `15` core), and v1.3 engineering/deploy playbooks ([PATTERNS.md](docs/PATTERNS.md), [deploy-docker-vps.md](docs/guides/deploy-docker-vps.md), [deploy-fly-and-cloud-run.md](docs/guides/deploy-fly-and-cloud-run.md)).

> **Operator decision remaining:** `laravel-rust-kit` stays deliberately brand-agnostic (`APP_NAME`, `APP_URL`, `LEGAL_*`). Commercial branding, domain-specific copy, live PSP/mail credentials, `git push`, and public launch/publishing remain operator decisions.

## Decisions still open

| Question | When |
|---|---|
| Initial billing models and pricing catalog scope | Phase 1–2, before expanding beyond base plans/one-time/recurring |
| Template distribution and long-term package versioning details | Phase 4 and real project usage |

Deferred: generic AI SDK, outgoing webhook system, generic metering and quotas, enterprise SSO, tenant-facing role editor, product-specific onboarding and future Laravel Go implementation. These are not outstanding launch blockers.

## Definition of initial completion

A working source-owned starter, three selectable frontends, configurable account model and optional modules, four individually selectable billing providers (per supported capabilities), a clear API for adding modules/providers and a tested self-hosting path. There should be a useful lean configuration, as well as a representative SaaS configuration.

Do not stall useful early releases waiting for all initial requirements; identify missing functionality explicitly rather than marking it completed.
