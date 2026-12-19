# SaaS Starter — Architecture

Status: initial architecture | 2026-12-19
Read PRODUCT.md for the agreed product scope and ROADMAP.md for sequencing.

## 1. Architectural decisions

- Rust-first full-stack Laravel application, with PostgreSQL as default, optional Redis, Inertia and Vite with TypeScript.
- Modular monolith: packages are ordinary source modules and/or Rust workspace crates, compiled into the application. Only extract reusable crates when a real sharing or dependency boundary warrants it.
- The starter is a generator/template, not a new application framework. Use framework services for HTTP, models, migrations, authentication primitives, validation, jobs, workflows, scheduling, flags, notifications, caching, search, broadcasting, storage and testing where documented and suitable.
- Source-owned projects and versioned dependencies coexist. No automatic template synchronization or overwrite of product code.
- Self-hostable, Docker-first; separate process types may use the same build artifact. No proprietary cloud dependency.
- Go is a potential separate implementation of the product specification, not a shared cross-language runtime.

## 2. Composition and lifecycle

There are three levels of module control:

| Level | Responsibility |
|---|---|
| Project generation / later installation | Select code, compatible frontend assets, dependencies and migrations |
| Application configuration | Activate installed modules and choose providers or environment-specific behavior |
| Account / tenant | Enable capabilities through entitlements or tenant settings while respecting global availability and authorization |

Modules declare logical identity, dependencies, registration hooks and any routes, services, migrations, models, commands, jobs, events, permissions, page contracts, settings and navigation contributions they need. Use Laravel service providers and native migration registration rather than inventing a parallel container. Nested service provider registration, available in Laravel Rust 0.4, is particularly relevant.

A generated application registers selected modules. Validate dependencies during generation/installation and fail clearly on conflicts. Phase 0 must explicitly define the boundary between **versioned reusable crates** (domain logic and provider adapters, updatable via Cargo) and **source-owned scaffold files** (UI pages, product policies, configuration and additive wiring), so post-generation installation stays additive without fragile patching of locally customized files or destructive migrations. Disabling a module does not automatically delete data. The precise removal/data retention workflow remains a design detail.

A possible source layout (illustrative, not a mandated directory scheme):

- app: executable, bootstrap, application configuration and product-specific domains.
- modules: domain modules with service providers, migrations, tests, logical pages and resources.
- frontend: shared shell, components, styles, page resolver and selected framework's implementations.
- provider crates: shared adapters where independently versioned code is valuable.
- generator: project and module scaffolding.
- examples/tests: lean and fully featured generated applications.

Use Cargo workspaces only where useful. Do not force every module into its own crate if ordinary Rust modules suffice.

## 3. Presentation architecture

The Rust server owns routing, authorization, business logic and page data. Inertia sends logical page names and their props to a frontend resolver. Each supported frontend provides its own implementation for those page contracts. The generated project includes one selected frontend (Vue default, React or Svelte); it does not serve three concurrent UI runtimes.

The application shell provides navigation, account/tenant switching, settings, notification entry points, user menu, theme and layout. Modules contribute logical entries and pages through a small registry. Menu visibility respects availability, tenant entitlements and permissions, but is never a substitute for backend enforcement.

Share types/contracts, navigation metadata and design tokens as practical; do not build a universal component renderer. Automate **Rust-to-TypeScript page prop contract generation** (or adopt a validated upstream equivalent) so Vue, React and Svelte stay aligned with Rust Inertia props without silent runtime drift. Switching frameworks requires replacing visual components, but should leave business logic and page contracts intact.

The **Platform Administration area uses native Inertia**, rendered by the project's single selected frontend. Do not introduce a separate React-only admin runtime alongside Vue or Svelte.

Vite bundles modules together. No Module Federation, remote loading or independently deployed microfrontends. SSR is an optional product choice, not a required Node production dependency. Evaluate typed route generation (Wayfinder) if stable and compatible.

Use existing UI libraries. Compare Shadcn and its Vue/Svelte variants and UI SDK-based kits against alternatives on accessibility, controls, maintainability, customization, licensing and ease of adoption. The final UI library decision is not yet made.

## 4. Account isolation

Account model is configurable: personal only, organizations only, or both. Use a **unified underlying `Account`/ownership schema** across all three modes (with `personal only` omitting organization switcher and invitation UI) to avoid conditional schema and migration explosion across optional modules. Default role names where relevant: owner, admin, member. Developers can define additional roles and permissions in code. A tenant-managed visual role editor is not required initially.

Proposed initial implementation: shared PostgreSQL database with explicit tenant/account scoping and **UUIDv7** globally unique record identifiers. Evaluate PostgreSQL row-level security as defense in depth only after verifying that transaction-scoped `SET LOCAL` works reliably with connection pooling and non-transactional ORM reads; do not assume native isolation. Database-per-tenant is not an agreed requirement.

Tenant context must propagate into jobs, workflows, queries, storage paths, cache keys, feature flags, notification streams, and search filters where relevant. Verify membership, resource ownership and policy checks server-side. Test tenant switching and cross-tenant access (including background processes, webhook mappings and broadcast subscriptions). Platform administration is separately authorized and auditable.

## 5. External boundaries

### Billing

Keep provider adapters at a boundary with explicit capabilities. The internal model expresses customers/accounts, product/plan mappings, payment/subscription state and entitlements. It must not require every provider to implement every billing operation.

Provider-specific incoming webhook handlers verify signatures and persist/deduplicate identifiers. Reconcile provider state safely when events are delayed or delivered out of order. Redirects are not payment evidence. Idempotency and verified state transitions are essential; unique job locks alone are not sufficient. Implement and test real provider flows in sandboxes where available. Preserve provider-specific references, monetary currency/precision, and payer/tax metadata (e.g., CPF/CNPJ and phone for AbacatePay and Woovi) at the billing customer/adapter boundary.

### OAuth connections

Identity login and connected external accounts have separate data models and lifecycle. Reuse native OAuth features where they fit, including recently added dynamic client configuration. The generic connection layer handles authorization/consent, scopes, key-rotation-safe encryption at rest for stored tokens and credentials, renewal, revocation and ownership. A provider-specific adapter handles deviations; product code owns API operations.

### In-app and external notification channels

Use native notification/event/broadcast capabilities when viable. Persist in-app notifications and read state, enforce preferences and tenant isolation on Reverb channels. External delivery is an optional extension; no mandatory email or push adapter at launch. Keep transactional authentication mail separate behind a configurable mail driver abstraction (e.g., log, SMTP or API).

### API and MCP

Expose product functions through application services and policies so web, public API and MCP do not duplicate business logic. API keys should be scoped and safely stored, with revocation and rate limiting. Reassess native MCP and OpenAPI support before implementing wrappers; the upstream proposals were open when reviewed. Do not make model SDKs or AI generation a prerequisite.

### Storage, localization and privacy

Use Laravel storage abstractions where possible. Snapshot check (2026-12-19): `laravel-rust 0.4.0` ships an `s3` (`aws-sdk-s3`) feature only, with no native GCS driver or published GCS crate yet, so GCS requires a custom storage driver validated for V4 signed URLs and private access. Preserve independence from S3 assumptions such as authentication and signed URL semantics. Validate private access, signed links and deletion for enabled providers.

Share localization and user locale/time zone with the frontend. Keep translation catalogs and formatting consistent for all frontend implementations. Modules register privacy lifecycle operations; deletion or anonymization must respect account ownership, billing retention and product-specific obligations. The kit is not a legal compliance certification.

## 6. Deployment and testability

Use multi-stage builds with Rust dependency caching (e.g., `cargo-chef` or equivalent), a native release binary and compiled assets. Web, queue workers, scheduler and Reverb may run independently from a common image, with appropriate liveness/readiness checks and graceful shutdown. Instrument structured observability (`tracing` and the native `opentelemetry` feature with request and tenant correlation IDs) and baseline web security hygiene for Inertia/Reverb (CSRF and CSP). Run migrations as a deliberate deployment step. Redis is optional; PostgreSQL-backed services may reduce the initial dependency count. Scale-to-zero remains a deployment concern rather than a framework guarantee.

Provide generator smoke tests, native Laravel tests for routing/policies/jobs, provider adapter contract tests with fakes, real PostgreSQL integration tests, and browser tests for the selected frontends. Include test cases for:

- Personal/organization account models, invitations and permissions.
- Module installation and navigation integration.
- Authentication lifecycle, revocation and sensitive action auditing.
- Tenant isolation across data, background work and real-time channels.
- Payment webhook signature checks, replay, failures, duplicate delivery and entitlement reconciliation.
- Feature flag assignment stability and experiment exposure.
- Storage access and privacy events.
- Source ownership, customized project upgrades and deployment smoke tests.

Measure build times (cold and cached), Docker image size, test runtime and dependency churn on real generated apps; no performance target has been proven.

## 7. Upstream and ecosystem research snapshot (2026-12-19)

Latest verified Laravel Rust crate and skeleton: 0.4.0 (December 16); 0.3.0 shipped December 8. Framework is pre-1.0; APIs and dependency compatibility are moving rapidly. Pin versions and lockfiles; test upgrades.

- Framework: https://github.com/laravel/rust-framework
- Changelog: https://github.com/laravel/rust-framework/blob/0.x/CHANGELOG.md
- Upgrade guide: https://github.com/laravel/rust-framework/blob/0.x/docs/upgrade.md
- Skeleton releases: https://github.com/laravel/rust/releases
- Docs: https://laravel.com/rust/docs
- Published crate: https://docs.rs/crate/laravel-rust/latest

Relevant 0.4 work: service-provider composition, dynamic OAuth client configuration, form Precognition, unique jobs, authentication events, transaction observers, request guards and Reverb middleware. Upstream API resource/OpenAPI (#1267), MCP (#1142), Wayfinder (#631) and JSON translation (#309) proposals were open during research. Treat proposals as unshipped; recheck at implementation.

Verified crates.io snapshot (2026-12-19, all MIT, pending Phase 0 code/security audit):
- Auth: `laravel-fortify 0.7.0` (`laravel-rust ^0.4`, postgres/mysql/sqlite; integrates `laravel-passkey 0.5.0` via `webauthn-rs-core` and `totp-rs`); `laravel-rust-fortify 0.4.0` (`laravel-rust ^0.4`, only `sqlite` feature listed at review).
- Spatie ports: `spatie-laravel-permission 0.1.7`, `spatie-laravel-activitylog 0.2.6`, `spatie-laravel-package-tools 0.1.10`, `spatie-laravel-query-builder 0.1.3` (`laravel-rust >=0.3.0, <1.0` where checked).
- Billing / API / MCP: `laravel-cashier 0.6.0` (Stripe, `laravel-rust ^0.4`, postgres), `laravel-sanctum 0.4.1` (postgres feature), `laravel-mcp 0.5.0`.
- Confirmed gaps (no published crate at review): GCS storage driver, Polar.sh, AbacatePay and Woovi.

### References to evaluate, not predetermined dependencies

| Project | Why |
|---|---|
| https://github.com/Matildevoldsen/laravel-rust-vue-starter | Vue, roles, optional Stripe, tests and typed frontend approach; MIT |
| https://github.com/mzet97/laravel-rust-saas-kit | Broad SaaS modules; MIT; published 0.3 kit still declared Laravel Rust 0.1 dependency at review |
| https://github.com/DocSpring/visualci | Open-source deployed SaaS example, organizations, billing, tokens, MCP; Apache-2.0 |
| https://visualci.com/blog/laravel-rust-starter-kit/ | Describes implementation and source locations |
| https://github.com/shadcn/laravel-starter-kits | UI SDK-based Laravel PHP/Rust/Go starter components |
| https://github.com/laravel/laravel-rust-flux-react | Experimental React auth scaffold |
| https://halogenhq.dev/ | Reference for typed admin resource patterns only; React-only renderer, so built-in platform admin uses native Inertia instead |
| https://github.com/filamentphp/filament | Reference for admin resource patterns only (Rust implementation in development at review); built-in platform admin uses native Inertia |
| https://spatie.be/open-source/rust | Evaluate Permission, Activity Log, Media Library, Package Tools and other suitable ports |
| https://docs.rs/crate/laravel-cashier/latest | Evaluate Stripe support via Cashier community port |
| https://github.com/php-saas/php-saas | PHP template/generator reference |
| https://saas-laravel.com/ | Shared backend and selectable frontends reference |
| https://laravel.com/starter-kits | Source-owned frontend approach and official Laravel PHP starter conventions |

Review package licenses, release compatibility, migration ownership, test quality and security before adopting. No listed package has been compiled together with the starter yet. Use existing code only in accordance with its license; do not assume a shared project can be copied wholesale.
