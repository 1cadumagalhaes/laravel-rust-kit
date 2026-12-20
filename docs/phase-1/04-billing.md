# Phase 1 — Billing Module Reference & Handoff (Wave 1.2)

Source of truth: `Cargo.toml`, `crates/kit-billing/**`, `crates/kit-billing-stripe/**`, and
`crates/kit-billing-abacatepay/**` on branch `phase1/billing`. Every symbol, table, column,
constraint, capability flag, and DTO below is verified directly against the workspace source.

This document is the technical reference for Wave 1.2 (`P1-Billing`) and the handoff contract
for Wave 1.3 (`P1-Integrate`) and Phase 2 provider expansion.

---

## 1. Overview & Crate Layout

Wave 1.2 ships three workspace crates on top of `kit-core` with **zero edits to `kit-core`**:

| Crate | Path | Default Features | Role |
|---|---|---|---|
| `kit-billing` | `crates/kit-billing` | `default = ["postgres"]` (`postgres = ["kit-core/postgres", "laravel-rust/database-postgres"]`) | Provider-independent billing domain: `BillingServiceProvider`, `BillingConfig`, embedded PostgreSQL 17 migrations & RLS, `BillingPiiCipher` & `scrub_webhook_payload`, `BillingProviderRegistry`, `PostgresEntitlementChecker`, `BillingAuditHook`, `BillingPrivacyHook`, `BillingService`, and `ts-rs` DTO exports. |
| `kit-billing-stripe` | `crates/kit-billing-stripe` | DB-free (`kit-core = { workspace = true, default-features = false }`) | Thin, typed, pure-Rust Stripe adapter implementing `kit_core::billing::BillingProvider` over `reqwest` + `rustls` with pinned `Stripe-Version: 2026-08-26.dahlia`. |
| `kit-billing-abacatepay` | `crates/kit-billing-abacatepay` | DB-free (`kit-core = { workspace = true, default-features = false }`) | Thin, typed, pure-Rust AbacatePay API v2 adapter implementing `kit_core::billing::BillingProvider` over `reqwest` + `rustls` (BRL centavos only, dual-layer webhook verification). |

Key workspace and dependency invariants:

- Root `Cargo.toml` members: `crates/kit-core`, `crates/kit-mail-smtp`, `crates/kit-billing`, `crates/kit-billing-stripe`, `crates/kit-billing-abacatepay` (`edition = "2024"`, `rust-version = "1.99"`, `resolver = "3"`, `license = "MIT"`, `publish = false`).
- All three billing crates opt into `[lints] workspace = true`.
- `crates/kit-billing/build.rs` emits `println!("cargo:rerun-if-changed=database/migrations");` so `laravel::db::migrations!(pub fn migrations = "database/migrations")` rebuilds when migration files are added or removed.
- **Pure-Rust HTTP/TLS & crypto stack:**
  - `kit-billing-stripe` and `kit-billing-abacatepay`: `reqwest = { version = "0.13", default-features = false, features = ["rustls", "json"] }`, `hmac = "0.13"`, `percent-encoding = "2.3"`, `subtle = "2.6"` (plus `base64 = "0.23"` in `kit-billing-abacatepay`). Sharing `rustls` + `aws-lc-rs` with the workspace crypto stack (per `Cargo.toml`).
  - `kit-billing`: `aes-gcm = { version = "0.11", default-features = false, features = ["aes", "alloc"] }`, `base64 = "0.23"`, `getrandom = "0.4"`, `hmac = "0.13"`.
- **Forbidden dependencies absent:** zero `laravel-cashier`, `abacatepay-rust-sdk`, `icu_experimental`, `printpdf`, `native-tls`, or `openssl-sys` in the dependency graph (see §9).

---

## 2. `BillingServiceProvider` Registration Contract

Defined in `crates/kit-billing/src/provider.rs` and re-exported from `kit_billing`.

### 2.1 Constants & `BillingConfig`

- `MODULE_ID: &str = "billing"`
- `PERMISSION_READ: &str = "billing.read"`
- `PERMISSION_MANAGE: &str = "billing.manage"`
- `DEFAULT_GRACE_PERIOD_SECS: u64 = 7 * 86_400` (`604_800` s — 7 days, covering Pix Automático pre-debit/retry windows)
- `DEFAULT_ROUTE_PREFIX: &str = "/billing"`

`BillingConfig` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`):

| Field | Type | Default | Purpose |
|---|---|---|---|
| `default_environment` | `BillingEnvironment` | `BillingEnvironment::Sandbox` | Default billing environment (`sandbox` or `live`). |
| `merchant_country` | `CountryCode` | `CountryCode::BR` | Merchant ISO-3166-1 alpha-2 country code for `tax_id_policy_for`. |
| `grace_period_secs` | `u64` | `604_800` (`7 * 86_400`) | Grace period for `PastDue` subscriptions before revoking entitlements. |
| `route_prefix` | `String` | `"/billing"` | Route prefix for billing Inertia pages and navigation link. |

### 2.2 `ServiceProvider` Lifecycle Hooks

`pub struct BillingServiceProvider;` (`Debug, Clone, Copy, Default`):

- **`providers(&self, providers: &mut Providers)`:** calls `providers.add(KitCoreServiceProvider)`. `Providers::expand` deduplicates by `TypeId`, so registering both `BillingServiceProvider` and `KitCoreServiceProvider` boots `kit-core` exactly once per application (`KitCoreBootState::count() == 1`).
- **`config(&self, config: &mut Config, _env: &Env)`:** sets `BillingConfig::default()`.
- **`register(&self, app: &mut Registrar)`:** reads `app.config().section::<BillingConfig>().clone()` and registers:
  - **Migrations** (`#[cfg(feature = "postgres")]`): `app.migrations().add(migrations())`.
  - **Module descriptor:** `ModuleDescriptor::new("billing", env!("CARGO_PKG_VERSION"), [])`.
  - **Permissions:**
    - `PermissionDef::new("billing.read", "billing", "View billing plans, subscriptions, payments, and entitlements")`
    - `PermissionDef::new("billing.manage", "billing", "Manage billing subscriptions, checkout, refunds, and entitlements")`
  - **Navigation item:** `NavItemDto::new("billing", "billing", "Billing", route_prefix, "credit-card", Some("billing.read"), 40)`. Hidden from anonymous actors and actors without `billing.read`.
  - **Page contract:** `PageContractDef::new("Billing/Overview", "BillingOverviewPageProps", "billing")` (`BillingOverviewPageProps::COMPONENT`).
  - **Audit hook:** `Arc::new(BillingAuditHook::new())` (name `"billing"`; in-memory `Arc<Mutex<Vec<AuditEvent>>>` with `recorded() -> Vec<AuditEvent>`).
  - **Privacy hook:** `Arc::new(BillingPrivacyHook::new())` (module id `"billing"`; GDPR/LGPD hook described in §4).
  - **Provider registry:** `BillingProviderRegistry::new()` (`BTreeMap<(u8, u8), Arc<dyn BillingProvider>>` keyed by `(BillingProviderId, BillingEnvironment)` so sandbox and live adapters for multiple providers coexist; `Debug` prints only `("stripe", "sandbox")`-style tuples; exposes `register`, `get`, `all`, and `capability_dtos(merchant_country)`).
  - **Config instance:** the resolved `BillingConfig`.
  - **Entitlement checker** (`#[cfg(feature = "postgres")]`): `PostgresEntitlementChecker::new()`.

### 2.3 Control-Plane Separation (`PostgresEntitlementChecker`)

`PostgresEntitlementChecker` (`crates/kit-billing/src/entitlements.rs`) implements `kit_core::controls::EntitlementChecker` strictly against `account_entitlements` inside `with_tenant_tx`. It is **completely independent** from:

- `Authorizer` / RBAC (`billing.read`, `billing.manage` gate UI/actions, never paid features);
- `ReleaseGate` (feature rollout flags);
- `ExperimentAssigner` (A/B tests).

Active entitlement rule (matching `kit_core::billing::EntitlementGrant::is_active_at`):
`revoked_at IS NULL AND granted_at <= now AND (expires_at IS NULL OR expires_at > now)`.

---

## 3. PostgreSQL 17 Schema & RLS Inventory

Embedded migrations live in `crates/kit-billing/database/migrations/`:

1. `2026_12_19_000001_create_billing_tables.rs` — 7 tables, indexes, and constraints.
2. `2026_12_19_000002_create_billing_rls.rs` — RLS enable/force + policies, `billing_resolve_account_id`, and conditional `app_user` grants.

Shared domain invariants:

- Every table uses a `UUID PRIMARY KEY` populated with **UUIDv7** (`Uuid::now_v7()`).
- Canonical provider slug `CHECK`: `provider IN ('stripe', 'polar', 'abacate_pay', 'woovi')` (note **`'abacate_pay'`** with underscore).
- Environment `CHECK`: `environment IN ('sandbox', 'live')`.
- Interval `CHECK`: `interval IN ('one_time', 'weekly', 'monthly', 'quarterly', 'semiannually', 'annually')`.
- Payment method `CHECK`: `payment_method_kind IN ('card', 'pix_automatico', 'pix_manual', 'boleto', 'other')`.
- Subscription status `CHECK`: `status IN ('incomplete', 'awaiting_mandate', 'trialing', 'active', 'past_due', 'paused', 'canceled', 'expired')`.
- Payment kind `CHECK`: `kind IN ('one_time', 'subscription_cycle', 'refund')`.
- Payment status `CHECK`: `status IN ('pending', 'processing', 'succeeded', 'failed', 'expired', 'refund_pending', 'refunded', 'partially_refunded', 'disputed')`.
- Webhook event status `CHECK`: `status IN ('pending', 'processed', 'ignored', 'failed')`.
- Entitlement source type `CHECK`: `source_type IN ('subscription', 'one_time_payment', 'manual_grant', 'free_tier')`.

### 3.1 Table Summary (7 Tables)

| Table | Scope | Key Columns & Notable Constraints | Indexes |
|---|---|---|---|
| `billing_plans` | Global catalog | `id` (UUIDv7 PK), `plan_key TEXT NOT NULL UNIQUE`, `name`, `description`, `features JSONB DEFAULT '[]'`, `is_free`, `active`, `sort_order INTEGER`, `metadata JSONB DEFAULT '{}'`, `created_at`, `updated_at`. | PK, unique `plan_key` |
| `billing_plan_prices` | Global catalog | `id` (UUIDv7 PK), `billing_plan_id` FK -> `billing_plans(id) ON DELETE CASCADE`, `provider`, `environment`, `provider_product_id`, `provider_price_id`, `interval`, `amount_minor BIGINT CHECK (amount_minor >= 0)`, `currency CHAR(3)`, `active`, `metadata JSONB`, `created_at`, `updated_at`; `UNIQUE (provider, environment, provider_price_id)`. | `billing_plan_prices_plan_idx (billing_plan_id)` |
| `billing_customers` | **Tenant (RLS)** | `id` (UUIDv7 PK), `account_id UUID NOT NULL`, `provider`, `environment`, `provider_customer_id`, `billing_email TEXT NOT NULL`, `payer_name_encrypted BYTEA`, `tax_id_type TEXT`, `tax_id_encrypted BYTEA`, `tax_id_hash TEXT`, `phone_encrypted BYTEA`, `billing_address_encrypted BYTEA`, `country CHAR(2)`, `provider_metadata JSONB DEFAULT '{}'`, `anonymized_at TIMESTAMPTZ`, `created_at`, `updated_at`; `UNIQUE (provider, environment, provider_customer_id)`, `UNIQUE (account_id, provider, environment)`. | PK, both uniques |
| `billing_subscriptions` | **Tenant (RLS)** | `id` (UUIDv7 PK), `account_id UUID NOT NULL`, `billing_customer_id` FK -> `billing_customers(id) ON DELETE RESTRICT`, `provider`, `environment`, `provider_subscription_id`, `plan_key`, `provider_price_id`, `status`, `payment_method_kind`, `interval`, `amount_minor BIGINT CHECK (amount_minor >= 0)`, `currency CHAR(3)`, `trial_ends_at`, `current_period_start`, `current_period_end`, `cancel_at_period_end BOOLEAN`, `canceled_at`, `provider_updated_at`, `raw_status`, `created_at`, `updated_at`; `UNIQUE (provider, environment, provider_subscription_id)`. | `billing_subscriptions_account_status_idx (account_id, status)` |
| `billing_payments` | **Tenant (RLS)** | `id` (UUIDv7 PK), `account_id UUID NOT NULL`, `billing_customer_id` FK -> `billing_customers(id) ON DELETE RESTRICT`, `billing_subscription_id` FK -> `billing_subscriptions(id) ON DELETE SET NULL`, `refund_of_payment_id` FK -> `billing_payments(id) ON DELETE RESTRICT`, `provider`, `environment`, `provider_payment_id`, `correlation_id TEXT`, `plan_key TEXT`, `kind`, `status`, `amount_minor BIGINT CHECK (amount_minor >= 0)`, `refunded_minor BIGINT NOT NULL DEFAULT 0`, `currency CHAR(3)`, `paid_at`, `expires_at`, `provider_updated_at`, `raw_status`, `created_at`, `updated_at`; `UNIQUE (provider, environment, provider_payment_id)`; **refund bounds** `CHECK (refunded_minor >= 0 AND refunded_minor <= amount_minor)`; **orphan refund guard** `CHECK (kind <> 'refund' OR refund_of_payment_id IS NOT NULL)`. | Partial unique `billing_payments_correlation_unique` on `(provider, environment, correlation_id) WHERE correlation_id IS NOT NULL`; `billing_payments_account_status_idx (account_id, status)` |
| `billing_webhook_events` | Ingestion log (nullable `account_id`) | `id` (UUIDv7 PK), `account_id UUID`, `provider`, `environment`, `provider_event_id TEXT` (nullable, **audit-only**), `dedup_key TEXT NOT NULL`, `payload_hash TEXT NOT NULL`, `event_type`, `entity_external_id`, `entity_status`, `event_occurred_at`, `payload JSONB NOT NULL DEFAULT '{}'`, `received_at`, `processed_at`, `status` (default `'pending'`), `error`, `attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0)`; **`UNIQUE (provider, environment, dedup_key)`**. | `billing_webhook_events_status_received_idx (status, received_at)` |
| `account_entitlements` | **Tenant (RLS)** | `id` (UUIDv7 PK), `account_id UUID NOT NULL`, `feature_key TEXT NOT NULL`, `source_type`, `source_id UUID`, `granted_at TIMESTAMPTZ NOT NULL DEFAULT now()`, `expires_at`, `revoked_at`, `metadata JSONB NOT NULL DEFAULT '{}'`; **`UNIQUE NULLS NOT DISTINCT (account_id, feature_key, source_type, source_id)`** (prevents duplicate `free_tier` / `manual_grant` rows with `source_id IS NULL`). | `account_entitlements_account_feature_idx (account_id, feature_key)` |

> **Schema note on `accounts(id)`:** `account_id` columns do not yet carry a foreign key to `accounts(id)` because `kit-tenancy` lives on a separate Wave 1.2 branch. Wave 1.3 adds those FKs once both branches integrate (see §8).

### 3.2 Fail-Closed RLS Policies & `billing_resolve_account_id`

Migration `000002` runs both `ALTER TABLE ... ENABLE ROW LEVEL SECURITY` and `ALTER TABLE ... FORCE ROW LEVEL SECURITY` on all **4 tenant-scoped tables** (`billing_customers`, `billing_subscriptions`, `billing_payments`, `account_entitlements`), installing:

```sql
CREATE POLICY tenant_isolation ON <table>
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
```

When `app.current_account_id` is unset or empty, `NULLIF(..., '')::uuid` evaluates to `NULL`, so reads return zero rows and writes fail closed.

Because webhooks arrive without a tenant session GUC, migration `000002` creates one narrow `SECURITY DEFINER` resolver:

- Signature: `billing_resolve_account_id(p_provider TEXT, p_environment TEXT, p_customer_id TEXT, p_subscription_id TEXT, p_payment_id TEXT) RETURNS UUID`
- Attributes: `LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path = pg_catalog, public`
- Resolution: looks up each non-null identifier independently into `v_pay_acct` (`public.billing_payments`), `v_sub_acct` (`public.billing_subscriptions`), and `v_cus_acct` (`public.billing_customers`) by `(provider, environment, external_id)`.
- Conflict detection (fail closed): if any two non-null resolved `account_id`s differ, it raises `RAISE EXCEPTION 'billing_cross_tenant_conflict' USING ERRCODE = 'P0001'`; `BillingService::resolve_and_verify_account` catches that error and returns `BillingServiceError::CrossTenantMismatch { .. }` with zero tenant mutation.
- Otherwise returns `COALESCE(v_pay_acct, v_sub_acct, v_cus_acct)`.
- Hardening: `REVOKE ALL ON FUNCTION billing_resolve_account_id(TEXT, TEXT, TEXT, TEXT, TEXT) FROM PUBLIC`.

### 3.3 Role Separation

- **`migrator_admin`** (`NOSUPERUSER BYPASSRLS`, schema owner in tests): runs DDL migrations (`migrate --database admin --force`).
- **`app_user`** (`NOSUPERUSER NOBYPASSRLS NOINHERIT`): runtime application role. When the role exists, migration `000002` conditionally grants `SELECT, INSERT, UPDATE, DELETE` on all 7 billing tables and `EXECUTE` on `billing_resolve_account_id(...)` to `app_user`. `app_user` cannot bypass RLS on any of the 4 tenant-scoped tables.

---

## 4. PII Encryption at Rest & LGPD/GDPR `PrivacyHook`

### 4.1 `BillingPiiCipher` (`crates/kit-billing/src/crypto.rs`)

Envelope encryption for `billing_customers` PII columns (`payer_name_encrypted`, `tax_id_encrypted`, `phone_encrypted`, `billing_address_encrypted`):

- Algorithm: **AES-256-GCM** via `aes-gcm 0.11` (`default-features = false, features = ["aes", "alloc"]`).
- Nonce: fresh 96-bit (12-byte) random nonce per encryption via `getrandom::fill` (`getrandom 0.4`).
- Wire format: `b"v1:" + key_id + b":" + nonce[12] + ciphertext_with_tag` (16-byte tag).
- **AAD binding:** the header bytes `b"v1:" + key_id + b":"` are passed as AEAD associated data, so tampering with the envelope version or `key_id` fails decryption with `CryptoError::DecryptionFailed`.
- Key ID rules: non-empty and must not contain `:` (`CryptoError::InvalidKeyId`).
- Constructors & rotation:
  - `BillingPiiCipher::new(active_key_id, active_key: [u8; 32], hash_key: [u8; 32])` — rejects key reuse (`active_key == hash_key`) with `CryptoError::KeyReuse`.
  - `BillingPiiCipher::from_base64_key(active_key_id, active_key_b64, hash_key_b64)` (standard base64, strictly 32 decoded bytes per key; delegates to `new`, so key reuse is also rejected)
  - `.with_previous_key(key_id, key: [u8; 32])` registers prior keys so pre-rotation envelopes remain decryptable while new encryptions use `active_key_id`.
- Deterministic tax ID lookup hash: `hash_tax_id(&self, tax_id: &str) -> String` keeps only ASCII alphanumeric characters, uppercases ASCII, and returns lowercase-hex **HMAC-SHA256** (64 hex chars) keyed by `hash_key`. Punctuation/case differences (e.g. `123.456.789-09` vs `12345678909`) produce the same digest.
- Note: `billing_customers.billing_email` is stored as `TEXT NOT NULL` (not AEAD-encrypted) for operational email lookup/contact and is wiped to `'anonymized@redacted.invalid'` on anonymize/delete.

### 4.2 `scrub_webhook_payload`

Before persisting `billing_webhook_events.payload`, `BillingService::ingest_webhook` passes parsed JSON through `scrub_webhook_payload(&Value) -> Value`, which recursively traverses objects and arrays, normalizes every key to lowercase ASCII alphanumerics (so `customer_email`, `customerEmail`, `tax_id`, `taxId`, `zip_code`, `billing_details` all collapse onto their normalized forms), and replaces values of the following **28 normalized keys** with `"[redacted]"`:

`email`, `customeremail`, `receiptemail`, `payeremail`, `phone`, `phonenumber`, `cellphone`, `cpf`, `cnpj`, `taxid`, `taxidvalue`, `taxids`, `address`, `billingaddress`, `shipping`, `zip`, `zipcode`, `postalcode`, `billingdetails`, `card`, `clientsecret`, `brcodebase64`, `name`, `customername`, `fullname`, `payername`, `document`, `secret`.

IDs, statuses, event types, amounts, currencies, timestamps, and non-sensitive metadata keys (such as `id`, `account_id`, `plan_key`, `correlation_id`, `provider`, `environment`) remain intact for audit and debugging.

### 4.3 Redacted `Debug` Implementations

| Type | Crate | Behavior |
|---|---|---|
| `BillingPiiCipher` | `kit-billing` | Prints `active_key_id` and `previous_key_ids`; prints `"[redacted]"` for `active_key` and `hash_key`. |
| `PayerMetadataFormDto` | `kit-billing` | Redacts `email` (empty stays `""`), `name`, `tax_id`, `phone`, `zip_code` (`Some("[redacted]")` or `None`); preserves `tax_id_type` and `country`. |
| `UpsertCustomerInput` | `kit-billing` | Prints `account_id`, `provider`, `environment`, and `provider_customer_id`; `payer` uses `PayerMetadata`'s redacted `Debug`; redacts `billing_address` (`Some("[redacted]")` or `None`) and replaces `provider_metadata` with `"[redacted]"`. |
| `StripeConfig` | `kit-billing-stripe` | Redacts non-empty `api_key` and `webhook_secret` as `"[redacted]"` (empty stays `""`). |
| `StripeBillingProvider` | `kit-billing-stripe` | Same redaction as `StripeConfig`; also redacts secrets from HTTP error strings. |
| `AbacatePayConfig` | `kit-billing-abacatepay` | Redacts non-empty `api_key`, `webhook_secret`, `webhook_public_key` as `"[redacted]"` (empty stays `""`). |
| `AbacateCustomerInput` | `kit-billing-abacatepay` | Redacts `email` (empty stays `""`), `name`, `tax_id`, `cellphone`, `zip_code` (`Some("[redacted]")` or `None`). |

### 4.4 `BillingPrivacyHook` (`crates/kit-billing/src/hooks.rs`)

Implements `kit_core::extensions::PrivacyHook` (`module_id = "billing"`). When `subject.account_id` is `None`, `export` returns empty arrays and `delete`/`anonymize` return `records_affected: 0`.

- **`export(subject)`:** runs inside `with_tenant_tx` and returns a `PrivacyExportBundle` with `customers`, `subscriptions`, `payments`, and `entitlements`. For `customers`, it emits only non-encrypted metadata (`provider`, `environment`, `providerCustomerId`, `billingEmail`, `taxIdType`, `country`, `anonymizedAt`) plus boolean presence flags (`hasPayerName`, `hasTaxId`, `hasPhone`, `hasBillingAddress`) — **never raw ciphertext or decrypted PII**.
- **`anonymize(subject)` & `delete(subject)`:** both call `anonymize_account_pii` inside `with_tenant_tx`:
  - Updates `billing_customers`: sets `billing_email = 'anonymized@redacted.invalid'`, NULLs `payer_name_encrypted`, `tax_id_type`, `tax_id_encrypted`, `tax_id_hash`, `phone_encrypted`, `billing_address_encrypted`, resets `provider_metadata = '{}'::jsonb`, sets `anonymized_at = COALESCE(anonymized_at, now())`, `updated_at = now()`.
  - Before wiping `billing_customers`, clears `billing_webhook_events.payload = '{}'::jsonb` where `payload <> '{}'::jsonb` AND (`account_id = {account_uuid}` OR (`account_id IS NULL` AND `entity_external_id` matches any `provider_customer_id`, `provider_subscription_id`, or `provider_payment_id` owned by `{account_uuid}`)), so un-attributed webhook rows linked to the account are scrubbed too.
  - **Preserves** `billing_payments`, `billing_subscriptions`, and `account_entitlements` rows and returns `retained_reason: Some("financial ledger rows preserved for fiscal retention")`.

---

## 5. Multi-Provider Capability Matrix & Adapter Comparison

### 5.1 Architecture & Transport Comparison

| Aspect | `StripeBillingProvider` (`kit-billing-stripe`) | `AbacatePayBillingProvider` (`kit-billing-abacatepay`) |
|---|---|---|
| Canonical `BillingProviderId` | `BillingProviderId::Stripe` (`"stripe"`) | `BillingProviderId::AbacatePay` (`"abacate_pay"`) |
| Default API base URL | `https://api.stripe.com` | `https://api.abacatepay.com/v2` |
| API versioning / envelope | Pinned header `Stripe-Version: 2026-08-26.dahlia` (`PINNED_STRIPE_VERSION`) | API v2 envelope `{ data, success, error }`; checks `success` & `error` even on HTTP 200 |
| Request encoding | Deterministic `application/x-www-form-urlencoded` via `flatten_form_pairs` / `encode_form_body` (`BTreeMap`, rejects floats & `null`); RFC 3986 path-segment encoding (`encode_path_segment_checked`) | Typed camelCase JSON bodies; percent-encoded query IDs |
| HTTP client redirects | Explicitly disabled (`reqwest::redirect::Policy::none()`) | Explicitly disabled (`reqwest::redirect::Policy::none()`) |
| Config validation | `api_base_url` parsed with `reqwest::Url::parse` (must be `http`/`https` with host) | `api_base_url` validated (`http`/`https` with host) before building the client |
| Currency & money bounds | Multi-currency ISO-4217; Pix requires `BRL`; rejects amounts outside `0..=9_007_199_254_740_991` | **BRL centavos only**; rejects non-BRL and amounts outside `0..=9_007_199_254_740_991` before HTTP |
| Checkout endpoints | `POST /v1/checkout/sessions` (`mode=payment\|subscription`; `Idempotency-Key` from `correlation_id` or UUIDv7; inline `price_data` for subscriptions carries `recurring[interval]`/`interval_count`; manual Pix sets `expires_after_seconds=14400`; US merchant + Pix directly requires explicit `tax_id` in `create_checkout`) | Hosted one-time: `POST /checkouts/create`; transparent Pix (`metadata["checkout_mode"]=="transparent"`): `POST /transparents/create`; recurring: `POST /subscriptions/create` |
| Cancellation | `DELETE /v1/subscriptions/{id}` (immediate) or `POST /v1/subscriptions/{id}` (`cancel_at_period_end=true`) | `POST /subscriptions/cancel` (immediate only; `at_period_end=true` returns `UnsupportedCapability`) |
| Refunds | `POST /v1/refunds` (full or partial; `cs_*` resolves `payment_intent` via `GET /v1/checkout/sessions/{id}` first and fails `InvalidRequest` if absent, `pi_*` -> `payment_intent`, `ch_*` -> `charge`, other prefixes rejected with `InvalidRequest`; `Idempotency-Key`) | Full only (`amount.is_some()` returns `UnsupportedCapability("partial_refunds")`); `POST /transparents/refund` (`pix_char_*`) or `POST /checkouts/refund`; refund statuses `PENDING`/`PROCESSING` -> `RefundPending`, unknown statuses fail closed as `BillingError::Provider` |
| Portal | `POST /v1/billing_portal/sessions` | `UnsupportedCapability("create_portal_session")` |
| Reconciliation endpoints | `cs_*` -> `GET /v1/checkout/sessions/{id}`, `pi_*` -> `GET /v1/payment_intents/{id}`, `ch_*` -> `GET /v1/charges/{id}`, unknown prefixes rejected with `InvalidRequest`; `GET /v1/subscriptions/{id}` (subscription parsing requires explicit currency, never defaults to BRL) | `GET /transparents/check?id=...` (`pix_char_*`) or `GET /checkouts/get?id=...`; `GET /subscriptions/get?id=...` |
| Webhook headers | `Stripe-Signature` (`t=...,v1=...`), default tolerance `300s` | `X-Webhook-Secret` + `X-Webhook-Signature` (no query-param fallback) |
| `tax_id_policy_for(country)` | `US => Required`, `BR => Optional`, other => `Prohibited` | Always `Required` (CPF 11 digits or CNPJ 14 digits; punctuation stripped, synthetic sandbox values accepted) |

### 5.2 Exact `ProviderCapabilities` Flags

All 20 fields of `kit_core::billing::ProviderCapabilities`:

| Capability Field | `StripeBillingProvider` | `AbacatePayBillingProvider` (default) | `AbacatePay` (`PixAutomatico` override) |
|---|---|---|---|
| `one_time_checkout` | `true` | `true` | `true` |
| `hosted_checkout` | `true` | `true` | `true` |
| `embedded_or_qr_checkout` | `true` | `true` | `true` |
| `recurring_card` | `true` | `true` | `true` |
| `pix_one_time` | `true` | `true` | `true` |
| `pix_automatico` | `true` | `true` | `true` |
| `pix_manual_rebilling` | `false` | `false` | `false` |
| `free_trials` | `true` | `true` | **`false`** |
| `coupons` | `true` | `true` | **`false`** |
| `seat_quantity_pricing` | `true` | `false` | `false` |
| `metered_usage_billing` | `true` | `false` | **`false`** |
| `prepaid_credits` | `false` | `false` | `false` |
| `customer_portal` | `true` | `false` | `false` |
| `partial_refunds` | `true` | `false` | `false` |
| `refunds_subscription_charges` | `true` | `false` | `false` |
| `cancel_at_period_end` | `true` | `false` | **`false`** |
| `mid_cycle_plan_change` | `true` | `false` | **`false`** |
| `is_merchant_of_record` | `false` | `false` | `false` |
| `pix_tax_id_policy` | `US`: `Required`, `BR`: `Optional`, other: `Prohibited` | `Required` | `Required` |
| `webhook_has_timestamp` | `true` | `false` | `false` |

> `StripeBillingProvider` inherits the default `capabilities_for_method` implementation from `kit-core` (returning `capabilities()` unchanged). `AbacatePayBillingProvider` overrides `capabilities_for_method(PaymentMethodKind::PixAutomatico)` to disable `free_trials`, `coupons`, `metered_usage_billing`, `mid_cycle_plan_change`, and `cancel_at_period_end`; `create_checkout` also rejects `trial_days > 0` for Pix Automático before issuing any HTTP call.

---

## 6. Fail-Closed Webhook Verification & Order-Tolerant Reconciliation Pipeline

### 6.1 Redirect Discipline

Browser redirects (`success_url`, `cancel_url`, `completionUrl`, `returnUrl`) are **never** payment evidence. `BillingService::create_checkout`:

1. Validates provider capabilities (`one_time_checkout`, `pix_one_time`/`pix_manual_rebilling`, `pix_automatico`, `recurring_card`, `free_trials`), Pix `tax_id_policy_for(merchant_country)`, and `0 <= amount.minor_units <= MAX_SAFE_MINOR_UNITS`.
2. **Server-authoritative catalog validation:** resolves an active `billing_plan_prices` row joined to an active `billing_plans` row matching `(provider, environment, provider_price_id)` (or `(plan_key, provider, environment, interval)` when `provider_price_id` is empty). Rejects missing rows or mismatches in `plan_key`, `interval`, `amount_minor`, or `currency` (`InvalidRequest`), rejects `amount_minor == 0` for non-free plans, and overwrites `req.plan_key` with the authoritative DB value.
3. Calls `provider.create_checkout(req)`.
4. For **one-time checkouts only**, looks up the `billing_customers` row for `(account_id, provider, environment)`; if none exists yet, inserts a placeholder customer row with `provider_customer_id = 'pending_customer:{account_id}:{provider}:{environment}'` and `billing_email` from `req.payer` (or `""`). Then inserts a `billing_payments` row with `kind = 'one_time'`, `status = 'pending'`, and `plan_key` (preserving existing `plan_key`/`correlation_id` on conflict).
5. Grants **zero** entitlements. Entitlements change only after verified webhook ingestion and canonical API reconciliation. When canonical reconciliation later sees a real `provider_customer_id`, an existing placeholder is replaced only if its stored id starts with `pending_customer:`.

### 6.2 Stripe Verification Order (`verify_stripe_webhook_at`)

Fail-closed, in strict order (`crates/kit-billing-stripe/src/webhook.rs`):

1. **Secret check:** empty or whitespace `secret` -> `WebhookError::MissingSecret`.
2. **Header parse:** requires exactly one UTF-8 `Stripe-Signature` header; splits comma-separated `k=v` pairs; rejects empty parts, unknown keys, non-digit or **duplicate `t=`**, and missing `v1=` -> `WebhookError::InvalidSignature`.
3. **Signature verification:** HMAC-SHA256 over `{t}.{raw_body}`, compared in **constant time** (`subtle::ConstantTimeEq`) across **every** `v1=` candidate without short-circuiting -> `WebhookError::InvalidSignature`.
4. **Timestamp tolerance:** `tolerance_secs <= 0` or `now_unix.abs_diff(t) > tolerance_secs` -> `WebhookError::ExpiredTimestamp` (non-positive tolerance fails closed instead of disabling verification).
5. **JSON parse:** decodes `id`, `type`, `created`, `livemode`, `data.object` (requires non-empty `data.object.id` and optional string `data.object.status`) -> `WebhookError::MalformedPayload`.
6. **Environment match:** `livemode == (expected_env == BillingEnvironment::Live)` -> `WebhookError::EnvironmentMismatch`.
7. **Output:** `BillingWebhookEvent` with `provider_event_id = Some(event.id)`, `event_occurred_at = Some(created)`, `dedup_key`, and `payload_hash`.

### 6.3 AbacatePay v2 Verification Order (`verify_webhook`)

Dual-layer, fail-closed, in strict order (`crates/kit-billing-abacatepay/src/webhook.rs`):

1. **Secrets check:** both `webhook_secret` and `webhook_public_key` must be non-empty/non-whitespace -> `WebhookError::MissingSecret`.
2. **Layer 1 — Origin proof (`X-Webhook-Secret`):** requires exactly one header via `headers.get_all(...)` (duplicate headers rejected with `WebhookError::InvalidSignature`; deliberately **no query-parameter fallback**); compares SHA-256 digests of expected and provided secrets in constant time (`subtle::ConstantTimeEq`) -> `WebhookError::InvalidSignature`.
3. **Layer 2 — Body integrity (`X-Webhook-Signature`):** requires exactly one header via `headers.get_all(...)` (duplicates rejected with `WebhookError::InvalidSignature`); base64-decodes signature and compares against HMAC-SHA256 over the exact `raw_body` keyed by `webhook_public_key` in constant time -> `WebhookError::InvalidSignature`.
4. **JSON parse:** decodes `{ id?, event, devMode, data }` (`event` non-empty, `data` must be a JSON object) -> `WebhookError::MalformedPayload`.
5. **Environment match:** `devMode == (expected_environment == BillingEnvironment::Sandbox)` -> `WebhookError::EnvironmentMismatch`.
6. **Entity & timestamp extraction:** checks `data.{billing,checkout,subscription,pixQrCode,transparent}.id` then `data.id`; extracts status from the matching container or `data.status`; extracts first valid RFC 3339 timestamp among `paidAt`, `createdAt`, `updatedAt` (container -> `data` -> root).
7. **Deduplication:** `BillingWebhookEvent::new` computes `dedup_key` over six length-prefixed canonical fields **excluding `provider_event_id`**, so AbacatePay manual dashboard redeliveries that emit a new `id` collide on `UNIQUE (provider, environment, dedup_key)` in `billing_webhook_events`.

### 6.4 Ingestion, Routing & Cross-Tenant Defense (`BillingService`)

- **`ingest_webhook`:** verifies signature against raw bytes, checks defense-in-depth that `event.provider == provider_id && event.environment == environment` (`InvalidRequest` otherwise), parses JSON only after verification passes, scrubs PII via `scrub_webhook_payload`, and inserts with `ON CONFLICT (provider, environment, dedup_key) DO NOTHING RETURNING id`. Duplicates return `IngestWebhookOutcome { event_id: None, duplicate: true, event }`.
- **`reconcile_webhook_event`:** increments `attempts`, skips rows already `processed` or `ignored`, marks rows without `entity_external_id` as `ignored`, routes lowercased `event_type` containing `"subscription"` to `reconcile_subscription_by_id` and `"payment"|"charge"|"checkout"|"invoice"|"refund"|"order"` to `reconcile_payment_by_id` (all others `ignored`). On error, marks the event `failed` with `error = err.to_string()` and **performs zero tenant mutation**.
- **Canonical provider/environment checks:** `reconcile_payment_by_id` and `reconcile_subscription_by_id` reject a canonical object whose `provider`/`environment` differs from the requested pair with `BillingServiceError::InvalidRequest` before any lookup or mutation.
- **`resolve_and_verify_account`:** calls `billing_resolve_account_id(...)` and cross-checks against the canonical object's `account_id`:
  - Resolver raises `billing_cross_tenant_conflict` (two non-null identifier lookups disagree) -> **`BillingServiceError::CrossTenantMismatch`** (fails closed, zero mutation).
  - `Some(resolved) != Some(canonical)` -> **`BillingServiceError::CrossTenantMismatch`** (fails closed, zero mutation).
  - `Some(resolved)` -> uses `resolved`.
  - `None, Some(canonical)` -> uses `canonical` (first-time attribution).
  - `None, None` -> `BillingServiceError::UnattributableEvent`.

### 6.5 Monotonic Reconciliation Inside `with_tenant_tx` + `FOR UPDATE`

Every state mutation locks the existing row with `SELECT ... FOR UPDATE` inside `with_tenant_tx(account_id, ...)`:

- **Subscriptions (`should_apply_subscription_update`):**
  - Terminal statuses (`Canceled`, `Expired`) **never resurrect** to a non-terminal status.
  - Both timestamps present -> apply iff `incoming.provider_updated_at >= existing.provider_updated_at`.
  - Untimestamped incoming never overwrites a timestamped row.
  - Timestamped incoming advances an untimestamped row (unless resurrecting terminal).
  - Neither timestamped -> apply iff `subscription_status_rank(incoming) >= subscription_status_rank(existing)` (`Incomplete=10 < AwaitingMandate=20 < Trialing=30 < Active=40 < PastDue=50 < Paused=60 < Canceled=70 < Expired=80`).
- **Payments (`should_apply_payment_update`):**
  - `Disputed` never transitions to any other status.
  - `Refunded` transitions only to `Refunded` or `Disputed`.
  - `PartiallyRefunded` / `RefundPending` never regress to `Pending`, `Processing`, `Failed`, `Expired`, or `Succeeded`.
  - `Succeeded` never regresses to `Pending`, `Processing`, `Failed`, or `Expired`.
  - Timestamp / rank fallback follows the same rules (`Pending=10 < Processing=20 < Failed|Expired=30 < Succeeded=40 < RefundPending=50 < PartiallyRefunded=60 < Refunded=70 < Disputed=80`).
- **Refund monotonicity, reservation ceiling & TOCTOU safety:**
  - `merged_refunded_minor(existing, incoming, amount_minor)` computes `existing.max(incoming).clamp(0, amount_minor.max(0))`.
  - `refund_payment` `tx1` locks the parent payment row with `FOR UPDATE`, rejects refunding a `kind = 'refund'` row, enforces `refunds_subscription_charges`, rejects `payment_status == Disputed` with `BillingServiceError::InvalidRequest("cannot refund a disputed payment")`, and enforces currency equality.
  - When `!caps.partial_refunds` and `req.amount` is `Some(m)`: an explicit full amount (`m.minor_units == row.amount_minor` and matching currency) is normalized to `req.amount = None` before calling the provider; a smaller amount is rejected with `BillingError::UnsupportedCapability("partial_refunds")`.
  - Remaining capacity is computed as `max(row.refunded_minor, SUM(child refund rows WHERE kind = 'refund' AND status NOT IN ('failed', 'expired')))`; `requested <= 0 || requested > remaining` rejects with `BillingServiceError::RefundExceedsRemaining`. Before releasing the lock, `tx1` inserts a reservation child row (`id = reservation_id`, `kind = 'refund'`, `refund_of_payment_id = parent_id`, `provider_payment_id = 'pending_refund:{reservation_id}'`, `status = 'refund_pending'`, `amount_minor = requested`, `correlation_id = idempotency_key`), where `idempotency_key` is `.trim()`med caller `req.idempotency_key` (when non-empty) or deterministic `refund:{reservation_id}`; that key is passed to `provider.refund_payment`.
  - If `provider.refund_payment` fails with a definitive client/capability error (`InvalidRequest`, `NotFound`, `UnsupportedCapability`, or `Provider { status: Some(400..=499) }` excluding HTTP `408`), a cleanup transaction marks the reservation row `status = 'failed'` and clears `correlation_id = NULL` (releasing capacity and allowing safe retry with the same caller key); any cleanup DB error is logged via `tracing::warn!`.
  - In `tx2`, the parent row is re-locked `FOR UPDATE`; a provider refund amount `<= 0` or `> requested_minor` is rejected (never silently clamped). The reservation row is promoted to the provider refund result (`provider_payment_id = refund.provider_refund_id`, final status, actual `amount_minor`, `raw_status`). `settled_sum` sums only `status IN ('refunded', 'partially_refunded')` for `merged_refunded_minor` while `has_pending` checks `EXISTS (... status = 'refund_pending')`; parent status (`Refunded` / `PartiallyRefunded` / `RefundPending`) is applied through `should_apply_payment_update` (so `Disputed` is never overwritten), and `one_time_payment` entitlements are revoked only when `new_parent_status` is `Refunded` or `Disputed` (never prematurely while `RefundPending`).
- **Pix Automático `processing` & `PastDue` grace:**
  - Only `PaymentKind::OneTime` payments directly grant/revoke entitlements during `apply_canonical_payment`. A `SubscriptionCycle` payment in `Processing` (e.g. Stripe Pix Automático's 3–7 day bank settlement window) **never** revokes subscription entitlements.
  - `subscription_grants_entitlement`: `Active` and `Trialing` grant unconditionally (`expires_at = current_period_end.or(trial_ends_at)`). `PastDue` remains active while `now < past_due_deadline(anchor, grace_period_secs)` where `anchor = current_period_end.or(trial_ends_at)` (shared helper `past_due_deadline(anchor, grace_secs) -> Option<jiff::Timestamp>` used by both `subscription_grants_entitlement` and `apply_canonical_subscription`; returns `false`/`None` fail-closed when no anchor exists or arithmetic overflows) and sets `expires_at` to that deadline. `Incomplete`, `AwaitingMandate`, `Paused`, `Canceled`, and `Expired` revoke subscription entitlements (`revoked_at = COALESCE(revoked_at, now())`).
  - **Plan downgrade revocation:** when a subscription grants entitlements, `apply_canonical_subscription` upserts the current plan's features and then revokes any active `account_entitlements` rows for `(account_id, 'subscription', sub_row_id)` whose `feature_key` is not in the newly loaded feature list; an empty feature list safely revokes every active subscription entitlement.
- **One-time `plan_key` grant & refund revocation:**
  - `create_checkout` persists `plan_key` on the `pending` `one_time` row (creating a placeholder customer first when needed). When canonical reconciliation observes `PaymentStatus::Succeeded`, `apply_canonical_payment` loads `billing_plans.features` for that `plan_key` and upserts `account_entitlements` with `source_type = 'one_time_payment'` and `source_id = pay_row_id`. Any subsequent non-`Succeeded` status (e.g. `Refunded`, `PartiallyRefunded`, `Disputed`) revokes those rows.

---

## 7. `ts-rs` Inertia DTO Contracts & Deterministic Exports

Defined in `crates/kit-billing/src/dto.rs` and `crates/kit-billing/src/exports.rs`.

- **Money safety bound:** `MAX_SAFE_MINOR_UNITS: i64 = 9_007_199_254_740_991` (`Number.MAX_SAFE_INTEGER`, 2⁵³ − 1), declared in `kit_billing::service::MAX_SAFE_MINOR_UNITS` and `kit_billing_stripe::MAX_SAFE_MINOR_UNITS` (and private `MAX_SAFE_CENTAVOS` in `kit-billing-abacatepay`). Payloads outside the safe range are rejected before crossing the JS boundary. Zero `bigint` appears in any generated `.ts` file.
- **No `#[ts(inline)]` noise:** `AccountId`, `IsoDateTime`, `CountryCode`, and `CurrencyCode` already provide hand-written `ts-rs` impls returning `"string"` in `kit-core`. All struct DTOs use `#[serde(rename_all = "camelCase")]` and all enum DTOs use `#[serde(rename_all = "snake_case")]`.

### 7.1 Exported Billing DTOs (6 Enums + 8 Structs)

**6 Enum DTOs:**

1. `BillingIntervalDto` (`one_time | weekly | monthly | quarterly | semiannually | annually`)
2. `PaymentKindDto` (`one_time | subscription_cycle | refund`)
3. `PaymentMethodKindDto` (`card | pix_automatico | pix_manual | boleto | other`)
4. `PaymentStatusDto` (`pending | processing | succeeded | failed | expired | refund_pending | refunded | partially_refunded | disputed`)
5. `SubscriptionStatusDto` (`incomplete | awaiting_mandate | trialing | active | past_due | paused | canceled | expired`)
6. `EntitlementSourceTypeDto` (`subscription | one_time_payment | manual_grant | free_tier`)

**8 Struct DTOs:**

1. `PlanPriceDto`
2. `PlanDto`
3. `SubscriptionDto`
4. `PaymentDto`
5. `EntitlementDto`
6. `ProviderCapabilityDto`
7. `PayerMetadataFormDto` (custom PII-redacting `Debug`)
8. `BillingOverviewPageProps` — implements `InertiaPage` with `const COMPONENT: &'static str = "Billing/Overview"`

### 7.2 `export_billing_types(out_dir)` & `billing.ts` Barrel

`BILLING_TYPE_FILES: [&str; 19]` exports the 14 billing DTO files above plus the 5 referenced `kit-core` billing files (`BillingEnvironment.ts`, `BillingProviderId.ts`, `Money.ts`, `ProviderCapabilities.ts`, `TaxIdPolicy.ts`).

`export_billing_types(out_dir: &Path) -> Result<Vec<String>, ExportError>`:

- Creates `out_dir` and exports all 19 `.ts` files via `ts_rs::Config::new().with_out_dir(out_dir)`.
- Writes **`billing.ts`** (not `index.ts`, so it coexists cleanly with `kit-core`'s exported directory) with header `// @generated by kit-billing — DO NOT EDIT MANUALLY.` followed by 19 sorted, extensionless lines: `export type { Name } from './Name';`.
- Returns the sorted list of all 20 filenames. Output is byte-for-byte deterministic, zero `bigint`, and zero `ts-rs` warnings.

---

## 8. Wave 1.3 (`P1-Integrate`) Wiring & Phase 2 Handoff

Concrete follow-up items for integration and Phase 2:

1. **Foreign keys to `accounts(id)`:** once `kit-tenancy` merges with `phase1/billing`, add a migration adding `FOREIGN KEY (account_id) REFERENCES accounts(id)` on `billing_customers`, `billing_subscriptions`, `billing_payments`, `account_entitlements` (and optionally `billing_webhook_events` where `account_id IS NOT NULL`).
2. **HTTP routes & raw-body webhook handlers:**
   - Mount Inertia page route under `BillingConfig::route_prefix` (`/billing`) returning `render_page(service.get_overview(account_id).await?)`, gated by `billing.read` (and mutations by `billing.manage`).
   - Mount webhook endpoints (e.g. `POST /webhooks/billing/stripe`, `POST /webhooks/billing/abacate-pay`) that extract **exact raw request bytes** and `http::HeaderMap` and pass them straight to `BillingService::ingest_and_reconcile_webhook`. **Never parse or re-serialize JSON before verifying signatures.**
3. **Production secrets & audit hook wiring:** construct `BillingPiiCipher` from env/secret manager (supporting `with_previous_key` during rotation), register configured live/sandbox adapters in `BillingProviderRegistry`, and replace or complement the in-memory `BillingAuditHook` with a persistent audit sink.
4. **Scheduled reconciliation sweep:** enqueue a periodic job to re-check stuck/pending `billing_webhook_events`, `pending_refund:{uuid}` reservations left by transient `5xx`/`408`/timeout failures, and long-running payments/subscriptions, covering short provider retry windows:
   - Woovi (~42.5m webhook retry window);
   - Polar (auto-disable on sustained webhook failures);
   - Stripe Pix Automático (3–7 day `processing` settlement window).
5. **Phase 2 providers behind `BillingProvider`:**
   - **Polar.sh** (`BillingProviderId::Polar`, `'polar'`): use `standardwebhooks 1.4.2` for webhook verification; note **no Brazil payouts** (Merchant of Record international option only).
   - **Woovi / OpenPix** (`BillingProviderId::Woovi`, `'woovi'`): Brazilian Pix-first adapter complementing AbacatePay.
6. **Pre-existing workspace warning:** `unused workspace dependency kit-mail-smtp` at `Cargo.toml:21` clears once the app crate wires mail in Wave 1.3.

---

## 9. Verified Checks & Test Counts

Results recorded by the verification run against PostgreSQL 17 on `127.0.0.1:55443`:

- **`cargo clippy --workspace --all-targets -- -D warnings`** -> exit `0` (only pre-existing workspace warning: `unused workspace dependency kit-mail-smtp` at `Cargo.toml:21`).
- **`cargo test --workspace`** -> exit `0`, **0 failed, 0 ignored**:
  - `kit-billing` lib: **17** passed (`provider.rs` 2, `registry.rs` 1, `crypto.rs` 7, `dto.rs` 1, `exports.rs` 1, `service.rs` 5).
  - `kit-billing` `postgres_billing` (real PostgreSQL 17 + dual-adapter Axum mock E2E): **32** passed (listed below).
  - `kit-billing-stripe` `contract`: **33** passed.
  - `kit-billing-abacatepay` `contract`: **32** passed.
  - `kit-core` lib: **53** passed.
  - `kit-mail-smtp`: **14 + 4 + 1 + 5 + 4** doctests passed.
- **`cargo tree -p kit-billing -p kit-billing-stripe -p kit-billing-abacatepay | grep -E 'laravel-cashier|icu_experimental|printpdf|native-tls|openssl-sys|abacatepay-rust-sdk'`** -> **zero matches**.

### `postgres_billing.rs` E2E Scenario Inventory (32 Scenarios)

1. `scenario_00_isolated_mock_port_18013`
2. `scenario_01_boot_migrations_and_rls_metadata`
3. `scenario_02_redirect_discipline_stripe_and_abacate`
4. `scenario_03_stripe_webhooks_fail_closed`
5. `scenario_03_abacate_webhooks_fail_closed`
6. `scenario_04_dedup_stripe_event_id`
7. `scenario_04_dedup_abacate_new_id_same_canonical_fields`
8. `scenario_05_stripe_subscription_out_of_order_never_resurrects`
9. `scenario_05_abacate_subscription_out_of_order_never_resurrects`
10. `scenario_05_payment_refunded_then_stale_succeeded`
11. `scenario_06_stripe_pix_automatico_processing_and_grace`
12. `scenario_06_abacate_pix_automatico_rejects_free_trials`
13. `scenario_07_multi_provider_coexistence_and_rbac_separation`
14. `scenario_08_free_tier_grant_and_duplicate_prevention`
15. `scenario_08_subscription_lifecycle_trialing_active_canceled`
16. `scenario_08_one_time_checkout_reconcile_refund_revokes`
17. `scenario_08_abacate_capability_gates`
18. `scenario_09_cross_tenant_isolation_and_spoofed_webhook_fail_closed`
19. `scenario_10_pii_encryption_at_rest_and_privacy_hook`
20. `scenario_11_export_types_deterministic_and_overview_dto_contract`
21. `scenario_12_checkout_catalog_validation_rejects_mismatches`
22. `scenario_13_first_time_one_time_checkout_grants_after_webhook`
23. `scenario_14_refund_reservation_blocks_concurrent_duplicate_and_reconciles`
24. `scenario_14b_refund_rejects_disputed_payment`
25. `scenario_14c_abacate_full_refund_normalizes_explicit_amount_and_rejects_partial`
26. `scenario_14d_refund_provider_client_error_marks_reservation_failed_and_releases_capacity`
27. `scenario_14e_refund_pending_keeps_entitlement_and_reserves_capacity`
28. `scenario_15_stripe_pii_scrubber_and_tax_id_decrypt_round_trip`
29. `scenario_16_subscription_downgrade_revokes_dropped_features`
30. `scenario_17_resolver_conflicting_identifiers_return_cross_tenant_mismatch`
31. `scenario_18_rls_with_check_denies_cross_tenant_writes_and_role_is_noinherit`
32. `scenario_19_privacy_hook_wipes_unattributed_webhook_payloads`
