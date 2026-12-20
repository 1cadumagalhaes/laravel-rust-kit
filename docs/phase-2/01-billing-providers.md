# Phase 2 — Billing Providers Reference (`kit-billing-polar` & `kit-billing-woovi`)

Status: implemented on branch `feat/p2-billing-providers` (base `main` @ `39db89f`) | Date: `2026-12-20`  
Related docs: [PRODUCT.md](../../PRODUCT.md) · [ARCHITECTURE.md](../../ARCHITECTURE.md) · [ROADMAP.md](../../ROADMAP.md) · [01-core-contracts.md](../phase-1/01-core-contracts.md) · [04-billing.md](../phase-1/04-billing.md) · [05-billing-matrix.md](../phase-0/05-billing-matrix.md)

---

## 1. Crate Layout & Workspace Wiring

Two new DB-free, pure-Rust adapters implement `kit_core::billing::BillingProvider` with zero changes to `kit-core`, `kit-billing`, `kit-auth`, `kit-tenancy`, `tools/kit-cli`, or `templates/vue-shell`:

| Crate | Path | `BillingProviderId` | Role |
|---|---|---|---|
| `kit-billing-polar` | `crates/kit-billing-polar` | `BillingProviderId::Polar` (`"polar"`) | Thin, typed Polar.sh Merchant-of-Record adapter over `reqwest` + `rustls` with fail-closed Standard Webhooks verification. |
| `kit-billing-woovi` | `crates/kit-billing-woovi` | `BillingProviderId::Woovi` (`"woovi"`) | Thin, typed Woovi (OpenPix) Pix & Pix Automático adapter over `reqwest` + `rustls` with RSA-SHA256 (`x-webhook-signature`) + optional HMAC-SHA256 (`x-openpix-signature`) verification. |

Workspace changes:
- `Cargo.toml`: added `"crates/kit-billing-polar"` and `"crates/kit-billing-woovi"` to `[workspace] members` and `[workspace.dependencies]` (alphabetical order).
- `Cargo.lock`: updated to record both new workspace packages and pinned `rsa 0.10.0` / `rand 0.10.5` (dev) edges.
- Both crates set `edition.workspace = true` (2024), `rust-version.workspace = true` (1.99), `[lints] workspace = true`, `kit-core = { workspace = true, default-features = false }`, and `#![forbid(unsafe_code)]`.
- Pure-Rust TLS & crypto: `reqwest = { version = "0.13", default-features = false, features = ["rustls", "json"] }`, `hmac = "0.13"`, `base64 = "0.23"`, `percent-encoding = "2.3"`, `subtle = "2.6"`; `kit-billing-woovi` additionally uses `rsa = { version = "0.10", default-features = false, features = ["std", "encoding", "getrandom", "pkcs1v15"] }` and `signature = "3"`. (`rsa` 0.10 renamed `sha2`/`pem` to `pkcs1v15`/`encoding`.)
- Zero `native-tls`, `openssl-sys`, `ring`, or `openssl` bindings in `cargo tree -p kit-billing-polar -p kit-billing-woovi`. Only pure-Rust `openssl-probe v0.2.2` (CA-path lookup pulled transitively by `reqwest`) matches `openssl`.

---

## 2. Four-Provider `ProviderCapabilities` Matrix

All 20 fields of `kit_core::billing::ProviderCapabilities` across every adapter in the workspace:

| Capability Field | `Stripe` | `AbacatePay` (default / `PixAutomatico`) | `Polar` | `Woovi` (default / `PixAutomatico`) |
|---|---|---|---|---|
| `one_time_checkout` | `true` | `true` / `true` | `true` | `true` / `true` |
| `hosted_checkout` | `true` | `true` / `true` | `true` | `true` / `true` |
| `embedded_or_qr_checkout` | `true` | `true` / `true` | `true` | `true` / `true` |
| `recurring_card` | `true` | `true` / `true` | `true` | `false` / `false` |
| `pix_one_time` | `true` | `true` / `true` | `false` | `true` / `true` |
| `pix_automatico` | `true` | `true` / `true` | `false` | `true` / `true` |
| `pix_manual_rebilling` | `false` | `false` / `false` | `false` | `true` / `true` |
| `free_trials` | `true` | `true` / `false` | `true` | `false` / `false` |
| `coupons` | `true` | `true` / `false` | `true` | `false` / `false` |
| `seat_quantity_pricing` | `true` | `false` / `false` | `true` | `false` / `false` |
| `metered_usage_billing` | `true` | `false` / `false` | `true` | `false` / `false` |
| `prepaid_credits` | `false` | `false` / `false` | `true` | `false` / `false` |
| `customer_portal` | `true` | `false` / `false` | `true` | `false` / `false` |
| `partial_refunds` | `true` | `false` / `false` | `true` | `true` / `true` |
| `refunds_subscription_charges` | `true` | `false` / `false` | `true` | `true` / `true` |
| `cancel_at_period_end` | `true` | `false` / `false` | `true` | `false` / `false` |
| `mid_cycle_plan_change` | `true` | `false` / `false` | `true` | `false` / `false` |
| `is_merchant_of_record` | `false` | `false` / `false` | **`true`** | `false` / `false` |
| `pix_tax_id_policy` | `US`: `Required`, `BR`: `Optional`, other: `Prohibited` | `Required` / `Required` | `Prohibited` | `ensure_same_tax_id ? Required : Optional` / **`Required`** |
| `webhook_has_timestamp` | `true` | `false` / `false` | `true` | `false` / `false` |

> **Important regional constraint (Polar.sh):** As documented in [05-billing-matrix.md](../phase-0/05-billing-matrix.md), **Brazil is NOT a supported payout country** on Polar.sh. Polar is an international Merchant-of-Record option for entities registered in supported payout countries only.

---

## 3. API Surface, Auth, Money Bounds & Error Mapping

### 3.1 `kit-billing-polar`

- **Base URLs:**
  - Sandbox (`DEFAULT_SANDBOX_API_BASE_URL`): `https://sandbox-api.polar.sh`
  - Live (`DEFAULT_LIVE_API_BASE_URL`): `https://api.polar.sh`
- **Auth header:** `Authorization: Bearer <access_token>` (validated to reject empty/header-injection tokens).
- **HTTP client:** redirects disabled (`Policy::none()`), configurable timeout (`DEFAULT_TIMEOUT = 30s`), RFC 3986 path-segment encoding rejecting blank, `.`, and `..`.
- **Money bounds:** integer minor units (`0..=MAX_SAFE_MINOR_UNITS`, `9_007_199_254_740_991`); explicit ISO-4217 uppercase currency validation on responses.
- **Endpoints:**
  - `create_checkout`: `POST /v1/checkouts/` (card only; rejects Pix/Boleto/Other before HTTP; requires `provider_price_id`; optional `Idempotency-Key` from `correlation_id`; sends `products`, `success_url`, optional `return_url`, `external_customer_id: account_id`, optional customer email/name/country, optional `trial_interval: "day"` + `trial_interval_count`, `metadata`).
  - `create_portal_session`: `POST /v1/customer-sessions/` (`customer_id`, optional `return_url`; returns `customer_portal_url` + optional `expires_at`).
  - `cancel_subscription`: `PATCH /v1/subscriptions/{id}` (`{ "cancel_at_period_end": true }`) when `at_period_end == true`; `DELETE /v1/subscriptions/{id}` when `at_period_end == false`.
  - `reconcile_payment`: `GET /v1/orders/{id}`; on HTTP `404` falls back to `GET /v1/checkouts/{id}` so both `order.*` and `checkout.*` webhooks reconcile.
  - `reconcile_subscription`: `GET /v1/subscriptions/{id}` (extracts `account_id` from `metadata.account_id` or `customer.external_id`; fails closed on unknown statuses/intervals/currencies/out-of-range amounts).
  - `refund_payment`: `POST /v1/refunds/` (supports partial refunds; when `amount` is `None`, fetches `GET /v1/orders/{id}` and computes `total - refunded`; maps `reason` to Polar enum `duplicate | fraudulent | customer_request | service_disruption | satisfaction_guarantee | other`, moving non-enum text to `comment`; sets `revoke_benefits: false`; sends `Idempotency-Key`).
- **Error mapping:** `400 | 422 -> InvalidRequest`, `404 -> NotFound`, `429 -> RateLimited`, others -> `Provider { status, message }`, all redacting `access_token` and `webhook_secret`.

### 3.2 `kit-billing-woovi`

- **Base URLs:**
  - Sandbox (`DEFAULT_SANDBOX_API_BASE_URL`): `https://api.woovi-sandbox.com`
  - Live (`DEFAULT_LIVE_API_BASE_URL`): `https://api.woovi.com`
- **Auth header:** raw `Authorization: <app_id>` (**NO** `Bearer ` prefix, per Woovi convention).
- **HTTP client:** redirects disabled (`Policy::none()`), configurable timeout (`DEFAULT_TIMEOUT = 30s`), public-key cache TTL (`DEFAULT_PUBLIC_KEY_CACHE_TTL = 3600s`), rotation refresh cooldown (`DEFAULT_PUBLIC_KEY_REFRESH_COOLDOWN = 30s`), RFC 3986 path-segment validation & encoding rejecting blank, `.`, and `..`.
- **Currency & money bounds:** **BRL centavos only**, validated within `0..=MAX_SAFE_CENTAVOS` (`9_007_199_254_740_991`) before HTTP (`1..=MAX_SAFE_CENTAVOS` for explicit refund amounts).
- **Brazilian payer validation (`payer.rs`):**
  - `normalize_and_validate_tax_id`: strips `.`, `-`, `/`, whitespace; requires 11 (CPF) or 14 (CNPJ) ASCII digits (mod-11 check digits intentionally skipped so sandbox synthetic values like `000.000.000-00` pass).
  - `normalize_and_validate_phone`: strips whitespace, `-`, `(`, `)`, `+`; requires 10–15 ASCII digits; prefixes 10–11 digit BR numbers with `55`.
  - `WooviCustomerInput::from_payer_metadata(payer, require_tax_id)`: requires non-empty `name`, at least one of `tax_id`/`email`/`phone`, and valid `tax_id` when `require_tax_id == true`. Zero PII in error strings; `Debug` redacts `name`, `tax_id`, `email`, and `phone`.
- **Endpoints:**
  - `create_checkout` (one-time, `BillingInterval::OneTime`): `POST /api/v1/charge` (`correlationID`, `value`, optional `customer`, optional `ensureSameTaxID`, `additionalInfo` carrying authoritative `account_id`, `plan_key`, `provider_price_id` — caller metadata keys colliding case-insensitively with those reserved keys are filtered out — plus optional `expiresIn` from `metadata["expires_in"]`). Returns EMV `brCode` as `qr_code` and `paymentLinkUrl` (falling back to `brCode`) as `url`.
  - `create_checkout` (recurring, `interval != OneTime`): `POST /api/v1/subscriptions` supporting `PixAutomatico` (`type: "PIX_RECURRING"`, `pixRecurringOptions` defaulting to `journey: "PAYMENT_ON_APPROVAL"` and `retryPolicy: "NON_PERMITED"`, overridable via `metadata["pix_recurring_journey"]`, `metadata["pix_recurring_retry_policy"]`, `metadata["day_generate_charge"]`; requires `tax_id`, and `ensure_same_tax_id == true` also enforces `tax_id` on recurring `PixManual`). Rejects `Card`, `Boleto`, `Other`, and `trial_days > 0` before HTTP.
  - `cancel_subscription`: rejects `at_period_end: true` (`UnsupportedCapability("cancel_at_period_end")`); sends `DELETE /api/v1/subscriptions/{id}` (handles empty 2xx/204 body by returning a minimal `Canceled` record).
  - `reconcile_payment`: `GET /api/v1/charge/{id}` (fail-closed status mapping; `IN_PROCESSING` maps to `RefundPending`, `PAID_AFTER_EXPIRED` stays `Pending` for review). Charge ID precedence is uniform across checkout, reconciliation, and webhooks: `id -> correlationID -> identifier -> transactionID`.
  - `reconcile_subscription`: `GET /api/v1/subscriptions/{id}` (distinguishes `PIX_RECURRING`/`PIX_AUTOMATIC` vs `PixManual`; unknown `frequency` fails closed with `BillingError::Provider`). Subscription ID precedence is `id -> globalID -> correlationID`.
  - `refund_payment`: `POST /api/v1/charge/{id}/refund` with `correlationID` (from `idempotency_key` or UUIDv7), optional `value` (omitted for full refund), optional `comment` (truncated to 140 chars).
  - `create_portal_session`: returns `UnsupportedCapability("create_portal_session")`.
  - Response decoder unwraps single-key envelopes (`charge`/`subscription`/`refund`) with bare-object fallback and accepts both `publicKeys` and `public_keys`.
- **PII rule:** `provider_customer_id` is populated strictly from opaque `customer.correlationID` / `customer.id`, **never** from `taxID` (CPF/CNPJ).
- **Error mapping:** `400 | 422 -> InvalidRequest`, `404 -> NotFound`, `429 -> RateLimited`, others -> `Provider { status, message }`, all redacting `app_id`, `webhook_hmac_secret`, and `webhook_auth_header`.

---

## 4. Configuration & Environment Variables Convention

Both crates are pure configuration structs (they do not read `std::env` directly). Wave 2.2 app wiring should populate `PolarConfig` / `WooviConfig` from these recommended env vars (matching the existing Stripe/AbacatePay convention):

| Provider | Recommended Env Var | Maps To | Notes |
|---|---|---|---|
| Polar | `POLAR_ACCESS_TOKEN` | `PolarConfig.access_token` | Organization access token (`polar_oat_...`); redacted in `Debug`/errors. |
| Polar | `POLAR_WEBHOOK_SECRET` | `PolarConfig.webhook_secret` | Standard Webhooks secret (`whsec_...` + base64). Empty fails closed with `MissingSecret`. |
| Polar | `POLAR_API_BASE_URL` | `PolarConfig.api_base_url` | Optional override; defaults to sandbox/live URL from `BillingEnvironment`. |
| Polar | `POLAR_WEBHOOK_TOLERANCE_SECS` | `PolarConfig.webhook_tolerance_secs` | Optional; defaults to `300`. Non-positive values fail closed. |
| Polar | `POLAR_ALLOW_LEGACY_UTF8_WEBHOOK_SECRET` | `PolarConfig.allow_legacy_utf8_webhook_secret` | Optional (`false` default). Opt-in only for pre-2026-09-08 legacy Polar webhook secrets. |
| Woovi | `WOOVI_APP_ID` | `WooviConfig.app_id` | Sent verbatim as `Authorization: <AppID>` (no `Bearer ` prefix); redacted in `Debug`/errors. |
| Woovi | `WOOVI_WEBHOOK_PUBLIC_KEYS_PEM` | `WooviConfig.webhook_public_keys_pem` | Optional static PEM list; when empty, fetches & caches `GET /api/v1/webhook/public-keys`. |
| Woovi | `WOOVI_WEBHOOK_HMAC_SECRET` | `WooviConfig.webhook_hmac_secret` | Optional HMAC-SHA256 secret for `x-openpix-signature` (SHA-1 rejected/never used). |
| Woovi | `WOOVI_WEBHOOK_AUTH_HEADER` | `WooviConfig.webhook_auth_header` | Optional origin secret compared in constant time against incoming `Authorization` header. |
| Woovi | `WOOVI_API_BASE_URL` | `WooviConfig.api_base_url` | Optional override; defaults to `api.woovi-sandbox.com` / `api.woovi.com`. |
| Woovi | `WOOVI_PUBLIC_KEY_REFRESH_COOLDOWN_SECS` | `WooviConfig.public_key_refresh_cooldown` | Optional (`30s` default). Coalesces rotation refreshes and caps API quota usage on invalid signatures. |
| Woovi | `WOOVI_ENSURE_SAME_TAX_ID` | `WooviConfig.ensure_same_tax_id` | Optional (`false` default). When `true`, flips default `pix_tax_id_policy` to `Required`. |

---

## 5. Webhook Verification & Deduplication

### 5.1 Polar (Standard Webhooks)

Implemented in `crates/kit-billing-polar/src/webhook.rs` (`verify_polar_webhook_at`):
1. Blank/whitespace secret -> `WebhookError::MissingSecret`.
2. Key derivation: when `allow_legacy_utf8_webhook_secret == false`, strips optional `"whsec_"` prefix and base64-decodes (`STANDARD`); invalid/empty decode fails closed with `WebhookError::VerificationUnavailable` (never falls back to raw UTF-8).
3. Strictly requires single non-empty UTF-8 `webhook-id`, `webhook-timestamp`, and `webhook-signature` headers (missing/duplicates -> `WebhookError::InvalidSignature`).
4. Parses `webhook-timestamp` as strict ASCII digits `i64` and `webhook-signature` as space-separated `<ver>,<b64>` tokens (requires at least one `v1`).
5. Computes HMAC-SHA256 over `{webhook-id}.{webhook-timestamp}.{raw_body}` and checks **all** `v1` candidates in constant time (`subtle::ConstantTimeEq`) without short-circuiting.
6. Enforces bounded timestamp replay window (`tolerance_secs <= 0` or `now_unix.abs_diff(ts) > tolerance` -> `WebhookError::ExpiredTimestamp`).
7. Parses JSON only after crypto + timestamp checks succeed; validates `type`, object `data`, and optional explicit `environment` (`EnvironmentMismatch` on mismatch).
8. For `refund.*` events, prefers `data.order_id` as `entity_external_id` so reconciliation hits the parent order.
9. Extracts `event_occurred_at` strictly from payload (`root.timestamp` -> `data.modified_at` -> `data.created_at`), **never** from the per-retry `webhook-timestamp` header, so retries collide on `compute_webhook_dedup_key`.

### 5.2 Woovi (RSA-SHA256 + Optional HMAC-SHA256)

Implemented in `crates/kit-billing-woovi/src/webhook.rs` and `client.rs`:
1. If `webhook_auth_header` is configured, rejects missing/duplicate/mismatched `Authorization` header using constant-time SHA-256 digest comparison (`InvalidSignature`).
2. `x-webhook-signature` (preferred): base64 **RSA-SHA256 (`PKCS#1 v1.5`)** over exact raw body via `rsa 0.10.0`. Pre-decodes and rejects blank, malformed, or implausible-length signatures (`!(128..=1024)` bytes) **before** touching the key cache or remote endpoint. Accepts both **1024-bit** (Woovi's published key size, `PublicKey::MIN_SIZE == 1024`) and **2048/4096-bit** keys in SPKI (`BEGIN PUBLIC KEY`) or PKCS#1 (`BEGIN RSA PUBLIC KEY`) PEM format. Uses static `webhook_public_keys_pem` when configured, or fetches/TTL-caches `GET {api_base_url}/api/v1/webhook/public-keys` (`publicKeys` / `public_keys`), validating that at least one entry parses before caching (unparseable sets fail closed with `VerificationUnavailable` without poisoning the cache). Concurrent refreshes are coalesced behind a `tokio::sync::Mutex`, and rotation-triggered refreshes are bounded by `public_key_refresh_cooldown` (`30s` default) returning `InvalidSignature` within the cooldown window.
3. Defense-in-depth (no header-stripping bypass): when `webhook_hmac_secret` is configured, `x-openpix-signature` is **required** and must pass even when `x-webhook-signature` is present. Symmetrically, when static `webhook_public_keys_pem` are configured, `x-webhook-signature` is **required** and must pass even when `x-openpix-signature` is present.
4. `x-openpix-signature` alone (only when no static RSA keys are configured): requires configured `webhook_hmac_secret` and verifies constant-time **HMAC-SHA256** (base64) over raw body. Weak SHA-1 is never used.
5. Neither signature header present -> fails closed (`InvalidSignature`).
6. Parses JSON only after signature verification passes; rejects missing/empty/overlong `event` and mismatched/non-string `environment` (`EnvironmentMismatch`); extracts entity ID/status/timestamp across `charge`, `refund`, `subscription`, `pixRecurring`, `pixAutomatic`, and `pix` payloads into `BillingWebhookEvent::new` (canonical `compute_webhook_dedup_key`). For refund events, routes strictly via parent charge identifiers (`charge.{id,correlationID,identifier,transactionID}` -> `refund.chargeCorrelationID` -> `refund.chargeId` -> `refund.transactionID`), never `refund.correlationID`.

---

## 6. Wave 2.2 (`P2-Integrate`) Caveats

1. **Webhook HTTP routes:** `crates/kit-billing/src/http.rs` currently registers `/webhooks/billing/stripe` and `/webhooks/billing/abacate-pay` only. Wave 2.2 must add `/webhooks/billing/polar` and `/webhooks/billing/woovi` outside CSRF middleware, passing exact raw bytes and headers to `BillingService::ingest_and_reconcile_webhook`.
2. **Webhook event routing (`kit-billing/src/service.rs:1814-1834`):** `reconcile_webhook_event` routes `event_type` substrings `"subscription"` -> subscription reconciliation and `"payment" | "charge" | "checkout" | "invoice" | "refund" | "order"` -> payment reconciliation. Woovi `PIX_AUTOMATIC_*` events (`PIX_AUTOMATIC_APPROVED`, `PIX_AUTOMATIC_REJECTED`, `PIX_AUTOMATIC_COBR_TRY_REJECTED`, `PIX_AUTOMATIC_COBR_REJECTED`) do **not** contain `"subscription"`, so Wave 2.2 must extend that router (otherwise they will be marked `ignored`).
3. **Scheduled reconciliation sweeps:**
   - **Woovi:** ~42.5-minute webhook retry window (8 attempts, `10 * 2^attempt` s) and no signed timestamp header.
   - **Polar:** 10 consecutive failed webhook deliveries auto-disable the endpoint.
   - Pair both with periodic reconciliation jobs and alerting on endpoint health / stuck pending events.
4. **No live sandbox calls:** All contract tests run against local Axum fake-HTTP servers (no live credentials in CI). Verify against Polar sandbox (`sandbox-api.polar.sh`) and Woovi sandbox (`api.woovi-sandbox.com`) when operator credentials are available.
5. **Pre-existing unused workspace dependency warnings:** `cargo clippy` emits `unused workspace dependency` for `kit-billing-polar` and `kit-billing-woovi` (same as `kit-mail-smtp`), clearing once Wave 2.2 wires them into the app crate.
6. **Polar payout geography:** Exclude Brazil from Polar seller-payout onboarding guidance; keep Polar documented for non-Brazil payout entities.
7. **Direct `PolarBillingProvider::refund_payment` precondition:** When bypassing `kit-billing::BillingService` and supplying `req.amount = Some(money)`, callers must ensure `money.currency` matches the target order currency (`amount.currency` is only a fallback if Polar omits `currency` in the refund response).

---

## 7. Verified Checks & Test Counts

Recorded on `feat/p2-billing-providers`:

- **`cargo check -p kit-billing-polar -p kit-billing-woovi`** -> exit `0` (2 workspace manifest `unused workspace dependency` warnings; zero crate warnings).
- **`cargo clippy -p kit-billing-polar -p kit-billing-woovi --all-targets -- -D warnings`** -> exit `0` (zero crate warnings; same 2 workspace manifest warnings).
- **`cargo test -p kit-billing-polar -p kit-billing-woovi --locked`** -> exit `0`, **74 passed, 0 failed, 0 ignored**:
  - `kit-billing-polar`: **27 passed** (`tests/contract.rs`: 27, lib: 0, doc-tests: 0).
  - `kit-billing-woovi`: **47 passed** (lib unit tests: 3, `tests/config_payer.rs`: 8, `tests/http_contract.rs`: 13, `tests/reconcile_errors.rs`: 7, `tests/webhook_contract.rs`: 16, doc-tests: 0).
- **Forbidden dependency audit:**
  `cargo tree -p kit-billing-polar -p kit-billing-woovi | grep -E '(native-tls|openssl-sys|\bring\b|\bopenssl v)'` -> **0 matches**.
  `cargo tree -p kit-billing-polar -p kit-billing-woovi | grep -i openssl` -> `openssl-probe v0.2.2` only (pure-Rust CA lookup).
- **`unsafe` audit:**
  `grep -rn unsafe crates/kit-billing-polar/src crates/kit-billing-woovi/src` -> `#![forbid(unsafe_code)]` in both `src/lib.rs` files only.
- **RSA runtime test keys:** `kit-billing-woovi/tests/webhook_contract.rs` generates both 1024-bit (128-byte signature) and 2048-bit (256-byte signature) keys at runtime via `OnceLock` + seeded `ChaCha8Rng`; zero committed PEM private keys.
- **Cross-family review (`antigravity / gemini-helium`, `thought_level: high`):**
  - Round 1: `CHANGES_REQUESTED` (`0 BLOCKER, 4 MAJOR, 6 MINOR, 4 NIT`) — all fixed.
  - Round 2: `PASS` (`0 BLOCKER, 0 MAJOR, 0 MINOR, 3 NIT` — non-blocking suggestions: check HMAC before RSA when both headers arrive, truncate/redact unknown Woovi frequency error text, add explicit non-200 `with_status` unit test).
