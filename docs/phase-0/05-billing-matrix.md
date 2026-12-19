# Billing Provider Capability Matrix & Domain Contract

Status: Phase 0 research artifact (`P0-D`, Slice 1C) | Verification date: `2026-12-19`  
Related specs: [PRODUCT.md](../../PRODUCT.md) · [ARCHITECTURE.md](../../ARCHITECTURE.md) · [ROADMAP.md](../../ROADMAP.md)

> **Accuracy & staleness note.** Every factual claim below was checked against official provider documentation and the crates.io JSON API on **2026-12-19**. Where an official page did not state a value (or a dynamic page could not be extracted cleanly), the cell is explicitly marked **`Unverified — needs runtime check`**. Billing APIs evolve rapidly (for example, Polar.sh changed webhook signing on `2026-09-08`, and AbacatePay migrated from `v1` to `v2`); re-verify before implementing each adapter.

---

## 1. Executive Summary & Phase 1 Pilot Recommendation

### Primary Phase 1 Pilot Recommendation: **Stripe**

Start Phase 1 with **Stripe** as the single pilot payment adapter, validating the provider-independent billing domain end-to-end in Stripe test mode / sandboxes before fanning out the remaining three adapters in Phase 2.

- **Why Stripe first:** Highest ecosystem maturity, strongest sandbox and local webhook tooling (`stripe listen` / `stripe trigger`), full lifecycle coverage (one-time payments, subscriptions, trials, hosted checkout, Customer Portal, partial/full refunds, immediate and period-end cancellation), verified BRL Pix and **Pix Automático** support for both BR and US accounts, and direct alignment with `ARCHITECTURE.md` §7 (`laravel-cashier 0.6.0` on crates.io, targeting `laravel-rust ^0.4`, `postgres`).
- **Rust adapter caveat to validate in Phase 0/1:** Audit `laravel-cashier 0.6.0` before adopting it directly — it pulls `icu_experimental:^0.7` in default features, uses its own `cashier_customers` / `cashier_subscriptions` tables (migration ownership conflict with our unified billing schema), and does not depend on `async-stripe` (its `msrv = 1.99` matches `laravel-rust 0.4.0`'s own `rust-version = "1.99"` and is already satisfied by `rustc 1.100.0`, so MSRV is **not** a constraint). If those constraints conflict with the starter's domain boundary, keep `async-stripe 0.41.0` (or a thin `reqwest` adapter) strictly behind the internal `BillingProvider` trait.

### Runner-Up / Phase 2 Ordering

1. **AbacatePay (API v2) — Brazilian Pix/Card/Boleto follow-up:** Fastest self-serve Brazilian integration with `devMode` sandbox requiring **no KYC** to start, native **Pix Automático** + Credit Card + Boleto, hosted & transparent checkout, built-in Customer Portal, and a clear `100 req/s` rate limit. Best second adapter to pressure-test Brazilian payer/tax metadata (`taxId`, `cellphone`), dual-layer webhook verification (`X-Webhook-Secret` + `X-Webhook-Signature`), and non-trial / fixed-amount Pix Automático semantics.
2. **Woovi (formerly OpenPix) — Enterprise / Direct-Pix-participant option:** Regulated by the Central Bank of Brazil (direct Pix participant), offering one-time Pix charges, **Pix Automático** (`PIX_RECURRING`), split payments, sub-accounts, MED disputes, `ensureSameTaxID` anti-fraud enforcement, and dedicated sandbox (`api.woovi-sandbox.com`). Strongest fit for Brazilian B2B / marketplace / BaaS use cases, with heavier webhook/reconciliation ergonomics (`RSA-SHA256` 1024-bit public key, short ~42 min retry window, no built-in replay timestamp).
3. **Polar.sh — Global Merchant of Record (non-Brazil payout entities):** Handles global VAT/GST/sales tax across 100+ markets, seats, metered/usage billing, prepaid credits, Standard Webhooks, and hosted Customer Portal. **Critical constraint:** as of `2026-12-19`, **Brazil is NOT a supported payout country** on Polar.sh (verified directly in `supported-countries.md`). Polar.sh is still valuable for starter-kit users operating entities in the US, EU, UK, Argentina, Chile, Uruguay, etc., selling globally (including to Brazilian buyers).

### Why the Billing Domain Must Be Multi-Provider & Capability-Flagged from Day 1

`PRODUCT.md` prohibits workflows from assuming identical subscription, currency, checkout, cancellation, or payer-field semantics across providers. Concrete verified divergences that would break a lowest-common-denominator or Stripe-shaped model:

| Divergence | Concrete Example |
|---|---|
| **Recurring Pix vs. card** | AbacatePay **Pix Automático** forbids free trials, coupons, plan amount changes, usage billing, and `retryPolicy`; a rejected bank debit fires `subscription.payment_failed` while keeping the subscription `ACTIVE`. Stripe Pix Automático has a mandatory **3-day pre-debit notification** (`billing cycle + 3 days` in `processing`). |
| **Role & tax ownership** | Polar.sh acts as **Merchant of Record** (reseller, global indirect tax remittance, USD balance settlement). Stripe, AbacatePay, and Woovi are **PSPs** (merchant owns tax/invoicing obligations; Stripe Tax assists optionally). |
| **Refund granularity** | Stripe, Polar.sh, and Woovi support **full and partial refunds**. AbacatePay API refunds are **full refunds only** and **do not support subscription charges via v2 refund routes**. |
| **Webhook cryptography & replay protection** | Stripe (`Stripe-Signature` HMAC-SHA256 + `t=`, 5 min tolerance) and Polar.sh (Standard Webhooks HMAC-SHA256 + `webhook-timestamp`, 5 min tolerance) include replay windows. **AbacatePay** and **Woovi** do **not** include signed timestamps; AbacatePay's `X-Webhook-Signature` uses a *global public key* (integrity only — `X-Webhook-Secret` proves origin); Woovi's `x-webhook-signature` uses RSA-SHA256 (1024-bit key) proving Woovi origin (not tenant binding). |
| **Deduplication keys** | AbacatePay manual dashboard redeliveries emit a **new `id`** (only automatic retries reuse `id`). Entity-level idempotency is mandatory alongside event-ID uniqueness. |
| **Payer / tax PII** | Stripe requires `billing_details.tax_id` (CPF/CNPJ) for US-account Pix and rejects it with `tax_id_prohibited` where prohibited. AbacatePay deduplicates customers by `taxId` → `email` → `cellphone`. Woovi supports optional `customer` on standard charges (minimum pair with `name`) and stricter fields for card/credit or `ensureSameTaxID`. |
| **Currency & payout geography** | AbacatePay and Woovi operate strictly in **BRL** (integer centavos). Polar.sh settles balances strictly in **USD** and does not pay out to Brazil. Stripe settles BR accounts in BRL and US accounts in USD while requiring Pix line items in BRL. |

---

## 2. Side-by-Side Capability Matrix (`2026-12-19`)

| Dimension | Stripe | Polar.sh | AbacatePay (API v2) | Woovi (OpenPix) |
|---|---|---|---|---|
| **Role** | PSP (Payment Service Provider) | **Merchant of Record (MoR)** | PSP (Brazilian gateway) | PSP / Payment Institution (BCB-regulated, direct Pix participant) |
| **Primary markets** | Global (46+ countries incl. BR & US; Pix for BR, US, EU, CA, GB, AU, SG, CH) | Global buyers (excl. sanctioned: CU, IR, KP, RU, SY). **Seller payouts exclude Brazil.** | Brazil | Brazil |
| **Supported currencies** | 135+ presentment currencies; **Pix line items must be BRL** | Multi-currency checkout (localized buyer experience incl. Portuguese/BRL formatting); **all seller balances tracked & settled in USD** | **BRL only** (integer centavos, e.g., `10000` = R$ 100,00) | **BRL only** (integer centavos, e.g., `100` = R$ 1,00) |
| **Settlement / payout notes** | BR account Pix settles in BRL; US account Pix settles in USD. Cross-border Pix caps: $3k/day, $10k/mo per customer/business | Payouts via **Stripe Connect Express** in supported countries (Argentina, Bolivia, Chile, Colombia, Ecuador, Guyana, Paraguay, Peru, Uruguay in South America — **not Brazil**) | Withdrawals via Pix/TED to merchant bank account (min withdrawal **R$ 3,50**). Fees per successful tx; no monthly fee | Direct Pix settlement into Woovi/merchant account; BaaS sub-accounts & split supported. Fees per [woovi.com/planos-e-precos](https://woovi.com/planos-e-precos/) (not estimated here) |
| **Tax handling** | Merchant is legally responsible; optional **Stripe Tax**; supports `br_cpf` / `br_cnpj` on customer `tax_ids` (displayed on invoice PDFs) | **MoR handles global sales tax, VAT & GST** calculation, collection, and remittance (100+ markets) | Merchant responsible; stores `taxId` (CPF/CNPJ) on customer records; no MoR tax remittance | Merchant responsible; supports `taxID` (`BR:CPF` / CNPJ) and separate invoice integration guides; no MoR tax remittance |
| **One-time payments** | Yes (PaymentIntents, Checkout Sessions, Payment Links) | Yes (unified product/order model) | Yes (`POST /v2/checkouts/create`, Payment Links, `POST /v2/transparents/create`) | Yes (`POST /api/v1/charge`, Boleto, Crediário, card docs) |
| **Recurring subscriptions** | Yes (`Billing` Subscriptions; `incomplete`, `trialing`, `active`, `past_due`, `canceled`, `unpaid`) | Yes (daily, weekly, monthly, yearly, custom intervals) | Yes (`WEEKLY`, `MONTHLY`, `QUARTERLY`, `SEMIANNUALLY`, `ANNUALLY`; `POST /v2/subscriptions/create`) | Yes (both **Pix Automático** `type: "PIX_RECURRING"` and scheduled recurring Pix charges) |
| **Free trials** | Yes (`trial_end` / `trial_period_days`, Trial Offers, `missing_payment_method` behavior) | Yes (auto-converts at trial end) | **Card: Yes.** **Pix Automático: No** (first charge collected at authorization) | Pix Automático: **Unverified — needs runtime check** (scheduled charges naturally support delayed first due date) |
| **Seat / quantity pricing** | Yes (subscription item `quantity`; 200 qty updates/sub/hr) | Yes (native seat-based & unit-based pricing tiers) | `quantity` field on checkout/subscription items; mid-cycle proration semantics **Unverified — needs runtime check** | No native SaaS seat engine (product computes total `value` in centavos) |
| **Metered / usage billing** | Yes (Billing Meters & usage aggregation) | Yes (event ingestion, aggregations, `metered_unit` / `metered_tiers`) | Card: **Unverified — needs runtime check**; **Pix Automático: No** | No native SaaS metering engine |
| **Prepaid credits** | Billing Credit Grants / customer balance (**Unverified — needs runtime check** for exact scope) | **Yes — first-class** credit balances + auto top-ups | Not documented | Not documented |
| **Hosted checkout vs embedded / QR / API** | Both: Hosted Checkout, Payment Element, raw API (Pix QR `next_action`) | Hosted Checkout + Checkout API/links/embed (`success_url` supports `{CHECKOUT_ID}`) | Both: Hosted Checkout (`/checkouts/create`), Payment Links, **Transparent Checkout** (`/transparents/create` for Pix QR, Boleto, tokenized Card via `abacatepay.js` `ctok_`) | Both: Hosted checkout link / Woovi QR / Payment API returning `brCode` + QR image |
| **Customer portal** | Yes (hosted Customer Portal; some trial-offer edits restricted) | Yes (`https://polar.sh/<org>/portal`, sandbox equivalent, pre-auth via Customer Session API) | Yes (built-in Customer Portal; docs confirm cancellation & payment history) | No generic SaaS billing portal equivalent documented (charge/subscription links) |
| **Refund semantics** | **Full & partial** (Pix submission window: **90 days**) | **Full & partial** (`POST /v1/refunds/`; optional `revoke_benefits`) | **Full only** via API (`POST /v2/checkouts/refund` / transparent refund); **no partial refunds**; **no subscription refunds via v2 API** | **Full & partial** (`POST /api/v1/charge/{correlationID}/refund`; `value` omitted = full; returns `IN_PROCESSING` + `endToEndId`) |
| **Cancellation semantics** | Immediate or `cancel_at_period_end`; proration supported; canceled subs cannot reactivate | `subscription.canceled` / `subscription.revoked` / `customer.state_changed` | `POST /v2/subscriptions/cancel` (also cancels bank authorization for Pix Automático); customer bank revocation emits `subscription.cancelled` with `cancelledDueTo: "pix_automatic_authorization_refused"` | Cancel subscription via API/dashboard; `OPENPIX:SUBSCRIPTION_CANCELLED` event; exact mid-cycle/proration **Unverified — needs runtime check** |
| **Pix one-time QR & TTL** | Yes (BRL). Default TTL: **14,400 s (4 h)**; configurable **60 s – 1,209,600 s (14 days)** via `payment_method_options[pix][expires_after_seconds]` | Not documented / **Unverified** (card/MoR rails) | Yes (`brCode` Copia-e-Cola + `brCodeBase64` PNG). Configurable `expiresIn` (seconds); exact min/max bounds **Unverified — needs runtime check** | Yes (`brCode` + QR). Configurable `expiresIn` (seconds) or `dayDue` (COBV); supports `ensureSameTaxID` (`REFUND_PENDING` / `PAYER_MISMATCH`) |
| **Pix recurring model (bank-authorized vs manual re-billing)** | **Native Pix Automático** (mandate in bank app; bank sends pre-debit notification **3 days before debit**; charge settles `billing cycle + 3 days`, up to 7 days with retries) | **No Pix Automático** (native card/MoR subscription engine) | **Native Pix Automático** (bank-authorized auto-debit; authorization QR valid **1 hour**; fixed value; no trial/coupon/retryPolicy/amount change). Card subscriptions use saved token + `retryPolicy` | **Both:** (1) **Native Pix Automático** (`POST /api/v1/subscriptions` with `type: "PIX_RECURRING"`, `pixRecurringOptions`, `PUSH_NOTIFICATION` journey) **and** (2) **scheduled/manual re-billing** (new QR each cycle) |
| **Webhook HTTP headers** | `Stripe-Signature: t=<unix>,v1=<hex>,...` | Standard Webhooks: `webhook-id`, `webhook-timestamp`, `webhook-signature` (`v1,<base64>`), plus `webhook-api-version` (e.g., `2026-10`) | `X-Webhook-Secret` (also `?webhookSecret=` query param) + `X-Webhook-Signature` (`<base64>`) | Recommended: `x-webhook-signature` (`<base64>`); Legacy/deprecated: `X-OpenPix-Signature` (`<base64>`) |
| **Webhook signing algorithm** | **HMAC-SHA256** (hex) over `{t}.{raw_body}` using per-endpoint `whsec_` secret | **HMAC-SHA256** (base64) over `{webhook-id}.{webhook-timestamp}.{raw_body}`. **Post-`2026-09-08 00:00 UTC`:** Standard Webhooks key (`whsec_` base64-decoded). **Pre-`2026-09-08`:** UTF-8 bytes of full `whsec_` string | Dual check: (1) constant-time compare `X-Webhook-Secret` (proves origin, >=32 chars); (2) **HMAC-SHA256** (base64) over `raw_body` using AbacatePay's **global public key** (proves integrity only, NOT origin) | Recommended: **RSA-SHA256** (base64) over `raw_body` verified via Woovi public key from `GET /api/v1/webhook/public-keys` (**1024-bit RSA key** at check time). Deprecated: **HMAC-SHA1** (base64) using webhook `hmacSecretKey` |
| **Timestamp tolerance / replay window** | Default **300 s (5 min)** via `t=` | Default **300 s (5 min)** via `webhook-timestamp` | **None built in** (no timestamp header in signature) | **None built in** (no timestamp header in signature) |
| **Event ID / deduplication key** | `event.id` (`evt_...`) | `webhook-id` header (reused across retries & redeliveries) | `id` (`log_...`) — **reused on automatic retries, NEW on manual dashboard redelivery** (require entity-level idempotency!) | No universal envelope event ID verified; deduplicate by event type + entity ID (`charge.correlationID`, `pixAuth.id`, transaction/endToEndId) — **verify exact payload schema per event** |
| **Webhook timeout, retries & backoff** | Timeout ~10 s; exponential backoff up to **72 hours (3 days)** in live mode; new `t=` & signature per retry | Timeout **10 s** (no redirects); **10 attempts** total, exp. backoff up to **20 min** between attempts. **10 consecutive failed events auto-disables endpoint** | Timeout **30 s**; **7 attempts over ~18 h** (`0s, 5s, 5m, 30m, 2h, 5h, 10h`). Retries `5xx`, `408`, `429`, DNS/TLS/timeout. Does **not** retry `3xx` or other `4xx`. **`410 Gone` disables webhook** | **8 attempts** on HTTP `> 400`, unavailable URL, or internal error. Formula: `10 * 2^attempt` s (`10, 20, 40, 80, 160, 320, 640, 1280` s ≈ **42.5 min** total). Manual retry in dashboard afterward |
| **Canonical API reconciliation endpoint** | `GET /v1/payment_intents/{id}`, `GET /v1/subscriptions/{id}`, `GET /v1/checkout/sessions/{id}`, `GET /v1/invoices/{id}` | `GET /v1/checkouts/{id}`, `GET /v1/orders/{id}`, `GET /v1/subscriptions/{id}` | `GET /v2/checkouts/get` (by `id`/`externalId`/`customerId`), `GET /v2/subscriptions/get`, `GET /v2/transparents/...` status check | `GET /api/v1/charge/{id}` (or `correlationID`), `GET /api/v1/subscriptions/{id}` (verify exact route params against `api.woovi.com/api/openapi.json`) |
| **Required payer & tax fields** | Pix (US account): `payment_method.billing_details.tax_id` (CPF/CNPJ) **required**; prohibited where not required (`tax_id_prohibited`). Billing: `tax_ids` (`br_cpf`, `br_cnpj`). Test CPF: `000.000.000-00` | Email + checkout-collected address/tax ID by jurisdiction; `external_customer_id` links tenant/account. No Brazil CPF/CNPJ mandate documented | `POST /v2/customers/create`: **`email` required**; `name`, `taxId` (CPF/CNPJ), `cellphone`, `zipCode` optional at create — **Card transparent requires** `name`, `email`, `taxId`, `cellphone`; **Pix Automático checkout collects** `name`, CPF/CNPJ, `email`, address. Dedup priority: `taxId` → `email` → `cellphone` | `POST /api/v1/charge`: `customer` optional; if sent, requires **`name` + at least one of `taxID`, `email`, or `phone`**. Credit/card/Crediário require full `name`, `taxID`, `email`, `phone`, and address. `taxID` accepts CPF/CNPJ (e.g., `BR:CPF`). `ensureSameTaxID` optional |
| **Sandbox / dev mode & base URLs** | General **Sandboxes** (recommended) + legacy Test Mode; API `https://api.stripe.com` (mode determined by `sk_test_` / sandbox key) | Dedicated sandbox: **`https://sandbox-api.polar.sh`** (dashboard `sandbox.polar.sh`, portal `sandbox.polar.sh/<org>/portal`) | **`devMode`** flag + separate test API keys on **`https://api.abacatepay.com/v2`**; no KYC needed; **simulate endpoint** `POST /v2/transparents/simulate-payment` (test mode only, scope `TRANSPARENT:CREATE`) | Dedicated sandbox: **`https://api.woovi-sandbox.com`** (dashboard `app.woovi-sandbox.com`, separate `AppID`, error simulation docs) |
| **Local webhook forwarding & CI** | **Stripe CLI**: `stripe listen --forward-to ...` + `stripe trigger ...`; ideal for CI + sandbox isolation | **Polar CLI**: `polar auth login --sandbox` + `polar webhook listen <url>` (`polar webhook trigger`); redeliver via CLI/API | No official AbacatePay CLI found in `docs.abacatepay.com/llms.txt` (**Unverified — needs runtime check**); use `POST /v2/transparents/simulate-payment` in `devMode` + tunnel/public HTTPS or signed-fixture replay in CI | No official CLI tunneling tool verified (**Unverified**); use tunnel/public HTTPS or signed fixture replay in CI against `api.woovi-sandbox.com` |
| **API rate limits** | Default **100 req/s live**, **25 req/s test**; stricter Billing limits (10 invoices/sub/min, 20/day, 200 qty updates/hr) | **10 req/s** per workspace (strict 1 s rolling window, shared across keys, no burst); max body **5 MiB** | **100 req/s per store** (`429` + `RateLimit-Limit`, `RateLimit-Remaining`, `RateLimit-Reset`) | **10 req/s** standard; max payload **10 MB** (confirm per-endpoint limits in OpenAPI spec) |
| **Rust ecosystem readiness (`crates.io`, `2026-12-19`)** | `laravel-cashier 0.6.0` (MIT, `2026-12-17`, 184 dl, `laravel-rust ^0.4`, MSRV `1.99` — same as `laravel-rust 0.4.0`); `async-stripe 0.41.0` (stable, `2026-10-26`, 6.34M dl; `1.0.0-rc.10` prerelease) | `polar-sh 0.1.2` (Apache-2.0, `2026-06-30`, 46 dl — **stale pre-`2026-09-08` webhook change!**). Recommend **custom `reqwest`** + **`standardwebhooks 1.4.2`** (MIT, `2026-12-04`, 403k dl) | `abacatepay-rust-sdk 0.1.12` (MIT, `2025-05-25`, 6.3k dl — **predates API v2**, bundles `tracing-subscriber`!). Recommend **custom `reqwest`** adapter targeting `/v2` | **No crate** (`woovi` / `openpix` return 404 on crates.io). **Custom `reqwest`** adapter required |

**Canonical redirect rule (all 4 providers):** Browser redirect / `success_url` / `completionUrl` returns are **never** payment evidence. Access is granted **only** after a verified webhook + deduplicated persistence + canonical API state reconciliation (or scheduled reconciliation).

---

## 3. Provider-by-Provider Deep Dive & Gotchas

### 3.1 Stripe
- **Environment separation:** Stripe recommends general **Sandboxes** over legacy Test Mode for isolated local dev and CI runs (`docs.stripe.com/sandboxes`).
- **Pix Automático timing trap:** Subsequent recurring debits require a mandatory bank **pre-debit notification 3 days prior**. `PaymentIntent` sits in `processing` for ~3 days (up to 7 days with retries) — never mark a subscription `past_due` or revoke entitlements synchronously on cycle boundary day!
- **Pix mandate cap:** Upgrades above the mandate-authorized `amount` fail unless a higher cap was authorized initially (include estimated sales tax inside `mandate_options.amount`).
- **Conditional `tax_id` validation:** Sending `billing_details.tax_id` when Stripe does not require it returns `tax_id_prohibited`. Let Checkout / Payment Element collect it when using hosted flows, or gate explicitly by merchant account country (`US` vs `BR`).
- **Currency minor units:** Store integer minor units **plus** ISO-4217 currency code. Zero-decimal currencies (e.g., `JPY`) have no `/100` scaling; BRL/USD use 2 decimals (`centavos` / cents).
- **Rate limits & retries:** Respect `429` with exponential backoff; test-mode global limit (25 req/s) is 4x lower than live (100 req/s).
- **Rust crate choice:** Evaluate `laravel-cashier 0.6.0` during Phase 0 (`icu_experimental:^0.7` in default features, `cashier_*` tables vs our own unified schema, MIT license; MSRV `1.99` matches `laravel-rust 0.4.0`'s own `rust-version = "1.99"` and is satisfied by `rustc 1.100.0`). `async-stripe 0.41.0` gives direct low-level API control without table ownership conflicts. Note `async-stripe 1.0.0-rc.10` is still prerelease as of `2026-12-19`.

### 3.2 Polar.sh
- **Brazil payout blocker:** Verified directly in `https://polar.sh/docs/merchant-of-record/supported-countries.md` — **Brazil is absent** from Polar's Stripe Connect Express payout country list. Document this prominently in starter-kit generator prompts/docs so Brazilian solo founders without a foreign entity do not pick Polar.sh expecting local BRL payouts.
- **Webhook secret migration break (`2026-09-08 00:00 UTC`):** Secrets generated on/after that timestamp follow Standard Webhooks directly; older secrets used UTF-8 bytes of the full `whsec_...` string. New endpoints only need Standard Webhooks (`standardwebhooks 1.4.2`), and the handler should return `403` on verification error and `202` on unknown event types (to prevent retries on new event versions).
- **Auto-disable hazard:** **10 consecutive failed events** silently disables the webhook endpoint (emails org members and skips pending events). Pair webhook ingestion with a health alert + reconciliation job.
- **Strict rate limit:** **10 req/s** per workspace on a strict 1-second rolling window with **no burst allowance** and shared across all access tokens. Cache product/catalog reads and never trigger N+1 API reconciliation inside hot webhook loops.
- **API versioning:** Pin endpoints and schemas to an explicit API version (`2026-10` current; `2027-01` OpenAPI already published). Read `webhook-api-version` on incoming deliveries.
- **Rust crate risk:** `polar-sh 0.1.2` (`2026-06-30`, 46 downloads) predates the `2026-09-08` webhook signing migration and `2026-10` API revision. Build a small `reqwest` client generated/validated against `/docs/openapi/2026-10.openapi.json` and verify webhooks with `standardwebhooks 1.4.2`.
- **Fees (public snapshot, confirm before budgeting):** Starter 5% + $0.50; Pro $20/mo + 3.8% + $0.40; Growth $100/mo + 3.6% + $0.35; Scale $400/mo + 3.4% + $0.30; cross-border FX ~0.25% (EU) – 1% (elsewhere); dispute fee $15.

### 3.3 AbacatePay (API v2)
- **Use v2 exclusively for new integrations:** Base URL `https://api.abacatepay.com/v2`, envelope `{ "data": {...}, "success": true, "error": null }`, `Authorization: Bearer <key>` with **immutable per-key scopes** (e.g., `CHECKOUT:CREATE`). Rotating permissions requires issuing a new key.
- **Critical webhook security gotchas:**
  1. `X-Webhook-Signature` uses a **global public key shared across all AbacatePay accounts** (`HMAC-SHA256` base64 over raw body). Checking only `X-Webhook-Signature` proves body integrity, **not** that the webhook belongs to your account or even originated from AbacatePay! **Always** check `X-Webhook-Secret` (constant-time) **and** `X-Webhook-Signature`, **and** verify `devMode` matches the expected environment.
  2. Prefer reading `X-Webhook-Secret` from the **header** rather than `?webhookSecret=` query param (and configure reverse proxies/logs to redact `webhookSecret` if present on the URL).
  3. **No timestamp header / replay window:** Compensate with strict entity-level idempotency + canonical `GET` reconciliation.
  4. **Manual redelivery emits a new `id`:** Never rely solely on `billing_webhook_events.provider_event_id` uniqueness; enforce state-machine transitions and unique entity payment constraints.
  5. **`410 Gone` disables the webhook; `401` is not retried.**
- **Pix Automático limitations:** Authorization QR expires in **1 hour**; no free trial, no coupons, no usage billing, no changing plan amount (only same-amount plan change). `retryPolicy` applies only to **card**, not Pix Automático. A failed bank debit emits `subscription.payment_failed` with `rejectCode` while leaving the subscription `ACTIVE` — your domain must decide grace period vs. explicit `POST /v2/subscriptions/cancel`.
- **KYC / production gates:** `devMode` requires **zero KYC** and lets you develop/test freely. Production processing and withdrawals require business approval (CNPJ incl. MEI, site/operation info, managing partner docs; docs quote ~3 business days average). Card and Pix Automático require separate risk activation on the account.
- **Card transparent checkout:** Browser loads `https://abacatepay.com/abacatepay.js` with `pk_...` to mint single-use 60-second `ctok_` tokens; backend charges with `method: "CARD"` passing `name`, `email`, `taxId`, and `cellphone`.
- **Customer upsert quirk:** `POST /customers/create` matches sequentially by `taxId` → `email` → `cellphone`, updating fields (except `metadata`) and returning the existing customer.
- **Rust crate risk:** `abacatepay-rust-sdk 0.1.12` was last updated `2025-05-25` (predates API v2) and lists `tracing-subscriber` as a normal dependency. Write a thin `reqwest` v2 adapter instead.

### 3.4 Woovi (OpenPix)
- **Dual signature headers & cryptographic caveats:**
  1. `x-webhook-signature` (recommended): Base64 **RSA-SHA256** over raw body. Fetch keys dynamically (no auth) from `GET /api/v1/webhook/public-keys` on the matching domain (`api.woovi.com` / `api.openpix.com.br` / `api.woovi-sandbox.com`). Accept **any** key in `public_keys` (not only `is_current`) for zero-downtime rotation.
  2. **Key-size check:** The published public key observed on `2026-12-19` is **1024-bit RSA** (`MIGf...`). Verify your chosen Rust RSA/crypto crate accepts 1024-bit PKCS#1 v1.5 verification without rejecting it under a 2048-bit policy.
  3. **Origin vs. tenant binding:** Because `x-webhook-signature` is signed by Woovi's global private key (and has no timestamp header), **always** validate tenant ownership via `correlationID` / stored charge ID and reconcile state via `GET /api/v1/charge/{id}` (do not blindly trust arbitrary payloads signed by Woovi).
  4. `X-OpenPix-Signature` is **deprecated HMAC-SHA1** — do not build new primary verification on SHA-1; treat it only as an optional legacy defense-in-depth header if enabled.
- **Short retry window:** Only **8 attempts** (`10 * 2^attempt` s → max 1280 s, ~42.5 min total) — **far shorter** than Stripe (72 h) or AbacatePay (~18 h). A brief maintenance outage will drop deliveries; a **periodic reconciliation job** for pending charges/subscriptions is essential. Also verify exact behavior on HTTP `400` (docs state "above 400").
- **Idempotency key:** Always supply a deterministic UUIDv7 / opaque `correlationID` when creating charges and refunds (`POST /api/v1/charge/{correlationID}/refund`).
- **Two recurring models:** Clearly distinguish `PIX_RECURRING` (**Pix Automático**, bank-authorized debit via `pixRecurringOptions` + `PUSH_NOTIFICATION` journey; status `CREATED` → `APPROVED` / `REJECTED`; events `PIX_AUTOMATIC_APPROVED`, `PIX_AUTOMATIC_REJECTED`, `PIX_AUTOMATIC_COBR_TRY_REJECTED`, `PIX_AUTOMATIC_COBR_REJECTED`) from scheduled Pix billing (generating a new QR every cycle). Note: Woovi's overview docs also list `OPENPIX:SUBSCRIPTION_AUTHORIZED` / `OPENPIX:SUBSCRIPTION_CANCELLED` — verify the exact event names emitted by `api.woovi-sandbox.com` against `api.woovi.com/api/openapi.json` during Phase 2.
- **Anti-fraud / `PAYER_MISMATCH`:** Enabling `ensureSameTaxID: true` auto-triggers `REFUND_PENDING` (`PAYER_MISMATCH`) if a third party pays from a different CPF/CNPJ. Your state machine must handle `PAID_AFTER_EXPIRED` and `REFUND_PENDING` cleanly.
- **Rate limit & auth:** `AppID` in `Authorization` header (never mix sandbox & production `AppID`s); **10 req/s** standard, **10 MB** body max.
- **KYC / BaaS:** Production merchant account requires standard onboarding/compliance; Woovi also exposes BaaS KYC APIs (`/api/v1/kyc/onboarding`) for platform/sub-account setups.
- **Rust crate status:** No published crate (`woovi` / `openpix` 404 on crates.io). Use a custom `reqwest` adapter generated/typed against `https://api.woovi.com/api/openapi.json`.

---

## 4. Recommended Provider-Independent Billing Domain Contract

### 4.1 Explicit Capability Flags & Adapter Trait Sketch

Workflows, controllers, and Inertia UI props **must inspect capability flags** rather than branching on provider names (`if provider == "stripe"`).

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaxIdPolicy {
    Required,
    Optional,
    Prohibited,
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct ProviderCapabilities {
    pub one_time_checkout: bool,
    pub hosted_checkout: bool,
    pub embedded_or_qr_checkout: bool,
    pub recurring_card: bool,
    pub pix_one_time: bool,
    pub pix_automatico: bool,             // Bank-authorized recurring debit
    pub pix_manual_rebilling: bool,       // New QR generated per cycle
    pub free_trials: bool,                // Note: false for AbacatePay Pix Automático
    pub coupons: bool,                    // Note: false for AbacatePay Pix Automático
    pub seat_quantity_pricing: bool,
    pub metered_usage_billing: bool,
    pub prepaid_credits: bool,
    pub customer_portal: bool,
    pub partial_refunds: bool,            // false for AbacatePay v2 API
    pub refunds_subscription_charges: bool, // false for AbacatePay v2 API
    pub cancel_at_period_end: bool,
    pub mid_cycle_plan_change: bool,      // Same-amount only on AbacatePay Pix Automático
    pub is_merchant_of_record: bool,      // true for Polar.sh only
    pub pix_tax_id_policy: TaxIdPolicy,   // Distinguishes Required / Optional / Prohibited (e.g., Stripe tax_id_prohibited)
    pub webhook_has_timestamp: bool,      // true for Stripe & Polar; false for AbacatePay & Woovi
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingProviderId {
    Stripe,
    Polar,
    AbacatePay,
    Woovi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingEnvironment {
    Live,
    Sandbox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Currency([u8; 3]); // Serializes as ISO-4217 string (e.g. "BRL"), not [66,82,76]

impl TryFrom<String> for Currency {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        let bytes = value.as_bytes();
        if bytes.len() == 3 && bytes.iter().all(|b| b.is_ascii_uppercase()) {
            Ok(Self([bytes[0], bytes[1], bytes[2]]))
        } else {
            Err("currency must be 3 uppercase ISO-4217 ASCII letters")
        }
    }
}

impl From<Currency> for String {
    fn from(c: Currency) -> Self {
        std::str::from_utf8(&c.0).expect("validated ASCII").to_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct Money {
    pub amount_minor: i64,     // Integer smallest unit (e.g., BRL centavos, USD cents, JPY yen)
    pub currency: Currency,
}

#[derive(Debug, Clone)]
pub struct VerifiedWebhookEnvelope {
    pub provider: BillingProviderId,
    pub environment: BillingEnvironment,
    pub event_type: String,
    pub provider_event_id: Option<String>,
    pub entity_external_id: Option<String>,
    pub occurred_at: Option<chrono::DateTime<chrono::Utc>>,
    pub payload_hash: [u8; 32],
}

/// ISO-3166-1 alpha-2 merchant country code (e.g., `Country("BR")`, `Country("US")`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Country(pub [u8; 2]);

#[async_trait::async_trait]
pub trait BillingProvider: Send + Sync {
    fn id(&self) -> BillingProviderId;
    fn capabilities(&self) -> ProviderCapabilities;
    /// Overrides the adapter-wide `ProviderCapabilities::pix_tax_id_policy` default per merchant country.
    fn tax_id_policy_for(&self, merchant_country: Country) -> TaxIdPolicy;

    /// Async because Woovi fetches/caches public keys from GET /api/v1/webhook/public-keys.
    /// Verify cryptographic signature + (when supported) replay timestamp against raw body.
    async fn verify_webhook(
        &self,
        headers: &http::HeaderMap,
        raw_body: &[u8],
    ) -> Result<VerifiedWebhookEnvelope, WebhookError>;

    /// Canonical server-to-server fetch used to reconcile state (never trust redirects/payloads blindly).
    async fn fetch_payment_state(&self, provider_payment_id: &str) -> Result<CanonicalPayment, BillingError>;
    async fn fetch_subscription_state(&self, provider_subscription_id: &str) -> Result<CanonicalSubscription, BillingError>;

    // Optional capability-gated operations (return BillingError::UnsupportedCapability when absent).
    // Callers MUST gate `refund_payment` on `(payment.kind == PaymentKind::OneTime || caps.refunds_subscription_charges)`.
    async fn create_checkout(&self, req: CreateCheckoutRequest) -> Result<CheckoutSession, BillingError>;
    async fn cancel_subscription(&self, req: CancelSubscriptionRequest) -> Result<CanonicalSubscription, BillingError>;
    async fn refund_payment(&self, req: RefundRequest) -> Result<CanonicalRefund, BillingError>;
    async fn create_portal_session(&self, req: PortalRequest) -> Result<PortalSession, BillingError>;
}
```

> **Note:** Payment-method capabilities can differ *within* the same provider (e.g., AbacatePay supports free trials on `CARD` but not on `PIX_AUTOMATIC`). Expose method-level capability queries (`capabilities_for_method(method)`) where UI checkout flows branch on method selection.

### 4.2 Minimal Core Tables (PostgreSQL, UUIDv7 IDs, Multi-Provider Coexistence)

Regional payer and tax data (`CPF`, `CNPJ`, `cellphone`, country tax IDs) live **strictly** in `billing_customers` at the billing boundary — **never** on `users` or `accounts`.

| Table | Key Columns | Constraints & Notes |
|---|---|---|
| `billing_plans` | `id` (UUIDv7 PK), `plan_key` (internal slug), `provider` (`stripe` \| `polar` \| `abacatepay` \| `woovi`), `environment` (`live` \| `sandbox`), `provider_product_id` (text), `provider_price_id` (text), `interval` (`one_time`, `weekly`, `monthly`, `quarterly`, `semiannually`, `annually`), `amount_minor` (bigint), `currency` (char(3)), `active` (bool), timestamps | `UNIQUE (provider, environment, provider_price_id)`. Maps internal product/plan slugs cleanly across all 4 providers (per `ARCHITECTURE.md` §5). |
| `billing_customers` | `id` (UUIDv7 PK), `account_id` (FK → `accounts.id`), `provider` (`stripe` \| `polar` \| `abacatepay` \| `woovi`), `environment` (`live` \| `sandbox`), `provider_customer_id` (text), `billing_email` (text), `tax_id_type` (nullable: `br_cpf`, `br_cnpj`, `eu_vat`, ...), `tax_id_encrypted` (nullable bytea/ciphertext), `tax_id_hash` (nullable keyed HMAC-SHA256 for dedup/lookup), `phone_encrypted` (nullable bytea/ciphertext), `billing_address_encrypted` (nullable), `provider_metadata` (jsonb), timestamps | `UNIQUE (provider, environment, provider_customer_id)` and `UNIQUE (account_id, provider, environment)` (allowing one account to hold customers in multiple providers simultaneously). |
| `billing_subscriptions` | `id` (UUIDv7 PK), `account_id` (FK), `billing_customer_id` (FK), `provider`, `environment`, `provider_subscription_id` (text), `plan_key` (internal slug), `status` (`incomplete`, `awaiting_mandate`, `trialing`, `active`, `past_due`, `paused`, `canceled`, `expired`), `payment_method_kind` (`card`, `pix_automatico`, `pix_manual`, `boleto`, `other`), `amount_minor` (bigint), `currency` (char(3)), `trial_ends_at` (nullable timestamptz), `current_period_start`, `current_period_end`, `cancel_at_period_end` (bool), `canceled_at`, `provider_updated_at` (timestamptz — guards out-of-order updates), `raw_status` (text), timestamps | `UNIQUE (provider, environment, provider_subscription_id)`. Index on `(account_id, status)`. Derive entitlement expiry from `COALESCE(trial_ends_at, current_period_end)`. |
| `billing_payments` | `id` (UUIDv7 PK), `account_id` (FK), `billing_customer_id` (FK), `billing_subscription_id` (nullable FK), `refund_of_payment_id` (nullable FK → `billing_payments.id`), `provider`, `environment`, `provider_payment_id` (text), `correlation_id` (text — our idempotency key sent to Woovi/AbacatePay/Stripe), `kind` (`one_time`, `subscription_cycle`, `refund`), `status` (`pending`, `processing`, `succeeded`, `failed`, `expired`, `refund_pending`, `refunded`, `partially_refunded`, `disputed`), `amount_minor` (bigint), `refunded_minor` (bigint default 0), `currency` (char(3)), `paid_at`, `expires_at`, `provider_updated_at`, `raw_status` (text), timestamps | `UNIQUE (provider, environment, provider_payment_id)` and `UNIQUE (provider, environment, correlation_id)`. `CHECK (refunded_minor >= 0 AND refunded_minor <= amount_minor)` and `CHECK (kind <> 'refund' OR refund_of_payment_id IS NOT NULL)` guard single-row bounds and orphan refund rows (cross-row refund ceiling vs parent remaining balance is enforced in the refund transaction or a trigger, not by `CHECK`; filter `kind <> 'refund'` for gross revenue sums). Index on `(account_id, status)`. |
| `billing_webhook_events` | `id` (UUIDv7 PK), `account_id` (nullable FK → `accounts.id`, populated after reconciliation), `provider`, `environment`, `provider_event_id` (nullable text — audit column only), `dedup_key` (text NOT NULL — **always** `SHA-256(provider, environment, event_type, entity_external_id, entity_status, event_occurred_at)` where `entity_status` is the payload status e.g. `checkout.paid` and `event_occurred_at` is the payload timestamp, not table columns), `event_type` (text), `entity_external_id` (nullable text), `payload` (jsonb — scrubbed or encrypted if PII present), `received_at`, `processed_at` (nullable), `status` (`pending`, `processed`, `ignored`, `failed`), `error` (nullable text), `attempts` (int) | `UNIQUE (provider, environment, dedup_key)` and `INDEX (status, received_at)`. Uniform deterministic `dedup_key` guarantees AbacatePay manual redeliveries (new `id`) collide cleanly; unattributable events (`account_id IS NULL`) must never mutate entitlements. |
| `account_entitlements` | `id` (UUIDv7 PK), `account_id` (FK), `feature_key` (text), `source_type` (`subscription`, `one_time_payment`, `manual_grant`, `free_tier`), `source_id` (nullable UUIDv7), `granted_at`, `expires_at` (nullable), `revoked_at` (nullable), `metadata` (jsonb) | `UNIQUE NULLS NOT DISTINCT (account_id, feature_key, source_type, source_id)` (PostgreSQL 15+ — prevents duplicate `free_tier` / `manual_grant` rows when `source_id IS NULL`). **Authorization checks permissions; feature access checks `account_entitlements` derived from verified billing state.** |

#### PII Minimization & Encryption Considerations
- Regional tax identifiers (**CPF/CNPJ**), **phone numbers**, and **billing addresses** are sensitive PII (and subject to Brazil's **LGPD** / GDPR).
- **Do not** copy CPF/CNPJ or phone into `users`, `accounts`, audit logs, structured `tracing` spans, or error reports.
- Encrypt `tax_id_encrypted`, `phone_encrypted`, and `billing_address_encrypted` at rest with key-rotation-safe envelope encryption (e.g., AEAD with key ID prefix, matching `ARCHITECTURE.md` §5 OAuth token pattern). Use a keyed `HMAC-SHA256` (`tax_id_hash`) only if lookup/deduplication is required.
- Scrub or minimize raw webhook JSON stored in `billing_webhook_events.payload` after reconciliation (retain only event metadata + entity reference past a configurable retention window).
- On account deletion/anonymization requests (`PRODUCT.md` privacy foundation), preserve legally required fiscal/payment ledger rows while anonymizing non-mandated payer PII per product retention policy.

### 4.3 Webhook Ingestion, Idempotency & Out-of-Order Reconciliation Flow

```mermaid
flowchart TD
    A[Incoming POST /webhooks/:provider] --> B[Capture raw body bytes BEFORE JSON parse]
    B --> C[Verify signature and timestamp tolerance]
    C -- Invalid --> X[Return 401 or 403 without PII]
    C -- Valid --> P[Parse JSON payload]
    P --> C2[Assert payload environment matches adapter environment]
    C2 -- Mismatch --> X
    C2 -- Match --> D[Insert into billing_webhook_events with UNIQUE dedup_key]
    D -- Duplicate conflict --> Y[Return 200/202 idempotently]
    D -- Inserted --> E[Enqueue background reconciliation job]
    E --> F[Return 200/202 fast within provider timeout]
    F --> G[Worker fetches canonical object via provider API]
    G --> H[Single DB tx: lock row, guard provider_updated_at & terminal states]
    H --> I[Update billing_payments / billing_subscriptions]
    I --> J[Recompute account_entitlements from verified state]
    J --> K[Mark billing_webhook_events processed]
```

**Why this holds up under real-world failure modes:**
1. **No reliance on redirects:** Success URLs show a "Confirming payment…" polling/Reverb view backed by `billing_payments` status.
2. **DB-enforced idempotency:** Unique constraint on `(provider, environment, dedup_key)` **plus** canonical row-level locking and monotonic state/timestamp checks survive duplicate deliveries, AbacatePay manual redeliveries (new `id`), and lost `2xx` responses.
3. **Out-of-order safety:** Fetching canonical state from the provider API before mutating `account_entitlements` prevents an older delayed `payment.pending` or `subscription.created` webhook from clobbering a newer `active` or `canceled` state.
4. **Short retry-window safety:** A scheduled reconciliation sweep re-checks `pending` / `processing` / `awaiting_mandate` rows older than provider thresholds (critical for **Woovi's ~42.5 min retry window**, **Polar's 10-failure auto-disable**, and **Stripe Pix Automático's 3–7 day processing window**).

---

## 5. Phase 1 Pilot vs. Phase 2 Rollout Plan

### Recommended Smallest Phase 1 Billing Model (per `PRODUCT.md`)
Keep Phase 1 deliberately minimal to validate the core contract against a real product:
- **Included in Phase 1 (Stripe pilot):**
  - **Free tier** (baseline entitlement without requiring payment method)
  - **One recurring subscription plan tier** (monthly/annual, flat price, hosted Checkout + hosted Customer Portal)
  - **One optional one-time payment** flow (validates `billing_payments` without a subscription)
  - **Optional free trial** flag (exercising `trialing` → `active` / `canceled`)
  - Full webhook signature verification, DB-enforced idempotency, canonical API reconciliation, and `account_entitlements` projection
  - Capability-flagged UI (no hardcoded Stripe assumptions in core domain or Vue shell)
- **Deferred to Phase 2+ (per `PRODUCT.md` & `ROADMAP.md`):**
  - Remaining 3 adapters: **AbacatePay v2**, **Woovi**, **Polar.sh** (built in parallel against the frozen `BillingProvider` contract)
  - Multi-provider coexistence routing (e.g., BRL account → AbacatePay/Woovi, non-BRL → Stripe/Polar)
  - Metered / usage billing, generic quota engines, prepaid credit ledgers
  - Seat-based mid-cycle proration matrices, complex coupon engines
  - Tenant-facing invoice PDF customization & outgoing customer webhooks

### Phase 1 Pilot End-to-End Sandbox Validation Checklist
Before freezing the billing contract and fanning out Phase 2 adapters:
- [ ] **Checkout & redirect discipline:** Complete Stripe Checkout in an isolated Sandbox; verify returning to `success_url` *without* webhook delivery does **not** grant entitlements.
- [ ] **Signature & replay rejection:** Reject tampered raw body, wrong `whsec_`, and stale `t=` (>300 s) with `400`/`401`/`403` and zero DB mutation.
- [ ] **Duplicate delivery & concurrency:** Replay the exact same `evt_...` payload twice (sequentially and concurrently); confirm `billing_webhook_events` stores one row and `account_entitlements` is mutated exactly once.
- [ ] **Out-of-order resilience:** Deliver `customer.subscription.created` *after* `customer.subscription.deleted` (or `updated`); confirm canonical API fetch keeps the terminal/latest state.
- [ ] **Full lifecycle:** Verify trial start → active → `cancel_at_period_end` → period-end revocation → full refund → entitlement revocation.
- [ ] **Tenant isolation:** Confirm cross-account webhook manipulation cannot attach a subscription or entitlement to another `account_id`, and PII fields (`tax_id`, `phone`) never appear in `users`, `accounts`, logs, or Inertia props.
- [ ] **Reconciliation sweep:** Simulate a missed webhook (drop delivery during downtime) and verify the scheduled reconciliation command heals `billing_payments` / `billing_subscriptions` / `account_entitlements`.
- [ ] **Crate audit recorded:** Record decision on `laravel-cashier 0.6.0` vs. `async-stripe 0.41.0` (`icu_experimental` default-feature weight, `cashier_*` migration ownership, Pix/Pix Automático coverage, MIT license; MSRV `1.99` matches `laravel-rust 0.4.0` and is already satisfied by `rustc 1.100.0`).

---

## 6. Verified Reference URLs (`2026-12-19`)

### Stripe
- Docs index: https://docs.stripe.com/llms.txt
- Webhooks & signatures: https://docs.stripe.com/webhooks · https://docs.stripe.com/webhooks/signatures.md
- Pix payments (TTL, BRL, US/BR settlement, `tax_id`, 90-day refunds): https://docs.stripe.com/payments/pix · https://docs.stripe.com/payments/pix.md
- Pix Automático (mandates, 3-day pre-debit notification): https://docs.stripe.com/payments/pix/pix-automatico · https://docs.stripe.com/payments/pix/pix-automatico.md
- Billing subscriptions: https://docs.stripe.com/billing/subscriptions/overview
- Customer tax IDs (`br_cpf`, `br_cnpj`): https://docs.stripe.com/billing/customer/tax-ids
- Currencies & zero-decimal units: https://docs.stripe.com/currencies
- Rate limits: https://docs.stripe.com/rate-limits
- Stripe CLI: https://docs.stripe.com/stripe-cli

### Polar.sh
- Docs index & OpenAPI specs (`2026-04`, `2026-10`, `2027-01`): https://polar.sh/docs/llms.txt
- Webhook endpoints & CLI: https://polar.sh/docs/integrate/webhooks/endpoints.md · https://polar.sh/docs/integrate/cli/introduction.md · https://polar.sh/docs/integrate/cli/reference.md
- Webhook delivery, `2026-09-08` secret migration, retries & auto-disable: https://polar.sh/docs/integrate/webhooks/delivery.md
- Sandbox environment: https://polar.sh/docs/integrate/sandbox
- Supported payout countries (confirming Brazil absent): https://polar.sh/docs/merchant-of-record/supported-countries.md
- Pricing & MoR fees: https://polar.sh/docs/merchant-of-record/fees
- Usage-based billing: https://polar.sh/docs/features/usage-based-billing/introduction
- Standard Webhooks specification: https://www.standardwebhooks.com/

### AbacatePay (API v2)
- Docs index & API v2 conventions (rate limits, auth scopes, BRL centavos): https://docs.abacatepay.com/llms.txt
- Webhooks delivery, retry schedule & idempotency (`id` reuse caveat): https://docs.abacatepay.com/pages/notificacoes/webhooks.md
- Webhook security (`X-Webhook-Secret` + global-key HMAC-SHA256 `X-Webhook-Signature`): https://docs.abacatepay.com/pages/notificacoes/seguranca.md
- Modo Teste (sandbox, no KYC): https://docs.abacatepay.com/pages/comecar/modo-teste.md
- Assinaturas (recurring billing): https://docs.abacatepay.com/pages/cobrar/assinaturas.md
- Pix Automático (1 h QR, no trial/coupon/retryPolicy): https://docs.abacatepay.com/pages/cobrar/pix-automatico.md
- Transparent Checkout create: https://docs.abacatepay.com/pages/transparents/create

### Woovi (OpenPix)
- Docs index & OpenAPI reference (`https://api.woovi.com/api/openapi.json`): https://developers.woovi.com/llms.txt
- Getting started API: https://developers.woovi.com/en/docs/apis/getting-started-api
- Webhook signature validation (`x-webhook-signature` RSA-SHA256): https://developers.woovi.com/docs/webhook/seguranca/webhook-signature-validation
- Webhook public keys endpoint (`GET /api/v1/webhook/public-keys`): https://developers.woovi.com/docs/webhook/seguranca/webhook-public-keys
- Deprecated HMAC-SHA1 (`X-OpenPix-Signature`): https://developers.woovi.com/docs/webhook/seguranca/webhook-hmac
- Webhook retry policy (8 attempts, `10 * 2^attempt` s): https://developers.woovi.com/docs/webhook/webhook-retry
- Pix Automático API routes (`POST/GET/PUT /api/v1/subscriptions`): https://developers.woovi.com/docs/pix-automatic/pix-api-routes
- Platform webhook API: https://developers.woovi.com/docs/webhook/platform/webhook-platform-api
- Plans & fees (canonical source; not estimated here): https://woovi.com/planos-e-precos/

### Rust Ecosystem (`crates.io` JSON API, verified `2026-12-19`)
- `laravel-cashier` `0.6.0` (MIT, updated `2026-12-17`, MSRV `1.99`, 184 downloads): https://crates.io/api/v1/crates/laravel-cashier · https://github.com/rivervo/laravel-cashier
- `async-stripe` `0.41.0` (newest prerelease `1.0.0-rc.10`, updated `2026-10-26`, 6.34M downloads): https://crates.io/api/v1/crates/async-stripe · https://github.com/arlyon/async-stripe
- `polar-sh` `0.1.2` (Apache-2.0, updated `2026-06-30`, 46 downloads): https://crates.io/api/v1/crates/polar-sh · https://github.com/franzos/polar-rs
- `abacatepay-rust-sdk` `0.1.12` (MIT, updated `2025-05-25`, 6,325 downloads): https://crates.io/api/v1/crates/abacatepay-rust-sdk · https://github.com/m1guer/abacatepay-rust-sdk
- `standardwebhooks` `1.4.2` (MIT, updated `2026-12-04`, 403k downloads): https://crates.io/api/v1/crates/standardwebhooks · https://github.com/standard-webhooks/standard-webhooks
- `woovi` / `openpix` / `abacatepay`: **404 Not Found** on `crates.io` as of `2026-12-19`.

### Flagged Items Needing Runtime / Manual Check
1. **AbacatePay v2:** exact `expiresIn` min/max bounds for Pix QR; mid-cycle quantity proration behavior; whether any official AbacatePay CLI exists (none found in `docs.abacatepay.com/llms.txt`; payment simulation route is confirmed as `POST /v2/transparents/simulate-payment`, scope `TRANSPARENT:CREATE`, test mode only); card metered/usage billing details.
2. **Woovi:** exact behavior on HTTP `400` webhook responses ("acima de 400" vs `>= 400`); exact `PIX_AUTOMATIC_*` vs `OPENPIX:SUBSCRIPTION_*` webhook event names and universal deduplication event ID in `api.woovi-sandbox.com`; whether Woovi offers any official local webhook CLI tunnel; exact mid-cycle subscription cancellation rules; whether chosen Rust crypto library accepts Woovi's 1024-bit RSA key.
3. **Stripe:** exact `laravel-cashier 0.6.0` Pix / Pix Automático coverage, `icu_experimental` default-feature weight, and `cashier_*` migration ownership (MSRV `1.99` matches `laravel-rust 0.4.0`'s own floor and is satisfied by `rustc 1.100.0` — not a constraint); Billing Credit Grants exact scope.
4. **Polar.sh:** exact `2026-10` vs `2027-01` OpenAPI endpoint diffs before implementing the Phase 2 `reqwest` adapter.
