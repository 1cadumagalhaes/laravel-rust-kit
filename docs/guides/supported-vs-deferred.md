# Supported vs Deferred Capabilities

Status: `v1.0` baseline at `main@8c2f1eb` | 2026-12-20

This guide states honestly what `laravel-rust-kit` supports, how each capability was verified, what is explicitly **not** claimed as verified, and what is deliberately deferred. It complements [PRODUCT.md](../../PRODUCT.md), [ARCHITECTURE.md](../../ARCHITECTURE.md) and [ROADMAP.md](../../ROADMAP.md).

## 1. Supported `v1.0` Matrix

| Area | Supported in `v1.0` | Notes |
|---|---|---|
| Workspace | `19` members: `18` `crates/kit-*` crates + `tools/kit-cli` | `kit-core`, 11 module crates, 4 billing adapter crates, `kit-mail-smtp`, `kit-integration-tests`, `kit-cli` |
| Modules | `11` individually selectable modules | `admin`, `api`, `auth`, `billing`, `flags`, `mcp`, `notifications`, `oauth`, `privacy`, `storage`, `tenancy` |
| Billing providers | `4` adapters: `stripe`, `polar`, `abacate_pay`, `woovi` | Individually selectable and combinable; 20-field capability matrix below |
| Frontends | `3`: `vue` (default), `react`, `svelte` | `--frontend vue|react|svelte`; single selected frontend per app, no concurrent UI runtimes |
| Inertia pages | `36` in the full SaaS configuration | Includes `8` native Inertia Platform Admin pages (`Admin/{Dashboard,Users,UserDetail,Accounts,Billing,Flags,Audit,Jobs}`) |
| Rust → TS DTOs | `124` `.ts` files, `0` `bigint` | SHA-256 `854b61283056d282f32b234d48016ef4d3ea2d376be486421dc308e5d380c5bc`, byte-for-byte identical across Vue/React/Svelte |
| i18n | `937/937` `en` / `pt-BR` keys | `en` and `pt-BR` catalogs at parity across all three shells |
| TLS | Pure-Rust `rustls` + `aws-lc-rs` | Zero `libssl` / `libcrypto` linkage, zero `native-tls` / `openssl-sys` / `ring` dependencies |
| Mail drivers | `log`, `smtp`, `resend`, `ses` | `smtp` is `kit-mail-smtp` (`lettre` + `rustls`); SMTP has no native driver in `laravel-rust 0.4.0` so the kit provides one |
| Storage | `local`, `s3`, `gcs`, plus `custom` via `StorageDriver` | Private access, signed URLs, upload caps, deletion policy; `custom` must be supplied in code |
| Tenant isolation | PostgreSQL 17 RLS: `26` migrations, `21` RLS tables in full SaaS | `app_user` (`NOBYPASSRLS NOINHERIT`) vs `migrator_admin`; `with_tenant_tx` transaction-local `set_config`; `ENABLE + FORCE ROW LEVEL SECURITY` |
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

## 2. Verification & Runtime Boundaries (What Is NOT Claimed as Verified)

- **Billing adapters and cloud storage drivers are contract-tested, not live-tested.** Stripe, Polar, AbacatePay v2 and Woovi adapters, and the S3 and GCS storage drivers, are verified against local fake-HTTP contract servers plus real PostgreSQL 17. CI does not exercise live cloud provider sandboxes or real cloud credentials. Verify against provider sandboxes with operator credentials when available.
- **Debug-mode React Fast Refresh CSP nonce is not browser-verified.** The debug-only per-request CSP nonce in `templates/vue-shell/src/http/middleware/security_headers.rs` (`laravel::view::use_csp_nonce`) is verified by upstream `laravel-rust 0.4.0` source audit, compilation under `-D warnings`, and source assertions. Production empty-output behavior (`@react-refresh=0`) is verified in the React Docker smoke. Live Playwright HMR execution with `APP_DEBUG=true` + `public/hot` is **not** verified.
- **OpenTelemetry is traces-only.** The `opentelemetry` feature (HTTP/protobuf OTLP traces, opt-in via `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` / `OTEL_EXPORTER_OTLP_TRACES_HEADERS` and `OTEL_SERVICE_NAME`) ships traces only. There is no native metrics or logs pipeline, and Reverb is uninstrumented.
- **Reverb server is opt-in and not live-verified.** `reverb:start` sits behind the optional `reverb` Cargo feature in `laravel-rust` (`laravel-rust/reverb`) and is absent from the default template and `compose.yaml`. Channel authorization and broadcasting integration are implemented and tested; a live Reverb server process is not part of CI verification. Enabling it requires `REVERB_APP_ID`, `REVERB_APP_KEY` and `REVERB_APP_SECRET`.
- **`kit-cli upgrade` and `kit-cli doctor` do not exist yet.** They are Wave 4.1 sibling deliverables (`P4-Upgrade-CLI`), reconciled in Wave 4.2 (`P4-Integrate`). `kit-cli new`, `add`, `status` and `export-types` are the commands available on `main@8c2f1eb`.

## 3. Explicitly Deferred Capabilities

Per [PRODUCT.md](../../PRODUCT.md) §5 and [ROADMAP.md](../../ROADMAP.md):

- Generic multi-provider AI SDK, AI gateway, chat and agent features.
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
- `kit-cli upgrade` and `kit-cli doctor` arrive with the Wave 4.1 sibling deliverables and are reconciled in Wave 4.2.

### 4.2 Upstream `laravel-rust` proposals watchlist (recheck on upgrades)

The kit pins `laravel-rust = "=0.4.0"`. The following upstream proposals were open/unshipped at that version and should be rechecked on every upgrade:

| Proposal | Topic | Current kit position |
|---|---|---|
| `#1267` | API resources / OpenAPI | Unshipped upstream; the kit ships in-house `kit-api` with a generated OpenAPI 3.1 document at `/api/openapi.json` |
| `#1142` | MCP servers | Unmerged upstream; the kit ships in-house `kit-mcp` (Streamable HTTP `POST /mcp`, strict origins, scoped keys, PostgreSQL rate limits) |
| `#631` | Wayfinder (typed route generation) | Unshipped; keep on watchlist for typed frontend routes |
| `#309` | JSON translations | Unshipped; frontend catalogs (`en` / `pt-BR`, 937 keys each) remain TypeScript modules |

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
