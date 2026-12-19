# Phase 1 — Core Contracts Reference (Wave 1.1 Baseline)

Source of truth: `Cargo.toml`, `crates/kit-core/**`, `crates/kit-mail-smtp/**` at branch
`phase1/core-contracts`. Every symbol below is re-exported from the crate roots unless noted:
`kit_core::{...}` flatten every module via `pub use <module>::*`, and `kit_mail_smtp::{...}`
re-exports its four private modules.

---

## 1. Workspace & Dependency Pinning

Root `Cargo.toml`:

- `[workspace]`: `resolver = "3"`, `members = ["crates/kit-core", "crates/kit-mail-smtp"]`,
  `exclude = ["prototypes/skeleton", "prototypes/crates-audit", "prototypes/module-spike", "prototypes/tenancy-gcs/tenancy-rls", "prototypes/tenancy-gcs/gcs-storage"]`.
- `[workspace.package]`: `version = "0.1.0"`, `edition = "2024"`, `rust-version = "1.99"`,
  `license = "MIT"`, `publish = false`.
- `[workspace.dependencies]` (all crates inherit these):
  - `kit-core = { path = "crates/kit-core" }`, `kit-mail-smtp = { path = "crates/kit-mail-smtp" }`
  - `laravel-rust = { version = "=0.4.0", default-features = false, features = ["inertia"] }` —
    pinned exact `=0.4.0`. **DB feature gate rule:** the workspace dependency must NOT enable
    `database`/`database-postgres`/`database-sqlite`, so DB-free crates (`kit-mail-smtp`) build
    without a driver. `kit-core` enables `laravel-rust/database-postgres` through its own default
    `postgres` feature (and `database-sqlite` through `sqlite`).
  - `ts-rs = "12.0.1"`, `jiff = { version = "1", features = ["serde"] }`, `uuid = { version = "1", features = ["v7", "serde"] }`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `thiserror = "2"`, `async-trait = "0.1"`, `tracing = "0.1"`, `tokio = { version = "1", features = ["macros", "rt", "rt-multi-thread", "sync", "time", "net", "io-util"] }`, `bytes = "1"`, `futures-util = { version = "0.3", default-features = false, features = ["std"] }`, `http = "1"`, `sha2 = "0.11"`, `hex = "0.4"`, `tempfile = "3"`.
  - `lettre = { version = "0.11.26", default-features = false, features = ["smtp-transport", "pool", "tokio1", "tokio1-rustls", "webpki-roots", "aws-lc-rs", "hostname"] }` —
    pure-Rust SMTP over `rustls` + `aws-lc-rs`, sharing `laravel-rust`'s crypto provider. Zero
    `openssl-sys`, `native-tls`, `boring`, or deprecated `ring`. Note: `openssl-probe` can still
    appear transitively (pulled by `reqwest`/`laravel-rust`); it is a pure-Rust CA-path lookup,
    not OpenSSL bindings.
- `[workspace.lints.clippy]` (all crates opt in with `[lints] workspace = true`):
  `all = warn` (priority -1), `cast_lossless`, `cloned_instead_of_copied`, `inefficient_to_string`,
  `missing_errors_doc`, `needless_pass_by_value`, `redundant_clone`, `return_self_not_must_use`,
  `unnecessary_wraps` all `warn`; `[workspace.lints.rust]` `missing_debug_implementations = "warn"`.

Crate manifests:

- `kit-core` — features `default = ["postgres"]`, `postgres = ["laravel-rust/database-postgres"]`,
  `sqlite = ["laravel-rust/database-sqlite"]`. Deps: `laravel-rust`, `ts-rs`, `uuid`, `jiff`,
  `serde`, `serde_json`, `thiserror`, `async-trait`, `tracing`, `bytes`, `futures-util`, `http`,
  `sha2`, `hex`. Dev-deps: `tokio`, `tempfile`.
- `kit-mail-smtp` — deps: `laravel-rust`, `lettre`, `serde`, `thiserror`. Dev-deps: `kit-core`, `tokio`.

---

## 2. `kit-core` API Contract Reference

### 2.1 `provider`

- `pub struct KitCoreServiceProvider;` (`Debug, Default, Clone, Copy`), implements
  `laravel::foundation::ServiceProvider`:
  - `providers(&self, _providers: &mut Providers)` — no nested providers.
  - `register(&self, app: &mut Registrar)` — binds `KitCoreBootState::default()` as an instance,
    then touches every builder extension (`modules`, `navigation`, `permissions`,
    `page_contracts`, `audit`, `privacy`) so registries exist even when empty.
  - `boot(&self, app: &Container)` — increments per-app `KitCoreBootState` and the process-wide
    counter, runs `ModuleRegistry::validate()`, and resolves all six registries so missing
    bindings fail at boot, not on first request.
  - Nested-dedup safe: `Providers::expand` deduplicates by `TypeId`, so adding
    `KitCoreServiceProvider` from two module providers boots it exactly once per application.
  - **Boot order:** `Providers::expand` runs every `register()` first and only then every
    `boot()`, inserting parent providers before the nested providers they declare in
    `providers()`. So every module's `register()` has already populated all registries before
    any `boot()` runs, while a parent module provider's `boot()` executes *before* the nested
    `KitCoreServiceProvider::boot()` (which runs `ModuleRegistry::validate()` and increments
    `KitCoreBootState`). Because `boot(&self, app: &Container)` has no mutable `Registrar`,
    all module/navigation/permission/page/audit/privacy registrations must happen in
    `register()`.
- `pub struct KitCoreBootState(Arc<AtomicUsize>);` (`Debug, Clone, Default`) per-application
  boot counter: `count(&self) -> usize`, `reset(&self)`.
- `pub fn kit_core_boot_count() -> usize` — process-wide boot count ("did it boot at least once");
  parallel tests should assert on `KitCoreBootState` instead.
- `static PROCESS_BOOT_COUNT: AtomicUsize` is private.

### 2.2 `registries`

Registries are `Registrar::builder` types: modules mutate them from `ServiceProvider::register`.

- `pub struct ModuleDescriptor { pub id: String, pub version: String, pub depends_on: Vec<String> }`
  (`Debug, Clone, PartialEq, Eq`), `ModuleDescriptor::new(id: impl Into<String>, version: impl Into<String>, depends_on: impl IntoIterator<Item = impl Into<String>>) -> Self`.
- `pub struct ModuleRegistry` (`Debug, Clone, Default`):
  - `register(&mut self, module: ModuleDescriptor) -> &mut Self`
  - `modules(&self) -> &[ModuleDescriptor]` (registration order), `ids(&self) -> Vec<String>`,
    `contains(&self, id: &str) -> bool`
  - `validate(&self) -> laravel::Result<()>` — **three checks**, each returns a `500` Laravel
    error: (1) duplicate module id; (2) dependency on a missing module; (3) three-color DFS cycle
    detection (white/grey/black) including direct self-dependency, message
    `module dependency cycle detected: a -> b -> c -> a`. Runs from `KitCoreServiceProvider::boot`.
- `pub trait ModuleRegistryExt { fn modules(&mut self) -> &mut ModuleRegistry; }` implemented for
  `Registrar`.
- `pub struct NavigationRegistry` (`Debug, Clone, Default`):
  - `register(&mut self, item: NavItemDto) -> &mut Self`
  - `all(&self) -> &[NavItemDto]`
  - `visible_for(&self, actor: &ActorContext) -> Vec<NavItemDto>` — filters by
    `NavItemDto::required_permission` via `actor.has_permission` (None = public), sorts ascending
    by `order`, ties broken by `id`.
- `pub trait NavigationRegistryExt { fn navigation(&mut self) -> &mut NavigationRegistry; }` for `Registrar`.
- `pub struct PermissionDef { pub key: String, pub module_id: String, pub description: String }`
  (`Debug, Clone, PartialEq, Eq`), `PermissionDef::new(key, module_id, description) -> Self`.
- `pub struct PermissionRegistry` (`Debug, Clone, Default`): `register(&mut self, permission: PermissionDef) -> &mut Self`, `all(&self) -> &[PermissionDef]`, `contains(&self, key: &str) -> bool`, `for_module(&self, module_id: &str) -> Vec<PermissionDef>`.
- `pub trait PermissionRegistryExt { fn permissions(&mut self) -> &mut PermissionRegistry; }` for `Registrar`.
- `pub struct PageContractDef { pub component: String, pub rust_type: String, pub module_id: String }`
  (`Debug, Clone, PartialEq, Eq`), `PageContractDef::new(component, rust_type, module_id) -> Self`.
- `pub struct PageContractRegistry` (`Debug, Clone, Default`): `register(&mut self, contract: PageContractDef) -> &mut Self`, `all(&self) -> &[PageContractDef]`, `component(&self, component: &str) -> Option<&PageContractDef>`.
- `pub trait PageContractRegistryExt { fn page_contracts(&mut self) -> &mut PageContractRegistry; }` for `Registrar`.

### 2.3 `extensions`

- `pub struct AuditEvent { pub id: Uuid, pub account_id: Option<AccountId>, pub actor_id: Option<UserId>, pub action: String, pub target_type: Option<String>, pub target_id: Option<String>, pub metadata: serde_json::Value, pub occurred_at: IsoDateTime }`
  (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`); `AuditEvent::new(action: impl Into<String>, metadata: serde_json::Value) -> Self` sets a fresh UUIDv7 `id` and `IsoDateTime::now()`.
- `pub enum AuditError { HookFailed { hook: String, message: String } }` (`thiserror`, `Clone, PartialEq, Eq`).
- `#[async_trait] pub trait AuditHook: Send + Sync { fn name(&self) -> &'static str; async fn record(&self, event: &AuditEvent) -> Result<(), AuditError>; }`.
- `pub struct AuditRegistry` (`Clone, Default`; custom `Debug` lists hook names): `register(&mut self, hook: Arc<dyn AuditHook>) -> &mut Self`, `hooks(&self) -> &[Arc<dyn AuditHook>]`, `async fn dispatch(&self, event: &AuditEvent) -> Result<(), AuditError>` — runs every hook in registration order and stops at the first failure. A hook that already returns `AuditError::HookFailed { hook }` with its own `name()` is passed through unchanged; any other error is wrapped once in `AuditError::HookFailed`. The message is never nested into `audit hook \`x\` failed: audit hook \`x\` failed: ...`.
- `pub trait AuditRegistryExt { fn audit(&mut self) -> &mut AuditRegistry; }` for `Registrar`.
- `pub struct PrivacySubject { pub user_id: UserId, pub account_id: Option<AccountId> }` (`Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize`).
- `pub struct PrivacyExportBundle { pub module_id: String, pub records: serde_json::Value }` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`).
- `pub struct PrivacyOperationReport { pub module_id: String, pub records_affected: u64, pub retained_reason: Option<String> }` (same derives).
- `pub enum PrivacyError { HookFailed { module_id: String, operation: &'static str, message: String } }` — `operation` is `"export"`, `"delete"`, or `"anonymize"`.
- `#[async_trait] pub trait PrivacyHook: Send + Sync { fn module_id(&self) -> &'static str; async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError>; async fn delete(&self, subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError>; async fn anonymize(&self, subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError>; }`.
- `pub struct PrivacyRegistry` (`Clone, Default`; custom `Debug` lists module ids): `register(&mut self, hook: Arc<dyn PrivacyHook>) -> &mut Self`, `hooks(&self) -> &[Arc<dyn PrivacyHook>]`, `async fn export_all(&self, subject) -> Result<Vec<PrivacyExportBundle>, PrivacyError>`, `delete_all(&self, subject) -> Result<Vec<PrivacyOperationReport>, PrivacyError>`, `anonymize_all(&self, subject) -> Result<Vec<PrivacyOperationReport>, PrivacyError>`. The first failing hook aborts with `PrivacyError::HookFailed`, attributed through the private helper `privacy_failure(hook, operation, error)`: a failure the hook already reported with the same `module_id` and `operation` is passed through unchanged, any other error is wrapped exactly once.
- `pub trait PrivacyRegistryExt { fn privacy(&mut self) -> &mut PrivacyRegistry; }` for `Registrar`.

### 2.4 `i18n`

- `pub enum I18nError { EmptyLocale, EmptyFallbackLocale, InvalidTimezone(String) }` (`Debug, Clone, PartialEq, Eq, thiserror::Error`).
- `pub struct LocaleContext { pub locale: String, pub fallback_locale: String, pub timezone: String }` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`), `Default` = `en` / `en` / `UTC`.
  - `new(locale, fallback_locale, timezone) -> Self`
  - `validate(&self) -> Result<(), I18nError>` — both locales must be non-blank; timezone validated with `jiff::tz::TimeZone::get`.
- `pub struct IsoDateTime(jiff::Timestamp)` (`Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize`; `#[serde(transparent)]`, inner field private). `TS` is implemented by hand: `name()`/`inline()` return `"string"`, so a DTO field of this type needs no `#[ts(inline)]`.
  - `now() -> Self`, `from_timestamp(jiff::Timestamp) -> Self`, `as_timestamp(&self) -> jiff::Timestamp`, `parse_rfc3339(&str) -> Result<Self, jiff::Error>`, `to_rfc3339(&self) -> String`.
  - `Display`, `FromStr<Err = jiff::Error>`, `From<jiff::Timestamp>`, `From<IsoDateTime> for jiff::Timestamp`.

### 2.5 `tenancy`

- `pub enum TenancyError { InvalidId(String), InvalidAccountKind(String), InvalidRole(String), InvalidChannelTopic(String) }`.
- `pub struct UserId(pub Uuid)` and `pub struct AccountId(pub Uuid)` — UUIDv7 newtypes, `#[serde(transparent)]`, with a hand-written `ts_rs::TS` impl whose `name()`/`inline()` return `"string"` (no `#[ts(type = "string")]`, so no `ts-rs` serde-parse warning, and no `#[ts(inline)]` needed on fields). Both: `new()`, `from_uuid(Uuid)`, `as_uuid()`, `parse(&str) -> Result<Self, uuid::Error>`, `Default`, `Display`, `FromStr`, `From<Uuid>`, `Into<Uuid>`.
- `pub enum AccountMode { PersonalOnly, OrganizationsOnly, Both }` (`serde` snake_case: `personal_only`, `organizations_only`, `both`; exports `AccountMode.ts`): `creates_personal_account(self) -> bool`, `allows_organizations(self) -> bool`, `allows_invitations(self) -> bool` (both false for `PersonalOnly`).
- `pub enum AccountKind { Personal, Organization }` (`snake_case`, `AccountKind.ts`): `as_str(self) -> &'static str` (`"personal"`/`"organization"`), `Display`, `FromStr<Err = TenancyError>` (trims; others `InvalidAccountKind`).
- `pub enum AccountRole { Owner, Admin, Member, Custom(String) }` (`AccountRole.ts` TS type `"owner" | "admin" | "member" | (string & {})`): `as_str(&self) -> &str`, `Display`, `FromStr<Err = TenancyError>` (trims, rejects empty/whitespace as `InvalidRole`, unknown slug → `Custom`), manual `Serialize` (plain string) / `Deserialize`.
- `pub struct ActorContext` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`):
  `user_id: Option<UserId>`, `name: String`, `email: String`, `email_verified_at: Option<IsoDateTime>`, `active_account_id: Option<AccountId>`, `active_account_kind: Option<AccountKind>`, `active_role: Option<AccountRole>`, `permissions: BTreeSet<String>`, `locale: LocaleContext`, `is_platform_admin: bool`.
  - `Default` = `anonymous()`. Builders: `anonymous()`, `authenticated(user_id, name, email)`, `with_active_account(account_id, kind, role)`, `with_permissions(impl IntoIterator<Item = impl Into<String>>)`, `with_locale(LocaleContext)`, `with_email_verified_at(impl Into<Option<IsoDateTime>>)`, `with_platform_admin()`.
  - Checks: `is_authenticated()`, `has_permission(&str) -> bool` (wildcard `*` grants all), `require_permission(&str) -> laravel::Result<()>` (403), `require_platform_admin() -> laravel::Result<()>` (403).
  - `to_auth_user_dto(&self) -> Option<AuthUserDto>` (`None` when anonymous).
- `pub struct TenantContext { pub account_id: AccountId, pub user_id: UserId, pub role: AccountRole }` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`).
- Context keys: `pub const TENANT_CONTEXT_KEY: &str = "tenant"`, `pub const ACCOUNT_ID_CONTEXT_KEY: &str = "account_id"`; readers `current_tenant() -> Option<TenantContext>` and `current_account_id() -> Option<String>` (via `laravel::context::get`).
- `pub const RLS_ACCOUNT_GUC: &str = "app.current_account_id"`.
- `#[cfg(feature = "postgres")] pub async fn with_tenant_tx<T>(account_id: AccountId, callback: impl AsyncFnOnce(&mut laravel::db::Transaction<'_>) -> laravel::Result<T>) -> laravel::Result<T>` — opens `db::transaction` and binds `RLS_ACCOUNT_GUC` (as a parameter, so no identifier interpolation), **fail-closed in two steps**:
  1. **Nested check first.** `SELECT COALESCE(NULLIF(current_setting({guc}, true), ''), '')` reads the GUC the enclosing transaction (if any) already bound. `db::transaction` nests as `SAVEPOINT`, so a nested call would otherwise inherit the outer tenant scope and a plain `set_config` would leak the inner tenant to the rest of the outer transaction. A non-empty value that differs from `account_id` returns `500 cross-tenant nested transaction is forbidden` **before** any `set_config`, so the savepoint rolls back with the outer tenant GUC untouched. A non-empty value equal to `account_id` is same-tenant nesting: safely idempotent, so it goes straight to `callback(tx)`.
  2. **Otherwise bind and verify.** `SELECT set_config({guc}, {tenant}, true)` (transaction-local `set_config` instead of `SET LOCAL`, which cannot take bind parameters); if PostgreSQL does not echo exactly the requested tenant string, it returns `500` and rolls back, then `callback(tx)` runs.
  The PostgreSQL `SAVEPOINT`/`RELEASE SAVEPOINT` invariant — *a nested cross-tenant scope is refused before the GUC is written, so the refusal can never widen or clobber the outer tenant* — is documented on the function itself.
- Tenant cache: `tenant_cache_key(account_id, key) -> String` → `acct:{account_id}:{key}`; `tenant_cache_get<T: DeserializeOwned>(account_id, key) -> laravel::Result<Option<T>>`; `tenant_cache_put(account_id, key, value: impl Serialize, ttl: Duration) -> laravel::Result<()>`; `tenant_cache_forget(account_id, key) -> laravel::Result<bool>`.
- Reverb channels: topic must be non-empty and ASCII `[A-Za-z0-9_.,=@;-]` (else `TenancyError::InvalidChannelTopic`).
  - `account_channel_logical_name(account_id, topic) -> Result<String, TenancyError>` → `account.{account_id}.{topic}`.
  - `account_private_channel_name(account_id, topic) -> Result<String, TenancyError>` → `private-account.{account_id}.{topic}` (wire name).
  - `account_private_channel(account_id, topic) -> laravel::Result<laravel::broadcast::Channel>` — invalid topic → `400`; builds `Channel::private(logical)`. **`Channel::name()` returns the logical name without the `private-` prefix** while the serialized wire name carries `private-` and equals `account_private_channel_name`.

### 2.6 `controls`

Four independent control planes (per `PRODUCT.md` §4: entitlements, authorization, release gates,
experiment assignment are separate concerns; RBAC is not a replacement for flags or entitlements).

- `pub enum ControlError { Forbidden(String), Backend(String) }` (`Debug, Clone, PartialEq, Eq, thiserror::Error`).
- `#[async_trait] pub trait EntitlementChecker: Send + Sync`:
  - `async fn has_entitlement(&self, account_id: AccountId, feature_key: &str) -> Result<bool, ControlError>`
  - `async fn active_entitlements(&self, account_id: AccountId) -> Result<Vec<String>, ControlError>`
- `#[async_trait] pub trait Authorizer: Send + Sync`:
  - `async fn can(&self, actor: &ActorContext, permission: &str) -> Result<bool, ControlError>`
  - provided `async fn authorize(&self, actor, permission) -> Result<(), ControlError>` → `Forbidden(permission)` when `can` is false.
- `pub struct ActorPermissionAuthorizer;` (`Debug, Default, Clone, Copy`) — default `Authorizer` delegating to `ActorContext::has_permission`.
- `pub enum ReleaseScope { Global, Account(AccountId), User(UserId) }` (`Debug, Clone, Copy, PartialEq, Eq, Hash`).
- `#[async_trait] pub trait ReleaseGate: Send + Sync { async fn is_released(&self, flag_key: &str, scope: &ReleaseScope) -> Result<bool, ControlError>; }`.
- `pub enum ExperimentSubject { Account(AccountId), User(UserId), Anonymous(String) }` (`Debug, Clone, PartialEq, Eq, Hash`).
- `pub struct ExperimentAssignment { pub experiment_key: String, pub variant: String, pub subject: ExperimentSubject }` (`Debug, Clone, PartialEq, Eq`).
- `pub struct ExperimentOutcome { pub experiment_key: String, pub variant: String, pub subject: ExperimentSubject, pub outcome_key: String, pub value: Option<f64> }` (`Debug, Clone, PartialEq`).
- `#[async_trait] pub trait ExperimentAssigner: Send + Sync`:
  - `async fn assign(&self, experiment_key: &str, subject: &ExperimentSubject) -> Result<Option<ExperimentAssignment>, ControlError>` (`None` = experiment off)
  - `async fn record_exposure(&self, assignment: &ExperimentAssignment) -> Result<(), ControlError>`
  - `async fn record_outcome(&self, outcome: &ExperimentOutcome) -> Result<(), ControlError>`

### 2.7 `billing`

- `pub enum BillingProviderId { Stripe, Polar, AbacatePay, Woovi }` (`snake_case`, `BillingProviderId.ts`): `as_str` (`stripe`, `polar`, `abacate_pay`, `woovi`), `Display`, `FromStr<Err = String>`. **`abacate_pay` is the canonical slug** (underscore): `P1-Billing`'s `CHECK (provider IN ('stripe','polar','abacate_pay','woovi'))` and every column default must use exactly that spelling.
- `pub enum BillingEnvironment { Sandbox, Live }` (`BillingEnvironment.ts`): `as_str`, `Display`, `FromStr<Err = String>`.
- `pub enum TaxIdPolicy { Required, Optional, Prohibited }` (`snake_case`, `TaxIdPolicy.ts`).
- `pub struct ProviderCapabilities` (`Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS`; `#[serde(rename_all = "camelCase")]`, `ProviderCapabilities.ts`), all 20 fields:
  `one_time_checkout: bool`, `hosted_checkout: bool`, `embedded_or_qr_checkout: bool`, `recurring_card: bool`, `pix_one_time: bool`, `pix_automatico: bool`, `pix_manual_rebilling: bool`, `free_trials: bool`, `coupons: bool`, `seat_quantity_pricing: bool`, `metered_usage_billing: bool`, `prepaid_credits: bool`, `customer_portal: bool`, `partial_refunds: bool`, `refunds_subscription_charges: bool`, `cancel_at_period_end: bool`, `mid_cycle_plan_change: bool`, `is_merchant_of_record: bool`, `pix_tax_id_policy: TaxIdPolicy`, `webhook_has_timestamp: bool`.
- `pub struct CountryCode([u8; 2]);` (private bytes; two uppercase ASCII letters; `#[serde(try_from = "String", into = "String")]`, hand-written `ts_rs::TS` returning `"string"`): consts `CountryCode::BR`, `CountryCode::US`; `new(&str) -> Result<Self, &'static str>`, `as_str(&self) -> &str`, `Display`, `FromStr<Err = &'static str>`, `TryFrom<String>`, `Into<String>`.
- `pub struct CurrencyCode([u8; 3]);` (three uppercase ASCII letters; same serde and hand-written `TS` returning `"string"`): consts `BRL`, `USD`, `EUR`; `new`, `as_str`, `minor_unit_exponent(&self) -> u8` — `0` for `BIF CLP DJF GNF ISK JPY KMF KRW PYG RWF UGX VND VUV XAF XOF XPF`, `3` for `BHD IQD JOD KWD LYD OMR TND`, `2` otherwise.
- `pub struct Money { #[ts(type = "number")] pub minor_units: i64, pub currency: CurrencyCode }` (`camelCase` serde, `Money.ts`: `minorUnits: number`, `currency: string`; `currency` needs no `#[ts(inline)]` because `CurrencyCode::name()` is `"string"`). **`minor_units` portable bound:** the generated TypeScript type is `number`, so the safe range at the frontend boundary is ±(2^53 − 1) = `Number.MAX_SAFE_INTEGER` = ±9_007_199_254_740_991 minor units, while Rust keeps the full `i64` for storage and arithmetic; a provider payload outside the safe range must be rejected at the boundary, never round-tripped through JS: `Money::new(minor_units, currency)` const fn, `checked_add(self, other) -> Option<Self>`, `checked_sub(self, other) -> Option<Self>` (both `None` on currency mismatch or overflow), `is_zero(&self) -> bool`, `is_negative(&self) -> bool`.
- `pub struct PayerMetadata { pub email: String, pub name: Option<String>, pub tax_id: Option<String>, pub tax_id_type: Option<String>, pub phone: Option<String>, pub country: Option<CountryCode>, pub extra: BTreeMap<String, String> }` (`Clone, Default, PartialEq, Eq, Serialize, Deserialize`). **Custom `Debug` redacts every PII value:** `email` renders as `"[redacted]"` (empty stays `""`), `name`/`tax_id`/`phone` as `Some("[redacted]")` (or `None`), and `extra` prints every key with the value `"[redacted]"` — no key's value is ever printed. Only the non-PII tags survive: `tax_id_type`, `country`, and the `extra` key names.
- Enums (all `Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize`, `snake_case` unless noted):
  - `PaymentMethodKind { Card, PixAutomatico, PixManual, Boleto, Other }` (`pix_automatico`, `pix_manual`).
  - `BillingInterval { OneTime, Weekly, Monthly, Quarterly, Semiannually, Annually }`.
  - `SubscriptionStatus { Incomplete, AwaitingMandate, Trialing, Active, PastDue, Paused, Canceled, Expired }`.
  - `PaymentStatus { Pending, Processing, Succeeded, Failed, Expired, RefundPending, Refunded, PartiallyRefunded, Disputed }`.
  - `PaymentKind { OneTime, SubscriptionCycle, Refund }`.
  - `EntitlementSourceType { Subscription, OneTimePayment, ManualGrant, FreeTier }`.
- `pub struct EntitlementGrant { pub id: Uuid, pub account_id: AccountId, pub feature_key: String, pub source_type: EntitlementSourceType, pub source_id: Option<Uuid>, pub granted_at: IsoDateTime, pub expires_at: Option<IsoDateTime>, pub revoked_at: Option<IsoDateTime>, pub metadata: serde_json::Value }`: `is_active_at(&self, now: jiff::Timestamp) -> bool` — active iff not revoked, `granted_at <= now`, and `expires_at` is `None` or strictly `> now`.
- Webhook helpers:
  - `compute_payload_sha256(raw_body: &[u8]) -> String` — lowercase hex SHA-256 of the raw body.
  - `compute_webhook_dedup_key(provider: BillingProviderId, environment: BillingEnvironment, event_type: &str, entity_external_id: Option<&str>, entity_status: Option<&str>, event_occurred_at: Option<IsoDateTime>) -> String` — lowercase hex SHA-256 over six **length-prefixed** canonical fields (provider, environment, event_type, entity_external_id, entity_status, event_occurred_at RFC 3339); options are tagged `1`/`0`. `provider_event_id` is deliberately excluded, so AbacatePay manual dashboard redeliveries (new event id, same canonical fields) collide on `UNIQUE (provider, environment, dedup_key)`.
- `pub struct BillingWebhookEvent { pub provider, pub environment, pub provider_event_id: Option<String>, pub event_type: String, pub entity_external_id: Option<String>, pub entity_status: Option<String>, pub event_occurred_at: Option<IsoDateTime>, pub dedup_key: String, pub payload_hash: String }` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`); `BillingWebhookEvent::new(provider, environment, provider_event_id: Option<String>, event_type: impl Into<String>, entity_external_id: Option<String>, entity_status: Option<String>, event_occurred_at: Option<IsoDateTime>, raw_body: &[u8]) -> Self` computes `dedup_key` and `payload_hash`.
- Request DTOs (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`):
  - `CreateCheckoutRequest { account_id: AccountId, plan_key: String, provider_price_id: String, interval: BillingInterval, amount: Money, payment_method: PaymentMethodKind, success_url: String, cancel_url: String, payer: Option<PayerMetadata>, trial_days: Option<u32>, correlation_id: Option<String>, metadata: BTreeMap<String, String> }`.
  - `CancelSubscriptionRequest { account_id: AccountId, provider_subscription_id: String, at_period_end: bool }`.
  - `RefundRequest { account_id: AccountId, provider_payment_id: String, amount: Option<Money>, reason: Option<String>, idempotency_key: Option<String> }`.
  - `PortalRequest { account_id: AccountId, provider_customer_id: String, return_url: String }`.
- Response DTOs:
  - `CheckoutSession { provider, environment, external_id: String, url: String, client_secret: Option<String>, qr_code: Option<String>, amount: Money, expires_at: Option<IsoDateTime>, raw_status: Option<String> }`.
  - `PortalSession { url: String, expires_at: Option<IsoDateTime> }`.
- Canonical reconciliation DTOs:
  - `CanonicalPayment { provider, environment, provider_payment_id: String, provider_subscription_id: Option<String>, provider_customer_id: Option<String>, account_id: Option<AccountId>, kind: PaymentKind, status: PaymentStatus, amount: Money, refunded_amount: Money, correlation_id: Option<String>, paid_at: Option<IsoDateTime>, expires_at: Option<IsoDateTime>, provider_updated_at: Option<IsoDateTime>, raw_status: Option<String> }`.
  - `CanonicalSubscription { provider, environment, provider_subscription_id: String, provider_customer_id: Option<String>, account_id: Option<AccountId>, plan_key: Option<String>, provider_price_id: Option<String>, status: SubscriptionStatus, payment_method_kind: PaymentMethodKind, amount: Money, interval: BillingInterval, trial_ends_at: Option<IsoDateTime>, current_period_start: Option<IsoDateTime>, current_period_end: Option<IsoDateTime>, cancel_at_period_end: bool, canceled_at: Option<IsoDateTime>, provider_updated_at: Option<IsoDateTime>, raw_status: Option<String> }`.
  - `CanonicalRefund { provider, environment, provider_refund_id: String, provider_payment_id: String, amount: Money, status: PaymentStatus, created_at: Option<IsoDateTime>, raw_status: Option<String> }`.
  - `pub enum CanonicalBillingState { Payment(CanonicalPayment), Subscription(CanonicalSubscription) }`.
- `pub enum WebhookError { MissingSecret, InvalidSignature, ExpiredTimestamp, EnvironmentMismatch, MalformedPayload(String), VerificationUnavailable(String) }` — all fail-closed.
- `pub enum BillingError { UnsupportedCapability(&'static str), InvalidRequest(String), NotFound(String), Provider { status: Option<u16>, message: String }, RateLimited, Webhook(#[from] WebhookError) }`.
- `#[async_trait] pub trait BillingProvider: Send + Sync`:
  - Required: `id() -> BillingProviderId`, `environment() -> BillingEnvironment`, `capabilities() -> ProviderCapabilities`, `async fn create_checkout(req: CreateCheckoutRequest) -> Result<CheckoutSession, BillingError>`, `async fn cancel_subscription(req: CancelSubscriptionRequest) -> Result<CanonicalSubscription, BillingError>`, `async fn verify_webhook(headers: &http::HeaderMap, raw_body: &[u8]) -> Result<BillingWebhookEvent, WebhookError>`, `async fn reconcile_payment(provider_payment_id: &str) -> Result<CanonicalPayment, BillingError>`, `async fn reconcile_subscription(provider_subscription_id: &str) -> Result<CanonicalSubscription, BillingError>`.
  - Provided: `capabilities_for_method(&self, _method: PaymentMethodKind) -> ProviderCapabilities` (defaults to `capabilities()`), `tax_id_policy_for(&self, _merchant_country: CountryCode) -> TaxIdPolicy` (defaults to `capabilities().pix_tax_id_policy`), `async fn refund_payment(&self, _req: RefundRequest) -> Result<CanonicalRefund, BillingError>` (default `UnsupportedCapability("refund_payment")`), `async fn create_portal_session(&self, _req: PortalRequest) -> Result<PortalSession, BillingError>` (default `UnsupportedCapability("create_portal_session")`).

### 2.8 `mail`

- `pub enum AuthMailDriver { Log, Resend, Ses, Smtp, Custom(String) }` (`snake_case`, `Serialize, Deserialize`, `Hash`): `mailer_name(&self) -> &str` → `log`/`resend`/`ses`/`smtp`/custom string. `Smtp` is documented as `"SMTP (implemented by `kit-mail-smtp`)."` — the driver is live, not a later slice.
- `pub struct AuthMailConfig { pub driver: AuthMailDriver, pub from_address: String, pub from_name: Option<String> }`: `new(driver, from_address)`, `with_from_name(name)`, `validate(&self) -> Result<(), AuthMailError>` — `from_address` non-empty with no whitespace/control and a single `@` with non-empty local and domain; `from_name` may contain spaces but no control character (CR/LF/NUL are `From:` header injection); a `Custom` driver name must be non-blank and free of whitespace and control characters.
- Payloads (all `Clone, PartialEq, Eq`, **custom `Debug`** redacts the link field as `"[redacted]"`):
  - `EmailVerificationMail { to: String, recipient_name: Option<String>, verification_url: String, expires_at: Option<IsoDateTime> }`.
  - `PasswordResetMail { to: String, recipient_name: Option<String>, reset_url: String, expires_at: Option<IsoDateTime> }`.
  - `MagicLinkMail { to: String, magic_link_url: String, expires_at: Option<IsoDateTime> }`.
  - `OrgInvitationMail { to: String, organization_name: String, inviter_name: String, role: AccountRole, accept_url: String, expires_at: Option<IsoDateTime> }`.
- `pub enum AuthMailError { InvalidConfig(String), Delivery(String) }`.
- `#[async_trait] pub trait AuthMailer: Send + Sync { async fn send_verification(&self, &EmailVerificationMail) -> Result<(), AuthMailError>; async fn send_password_reset(&self, &PasswordResetMail) -> Result<(), AuthMailError>; async fn send_magic_link(&self, &MagicLinkMail) -> Result<(), AuthMailError>; async fn send_org_invitation(&self, &OrgInvitationMail) -> Result<(), AuthMailError>; }`.
- `pub struct LaravelAuthMailer` (`Debug, Clone`): `new(config: AuthMailConfig) -> Result<Self, AuthMailError>` (validates), `config(&self) -> &AuthMailConfig`; implements `AuthMailer`. Deliveries go through `laravel::mail::to(to).mailer(config.driver.mailer_name()).send(Message)` — subjects: `Verify your email address`, `Reset your password`, `Your magic sign-in link`, `You've been invited to {organization_name}`; expiry line appended only when `expires_at` is `Some`.

### 2.9 `storage`

- `pub type StorageResult<T, E = StorageError> = Result<T, E>;`
- `pub enum StorageError { InvalidPath { path: String, reason: String }, NotFound { path: String }, ExpirationOutOfRange { seconds: u64 }, Unauthorized(String), Config(String), Signing(String), Io(String), Backend { status: Option<u16>, message: String }, Unsupported(String) }`; helpers `invalid_path(path, reason) -> Self`, `path(&self) -> Option<&str>` (`InvalidPath`/`NotFound`), `reason(&self) -> Option<&str>`, `is_not_found(&self) -> bool`.
- Constants: `TENANT_STORAGE_ROOT: &str = "tenants"`, `LARAVEL_TEMPORARY_PREFIX: &str = ".laravel-storage-"`, `MAX_SIGNED_URL_SECONDS: u64 = 604_800`.
- Path helpers:
  - `validate_account_segment(account_id: &str) -> StorageResult<()>` — rejects empty, `.`, `..`, `/`, `\`, and any whitespace or control character.
  - `normalize_object_path(path: &str, allow_empty: bool) -> StorageResult<String>` — rejects leading `/`, `\`, control chars, `..`, any segment with `.laravel-storage-` prefix; collapses empty and `.` segments; empty result rejected unless `allow_empty`.
  - `tenant_storage_prefix(account_id: &str) -> StorageResult<String>` → `tenants/{account_id}/`.
  - `tenant_storage_key(account_id: &str, path: &str) -> StorageResult<String>` → prefix + normalized non-empty path.
- `pub type ByteStream = Pin<Box<dyn Stream<Item = StorageResult<Bytes>> + Send + 'static>>;`
- `pub struct ObjectMetadata { pub key: String, pub size: u64, pub content_type: Option<String>, pub updated: Option<IsoDateTime>, pub md5_hash: Option<String> }` (`Debug, Clone, Default, PartialEq, Eq`).
- `pub enum SignedUrlMethod { Get, Put }` (`snake_case`).
- `pub struct SignedUrlOptions { pub method: SignedUrlMethod, pub expires_in_seconds: u64, pub content_type: Option<String> }`: `new(method, expires_in_seconds) -> StorageResult<Self>` (1..=604_800 else `ExpirationOutOfRange`), `with_content_type(content_type)`.
- `#[async_trait] pub trait StorageDriver: Send + Sync + 'static`:
  - Required: `put(&self, key: &str, body: Bytes, content_type: Option<&str>) -> StorageResult<()>`, `get(&self, key) -> StorageResult<Bytes>`, `get_stream(&self, key) -> StorageResult<ByteStream>`, `exists(&self, key) -> StorageResult<bool>`, `metadata(&self, key) -> StorageResult<ObjectMetadata>`, `list(&self, prefix) -> StorageResult<Vec<ObjectMetadata>>` (sorted by key), `delete(&self, key) -> StorageResult<()>` (missing succeeds).
  - Provided: `size(&self, key) -> StorageResult<u64>` (via `metadata`), `signed_url(&self, key, SignedUrlOptions) -> StorageResult<String>` (default `StorageError::Unsupported`).
- `pub struct TenantScopedStorage<D: StorageDriver>` (`Clone`; custom `Debug`): `new(account_id: AccountId, driver: D) -> Self`, `from_segment(account_id: impl Into<String>, driver: D) -> StorageResult<Self>`, `account_id(&self) -> &str`, `driver(&self) -> &D`, `key(&self, path) -> StorageResult<String>`. Implements `StorageDriver`: every key is resolved through `tenants/{account_id}/` on the way in (never parsed from caller input). Keys returned to the caller are always tenant-relative:
  - **`list` fails closed**: it lists under `tenants/{account_id}/{normalized-prefix}` and drops any object whose key does not strip-prefix to this tenant, returning tenant-relative keys. When the caller's prefix ends with `'/'` and normalizes to something non-empty, the trailing `'/'` is preserved on the driver prefix, so `list("dir/")` is a directory listing that never matches `dir2/file`; `list("dir")` stays a plain prefix match and matches both.
  - **`metadata` fails closed and is tenant-relative**: it strips `tenants/{account_id}/` from the returned key (symmetric with `list`, so the key is safe to pass straight back to `get`/`delete`/`size`), and returns `StorageError::InvalidPath` when the driver reports a key outside `prefix_root` instead of handing back a foreign key.

### 2.10 `inertia`

- `pub trait InertiaPage { const COMPONENT: &'static str; }`; `pub fn render_page<P: InertiaPage + Serialize>(props: P) -> laravel::inertia::Page` (calls `laravel::inertia::render(P::COMPONENT, props)`).
- Shell DTOs (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS`, `#[serde(rename_all = "camelCase")]`):
  - `AuthUserDto { id: UserId, name: String, email: String, email_verified_at: Option<IsoDateTime>, is_platform_admin: bool, permissions: Vec<String> }` — no `#[ts(inline)]` on the newtype fields: `UserId::name()`/`IsoDateTime::name()` are already `"string"`.
  - `ActiveAccountDto { id: AccountId, kind: AccountKind, name: String, slug: String, role: AccountRole }` (same, no `#[ts(inline)]`).
  - `NavItemDto { id, module_id, label, href, icon: String, required_permission: Option<String>, order: i32 }`, `NavItemDto::new(id, module_id, label, href, icon, required_permission: Option<String>, order: i32) -> Self`.
  - `FlashLevel { Info, Success, Warning, Error }` (`snake_case`).
  - `FlashMessageDto { level: FlashLevel, message: String }`.
  - `LocaleDto { locale: String, fallback_locale: String, timezone: String, available_locales: Vec<String> }`.
  - `ShellProps { app_name: String, account_mode: AccountMode, auth: Option<AuthUserDto>, active_account: Option<ActiveAccountDto>, accounts: Vec<ActiveAccountDto>, navigation: Vec<NavItemDto>, flash: Option<FlashMessageDto>, locale: LocaleDto, installed_modules: Vec<String> }`.

### 2.11 `exports`

- `pub const CORE_TYPE_FILES: [&str; 15]` — alphabetical: `AccountKind.ts`, `AccountMode.ts`, `AccountRole.ts`, `ActiveAccountDto.ts`, `AuthUserDto.ts`, `BillingEnvironment.ts`, `BillingProviderId.ts`, `FlashLevel.ts`, `FlashMessageDto.ts`, `LocaleDto.ts`, `Money.ts`, `NavItemDto.ts`, `ProviderCapabilities.ts`, `ShellProps.ts`, `TaxIdPolicy.ts`.
- `pub enum ExportError { Io(std::io::Error), Ts(ts_rs::ExportError) }`.
- `pub fn export_core_types(out_dir: &Path) -> Result<Vec<String>, ExportError>` — creates `out_dir`, exports the 15 types with `ts_rs::Config::new().with_out_dir(out_dir)`, then writes `index.ts` verbatim as:
  ```
  // @generated by kit-core — DO NOT EDIT MANUALLY.

  export type { AccountKind } from './AccountKind';
  ... (one line per CORE_TYPE_FILES entry, in const order)
  ```
  Returns the sorted list of all 16 written filenames (`CORE_TYPE_FILES` + `index.ts`). Output is byte-for-byte deterministic (no timestamps/paths/map ordering). All inter-type imports use double-quoted, extensionless `import type { X } from "./X";` and resolve only to exported files. The `index.ts` barrel lines are **extensionless** too (`export type { Name } from './Name';`) — a `.ts` specifier is `TS5097` unless `allowImportingTsExtensions` is on, which strict `tsc`/`vue-tsc` setups do not enable.

---

## 3. `kit-mail-smtp` API Contract Reference

Public re-exports from `kit_mail_smtp`:

- `pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);`
- `pub enum SmtpTlsMode { StartTls, ImplicitTls, None }` (`Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize`, `snake_case`; default `StartTls`): `pub const fn default_port(self) -> u16` → `StartTls` = 587, `ImplicitTls` = 465, `None` = 1025.
- `pub struct SmtpCredentials { pub username: String, pub password: String }` (`Clone, PartialEq, Eq, Serialize, Deserialize`; **custom `Debug`** prints `password: "[redacted]"`): `SmtpCredentials::new(username, password) -> Self`.
- `pub struct SmtpConfig` (`Debug` derived and safe because credentials redact, `Clone, PartialEq, Eq, Serialize, Deserialize`):
  `host: String`, `port: u16`, `tls: SmtpTlsMode`, `credentials: Option<SmtpCredentials>`, `from_address: Option<String>`, `from_name: Option<String>`, `timeout: Duration`, `ehlo_name: Option<String>`.
  - `new(host: impl Into<String>, port: u16) -> Self` — STARTTLS, no credentials, 10 s timeout; port is not inferred from `tls`.
  - `local_mailpit(port: u16) -> Self` — `127.0.0.1:port`, `SmtpTlsMode::None`.
  - Builders: `tls(SmtpTlsMode)`, `credentials(username, password)`, `from(address, name)`, `timeout(Duration)`, `ehlo_name(name)` (all `#[must_use]`). `from(...)` only sets `from_address`/`from_name`; it does not change what the transport puts in `MAIL FROM`.
  - `validate(&self) -> Result<(), SmtpError>` — `InvalidConfig` when `host`, `credentials.username`, or `ehlo_name` is empty/blank/contains whitespace or control chars, when `from_name` contains a control character (CR/LF/NUL = `From:` header injection; spaces are fine), when `port == 0`, or when `timeout` is zero; `InvalidAddress` when `from_address` is not a valid `lettre::Address` (empty password is allowed).
  - `default_from(&self) -> Option<laravel::mail::Address>` — the sender this config describes (`Address::new(from_address)` with `.with_name(from_name)`), or `None` when `from_address` is unset.
  - `apply_default_from(&self, mail: &mut laravel::config::mail::Mail)` — sets `mail.from` from `default_from()`; a no-op when `from_address` is unset. Call it once, in the same `with_config` closure that registers the mailer, so `laravel::mail` fills `From:` for messages that set no sender of their own.
- `pub enum SmtpError { InvalidConfig(String), InvalidAddress { address: String, message: String }, Tls(String), MimeBuild(String), Delivery(String) }` (`Debug, thiserror::Error`; every variant safe to log).
- `pub struct SmtpTransport` (implements `laravel::mail::Transport`; custom `Debug` shows config, redacted):
  - `pub fn new(config: SmtpConfig) -> Result<Self, SmtpError>` — validates, maps `StartTls` → `Tls::Required(TlsParameters::new(host)?)`, `ImplicitTls` → `Tls::Wrapper(...)`, `None` → `Tls::None`, builds `AsyncSmtpTransport<Tokio1Executor>` with timeout, optional credentials and `ehlo_name` (`ClientId::Domain`). No connection is opened. **Requires a Tokio runtime** — `lettre`'s pool spawns its idle reaper when built; panics outside Tokio.
  - `pub const fn config(&self) -> &SmtpConfig`.
  - `Transport::send(&self, email: &Email) -> laravel::Result<SentMessage>` — builds the envelope from `from` + `to` + `cc` + `bcc` (so `Bcc` recipients receive `RCPT TO` even though `Email::to_mime()` omits the `Bcc` header per RFC 5322), renders MIME via `email.to_mime().await` (needs the application context for the `Date` header, as `laravel::mail` always calls it), sends raw. Errors map into `laravel::Error::new(500, SmtpError::...)`; success returns `SentMessage::new(email.id())`.
  - **DMARC alignment:** `send` always takes the SMTP `MAIL FROM` from the email itself (`email.from()`), never from `SmtpConfig`, so the envelope sender and the rendered RFC 5322 `From:` header can never disagree. `SmtpConfig`'s sender reaches the email only through `apply_default_from(&mut config.mail)` (or by passing `default_from()` to `Message::from`).
  - `Tls::Required` is STARTTLS fail-closed: never opportunistic. A server that stops advertising STARTTLS is refused.
- `pub const SMTP_DRIVER_NAME: &str = "smtp";`
- `pub fn mailer_config(config: SmtpConfig) -> MailerConfig` — `MailerConfig::custom("smtp").settings(config).into()`.
- `pub fn register_smtp_driver(drivers: &mut laravel::mail::Drivers)` — extends `"smtp"` with a factory that reads each mailer's own `SmtpConfig` settings (multiple smtp mailers can target different servers) and builds `SmtpTransport::new(config)` (mapping errors to `laravel::Error::new(500, error)`).
- `pub struct KitMailSmtpServiceProvider;` (`Debug, Default, Clone, Copy`) implementing `ServiceProvider::register` → `register_smtp_driver(app.mail())`.

Wiring example with `LaravelAuthMailer`:

```rust
use laravel::Application;
use kit_core::mail::{AuthMailConfig, AuthMailDriver, AuthMailer, LaravelAuthMailer, MagicLinkMail};
use kit_mail_smtp::{KitMailSmtpServiceProvider, SmtpConfig, SmtpTlsMode, mailer_config};

let smtp = SmtpConfig::new("smtp.example.test", 587)
    .tls(SmtpTlsMode::StartTls)
    .credentials("kit", "secret")
    .from("auth@example.test", "Kit Auth");

let app = Application::configure()
    .with_config(move |config, _| {
        config.mail.add_mailer("smtp", mailer_config(smtp.clone()));
        // DMARC: make the SMTP sender Laravel's default `From:`.
        smtp.apply_default_from(&mut config.mail);
    })
    .with_providers(|providers| {
        providers.add(KitMailSmtpServiceProvider);
    })
    .create();

app.scope(async || {
    let mailer = LaravelAuthMailer::new(
        AuthMailConfig::new(AuthMailDriver::Smtp, "auth@example.test")
            .with_from_name("Kit Auth"),
    )?;
    mailer.send_magic_link(&MagicLinkMail {
        to: "ada@example.test".to_owned(),
        magic_link_url: "https://app.example.test/magic?token=t".to_owned(),
        expires_at: None,
    }).await?;
    Ok::<_, kit_core::mail::AuthMailError>(())
}).await
```

---

## 4. Wave 1.2 Integration Guide

All four threads consume `kit-core` as-is: **do not modify `kit-core`**; add module crates/app code on top
of these contracts. Import from `kit_core::<module>::{...}` (flat re-exports also work).

| Thread | Imports from `kit-core` (+ crate) | Traits to implement / use | Invariants to uphold |
|---|---|---|---|
| **P1-Tenancy** | `tenancy::{UserId, AccountId, AccountMode, AccountKind, AccountRole, ActorContext, TenantContext, TENANT_CONTEXT_KEY, ACCOUNT_ID_CONTEXT_KEY, RLS_ACCOUNT_GUC, with_tenant_tx, current_tenant, current_account_id, tenant_cache_key, tenant_cache_get, tenant_cache_put, tenant_cache_forget, account_private_channel, account_private_channel_name, TenancyError}`, `inertia::{ActiveAccountDto, ShellProps}`, `storage::{TenantScopedStorage, StorageDriver}`, `exports::export_core_types` | `StorageDriver` (for object store driver), `ServiceProvider` adding `KitCoreServiceProvider` in `providers()`, `ModuleRegistryExt`/`PermissionRegistryExt`/`NavigationRegistryExt` | Register module descriptor with `depends_on`; run tenant-scoped writes inside `with_tenant_tx` (fail-closed GUC, never `SET LOCAL`; nested calls refuse a cross-tenant scope before writing the GUC, same-tenant nesting is idempotent); always scope storage with `TenantScopedStorage` (keys come back tenant-relative from `list` and `metadata`, so they are safe to pass back); cache keys via `tenant_cache_*` only; channel wire name = `private-` + `Channel::name()`; `AccountRole` custom slugs round-trip; `AccountMode` gates personal/org/invite flows. |
| **P1-Auth** | `mail::{AuthMailer, LaravelAuthMailer, AuthMailDriver, AuthMailConfig, AuthMailError, EmailVerificationMail, PasswordResetMail, MagicLinkMail, OrgInvitationMail}`, `tenancy::{ActorContext, UserId, AccountId, AccountKind, AccountRole}`, `i18n::LocaleContext`, `extensions::{AuditEvent, AuditHook, AuditRegistry}`, `controls::{Authorizer, ActorPermissionAuthorizer}`, `registries::{PermissionDef, ModuleDescriptor}`, SMTP mail driver: `kit_mail_smtp::{KitMailSmtpServiceProvider, SmtpConfig, SmtpTlsMode, mailer_config, SMTP_DRIVER_NAME}` | `AuthMailer` (if swapping delivery), `AuditHook`, `Authorizer` (or use `ActorPermissionAuthorizer`), `PrivacyHook` for user data export/delete/anonymize | Use `AuthMailDriver::Smtp` + configured `smtp` mailer for real delivery, and call `smtp.apply_default_from(&mut config.mail)` so `MAIL FROM`/`From:` stay DMARC-aligned; populate `ActorContext` (permissions, active account, locale, `is_platform_admin`) from the session; wildcard `*` grants all permissions; keep audit dispatch on auth events; redacted mail payload `Debug` and `SmtpCredentials` `Debug` must never be bypassed with custom logging. |
| **P1-Billing** | `billing::{BillingProvider, BillingProviderId, BillingEnvironment, ProviderCapabilities, TaxIdPolicy, Money, CurrencyCode, CountryCode, PayerMetadata, EntitlementGrant, EntitlementSourceType, BillingWebhookEvent, compute_webhook_dedup_key, compute_payload_sha256, WebhookError, BillingError, CreateCheckoutRequest, CheckoutSession, CancelSubscriptionRequest, RefundRequest, PortalRequest, PortalSession, CanonicalPayment, CanonicalSubscription, CanonicalRefund, CanonicalBillingState, PaymentStatus, PaymentKind, PaymentMethodKind, BillingInterval, SubscriptionStatus}`, `controls::{EntitlementChecker, ReleaseGate, ExperimentAssigner}`, `mail::{OrgInvitationMail, ...}` (if billing notifications), `exports::export_core_types` | `BillingProvider` (per adapter: Stripe/Polar/AbacatePay/Woovi), `EntitlementChecker`, `ReleaseGate`, `ExperimentAssigner` (separate impls) | Explicit `ProviderCapabilities` flags, never provider-name checks; webhook verify fail-closed in order (secret → signature → timestamp → environment → parse) and persist raw event with `dedup_key` under `UNIQUE (provider, environment, dedup_key)` (exclude `provider_event_id`); `Money` stays integer minor units with currency checks; `PayerMetadata` tax_id/phone stay redacted; entitlements are independent from RBAC and flags; override `capabilities_for_method`/`tax_id_policy_for` only when a method differs. |
| **P1-Frontend-CLI** | `inertia::{InertiaPage, render_page, ShellProps, AuthUserDto, ActiveAccountDto, NavItemDto, FlashLevel, FlashMessageDto, LocaleDto}`, `exports::{CORE_TYPE_FILES, export_core_types, ExportError}`, `registries::{PageContractDef, PageContractRegistry}`, `i18n::{LocaleContext, IsoDateTime}`, `tenancy::AccountMode` | `InertiaPage` (one props type per page, `const COMPONENT`), `ModuleRegistryExt`/`NavigationRegistryExt`/`PageContractRegistryExt` in module providers | Generate TS types only through `export_core_types` (all 15 files + `index.ts` barrel, deterministic bytes; never hand-edit generated files); `ShellProps` is the single shell contract (camelCase JSON); nav entries filtered/sorted by `NavigationRegistry::visible_for`; `Money.ts` uses `number` (`minorUnits`) not `bigint`; `IsoDateTime`/`UserId`/`AccountId` serialize as plain strings; page component names registered in `PageContractRegistry` must match `InertiaPage::COMPONENT`. |

Common to all four: add `KitCoreServiceProvider` from each module provider's `providers()` hook (nested
addition deduplicates to one boot); register `ModuleDescriptor` with accurate `depends_on`; declare
permissions via `PermissionDef` and navigation via `NavItemDto`; never alter `kit-core` public contracts
in a Wave 1.2 thread — raise a follow-up slice instead.

---

## 5. Known Constraints / Notes

- **`kit-mail-smtp` Tokio runtime at build time:** `SmtpTransport::new` (and thus `register_smtp_driver`
  factories resolving mailers) panics outside a Tokio runtime because `lettre`'s pool spawns its idle
  reaper on construction. Build transports inside the running app runtime.
- **`Email::to_mime()` app context:** `Transport::send` calls `Email::to_mime()` which renders the `Date`
  header from the application context; it must run inside the app scope (as `laravel::mail` always does).
- **Plaintext-only SMTP stub tests:** the current `kit-mail-smtp` test suite verifies TLS-mode
  construction and config validation without connecting; real STARTTLS/implicit-TLS handshakes are
  deferred to a live relay test. `SmtpTransport::new` still builds `TlsParameters` for TLS modes.
- **Pre-existing warning:** `unused workspace dependency kit-mail-smtp` appears until an app or workspace
  member consumes the crate (no functional impact).
- **Zero `ts-rs` parse warnings:** the five string newtypes — `UserId`, `AccountId`,
  `IsoDateTime`, `CountryCode`, `CurrencyCode` — implement `ts_rs::TS` by hand
  (`name()`/`inline()` return `"string"`) instead of `#[derive(TS)] + #[ts(type = "string")]`, because
  `ts-rs` cannot parse `#[serde(transparent)]` or `#[serde(try_from/into)]` and warns on the fallback.
  `cargo clippy`/`cargo test` emit no `ts-rs` warnings, the exported `TypeScript` contracts are
  unchanged, and **downstream Wave 1.2 DTOs need no `#[ts(inline)]`** on those fields.
- `kit-core` default feature is `postgres`; building with `--no-default-features` drops
  `with_tenant_tx` (gated by `#[cfg(feature = "postgres")]`).
- `exports.rs` `index.ts` uses `export type { Name } from './Name';` — single quotes and **no `.ts`
  extension**: a `.ts` specifier is `TS5097` under strict `tsc`/`vue-tsc` unless
  `allowImportingTsExtensions` is enabled, so the barrel matches the extensionless, double-quoted
  `import type { X } from "./X";` lines `ts-rs` writes inside each generated file.
