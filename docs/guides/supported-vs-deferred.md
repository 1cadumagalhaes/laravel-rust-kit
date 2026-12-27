# Supported vs Deferred Capabilities

Status: `v1.3` (Phases 0–7 + UX Waves 1–3 + Wave 4 Analytics on `main`; `laravel-rust = "=0.7.0"`, `mimalloc 3`) | 2026-12-27

This guide states honestly what `laravel-rust-kit` supports, how each capability was verified, what is explicitly **not** claimed as verified, and what is deliberately deferred. It complements [PRODUCT.md](../../PRODUCT.md), [ARCHITECTURE.md](../../ARCHITECTURE.md), [ROADMAP.md](../../ROADMAP.md), and [PATTERNS.md](../PATTERNS.md).

## 1. Supported `v1.3` Matrix

| Area | Supported in `v1.3` | Notes |
|---|---|---|
| Framework & allocator | `laravel-rust = "=0.7.0"`, `mimalloc 3` | Rust edition `2024`, `rust-version = "1.99"`; global `mimalloc::MiMalloc` allocator in generated apps |
| Workspace | `19` members: `18` `crates/kit-*` crates + `tools/kit-cli` | `kit-core`, 11 module crates, 4 billing adapter crates, `kit-mail-smtp`, `kit-integration-tests`, `kit-cli` |
| Modules | `11` individually selectable modules | `admin`, `api`, `auth`, `billing`, `flags`, `mcp`, `notifications`, `oauth`, `privacy`, `storage`, `tenancy` |
| Billing providers | `4` adapters: `stripe`, `polar`, `abacate_pay`, `woovi` | Individually selectable and combinable; one-time, recurring, authenticated PWYW (`$0` instant grant), and guest PWYW (`/checkout/public`); 20-field capability matrix below |
| Frontends | `3`: `vue` (default), `react`, `svelte` | `--frontend vue|react|svelte`; Vue uses TypeScript `~6.0.3` (`vue-tsc`), React and Svelte use TypeScript `~7.1.2`; ECharts `^6.1.0` across all three shells |
| Inertia pages | `46` pages in each shell (`templates/{vue,react,svelte}-shell/resources/js/pages`) | Includes `Analytics/Index`, `Onboarding/Index`, `Chat/Index`, `10` `Admin/*` pages (incl. `Admin/Leads`, `Admin/Mail`), and `5` `Public/*` pages (`Checkout`, `Terms`, `Privacy`, `Contact`, `Status`) |
| Rust → TS DTOs | `136` `.ts` files, `0` `bigint` | SHA-256 `15f595a52fbfe2f9788a46c63424cb1947eb6ca494c7ee49e732b1dc6680213e`, byte-for-byte identical across Vue/React/Svelte |
| Charts & Theme Studio | ECharts `^6.1.0`, `6` style packs, `8` CSS token axes | Packs: `default`, `precision`, `editorial`, `forest`, `brutal`, `soft`; axes: `data-theme`, `data-radius`, `data-shadow`, `data-border`, `data-font`, `data-density`, `data-sidebar`, `data-icon-stroke`; LP bridge `localStorage['lrk-landing:scheme']` |
| Dual-mode SSE chat | `WorkspaceChatResponder` (default, zero keys) + opt-in `LaravelAiChatResponder` | `assistant` / `support` modes over `EventStream` SSE; opt-in AI requires `--features ai` + `AI_CHAT_ENABLED=true` (`AI_PROVIDER`, `AI_MODEL`), degrades gracefully to `WorkspaceChatResponder` |
| Landing compiler | `templates/landing` (`--landing`, `--landing-mode`) | `3` themes (`precision`, `editorial`, `playful`) × `4` modes (`waitlist`, `lead`, `sale`, `pwyw`); billing interval toggle (`pricingIntervals`, `pricesByInterval`); strict CSP (`script-src 'self'`) |
| Auth & registration | Full auth + `AUTH_REGISTRATION_ENABLED` toggle | Email/password, social login, magic links, passkeys, TOTP MFA, verification, password reset, sessions; `AUTH_REGISTRATION_ENABLED` (`true` default, non-boolean fails closed) |
| Mail drivers & templates | `5` drivers: `log`, `smtp`, `resend`, `ses`, `postmark` + `kit_email_templates` | `postmark` is pure-Rust HTTP (`kit_core::mail_postmark`, redirects disabled, token redacted); `/admin/mail*` editor/preview/test with `5` keys × `2` locales (`en`, `pt-BR`) and XSS-proof markdown rendering |
| Platform Admin | `15` `admin.*` permissions, `9` nav entries | Adds `/admin/jobs` failed-job retry (`admin.jobs.manage`), `/admin/leads` + formula-safe `/admin/leads/export.csv` (`admin.leads.export`), and `/admin/mail*` (`admin.mail.{read,manage}`) |
| Public, legal & SEO | `/terms`, `/privacy`, `/contact`, `/status`, `/sitemap.xml`, `/robots.txt` | Parameterized via `APP_NAME`, `APP_URL`, `LEGAL_*`; `/contact` honeypot (`website`), rate-limit, salted IP hash; `/status` JSON/Inertia always HTTP `200`; XML/CRLF-escaped SEO |
| LGPD telemetry consent & analytics | `templates/vue-shell/src/config/telemetry.rs`, `GET /telemetry/config.json`, `ConsentBanner` UI | Supports `ga4`, `posthog`, `plausible`, `umami`, and `custom` with `ANALYTICS_API_HOST`, `trackEvent()` client API, automatic dynamic CSP derivation (exact HTTPS origins, no wildcards/userinfo), and defaults **off** until explicit `kit_consent` cookie (`granted`, `true`, `1`) |
| TLS | Pure-Rust `rustls` + `aws-lc-rs` | Zero `libssl` / `libcrypto` linkage, zero `native-tls` / `openssl-sys` / `ring` dependencies |
| Unsafe code | **`19/19`** workspace members forbid it | `unsafe_code = "forbid"` under root `[workspace.lints.rust]`, plus `#![forbid(unsafe_code)]` in all `18` `crates/*/src/lib.rs` and `tools/kit-cli/src/{lib,main}.rs`; **`0`** real `unsafe` blocks repo-wide |
| Storage | `local`, `s3` (SSE/KMS/StorageClass), `gcs` (`IamSignBlobSigner`), plus `custom` via `StorageDriver` | Private access, signed URLs, upload caps, deletion policy; `STORAGE_S3_{SSE,KMS_KEY_ID,BUCKET_KEY,STORAGE_CLASS}` signed on `PUT` only; `custom` must be supplied in code |
| Tenant & public RLS | PostgreSQL 17 RLS: `26` `ENABLE + FORCE` RLS tables in full SaaS (`15` in core stack) | `23` tenant-scoped (`with_tenant_tx`) + `3` platform/public (`billing_public_leads`, `contact_submissions`, `kit_email_templates`); `app_user` (`NOBYPASSRLS NOINHERIT`) vs `migrator_admin` |
| Audit | Append-only `kit_audit_events` | Row triggers reject `UPDATE` / `DELETE`; statement trigger rejects `TRUNCATE`, for every role |
| Notifications | In-app notification center, preferences, read/unread state, real-time authorization | Reverb channel `account.{account_id}.notifications` (private wire name `private-account.{account_id}.notifications`); `ExternalNotificationChannel` extension point |
| API and MCP | Scoped API keys, rate limiting, OpenAPI 3.1 at `/api/openapi.json`, Streamable HTTP MCP at `POST /mcp` | `McpOriginMiddleware` mounted outermost (before authentication, so a bad origin spends no quota), no loopback bypass, `PostgresRateLimiter` |
| Flags and experiments | Feature flags, release gates, percentage rollouts, A/B experiments | Deterministic SHA-256 bucketing, stable variant assignment, exposure tracking, product-defined conversion outcomes |
| Privacy | Export, deletion/anonymization hooks, consent lifecycle, configurable retention | **Not a legal compliance certification** — LGPD/GDPR/other obligations remain the adopter's responsibility |
| Sample domain | Replaceable `Projects` module | Source-owned, tenant-scoped example wired end to end; intended to be replaced by product code |

### 1.1 Billing Provider Capability Matrix (20 Fields)

All adapters declare `kit_core::billing::ProviderCapabilities`; none assumes identical subscription, currency, checkout, or cancellation semantics.

| Capability field | `Stripe` | `Polar` | `AbacatePay` (default / Pix Automático) | `Woovi` (default / Pix Automático) |
|---|---|---|---|---|
| `one_time_checkout` | `true` | `true` | `true` / `true` | `true` / `true` |
| `hosted_checkout` | `true` | `true` | `true` / `true` | `true` / `true` |
| `embedded_or_qr_checkout` | `true` | `true` | `true` / `true` | `true` / `true` |
| `recurring_card` | `true` | `true` | `true` / `true` | `false` / `false` |
| `pix_one_time` | `true` | `false` | `true` / `true` | `true` / `true` |
| `pix_automatico` | `true` | `false` | `true` / `true` | `true` / `true` |
| `pix_manual_rebilling` | `false` | `false` | `false` / `false` | `true` / `true` |
| `free_trials` | `true` | `true` | `true` / `false` | `false` / `false` |
| `coupons` | `true` | `true` | `true` / `false` | `false` / `false` |
| `seat_quantity_pricing` | `true` | `true` | `false` / `false` | `false` / `false` |
| `metered_usage_billing` | `true` | `true` | `false` / `false` | `false` / `false` |
| `prepaid_credits` | `false` | `true` | `false` / `false` | `false` / `false` |
| `customer_portal` | `true` | `true` | `false` / `false` | `false` / `false` |
| `partial_refunds` | `true` | `true` | `false` / `false` | `true` / `true` |
| `refunds_subscription_charges` | `true` | `true` | `false` / `false` | `true` / `true` |
| `cancel_at_period_end` | `true` | `true` | `false` / `false` | `false` / `false` |
| `mid_cycle_plan_change` | `true` | `true` | `false` / `false` | `false` / `false` |
| `is_merchant_of_record` | `false` | **`true`** | `false` / `false` | `false` / `false` |
| `pix_tax_id_policy` | `US`: `Required`, `BR`: `Optional`, other: `Prohibited` | `Prohibited` | `Required` / `Required` | `ensure_same_tax_id ? Required : Optional` / **`Required`** |
| `webhook_has_timestamp` | `true` | `true` | `false` / `false` | `false` / `false` |

Provider caveats (source: [Phase 2 billing reference](../phase-2/01-billing-providers.md)):

- **Stripe:** card, Pix and Pix Automático; customer portal; partial refunds; webhook timestamp present. Not a Merchant of Record.
- **Polar:** Merchant of Record with card-only checkout (Pix/Boleto/Other rejected before HTTP), customer portal, partial refunds. **Polar.sh does NOT pay out sellers registered in Brazil — use `abacate_pay` or `woovi` for Brazilian entities.**
- **AbacatePay (API v2):** Pix one-time, Pix Automático and card; `pix_tax_id_policy` is `Required`; no customer portal, no webhook timestamp.
- **Woovi (OpenPix):** Pix one-time, Pix Automático and manual rebilling; BRL centavos only; partial refunds; no card, no customer portal, no webhook timestamp; `Pix Automático` requires `tax_id`.
- **Capability vs kit scope:** `prepaid_credits` and `metered_usage_billing` above are the adapter's declared provider capability. The kit itself does **not** ship a generic usage/quota metering or prepaid credit ledger (see Section 3 below).

### 1.2 Unified Billing Webhook Idempotency

Incoming provider webhooks (Stripe, Polar, AbacatePay, Woovi) are verified fail-closed, persisted, deduplicated, and reconciled against provider state. The single idempotency schema is:

- Table `billing_webhook_events` with `UNIQUE (provider, environment, dedup_key)`.
- `dedup_key` is a SHA-256 digest derived from the provider event payload; `provider_event_id` is nullable and audit-only.
- This deduplicates retries and providers that issue a new event id for a manual redelivery, and keeps delayed/out-of-order events reconcilable. Redirects are not treated as payment evidence.
- An existing `status='failed'` row (for example a delivery that answered `502` because the provider API was transiently unavailable) is **not** deduplicated away: the HTTP provider path atomically claims it with `UPDATE ... WHERE id = (SELECT id ... AND status = 'failed' FOR UPDATE SKIP LOCKED) RETURNING id`, resets `status='pending', error=NULL`, re-reconciles, and answers `200 {"ok":true,"duplicate":false,"eventId":"<id>"}`.
- A row that is already `processed` or `ignored` — or `pending` in another in-flight worker — still deduplicates idempotently with `200 {"ok":true,"duplicate":true,"eventId":null}`, and `attempts` is **not** incremented for `processed`/`ignored` rows.

Provider retry windows are finite (Woovi ≈ **42.5 minutes**; Polar auto-disables an endpoint after **10** consecutive failed deliveries), so a periodic reconciliation sweep on `schedule:work` remains part of the operating model: [self-hosting §10.3](self-hosting-and-deployment.md#103-webhook-durability-retry-and-scheduled-reconciliation).

### 1.3 Fail-closed startup and encryption

A misconfigured security surface aborts the process rather than degrading it:

- `DATABASE_URL` unset — `compose.yaml` enforces `${DATABASE_URL:?...}` at container boot; the bare binary serves `/up` (`200`) and fails closed on `/ready` (`503 {"status":"degraded","database":"unavailable"}`) with no local-socket fallback.
- `SMTP_TLS` outside `starttls` / `implicit_tls` / `none` — boot fails with a **non-zero exit**.
- `OAUTH_ENCRYPTION_KEY` missing or malformed while the key id or previous-key list is set — boot fails; there is no unencrypted fallback.
- `BILLING_PII_KEY` / `BILLING_PII_HASH_KEY` partial or malformed — boot fails with `invalid billing PII configuration`.
- A provider webhook secret set without that provider's API credential — boot fails naming every offending provider.
- `APP_ENV=production` with a loopback/unspecified `APP_URL` — boot fails (`non-localhost URL`).
- `APP_KEY` missing or malformed is the documented exception: `laravel-rust 0.7.0` validates the encrypter lazily, so the process starts but every encrypted cookie/session route fails closed with HTTP `500` and **`0`** `Set-Cookie` headers, `Application::encrypter()` returns `Err(...)`. `templates/vue-shell/compose.yaml` additionally enforces `${APP_KEY:?APP_KEY must be set}` at container boot. There is no hard-coded or zero-byte fallback in either path.

### 1.4 Adversarial PostgreSQL 17 verification

Measured against a real PostgreSQL 17 server under `app_user`, not asserted from schema:

- **`26`/`26` RLS tables** (`23` tenant-scoped + `3` platform/public: `billing_public_leads`, `contact_submissions`, `kit_email_templates`) enforce `ENABLE` + `FORCE ROW LEVEL SECURITY` (`0` unscoped and `0` cross-tenant rows, `SQLSTATE 42501` on cross-tenant `INSERT`, nested cross-tenant `with_tenant_tx` refused).
- **Connection-pool interleaving:** `640` interleaved transactions (`32` tasks × `20` iterations) over `4` `app_user` connections produced **`0` GUC leaks**.
- **Append-only audit:** `UPDATE`/`DELETE`/`TRUNCATE` on `kit_audit_events` fail with `SQLSTATE 42501` for **both** `app_user` and `migrator_admin`; secret, token and PEM values are scrubbed to `[redacted]` / `[redacted-pem]`; an org `owner` with a `*` wildcard or spoofed admin headers is denied with `403`.
- **Storage privacy & DSAR:** cross-tenant `404`, HMAC signed-URL tamper/expiry/wrong-method `403`, traversal `400`, active MIME `image/svg+xml` served as `attachment` + `nosniff`, oversize `413`, clean `DELETE` (`204` → `404`), and cross-tenant DSAR isolation across `privacy_consents`, `privacy_export_requests` and `privacy_deletion_requests`.
- **Health probes:** `/up` `200` liveness regardless of the database; `/ready` `200 {"status":"ready","database":"ok"}` healthy and `503 {"status":"degraded","database":"unavailable"}` degraded.

Full scorecard and reproductions: [Phase 4 production readiness](../phase-4/02-production-readiness.md).

## 2. Verification & Runtime Boundaries (What Is NOT Claimed as Verified)

- **Billing adapters and cloud storage drivers are contract-tested, not live-tested.** Stripe, Polar, AbacatePay v2 and Woovi adapters, and the S3 and GCS storage drivers, are verified against local fake-HTTP contract servers plus real PostgreSQL 17. CI does not exercise live cloud provider sandboxes or real cloud credentials. Verify against provider sandboxes with operator credentials when available.
- **Debug-mode React Fast Refresh CSP nonce is not browser-verified.** The debug-only per-request CSP nonce in `templates/vue-shell/src/http/middleware/security_headers.rs` (`laravel::view::use_csp_nonce`) is verified by upstream source audit, compilation under `-D warnings`, and source assertions. Production empty-output behavior (`@react-refresh=0`) is verified in the React Docker smoke. Live Playwright HMR execution with `APP_DEBUG=true` + `public/hot` is **not** verified.
- **OpenTelemetry is traces-only.** The `opentelemetry` feature (HTTP/protobuf OTLP traces, opt-in via `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` / `OTEL_EXPORTER_OTLP_TRACES_HEADERS` and `OTEL_SERVICE_NAME`) ships traces only. There is no native metrics or logs pipeline, and Reverb is uninstrumented.
- **Reverb server is opt-in and not live-verified.** `reverb:start` sits behind the optional `reverb` Cargo feature in `laravel-rust` (`laravel-rust/reverb`) and is absent from the default template and `compose.yaml`. Channel authorization and broadcasting integration are implemented and tested; a live Reverb server process is not part of CI verification. Enabling it requires `REVERB_APP_ID`, `REVERB_APP_KEY` and `REVERB_APP_SECRET`.
- **`kit-cli upgrade` and `kit-cli doctor` are verified against generated apps, not against a real release upgrade.** `tools/kit-cli/tests/upgrade_flow.rs` covers customized Vue/React/Svelte apps (conflict refusal, `--overwrite-conflicts` byte-exact backups, idempotent re-runs, post-upgrade `add`, legacy-manifest adoption, contended locks, read-only `doctor`). No `kit-*` major version bump exists yet, so an upgrade across one is unverified by construction. `kit-cli new`, `add`, `status`, `upgrade`, `doctor` and `export-types` all ship.

## 3. Explicitly Deferred Capabilities

Per [PRODUCT.md](../../PRODUCT.md) §5 and [ROADMAP.md](../../ROADMAP.md):

- Generic multi-provider AI SDK, AI gateway, and autonomous agent orchestration. (Built-in dual-mode workspace chat with zero-key `WorkspaceChatResponder` and opt-in `LaravelAiChatResponder` behind `--features ai` + `AI_CHAT_ENABLED` **is** supported.)
- Outgoing customer-facing webhook subscription and delivery system. **Incoming** provider webhooks are supported.
- Generic usage/quota metering and prepaid credit ledgers.
- Enterprise SSO (OIDC/SAML).
- Tenant-facing visual role editor.
- Product-specific external API clients, onboarding flows, and analytics beyond the agreed experimentation scope.
- Laravel Go implementation.
- Runtime plugins, independently deployed microfrontends, and Module Federation. Vite bundles modules together.
- Database-per-tenant isolation. The shared-database `Account` schema with PostgreSQL 17 RLS is the supported isolation model.
- Mandatory external notification delivery adapters. In-app notifications are native; external channels are optional extensions implementing `ExternalNotificationChannel`.

Do not add functionality solely because another starter kit includes it.

## 4. Post-v1.0 Packaging, Template Distribution & Upstream Watchlist

### 4.1 Packaging and template distribution

- Root `Cargo.toml` sets `publish = false`; the workspace crates are not on crates.io yet.
- Generating with `--kit-path <PATH>` emits path dependencies pointing at a local checkout. For a standalone Docker build (the template `Dockerfile` runs `COPY vendor ./vendor`), vendor `crates/kit-*` into `vendor/` and synthesize a `vendor/Cargo.toml` workspace root that includes only `crates/kit-*` (**excluding `tools/kit-cli`**), then generate a lockfile. Generated apps built this way are what the Phase 3 Docker smokes verified.
- Generating without `--kit-path` emits `version = "0.1.0"` dependencies, which only resolve once the crates are published. Template distribution and long-term package versioning remain open Phase 4 / real-project decisions.
- `kit-cli upgrade` re-renders `managedFiles` (both registration files plus every generated `resources/js/types/generated/*.ts` DTO) and fails atomically with `UpgradeConflict` rather than touching user-owned code; `kit-cli doctor` reports the same drift read-only. Both ship in `v1.0`.

### 4.2 Upstream `laravel-rust` proposals watchlist (recheck on upgrades)

The kit pins `laravel-rust = "=0.7.0"`. The following upstream proposals were tracked from the original `0.4.0` audit and should be rechecked on future upgrades:

| Proposal | Topic | Current kit position |
|---|---|---|
| `#1267` | API resources / OpenAPI | Unshipped upstream; the kit ships in-house `kit-api` with a generated OpenAPI 3.1 document at `/api/openapi.json` |
| `#1142` | MCP servers | Unmerged upstream; the kit ships in-house `kit-mcp` (Streamable HTTP `POST /mcp`, strict origins, scoped keys, PostgreSQL rate limits) |
| `#631` | Wayfinder (typed route generation) | Unshipped; keep on watchlist for typed frontend routes |
| `#309` | JSON translations | Native `laravel::lang::get!` + `lang/pt_BR.json` now handles server flashes; frontend catalogs remain TypeScript modules |

### 4.3 Audited crate decisions

Full evidence and reasoning: [Phase 0 synthesis](../phase-0/00-synthesis.md) and [Phase 2 API/MCP](../phase-2/05-api-mcp.md).

| Crate | Decision | Reason |
|---|---|---|
| `spatie-laravel-package-tools 0.1.10` | Not adopted | No `postgres` feature and minimal sugar over native `laravel::foundation::ServiceProvider`; nested native providers are used directly |
| `laravel-cashier 0.6.0` | Rejected | Fail-open webhook verifier when `STRIPE_WEBHOOK_SECRET` is unset, no event deduplication, `i64` PK/FK blockers against UUIDv7, implicit subscription-as-entitlement coupling; replaced by a thin in-house Stripe adapter |
| `laravel-sanctum 0.4.1` | Rejected | Hard `i64` UUIDv7 model blockers; replaced by in-house `api_tokens` and `kit-api` |
| `laravel-mcp 0.5.0` | Rejected | Originally flagged `Wrap` in Phase 0, then rejected in [Phase 2 API/MCP](../phase-2/05-api-mcp.md) (unconditional loopback origin bypass, unauthenticated default web routes, missing JSON Schema argument validation, transitive bloat, and no reference to upstream `#1142`); replaced by in-house `kit-mcp` |
| `laravel-passkey 0.5.0` | Rejected | Runtime `i64` models incompatible with UUIDv7; passkeys are implemented in-house over `webauthn-rs` |
| `laravel-rust-fortify 0.4.0` | Rejected | `E0464` lib-name and duplicate migration collision with `laravel-fortify`; `laravel-fortify 0.7.0` is wrapped instead |

## Related documentation

- [README](../../README.md)
- [PRODUCT.md](../../PRODUCT.md)
- [ARCHITECTURE.md](../../ARCHITECTURE.md)
- [ROADMAP.md](../../ROADMAP.md)
- [Phase 0 synthesis](../phase-0/00-synthesis.md)
- [Phase 2 billing providers](../phase-2/01-billing-providers.md)
- [Phase 2 integration report](../phase-2/06-integration.md)
- [Phase 3 matrix integration report](../phase-3/03-matrix-integration.md)
- [Customization and upgrades](customization-and-upgrades.md)
- [Self-hosting and deployment](self-hosting-and-deployment.md)
- [VPS Docker Compose playbook](deploy-docker-vps.md)
- [Fly.io & Cloud Run playbook](deploy-fly-and-cloud-run.md)
- [Engineering patterns](../PATTERNS.md)
