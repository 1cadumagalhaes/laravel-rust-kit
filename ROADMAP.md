# SaaS Starter — Implementation roadmap

Date: 2026-12-19 | Status: planning

See PRODUCT.md and ARCHITECTURE.md. These are dependency-ordered continuous delivery waves (`v0.1` → `v0.2` → `v1.0`) toward a full reusable starter kit, not release dates. Stabilize serial core contracts first so independent modules, billing adapters and frontends can be built in parallel without rework, rather than stopping at a minimal `v0.1`. Sequencing may change based on upstream support and implementation evidence.

## Phase 0 — Validate foundation

- [ ] Pin the current Laravel Rust version (`0.4.0` at snapshot); check release notes and relevant upstream PRs.
- [ ] Build the official skeleton with PostgreSQL; run native tests and verify Docker deployability with Rust dependency caching (e.g., `cargo-chef`).
- [ ] Evaluate the Vue community starter, shadcn/UI SDK choices and official PHP template conventions.
- [ ] Define the boundary between versioned reusable crates and source-owned scaffold files; prototype two modules with separate migrations, routes, services, page contracts and navigation in one application, plus additive post-generation installation.
- [ ] Audit verified `^0.4` crates for security, Postgres support and migration ownership: `laravel-fortify 0.7.0` + `laravel-passkey 0.5.0`, `spatie-laravel-permission`, `spatie-laravel-activitylog`, `laravel-cashier`, `laravel-sanctum` and `laravel-mcp`.
- [ ] Validate Rust-to-TypeScript Inertia prop contract generation (and Wayfinder status if applicable).
- [ ] Validate the unified `Account` schema with UUIDv7 IDs and test whether PostgreSQL RLS (`SET LOCAL`) works reliably with connection pooling and non-transactional ORM reads.
- [ ] Prototype a custom GCS storage driver approach (V4 signed URLs and private access) and recheck localization, API/OpenAPI and MCP gaps upstream.
- [ ] Record decisions (including project license) and measured cold/cached build times, test runtime and runtime image size.

Exit: working minimal module prototype, audited dependency set, crate-vs-scaffold and Rust→TS contract decisions, GCS approach, selected Vue UI stack and measured build/image baselines.

## Phase 1 — Core application (v0.1 wave)

- [ ] Source-owned generator and Vue/Inertia shell with layout, settings, navigation, design tokens and typed Rust→TS page contracts.
- [ ] Module dependency registration, application-level configuration and core extension hooks/traits (navigation, audit and privacy).
- [ ] Unified `Account` schema supporting personal, organizations or both (hiding org UI in personal-only mode) with UUIDv7 IDs and tenant context propagation.
- [ ] Full configurable Authentication: email/password, social login (native), magic links, passkeys (WebAuthn), TOTP MFA, verification, password reset and session management, plus a configurable transactional auth mail driver abstraction.
- [ ] Membership/invitations, default and code-defined roles and module permissions.
- [ ] Billing domain with independent entitlements, provider-specific payer/tax metadata support and 1 pilot payment provider validated end-to-end.
- [ ] Localization and locale/time-zone preferences, baseline observability (`tracing`/`opentelemetry`) and Inertia/Reverb security hygiene (CSRF/CSP).
- [ ] Integration tests proving tenant isolation, authorization and billing pilot flows; basic dev docs, CI checks and cached container deployment.

Exit: a real, usable Vue full-stack starter base with complete auth, unified accounts, permissions and a validated billing contract, ready for parallel SaaS module fan-out.

## Phase 2 — SaaS capabilities (v0.2 wave — parallelizable modules)

- [ ] Remaining 3 payment providers (bringing Stripe, Polar.sh, AbacatePay and Woovi to individually selectable status, with provider-specific payer/tax metadata, webhook verification/deduplication/reconciliation and multi-provider coexistence).
- [ ] External OAuth account connection infrastructure with key-rotation-safe token encryption and connection adapters (no generic business API clients).
- [ ] Separate native Inertia Platform Administration area and admin-restricted audit events (`spatie-laravel-activitylog` where audited).
- [ ] In-app notification center, preferences, real-time Reverb delivery and external channel extension point; no required external delivery adapter.
- [ ] Storage options: local, S3 compatible and custom GCS driver; validate private access, signed links and deletion.
- [ ] Privacy foundation with module export/deletion hooks and feasible consent handling.
- [ ] Release gates and A/B experimentation on native flags: consistent assignment, exposure tracking and product-defined outcomes.
- [ ] Optional public API and MCP exposure with scoped authentication and rate limits (rechecking upstream PRs vs `laravel-sanctum` / `laravel-mcp`).

Exit: a full-featured generated SaaS with independently selectable billing providers and parallel modules; access gates, isolation and provider integrations pass integration tests.

## Phase 3 — Additional frontends and matrix verification (v1.0 wave)

- [ ] Implement Svelte and React page/layout adapters in parallel once the Vue shell and Rust→TS contracts freeze; keep backend and logical page contracts unchanged.
- [ ] Verify optional modules (including native Inertia Platform Admin) install into each supported frontend and contribute cleanly to the shell.
- [ ] Validate a lean internal-tool configuration and representative module + billing adapter combinations across Vue (default), React and Svelte.

Exit: developers can select Vue (default), React or Svelte and compose optional functionality without a runtime plugin system.

## Phase 4 — Stabilize generation and upgrades (v1.0 wave)

- [ ] Add CLI support for generation and installation after generation with conflict detection and non-destructive changes.
- [ ] Document customization boundaries, dependency upgrades, breaking changes and migration procedures.
- [ ] Test upgrade paths from generated projects containing customized UI and business logic.
- [ ] Complete production readiness checks: security and isolation, webhook replay, retry behavior, storage privacy, audit access, deployment health and test quality.
- [ ] Publish usage examples and clear documentation of supported versus deferred capabilities.

Exit: starter has documented, reproducible creation, installation, testing and deployment workflows, with no mandatory vendor hosting.

## Decisions still open

| Question | When |
|---|---|
| UI library choice | Phase 0, compare existing libraries |
| Versioned crate vs scaffold boundary and Rust→TS contract tooling | Phase 0 prototype |
| Project license and template distribution / package versioning model | Phase 0 (license), Phase 4 (distribution) |
| Pilot billing provider, initial billing models and provider capability matrix | Phase 0–1, before billing implementation |
| Transactional auth mail driver defaults | Phase 1 |
| PostgreSQL RLS viability with pooling and non-transactional ORM reads | Phase 0–1 |
| Exact privacy and retention operations | Phase 2, feasibility and product requirements |
| Upstream API/OpenAPI, MCP and Wayfinder status | Recheck upstream before corresponding module implementation |

Deferred: generic AI SDK, outgoing webhook system, generic metering and quotas, enterprise SSO, tenant-facing role editor, product-specific onboarding and future Laravel Go implementation. These are not outstanding launch blockers.

## Definition of initial completion

A working source-owned starter, three selectable frontends, configurable account model and optional modules, four individually selectable billing providers (per supported capabilities), a clear API for adding modules/providers and a tested self-hosting path. There should be a useful lean configuration, as well as a representative SaaS configuration.

Do not stall useful early releases waiting for all initial requirements; identify missing functionality explicitly rather than marking it completed.
