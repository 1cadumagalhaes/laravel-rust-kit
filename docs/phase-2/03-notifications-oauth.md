# Phase 2 — Notifications & OAuth Module Reference (Wave `P2-Notifications-OAuth`)

Source of truth: `Cargo.toml`, `Cargo.lock`, `crates/kit-notifications/**`, and
`crates/kit-oauth/**` on branch `feat/p2-notifications-oauth`. Every symbol,
table, column, constraint, index, route, environment variable, and DTO below is
verified directly against the workspace source.

This document is the technical reference for Phase 2 wave `P2-Notifications-OAuth`
and the handoff contract for Wave 2.2 (`kit-cli` + `templates/vue-shell`
integration).

---

## 1. Overview & Crate Layout

Wave `P2-Notifications-OAuth` ships two workspace crates on top of `kit-core`
with **zero edits to `kit-core`, `kit-auth`, `kit-tenancy`, or `kit-billing`**:

| Crate | Path | Default Features | Role |
|---|---|---|---|
| `kit-notifications` | `crates/kit-notifications` | `default = ["postgres"]` (`postgres = ["kit-core/postgres", "laravel-rust/database-postgres"]`) | Tenant-scoped in-app notifications: `NotificationsServiceProvider`, `NotificationsConfig`, embedded PostgreSQL 17 migrations & RLS, `NotificationsService` (dispatch, keyset pagination, read state, per-category channel preferences), `ExternalNotificationChannel` registry, Reverb broadcast payload + `/broadcasting/auth` channel authorization, `NotificationsPrivacyHook`, Inertia/JSON HTTP routes, and `ts-rs` DTO exports. |
| `kit-oauth` | `crates/kit-oauth` | `default = ["postgres"]` (`postgres = ["kit-core/postgres", "laravel-rust/database-postgres"]`) | External OAuth 2.0 account connections (strictly separate from `kit-auth` social login): `OAuthServiceProvider`, `OAuthConfig`, embedded PostgreSQL 17 migrations & RLS, AES-256-GCM envelope encryption (`OAuthTokenKeyring`, AAD binding, key rotation), PKCE S256 + single-use CSRF state, `StandardOAuth2Provider` / `FakeOAuthProvider` adapters, `OAuthConnectionService`, `OAuthAuditHook`, `OAuthPrivacyHook`, HTTP routes, and `ts-rs` DTO exports. |

Key workspace and dependency invariants:

- Root `Cargo.toml` `members` includes `crates/kit-notifications` and
  `crates/kit-oauth` (alongside `crates/kit-auth`, `crates/kit-billing`,
  `crates/kit-billing-abacatepay`, `crates/kit-billing-stripe`,
  `crates/kit-core`, `crates/kit-integration-tests`, `crates/kit-mail-smtp`,
  `crates/kit-tenancy`, `tools/kit-cli`).
- `[workspace.dependencies]` adds:
  - `kit-notifications = { path = "crates/kit-notifications" }`
  - `kit-oauth = { path = "crates/kit-oauth" }`
- `Cargo.lock` records two new packages: `kit-notifications` and `kit-oauth`
  (dependency lists in `Cargo.lock` match the manifests verbatim; `kit-tenancy`
  and `axum`/`tempfile`/`tokio` are dev-dependencies only).
- Workspace constants inherited by both crates: `version = "0.1.0"`,
  `edition = "2024"`, `rust-version = "1.99"`, `license = "MIT"`,
  `publish = false`, `resolver = "3"`, and `[lints] workspace = true`.
- Both crates have identical `build.rs`:
  `println!("cargo:rerun-if-changed=database/migrations");` so
  `laravel::db::migrations!(pub fn migrations = "database/migrations")` rebuilds
  when migration files are added or removed.
- **Feature flags:** both default to `postgres`, enabling
  `kit-core/postgres` and `laravel-rust/database-postgres`.
  - `kit-notifications`: modules `broadcast`, `channels`, `dto`, `error`,
    `exports`, `hooks`, `http`, `provider`, `service` all compile without the
    feature; DB-backed paths return `NotificationError::Database("postgres feature is disabled")`.
    `PostgresMembershipAuthorizer` and `migrations` are `#[cfg(feature = "postgres")]`.
  - `kit-oauth`: `http` and `service` modules, `register_web_routes`, `migrations`,
    and the `service::*` re-exports (`AUDIT_*`, `AuthorizationStart`,
    `CallbackOutcome`, `DecryptedOAuthTokens`, `KeyRotationReport`,
    `OAuthConnectionService`, `RevokeOutcome`) are `#[cfg(feature = "postgres")]`.
- **Pure-Rust dependencies:**
  - `kit-notifications`: `kit-core`, `laravel-rust`, `ts-rs`, `uuid`, `jiff`,
    `serde`, `serde_json`, `thiserror`, `async-trait`, `tracing`, `http`, and
    `base64 = "0.23"`. Dev: `tokio`, `tempfile`, `kit-tenancy`.
  - `kit-oauth`: the same workspace set plus `sha2`, `hex`,
    `aes-gcm = { version = "0.11", default-features = false, features = ["aes", "alloc"] }`,
    `base64 = "0.23"`, `getrandom = "0.4"`, `subtle = "2"`, `zeroize = "1.9"`,
    `url = "2"`, and
    `reqwest = { version = "0.13", default-features = false, features = ["rustls", "json"] }`.
    Dev: `tokio`, `tempfile`, `axum = "0.8"`.
- **Zero `unsafe`:**
  - `crates/kit-notifications/src/lib.rs:8` — `#![forbid(unsafe_code)]`
  - `crates/kit-oauth/src/lib.rs:20` — `#![forbid(unsafe_code)]`
- **Forbidden-dependency audit:** `ZERO_FORBIDDEN_DEPS` — no `native-tls`,
  `openssl-sys`, `ring`, or `openssl` anywhere in the dependency graph; HTTP
  uses `reqwest` + `rustls`, crypto uses `aes-gcm` + `subtle` + `zeroize` +
  `getrandom` + `sha2`.
- **Closed-scope confirmation:** the diff over `tools/kit-cli`,
  `templates/vue-shell`, `crates/kit-core`, `crates/kit-auth`,
  `crates/kit-tenancy`, and `crates/kit-billing` is empty. Workspace edits are
  limited to `Cargo.toml` (+4 lines: two members, two workspace dependencies)
  and `Cargo.lock` (two packages); the rest of the change is the two new crate
  trees and this document.
- **Expected manifest warnings:** `cargo clippy` reports
  `cargo::unused_workspace_dependencies` for `kit-notifications` and
  `kit-oauth` at `Cargo.toml:36:1` / `Cargo.toml:37:1` because no consumer crate
  references them yet; these clear in Wave 2.2 when `kit-cli` and
  `kit-integration-tests` wire the crates.

---

## 2. `kit-notifications` Contract Reference

Defined in `crates/kit-notifications/src/**` and re-exported from
`kit_notifications`.

### 2.1 `NotificationsServiceProvider`, Constants & `NotificationsConfig`

Constants in `crates/kit-notifications/src/provider.rs`:

- `MODULE_ID: &str = "notifications"`
- `PERMISSION_READ: &str = "notifications.read"`
- `PERMISSION_MANAGE: &str = "notifications.manage"`
- `DEFAULT_ROUTE_PREFIX: &str = "/notifications"`
- `DEFAULT_PAGE_SIZE: u32 = 20`
- `MAX_PAGE_SIZE: u32 = 100`

`NotificationCategoryDef` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`,
`#[serde(rename_all = "camelCase")]`): `key: String`, `label: String`,
`description: Option<String>`, `default_in_app: bool`; constructor
`NotificationCategoryDef::new(key, label, description, default_in_app)`.

`NotificationsConfig` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`,
`camelCase`):

| Field | Type | Default | Purpose |
|---|---|---|---|
| `route_prefix` | `String` | `"/notifications"` | Nav item href and Inertia redirect base. |
| `default_page_size` | `u32` | `20` (`DEFAULT_PAGE_SIZE`) | Page size when `limit` is omitted. |
| `max_page_size` | `u32` | `100` (`MAX_PAGE_SIZE`) | Upper clamp for requested limits. |
| `broadcast_enabled` | `bool` | `true` | Whether commit-time `notification.created` Reverb broadcasts are published. |
| `categories` | `Vec<NotificationCategoryDef>` | `system`, `account.security`, `billing` (all `default_in_app: true`, with descriptions `"Product and maintenance announcements."`, `"Sign-in and security activity alerts."`, `"Invoices, payment, and subscription updates."`) | UI catalog metadata only (labels, descriptions, defaults rendered in page props). Dispatch and preference writes validate category slugs against the canonical regex `^[a-z][a-z0-9_.-]{0,63}$`, not membership in this list. |

Methods:

- `effective_page_size(&self, requested: Option<u32>) -> u32`: returns
  `requested.unwrap_or(default_page_size).clamp(1, max_page_size.max(1))`.
- `category(&self, key: &str) -> Option<&NotificationCategoryDef>`.

`pub struct NotificationsServiceProvider;` (`Debug, Clone, Copy, Default`):

- **`providers`:** adds `KitCoreServiceProvider` (deduplicated by `TypeId` in
  `Providers::expand`).
- **`config`:** sets `NotificationsConfig::default()`.
- **`register`:** reads the resolved `NotificationsConfig` and registers:
  - Migrations (`#[cfg(feature = "postgres")]`): `app.migrations().add(migrations())`.
  - Module descriptor: `ModuleDescriptor::new("notifications", env!("CARGO_PKG_VERSION"), [] as [&str; 0])`.
  - Permissions:
    - `PermissionDef::new("notifications.read", "notifications", "View in-app notifications and notification preferences")`
    - `PermissionDef::new("notifications.manage", "notifications", "Mark notifications read and manage notification preferences")`
  - Navigation item: `NavItemDto::new(MODULE_ID, MODULE_ID, "Notifications", route_prefix, "bell", Some("notifications.read"), 30)` (id `notifications`, module `notifications`, icon `bell`, order `30`).
  - Page contracts:
    - `PageContractDef::new(NotificationsIndexPageProps::COMPONENT, "NotificationsIndexPageProps", MODULE_ID)` → component `Notifications/Index`.
    - `PageContractDef::new(NotificationsPreferencesPageProps::COMPONENT, "NotificationsPreferencesPageProps", MODULE_ID)` → component `Notifications/Preferences`.
  - Privacy hook: `Arc::new(NotificationsPrivacyHook::new())`.
  - Container instances: `NotificationsConfig`, `ExternalNotificationChannelRegistry::new()`, and `NotificationsService::new(notifications_config, registry)`.
  - **Not registered here:** no audit hook, no broadcast channel registration, no
    `ChannelAuthorizerService` binding, no external channel adapters. Wave 2.2
    (or the host) must bind `ChannelAuthorizerService` and call
    `register_broadcast_channels(&mut channels)` (see §6).
- **`boot`:** resolves `NotificationsConfig`, `NotificationsService`, and
  `ExternalNotificationChannelRegistry` from the container.

### 2.2 PostgreSQL 17 Schema & RLS

Embedded migrations in `crates/kit-notifications/database/migrations/`:

1. `2026_12_20_000030_create_notifications_tables.rs` — 2 tables, 4 indexes, CHECK constraints.
2. `2026_12_20_000031_create_notifications_rls.rs` — `ENABLE`/`FORCE` RLS, `tenant_isolation` policies, `REVOKE ALL FROM PUBLIC`, conditional `app_user` grants, conditional idempotent foreign keys.

All rows use `UUID PRIMARY KEY` populated with UUIDv7 (`Uuid::now_v7()`).

#### 2.2.1 Tables

**`notifications`** (tenant + user scoped, RLS):

| Column | DDL |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `account_id` | `UUID NOT NULL` |
| `user_id` | `UUID NOT NULL` |
| `category` | `TEXT NOT NULL CHECK (category ~ '^[a-z][a-z0-9_.-]{0,63}$')` |
| `kind` | `TEXT NOT NULL CHECK (kind ~ '^[a-z][a-z0-9_.-]{0,63}$')` |
| `title` | `TEXT NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200)` |
| `body` | `TEXT NOT NULL DEFAULT '' CHECK (char_length(body) <= 4000)` |
| `action_url` | `TEXT CHECK (action_url IS NULL OR char_length(action_url) <= 2048)` |
| `payload` | `JSONB NOT NULL DEFAULT '{}'::jsonb` |
| `dedup_key` | `TEXT` (nullable) |
| `read_at` | `TIMESTAMPTZ` (nullable) |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |

Indexes:

- `idx_notifications_account_user_created` on `notifications (account_id, user_id, created_at DESC, id DESC)`.
- `idx_notifications_account_user_unread` on `notifications (account_id, user_id) WHERE read_at IS NULL`.
- `uq_notifications_account_user_dedup` — `UNIQUE INDEX ... ON notifications (account_id, user_id, dedup_key) WHERE dedup_key IS NOT NULL`.

**`notification_preferences`** (tenant + user scoped, RLS):

| Column | DDL |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `account_id` | `UUID NOT NULL` |
| `user_id` | `UUID NOT NULL` |
| `category` | `TEXT NOT NULL CHECK (category ~ '^[a-z][a-z0-9_.-]{0,63}$')` |
| `channel` | `TEXT NOT NULL CHECK (channel ~ '^[a-z][a-z0-9_-]{0,63}$')` (note: digits/underscore/hyphen only; **no dot**) |
| `enabled` | `BOOLEAN NOT NULL DEFAULT true` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |

Constraints/indexes:

- `UNIQUE (account_id, user_id, category, channel)` (also the `ON CONFLICT` target for preference upserts).
- `idx_notification_preferences_account_user` on `notification_preferences (account_id, user_id)`.

#### 2.2.2 RLS, Grants & Conditional Foreign Keys

`2026_12_20_000031_create_notifications_rls.rs` executes, in order:

1. `ALTER TABLE notifications ENABLE ROW LEVEL SECURITY`; `ALTER TABLE notifications FORCE ROW LEVEL SECURITY`; `CREATE POLICY tenant_isolation ON notifications USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid) WITH CHECK (...same...)`.
2. The identical three statements on `notification_preferences`.
3. `REVOKE ALL ON notifications, notification_preferences FROM PUBLIC`.
4. Conditional grant inside `DO $$ ... $$`:
   `IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN GRANT SELECT, INSERT, UPDATE, DELETE ON notifications, notification_preferences TO app_user; END IF;`
5. Conditional idempotent foreign keys inside `DO $$ ... $$`, each guarded by
   `IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = '...')`:
   - If `to_regclass('public.accounts') IS NOT NULL`:
     - `fk_notifications_account_id`: `notifications.account_id → accounts(id) ON DELETE CASCADE`.
     - `fk_notification_preferences_account_id`: `notification_preferences.account_id → accounts(id) ON DELETE CASCADE`.
   - If `to_regclass('public.users') IS NOT NULL`:
     - `fk_notifications_user_id`: `notifications.user_id → users(id) ON DELETE CASCADE`.
     - `fk_notification_preferences_user_id`: `notification_preferences.user_id → users(id) ON DELETE CASCADE`.

The tenant predicate is fail-closed for both roles: `NULLIF(current_setting('app.current_account_id', true), '')::uuid` yields `NULL` when unset, so no row matches `account_id = NULL`.

### 2.3 Reverb Broadcasting & Channel Authorization

Defined in `crates/kit-notifications/src/broadcast.rs`.

Constants:

- `NOTIFICATIONS_CHANNEL_TOPIC: &str = "notifications"`
- `BROADCAST_CHANNEL_PATTERN: &str = "account.{account_id}.notifications"`
- `EVENT_NOTIFICATION_CREATED: &str = "notification.created"`

Channel builders:

- `notifications_channel(account_id: AccountId) -> laravel::Result<laravel::broadcast::Channel>`
  delegates to `kit_core::tenancy::account_private_channel(account_id, "notifications")`.
  `Channel::name()` yields the **logical** name
  `account.{account_id}.notifications` (no `private-` prefix).
- `notifications_channel_wire_name(account_id: AccountId) -> Result<String, kit_core::tenancy::TenancyError>`
  delegates to `kit_core::tenancy::account_private_channel_name` and yields the
  **wire** name `private-account.{account_id}.notifications`.

`NotificationBroadcastPayload` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`, `camelCase`):
`notificationId: Uuid`, `accountId: AccountId`, `userId: UserId`,
`category: String`, `kind: String`, `title: String`, `body: String`,
`actionUrl: Option<String>`, `payload: serde_json::Value`,
`unreadCount: u32`, `createdAt: IsoDateTime`.

`publish_notification_created(account_id: AccountId, payload: &NotificationBroadcastPayload) -> Result<(), NotificationError>`
builds the logical channel and calls:

```rust
laravel::broadcast::private(channel.name())
    .send(EVENT_NOTIFICATION_CREATED, payload)
    .await
```

The event is sent on the logical name (the broadcasting driver adds the
`private-` prefix); errors map to `NotificationError::Broadcast`.

Channel authorization:

- `#[async_trait] pub trait NotificationChannelAuthorizer: Debug + Send + Sync`
  with `async fn is_member(&self, user_id: UserId, account_id: AccountId) -> Result<bool, NotificationError>`.
- `ChannelAuthorizerService` (`Clone`, custom `Debug` via `finish_non_exhaustive`):
  `new(Arc<dyn NotificationChannelAuthorizer>)`,
  `from_authorizer<A: NotificationChannelAuthorizer + 'static>(A)`, and
  `async fn is_member(user_id, account_id)` delegating to the inner authorizer.
- `#[cfg(feature = "postgres")] pub struct PostgresMembershipAuthorizer;`
  (`Debug, Clone, Copy, Default`) implements the trait by running
  `SELECT COALESCE(app_account_role({user_uuid}, {account_uuid}), '')` and
  returning `Ok(!role.is_empty())`.
- `register_broadcast_channels(channels: &mut Channels)` registers
  `channels.private(BROADCAST_CHANNEL_PATTERN, authorize_notifications_channel)`.

`authorize_notifications_channel(Params(account_id): Params<String>, request: Request) -> laravel::Result<bool>`
**always fails closed (`Ok(false)`)** in this exact order:

1. `AccountId::parse(&account_id)` fails → `Ok(false)`.
2. No `ActorContext` extension → `Ok(false)`.
3. `!actor.is_authenticated()` or `!actor.has_permission(PERMISSION_READ)` or `actor.user_id.is_none()` → `Ok(false)`.
4. A `TenantContext` extension is present and `tenant.account_id != target_account_id || tenant.user_id != user_id` → `Ok(false)`.
5. Resolve `ChannelAuthorizerService` from the container. Resolution failure
   (including the authorizer never being bound) logs
   `tracing::warn!(account_id, error, "notification channel authorizer unavailable; denying subscription")`
   and returns `Ok(false)`; there is **no** fallback to
   `actor.active_account_id`/`TenantContext`.
6. Call `authorizer.is_member(user_id, target_account_id)`: `Ok(is_member)`
   returns that boolean; `Err(error)` logs
   `tracing::warn!(account_id, error, "notification channel membership lookup failed; denying subscription")`
   and returns `Ok(false)`.

The function never returns `Err`; authorizer resolution and lookup failures
are logged and denied.

### 2.4 External Notification Channels & Dispatch Semantics

Defined in `crates/kit-notifications/src/channels.rs` and `src/service.rs`.

Constants:

- `CHANNEL_IN_APP: &str = "in_app"`
- `RESERVED_AUTH_MAIL_CHANNEL: &str = "auth_mail"`
- `pub const MAX_CHANNEL_KEY_LEN: usize = 64` (module `channels`, not re-exported at crate root)
- Service limits in `service.rs`: `MAX_TITLE_CHARS = 200`, `MAX_BODY_CHARS = 4000`, `MAX_ACTION_URL_CHARS = 2048`, `MAX_KEY_CHARS = 64`, `MAX_DEDUP_KEY_CHARS = 255`.

Strict separation: transactional auth mail (`auth_mail`) never passes through
this registry and stays on `kit_core::mail::AuthMailer`. `in_app` is the built-in
database channel and is likewise rejected by the external registry.

`is_valid_channel_key(value: &str) -> bool` mirrors
`^[a-z][a-z0-9_-]{0,63}$` (first char ASCII lowercase, length ≤ 64, remaining
chars ASCII lowercase/digit/`_`/`-`).

`ExternalNotificationMessage` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`, `camelCase`):
`notificationId: Option<Uuid>`, `accountId: AccountId`, `userId: UserId`,
`category`, `kind`, `title`, `body`, `actionUrl: Option<String>`,
`payload: serde_json::Value`, `createdAt: IsoDateTime`.

`ExternalChannelError` (`Debug, Clone, PartialEq, Eq, thiserror::Error` with
`#[error("{message}")]`): `{ pub message: String }`, constructor
`ExternalChannelError::new(message)`.

`#[async_trait] pub trait ExternalNotificationChannel: Debug + Send + Sync`:

- `fn channel_key(&self) -> &'static str` — stable key stored in `notification_preferences.channel`.
- `fn display_name(&self) -> &'static str`.
- `fn default_enabled(&self) -> bool` (default `false`).
- `async fn deliver(&self, message: &ExternalNotificationMessage) -> Result<(), ExternalChannelError>`.

`ExternalNotificationChannelRegistry` (`Clone, Default`; `Debug` prints channel
keys only) backed by `BTreeMap<String, Arc<dyn ExternalNotificationChannel>>`:

- `new()` — empty registry (zero external channels by default).
- `register(channel: Arc<dyn ExternalNotificationChannel>) -> Result<(), NotificationError>`:
  - invalid key → `NotificationError::InvalidInput("channel key `{key}` must match ^[a-z][a-z0-9_-]{0,63}$")`
  - `in_app` → `NotificationError::ChannelConflict("channel key `in_app` is reserved for the built-in in-app channel")`
  - `auth_mail` → `NotificationError::ChannelConflict("channel key `auth_mail` is reserved for transactional auth mail")`
  - duplicate → `NotificationError::ChannelConflict("channel key `{key}` is already registered")`
- `contains(key) -> bool`, `keys() -> Vec<String>` (sorted), `all() -> Vec<Arc<dyn ExternalNotificationChannel>>` (sorted by key).

Built-in channel implementations:

- `NoopExternalChannel` (`Debug, Clone, Copy, Default`, `const fn new(key, display_name, default_enabled)`): `deliver` always returns `Ok(())`.
- `RecordingExternalChannel` (`Clone`, custom `Debug` via `finish_non_exhaustive`, `new(key, display_name, default_enabled)`): thread-safe `Arc<Mutex<...>>`; `set_failure(Option<&str>)` injects a failure message, `deliveries() -> Vec<ExternalNotificationMessage>`, `delivery_count() -> usize`; when failing, `deliver` returns that message as `ExternalChannelError` without recording.

Service inputs/outputs:

- `DispatchNotificationInput` (`camelCase`): `account_id`, `user_id`, `category`, `kind`, `title`, `body` (default `""`), `action_url: Option<String>`, `payload` (default `{}`), `dedup_key: Option<String>`, `bypass_preferences: bool` (default `false`).
- `ExternalChannelDelivery` (`camelCase`): `channel: String`, `delivered: bool`, `error: Option<String>`.
- `DispatchOutcome` (`Debug, Clone, PartialEq`, no `Serialize`): `notification: Option<NotificationDto>`, `notification_id: Option<Uuid>`, `deduplicated: bool`, `in_app_enabled: bool`, `unread_count: u32`, `broadcast: bool`, `broadcast_error: Option<String>`, `external_deliveries: Vec<ExternalChannelDelivery>`.
- `ListNotificationsQuery` (`Default`, `camelCase`): `cursor: Option<String>`, `limit: Option<u32>`, `unread_only: bool`, `category: Option<String>`.
- `NotificationsPage` (`Debug, Clone, PartialEq`): `items`, `next_cursor`, `has_more`, `unread_count`.
- `UpsertPreferenceInput` (`camelCase`): `category`, `channel`, `enabled`.

`NotificationsService` (`Debug, Clone`; holds `NotificationsConfig` and
`ExternalNotificationChannelRegistry`): `new(config, channels)`, `config()`,
`channels()`, plus:

1. `dispatch(&self, input: DispatchNotificationInput) -> Result<DispatchOutcome, NotificationError>`
   - **Validation (all fail with `InvalidInput`):** category/kind match
     `^[a-z][a-z0-9_.-]{0,63}$`; title 1..=200 chars with no control
     characters; body ≤ 4000 chars with no control characters except `\n`, `\r`,
     `\t`; `action_url` via `validate_action_url`; `payload` must be a JSON
     object; `dedup_key` trimmed, empty becomes `None`, non-empty ≤ 255 chars.
   - **Transaction 1 (`with_tenant_tx`):** loads
     `notification_preferences` for `(account_id, user_id, category)` into a
     `BTreeMap<channel, enabled>`; `in_app_enabled = bypass_preferences || preferences["in_app"].unwrap_or(true)`;
     when enabled inserts the row with
     `ON CONFLICT (account_id, user_id, dedup_key) WHERE dedup_key IS NOT NULL DO NOTHING RETURNING ...`
     (no returned row → `deduplicated = true`); counts unread rows for the
     user and commits.
   - **Commit-before-broadcast:** only when the row was persisted,
     `config.broadcast_enabled` is true, and not deduplicated, publishes
     `notification.created` to the account private channel. A broadcast failure
     after commit is logged via
     `tracing::warn!(notification_id, account_id, error, "notification broadcast failed after commit")`,
     leaves `broadcast = false`, records `broadcast_error = Some(error.to_string())`,
     and does **not** fail the dispatch or skip external channels. `dispatch`
     never returns `NotificationError::Broadcast`; only a direct call to
     `publish_notification_created` surfaces that variant.
   - **External delivery:** only when not deduplicated, and runs even after a
     post-commit broadcast failure; iterates `channels.all()`, resolves
     `enabled = preferences.get(key).copied().unwrap_or(channel.default_enabled())`,
     skips disabled channels, calls `deliver`. Failures are logged via
     `tracing::warn!(channel, notification_id, error, "external notification channel delivery failed")`
     and pushed as `ExternalChannelDelivery { delivered: false, error }`;
     **external failures never roll back the committed in-app row** and never
     fail the dispatch.
2. `list(account_id, user_id, query) -> Result<NotificationsPage, NotificationError>`
   - Validates category if present; rejects `limit == Some(0)` with
     `InvalidInput("limit must be greater than zero")`; clamps limit via
     `effective_page_size`; decodes opaque cursor
     (`URL_SAFE_NO_PAD` base64 of `{rfc3339}|{uuid}`, invalid → `InvalidInput("invalid cursor")`).
   - Keyset pagination: `WHERE account_id AND user_id AND (NOT unread_only OR read_at IS NULL) AND (category IS NULL OR category = ...) AND (cursor IS NULL OR (created_at, id) < (cursor_ts, cursor_id)) ORDER BY created_at DESC, id DESC LIMIT limit + 1`; returns `has_more`, `next_cursor` (encoding last item when `has_more`), and total `unread_count`.
3. `unread_count(account_id, user_id) -> Result<u32, NotificationError>`.
4. `mark_read(account_id, user_id, notification_id) -> Result<NotificationDto, NotificationError>` — idempotent `SET read_at = COALESCE(read_at, now())` scoped by account+user+id; missing row → `NotificationError::NotFound`.
5. `mark_all_read(account_id, user_id, category: Option<&str>) -> Result<u64, NotificationError>` — updates unread rows, optionally one category, returns rows affected.
6. `list_preferences(account_id, user_id) -> Result<Vec<NotificationPreferenceDto>, NotificationError>` — ordered `category ASC, channel ASC`.
7. `upsert_preference(account_id, user_id, input)` — validates category and
   channel (rejects `auth_mail` with `ChannelConflict`), then
   `INSERT ... ON CONFLICT (account_id, user_id, category, channel) DO UPDATE SET enabled = EXCLUDED.enabled, updated_at = now() RETURNING ...`.
8. `upsert_preferences_batch(account_id, user_id, inputs)` — validates all inputs first (`category` and `channel`), then performs every upsert atomically inside a **single** `with_tenant_tx`; any failure rolls back the whole batch.
9. `delete_preference(account_id, user_id, category, channel) -> Result<bool, NotificationError>`.
10. `index_page_props(account_id, user_id, query, can_manage) -> Result<NotificationsIndexPageProps, NotificationError>`.
11. `preferences_page_props(account_id, user_id, can_manage) -> Result<NotificationsPreferencesPageProps, NotificationError>`.

Pure helpers exported from `service.rs`:
`is_valid_category_key`, `validate_action_url`. `validate_action_url` rejects
empty, > 2048 chars, any control/whitespace/`\`, case-insensitive
`javascript:`/`data:`/`vbscript:` schemes, protocol-relative `//`, and anything
that is not a single-slash relative path or `http://`/`https://` URL.

`NotificationError` variants (`crates/kit-notifications/src/error.rs`):

| Variant | `Display` |
|---|---|
| `InvalidInput(String)` | `invalid notification input: {0}` |
| `NotFound` | `notification not found` |
| `ChannelConflict(String)` | `notification channel conflict: {0}` |
| `Forbidden` | `notification operation forbidden` |
| `Database(String)` | `notification database error: {0}` |
| `Broadcast(String)` | `notification broadcast error: {0}` |
| `ExternalChannel { channel: String, message: String }` | `external notification channel `{channel}` failed: {message}` |

### 2.5 HTTP Routes

Defined in `crates/kit-notifications/src/http.rs`, registered by
`register_web_routes(route: &mut Router)`. Mount behind authentication and
tenant-resolution middleware that inserts `ActorContext` and `TenantContext`.
Paths are hard-coded (not derived from `config.route_prefix`); the configured
route prefix is used only for nav and redirect targets.

| Method | Path | Permission | Handler behavior |
|---|---|---|---|
| `GET` | `/notifications` | `notifications.read` | Parses query (`cursor`, `limit` (positive `u32` else `422 "invalid limit"`), `unread_only`/`unreadOnly` (`""/0/false/off/no` → false, `1/true/on/yes` → true, else `422 "invalid unread_only flag"`), `category`), returns `render_page(NotificationsIndexPageProps)` (Inertia component `Notifications/Index`). |
| `GET` | `/notifications/unread-count` | `notifications.read` | JSON `{ "unreadCount": <u32> }`. |
| `GET` | `/notifications/preferences` | `notifications.read` | `render_page(NotificationsPreferencesPageProps)` (Inertia component `Notifications/Preferences`). |
| `POST` | `/notifications/read-all` | `notifications.manage` | Empty/whitespace-only body (or omitted content) defaults to `category: None`; a non-empty malformed JSON body → `400 "invalid request body"`. Optional `category` (missing/null → none, string → filter, other → `422 "category must be a string"`). Inertia request (`x-inertia` header) → `303 See Other` to `route_prefix.trim_end_matches('/')`; JSON → `{ "updated": n, "unreadCount": n }`. |
| `POST` | `/notifications/{id}/read` | `notifications.manage` | Invalid UUID → `404 "notification not found"`. Inertia → `303` to `route_prefix.trim_end_matches('/')`; JSON → `NotificationDto`. |
| `PUT` / `PATCH` | `/notifications/preferences` | `notifications.manage` | Body is a single preference object or `{ "preferences": [ ... ] }` (non-array → `422`; empty array → `InvalidInput`). Each preference requires `category`, `channel`, and `enabled` (bool or `"true"/"1"/"on"` / `"false"/"0"/"off"`). Invalid JSON → `400 "invalid request body"`. Inertia → `303` to `{route_prefix.trim_end_matches('/')}/preferences`; JSON → `{ "preferences": [...] }`. |

Context gate (`require_context`):

- Missing `ActorContext`, `!actor.is_authenticated()`, or `actor.user_id.is_none()` → `401 { "error": "authentication required" }`.
- Missing `TenantContext` → `403 { "error": "active account required" }`.
- `tenant.user_id != user_id`, or `actor.active_account_id` is set and differs from `tenant.account_id` → `403 { "error": "forbidden" }`.
- Missing required permission → `403 { "error": "forbidden" }`.
- `can_manage` is computed as `actor.has_permission("notifications.manage")` for page props.

Error mapping (`notification_error_response`) returns static JSON
`{ "error": "..." }`:

| Error | Status | Message |
|---|---|---|
| `InvalidInput` | `422` | `invalid notification input` |
| `NotFound` | `404` | `notification not found` |
| `ChannelConflict` | `409` | `notification channel conflict` |
| `Forbidden` | `403` | `forbidden` |
| `Database` | `500` | `internal notification error` |
| `Broadcast` | `502` | `notification broadcast failed` |
| `ExternalChannel` | `502` | `external notification channel failed` |

Inertia redirects use `laravel::http::Redirect::to(target).status(StatusCode::SEE_OTHER)` (empty target maps to `"/"`).

### 2.6 `NotificationsPrivacyHook`

Defined in `crates/kit-notifications/src/hooks.rs` (`Debug, Clone, Copy, Default`,
`const fn new()`), implements `kit_core::extensions::PrivacyHook` with
`module_id() == "notifications"`.

- **`export(&PrivacySubject)`:** without `subject.account_id` returns empty
  records `{ "notifications": [], "preferences": [] }`. Otherwise reads all
  `notifications` for `(account_id, user_id)` ordered `created_at ASC, id ASC`
  and `notification_preferences` ordered `category ASC, channel ASC` inside
  `with_tenant_tx`, returning `PrivacyExportBundle { module_id: "notifications", records: { "notifications": [...], "preferences": [...] } }`. Exported notification rows serialize snake_case fields (`id`, `account_id`, `user_id`, `category`, `kind`, `title`, `body`, `action_url`, `payload`, `dedup_key`, `read_at`, `created_at`); preference rows serialize `id`, `account_id`, `user_id`, `category`, `channel`, `enabled`, `created_at`, `updated_at`.
- **`anonymize(&PrivacySubject)`:** without `account_id` returns
  `records_affected: 0`. Otherwise updates notifications for
  `(account_id, user_id)` where not already scrubbed (the predicate also checks
  `dedup_key IS NOT NULL`): `title = '[redacted]', body = '', action_url = NULL,
  payload = '{}'::jsonb, dedup_key = NULL`; deletes that user's
  `notification_preferences`; `records_affected` is the sum of both
  `rows_affected()` values. Other users in the same account are untouched.
- **`delete(&PrivacySubject)`:** without `account_id` returns
  `records_affected: 0`. Otherwise deletes all `notifications` and
  `notification_preferences` rows for `(account_id, user_id)`, returning the sum.
- DB errors map to `PrivacyError::HookFailed { module_id: "notifications", operation, message }`; `postgres`-disabled builds return the same with `"postgres feature is disabled"`.

### 2.7 `ts-rs` Exports & DTOs

`NOTIFICATIONS_TYPE_FILES: [&str; 7]` (alphabetical):

1. `NotificationCategoryDto.ts`
2. `NotificationChannelDto.ts`
3. `NotificationDto.ts`
4. `NotificationPreferenceDto.ts`
5. `NotificationsIndexPageProps.ts`
6. `NotificationsPageMetaDto.ts`
7. `NotificationsPreferencesPageProps.ts`

`export_notifications_types(out_dir: &Path) -> Result<Vec<String>, ExportError>`
creates `out_dir`, exports all 7 files via `ts_rs::Config::new().with_out_dir`,
then writes the **`notifications.ts`** barrel (never `index.ts`, so it coexists
with `kit_core::exports::export_core_types`). Header:
`// @generated by kit-notifications — DO NOT EDIT MANUALLY.`; each line is
`export type { <Name> } from './<Name>';` (extensionless single quotes, no
`.ts` suffix). Returns the sorted list of 8 filenames including
`notifications.ts`. Output is byte-for-byte deterministic and contains **zero
`bigint`**.

DTOs (`crates/kit-notifications/src/dto.rs`, all `camelCase`, `Uuid` fields typed
as `string`, no `bigint`):

- `NotificationDto` — `id: string`, `accountId: AccountId`, `userId: UserId`, `category`, `kind`, `title`, `body`, `actionUrl: Option<String>`, `payload: Record<string, unknown>`, `dedupKey: Option<String>`, `readAt: Option<IsoDateTime>`, `createdAt: IsoDateTime`.
- `NotificationPreferenceDto` — `id: string`, `accountId`, `userId`, `category`, `channel`, `enabled`, `createdAt`, `updatedAt`.
- `NotificationCategoryDto` — `key`, `label`, `description: Option<String>`, `defaultInApp`.
- `NotificationChannelDto` — `key`, `displayName`, `defaultEnabled`.
- `NotificationsPageMetaDto` — `unreadCount: number`, `hasMore`, `nextCursor: Option<String>`, `limit: number`.
- `NotificationsIndexPageProps` — `notifications`, `meta`, `categories`, `channels`, `canManage`; `impl InertiaPage { const COMPONENT: &'static str = "Notifications/Index"; }`.
- `NotificationsPreferencesPageProps` — `preferences`, `categories`, `channels`, `canManage`; `impl InertiaPage { const COMPONENT: &'static str = "Notifications/Preferences"; }`.

`NotificationsService::channels_dto()` always prepends the built-in in-app
channel `{ key: "in_app", displayName: "In-app", defaultEnabled: true }` before
registered external channels in alphabetical key order.

---

## 3. `kit-oauth` Contract Reference

Defined in `crates/kit-oauth/src/**` and re-exported from `kit_oauth`.

### 3.1 Separation, `OAuthServiceProvider`, Constants & `OAuthConfig`

**Strict separation:** this crate is **not** social login — `kit-auth` signs
users in, while `kit-oauth` connects a tenant's external provider accounts and
keeps their tokens envelope-encrypted and tenant-isolated. There are
deliberately no generic business API clients: `OAuthConnectionProvider` only
builds an authorization URL, redeems a code, refreshes a grant, and revokes a
token. Nothing here reads mail, files, or any provider resource.

Constants in `crates/kit-oauth/src/provider.rs`:

- `MODULE_ID: &str = "oauth"`
- `PERMISSION_READ: &str = "integrations.read"`
- `PERMISSION_MANAGE: &str = "integrations.manage"`
- `DEFAULT_ROUTE_PREFIX: &str = "/settings/connections"`
- `DEFAULT_CALLBACK_BASE_PATH: &str = "/oauth/connections"`
- `DEFAULT_STATE_TTL_SECS: u64 = 600`

`OAuthConfig` (`Debug, Clone, PartialEq, Eq, Serialize, Deserialize`; **no**
`rename_all`, fields keep snake_case JSON names):

| Field | Type | Default | Purpose |
|---|---|---|---|
| `route_prefix` | `String` | `"/settings/connections"` | Nav href, Inertia page path, and redirect target after callback/refresh/revoke. |
| `callback_base_path` | `String` | `"/oauth/connections"` | Declared callback base path (registered routes are hard-coded at `/oauth/connections/...`; the field is not read by handlers in this wave). |
| `state_ttl_secs` | `u64` | `600` | Authorization-state lifetime, clamped to `60..=900` by `clamped_state_ttl_secs()`. |
| `allowed_redirect_origins` | `Vec<String>` | `[]` | **Fail-closed:** a redirect URI is rejected with `InvalidRedirectUri` unless its origin matches an entry (trailing `/` trimmed on both sides). An empty list therefore accepts **no** redirect URI; every deployment must configure its origins explicitly. |

`clamped_state_ttl_secs(&self) -> u64` returns `self.state_ttl_secs.clamp(60, 900)`.

`pub struct OAuthServiceProvider;` (`Debug, Clone, Copy, Default`):

- **`providers`:** adds `KitCoreServiceProvider`.
- **`config`:** sets `OAuthConfig::default()`.
- **`register`:** reads `OAuthConfig` and registers:
  - Migrations (`#[cfg(feature = "postgres")]`): `app.migrations().add(migrations())`.
  - Module descriptor: `ModuleDescriptor::new("oauth", env!("CARGO_PKG_VERSION"), [] as [&str; 0])`.
  - Permissions:
    - `PermissionDef::new("integrations.read", "oauth", "View connected external accounts")`
    - `PermissionDef::new("integrations.manage", "oauth", "Connect, refresh, and revoke external accounts")`
  - Navigation item: `NavItemDto::new("oauth.connections", MODULE_ID, "Connections", route_prefix, "link", Some("integrations.read"), 120)` (id `oauth.connections`, module `oauth`, icon `link`, order `120`).
  - Page contract: `PageContractDef::new(ConnectionsSettingsPageProps::COMPONENT, "ConnectionsSettingsPageProps", MODULE_ID)` → component `Settings/Connections`.
  - Audit hook: `Arc::new(OAuthAuditHook::new())`.
  - Privacy hook: `Arc::new(OAuthPrivacyHook::new())`.
  - Container instances: `OAuthProviderRegistry::new()` (empty) and `OAuthConfig`.
- **`OAuthConnectionService` is deliberately NOT bound here** — it requires the
  encryption keyring loaded from environment secrets
  (`build_keyring_from_env`) and the host's provider adapters. The host/`kit-cli`
  must bind it before serving `register_web_routes`. Same for
  `OAuthTokenKeyring` if needed as a directly resolvable instance.

### 3.2 PostgreSQL 17 Schema & RLS

Embedded migrations in `crates/kit-oauth/database/migrations/`:

1. `2026_12_20_000040_create_oauth_tables.rs` — 2 tables, 3 indexes, CHECK constraints.
2. `2026_12_20_000041_create_oauth_rls.rs` — `ENABLE`/`FORCE` RLS, `tenant_isolation` policies, `REVOKE ALL FROM PUBLIC`, conditional `app_user` grants, conditional idempotent foreign keys.

All rows use `UUID PRIMARY KEY` populated with UUIDv7 (`Uuid::now_v7()`).

#### 3.2.1 Tables

**`oauth_connections`** (tenant scoped, RLS; one encrypted token set per
`(account, provider, provider account)`):

| Column | DDL |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `account_id` | `UUID NOT NULL` |
| `connected_by_user_id` | `UUID` (nullable) |
| `provider` | `TEXT NOT NULL CHECK (provider ~ '^[a-z][a-z0-9_-]{0,63}$')` |
| `provider_account_id` | `TEXT NOT NULL CHECK (char_length(provider_account_id) BETWEEN 1 AND 255)` |
| `provider_account_label` | `TEXT` |
| `status` | `TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'expired', 'revoked', 'error'))` |
| `scopes` | `JSONB NOT NULL DEFAULT '[]'::jsonb` |
| `key_id` | `TEXT NOT NULL CHECK (key_id ~ '^[A-Za-z0-9._-]{1,64}$')` |
| `access_token_encrypted` | `BYTEA` |
| `refresh_token_encrypted` | `BYTEA` |
| `id_token_encrypted` | `BYTEA` |
| `token_type` | `TEXT NOT NULL DEFAULT 'Bearer'` |
| `access_token_expires_at` | `TIMESTAMPTZ` |
| `last_refreshed_at` | `TIMESTAMPTZ` |
| `last_error_code` | `TEXT` |
| `revoked_at` | `TIMESTAMPTZ` |
| `metadata` | `JSONB NOT NULL DEFAULT '{}'::jsonb` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |

Constraints:

- `UNIQUE (account_id, provider, provider_account_id)`.
- Table CHECK (revoked-row NULL-token invariant / non-revoked access-token invariant):
  ```sql
  CHECK (
      (status = 'revoked'
          AND revoked_at IS NOT NULL
          AND access_token_encrypted IS NULL
          AND refresh_token_encrypted IS NULL
          AND id_token_encrypted IS NULL)
      OR (status <> 'revoked' AND access_token_encrypted IS NOT NULL)
  )
  ```
- Index `idx_oauth_connections_account_provider` on `(account_id, provider, status)`.
- Index `idx_oauth_connections_account_key_id` on `(account_id, key_id)`.

**`oauth_states`** (tenant scoped, RLS; short-lived CSRF state + envelope-encrypted PKCE verifier):

| Column | DDL |
|---|---|
| `id` | `UUID PRIMARY KEY` |
| `account_id` | `UUID NOT NULL` |
| `user_id` | `UUID NOT NULL` |
| `provider` | `TEXT NOT NULL CHECK (provider ~ '^[a-z][a-z0-9_-]{0,63}$')` |
| `state_hash` | `TEXT NOT NULL UNIQUE CHECK (state_hash ~ '^[0-9a-f]{64}$')` |
| `pkce_verifier_encrypted` | `BYTEA NOT NULL` |
| `pkce_key_id` | `TEXT NOT NULL CHECK (pkce_key_id ~ '^[A-Za-z0-9._-]{1,64}$')` |
| `requested_scopes` | `JSONB NOT NULL DEFAULT '[]'::jsonb` |
| `redirect_uri` | `TEXT NOT NULL CHECK (char_length(redirect_uri) BETWEEN 1 AND 2048)` |
| `return_to` | `TEXT CHECK (return_to IS NULL OR char_length(return_to) <= 2048)` |
| `expires_at` | `TIMESTAMPTZ NOT NULL` |
| `consumed_at` | `TIMESTAMPTZ` (nullable) |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |

Index: `idx_oauth_states_account_expires` on `(account_id, expires_at)`.

#### 3.2.2 RLS, Grants & Conditional Foreign Keys

`2026_12_20_000041_create_oauth_rls.rs` executes, in order:

1. `ALTER TABLE oauth_connections ENABLE ROW LEVEL SECURITY`; `FORCE ROW LEVEL SECURITY`; `CREATE POLICY tenant_isolation ON oauth_connections USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid) WITH CHECK (...same...)`.
2. The identical three statements on `oauth_states`.
3. `REVOKE ALL ON oauth_connections, oauth_states FROM PUBLIC`.
4. Conditional grant: if role `app_user` exists,
   `GRANT SELECT, INSERT, UPDATE, DELETE ON oauth_connections, oauth_states TO app_user`.
5. Conditional idempotent foreign keys (each guarded by
   `IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = '...')`):
   - If `to_regclass('public.accounts') IS NOT NULL`:
     - `fk_oauth_connections_account_id`: `oauth_connections.account_id → accounts(id) ON DELETE CASCADE`.
     - `fk_oauth_states_account_id`: `oauth_states.account_id → accounts(id) ON DELETE CASCADE`.
   - If `to_regclass('public.users') IS NOT NULL`:
     - `fk_oauth_connections_connected_by_user_id`: `oauth_connections.connected_by_user_id → users(id) ON DELETE SET NULL`.
     - `fk_oauth_states_user_id`: `oauth_states.user_id → users(id) ON DELETE CASCADE`.

Note the asymmetry: `connected_by_user_id` is nullable and `ON DELETE SET NULL`; all other FKs are `ON DELETE CASCADE`.

### 3.3 Envelope Encryption at Rest & Key Rotation

Defined in `crates/kit-oauth/src/crypto.rs`.

Primitives and constants (private unless noted):

- Cipher: AES-256-GCM via `aes-gcm 0.11` (`Aes256Gcm`, 32-byte key, 12-byte nonce, 16-byte tag).
- `ENVELOPE_PREFIX = b"v1:"`, `NONCE_LEN = 12`, `TAG_LEN = 16`, `KEY_LEN = 32`, `AAD_DOMAIN = "kit-oauth-v1"`, `PKCE_VERIFIER_BYTES = 32`, `STATE_TOKEN_BYTES = 32`.
- Nonce: fresh 12 random bytes per encryption via `getrandom::fill` (`getrandom 0.4`).
- Wire format: `v1:<key_id>:<nonce12><ciphertext+tag>`; header = `b"v1:" + key_id + b":"`, then 12-byte nonce, then ciphertext with trailing 16-byte tag. The key id is included in the AAD, so rewriting the key-id prefix fails closed or yields `UnknownKeyId`. Header key ids are validated against `^[A-Za-z0-9._-]{1,64}$` before any key lookup: an empty, invalid, or oversized key id is `CryptoError::MalformedEnvelope` (never `UnknownKeyId` carrying attacker-controlled text).
- Intermediate secret buffers are wrapped in `Zeroizing`: `decode_key_32` zeroizes the decoded base64 buffer on every path (including error paths), and `decrypt` zeroizes the AEAD plaintext buffer after copying UTF-8 text into `SecretString`.

`CryptoError` variants: `InvalidKeyId(String)`,
`InvalidKeyMaterial { label: &'static str }`, `RandomnessFailed`,
`EncryptionFailed`, `MalformedEnvelope`, `UnknownKeyId(String)`,
`DecryptionFailed`, `InvalidPlaintext`.

`SecretString` (`Clone, Default`): zeroizes on `Drop` (`zeroize`), custom `Debug`
prints `"[redacted]"`, **no `Display` and no `Serialize`**, constant-time
`PartialEq` via `subtle::ConstantTimeEq`; methods `new`, `expose_secret`,
`is_empty`, `len`.

`EnvelopePurpose` (`Debug, Clone, Copy, PartialEq, Eq, Hash`) and
`as_str()`: `AccessToken → "access_token"`, `RefreshToken → "refresh_token"`,
`IdToken → "id_token"`, `PkceVerifier → "pkce_verifier"`.

`TokenEnvelopeAad { account_id: AccountId, connection_id: Uuid, provider: String, purpose: EnvelopePurpose }`
(constructor `new(account_id, connection_id, provider, purpose)`), bound fields
`(account_id, connection_id, provider, purpose)` plus key id and domain.
`to_bytes(&self, key_id: &str) -> Vec<u8>` is length-prefixed
(`u32_be(len) || bytes`) over the fields, in order:

1. `"kit-oauth-v1"` (domain)
2. `key_id`
3. `account_id.to_string()`
4. `connection_id.to_string()`
5. `provider`
6. `purpose.as_str()`

Moving a ciphertext to another account, connection, provider, purpose, or key
id therefore fails to decrypt (`DecryptionFailed`).

`OAuthTokenKeyring` (`Clone`; `Debug` prints only `active_key_id`, `key_ids`,
and `key_material: "[redacted]"`; `Drop` zeroizes `active_key` and every
previous key):

- `new(active_key_id, active_key: [u8; 32])` — validates key id `^[A-Za-z0-9._-]{1,64}$`.
- `from_base64(active_key_id, active_key_b64)` — standard base64, must decode to 32 bytes (`CryptoError::InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_KEY" }`).
- `with_previous_key(key_id, key)`, `with_previous_base64_key(key_id, key_b64)` (label `"OAUTH_ENCRYPTION_PREVIOUS_KEYS"`) — both reject `key_id == self.active_key_id` with `CryptoError::InvalidKeyId(key_id)`, since a colliding previous key would shadow the active key and lose the ability to decrypt old envelopes.
- `active_key_id()`, `key_ids()` (active first, then previous in `BTreeMap` order).
- `encrypt(&TokenEnvelopeAad, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError>`.
- `decrypt(&TokenEnvelopeAad, envelope: &[u8]) -> Result<SecretString, CryptoError>` — calls `envelope_key_id` first (so malformed/invalid key ids are `MalformedEnvelope`), requires at least `NONCE_LEN + TAG_LEN` payload bytes, selects active or previous key (`UnknownKeyId` only for a valid key id absent from the keyring), verifies AEAD+AAD, rejects non-UTF-8 plaintext.
- `envelope_key_id(&self, envelope) -> Result<&str, CryptoError>` — validates the header key id against `^[A-Za-z0-9._-]{1,64}$`; invalid framing, empty key id, invalid characters, or length > 64 return `MalformedEnvelope`.
- `needs_rotation(&self, envelope) -> Result<bool, CryptoError>` (`header key id != active_key_id`).
- `reencrypt_if_needed(&self, aad, envelope) -> Result<Option<Vec<u8>>, CryptoError>` — `Ok(None)` when current, else decrypt + encrypt under active key.

`build_keyring_from_env(env: &Env) -> Result<Option<OAuthTokenKeyring>, CryptoError>`:

- Reads `OAUTH_ENCRYPTION_KEY` (active standard-base64 32-byte key),
  `OAUTH_ENCRYPTION_KEY_ID` (optional, default `"k1"`), and
  `OAUTH_ENCRYPTION_PREVIOUS_KEYS` (optional comma-separated `key_id:base64`
  pairs; empty entries skipped, whitespace trimmed; `key_id` trimmed).
- Returns `Ok(None)` **only** when all three variables are unset/blank.
- Fails closed for partial configuration: `OAUTH_ENCRYPTION_KEY_ID` or
  `OAUTH_ENCRYPTION_PREVIOUS_KEYS` set without `OAUTH_ENCRYPTION_KEY` →
  `Err(InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_KEY" })`.
- Previous entry without `:` → `Err(InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS" })`
  (the raw entry is never echoed in `Display` or `Debug`, since it may contain
  secret key material).
- Invalid previous key id, or a previous key id colliding with the active key
  id → `Err(InvalidKeyId(key_id))`; malformed base64 or wrong decoded length →
  `Err(InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS" })`.

Key-rotation orchestration in `OAuthConnectionService`:

- `rotate_account_keys(account_id) -> Result<KeyRotationReport, OAuthError>` — all connections in the account.
- `rotate_connection_key(account_id, connection_id) -> Result<KeyRotationReport, OAuthError>` — exactly one connection.
- `KeyRotationReport { connections_scanned: u64, connections_rotated: u64, tokens_rotated: u64 }`.
- Reads rows `FOR UPDATE` (all ordered `created_at ASC`) and checks **every
  present column's actual envelope `key_id`** via `rotate_column` →
  `reencrypt_if_needed`; there is no row-level `row.key_id == active_key_id`
  short-circuit, so a row holding a mix of key ids (e.g. after a partial
  failure or a preserved token column) still has its stale envelopes rotated.
  Each rewritten column is counted; an update sets `key_id = active_key_id`
  and `COALESCE(new, old)` per column. When all present columns are already
  current (or all ciphertext columns are `NULL`, e.g. a wiped revoked row) and
  the recorded `key_id` differs from `active_key_id`, only `key_id` is updated
  (no connection/token rotation counted); when everything including recorded
  `key_id` matches, the row is skipped. Emits audit
  `oauth.keyring.rotated` with `{ activeKeyId, connectionsScanned, connectionsRotated, tokensRotated }`.
- `preserve_token` (used by upsert and refresh) keeps an existing
  `refresh_token_encrypted`/`id_token_encrypted` envelope when the provider
  omitted a fresh value, but if `keyring.needs_rotation(existing)` is true it
  re-encrypts that preserved envelope under `active_key_id` (decrypt with the
  old key and AAD, encrypt with the active key) instead of leaving a stale
  envelope to outlive a rotation.

Reconnect upsert AAD preservation (`upsert_connection`): inside a tenant
transaction the service first acquires
`SELECT pg_advisory_xact_lock(hashtextextended(CAST('kit_oauth:conn:{account_id}:{provider}:{provider_account_id}' AS text), CAST(0 AS bigint)))`
to serialize concurrent first-time callbacks for the same provider account
before reading or minting a connection id or encrypting any token; otherwise
two racing inserters could encrypt under different `id`s and one could later
fail AAD verification. It then runs
`SELECT id, refresh_token_encrypted, id_token_encrypted FROM oauth_connections WHERE account_id = ... AND provider = ... AND provider_account_id = ... FOR UPDATE`.
If a row exists, that existing `id` is used as `connection_id` when encrypting
all tokens; otherwise `Uuid::now_v7()`. Preserved refresh/id envelopes are
passed through `preserve_token`, so they are re-encrypted under `active_key_id`
when stale. The subsequent
`INSERT ... ON CONFLICT (account_id, provider, provider_account_id) DO UPDATE`
reuses the same connection id, so the AES-GCM AAD `(account_id, connection_id,
provider, purpose)` always matches the stored row. On conflict it preserves
`refresh_token_encrypted` and `id_token_encrypted` via `COALESCE(EXCLUDED, existing)`,
clears `last_error_code`/`revoked_at`, sets `status = 'active'`, and preserves
the original `connected_by_user_id` (`COALESCE(existing, EXCLUDED)`).

### 3.4 PKCE S256 & Single-Use CSRF State Lifecycle

Crypto helpers (`crypto.rs`):

- `generate_pkce_pair() -> Result<(SecretString, String), CryptoError>` — 32
  random bytes, unpadded base64url verifier (43 chars, inside RFC 7636's
  `43..=128` range), challenge = unpadded base64url of `SHA-256(verifier)`.
- `verify_pkce_s256(verifier: &str, challenge: &str) -> bool` — recomputes S256
  and compares in constant time with `subtle`.
- `generate_state_token() -> Result<(SecretString, String), CryptoError>` — 32
  random bytes, unpadded base64url raw token plus hex SHA-256 digest.
- `hash_state_token(raw: &str) -> String` — lowercase hex SHA-256 (64 hex chars).

State storage: `oauth_states.state_hash` is unique (`^[0-9a-f]{64}$`) and only
the hash is stored; the raw state appears in the authorization URL and callback.
The PKCE verifier is encrypted with `EnvelopePurpose::PkceVerifier` bound to
`(account_id, state_id, provider, PkceVerifier)` and stored in
`pkce_verifier_encrypted` with `pkce_key_id`.

`complete_callback` failure distinctions (all from a single transaction):

- Query on `oauth_states WHERE state_hash = $1 AND account_id = $2 FOR UPDATE`
  — no row → `OAuthError::InvalidState`.
- `consumed_at IS NOT NULL` → `OAuthError::StateReplayed`.
- `expires_at <= now()` → `OAuthError::StateExpired`.
- Row `user_id != caller user_id` or `provider != callback provider` →
  `OAuthError::StateMismatch`.
- Otherwise the same transaction sets `consumed_at = now()` (single-use), commits,
  then decrypts the PKCE verifier with the state AAD and calls
  `provider.exchange_code` outside any transaction. The exchange sends
  `code_verifier: provider.supports_pkce().then_some(&verifier)` (a verifier is
  never disclosed to a provider whose `supports_pkce()` is false) and the exact
  stored `redirect_uri`.

Errors are carried out of `with_tenant_tx` through a private `TxSignal`
(`Arc<Mutex<Option<OAuthError>>>`) without leaking them through the database
error channel.

`complete_callback_outcome(...) -> Result<CallbackOutcome, OAuthError>` runs
the same flow and returns `CallbackOutcome { connection, return_to }`, carrying
the validated `return_to` persisted with the authorization state so an Inertia
callback can redirect the browser back to where the flow started;
`complete_callback` returns only `.connection`.

### 3.5 Adapters: `StandardOAuth2Provider` & `FakeOAuthProvider`

Defined in `crates/kit-oauth/src/adapter.rs`.

`DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(10)`,
`MAX_RESPONSE_BODY_BYTES: usize = 1_048_576` (1 MiB).

Request/response types:

- `AuthorizationRequest<'a>`: `state: &'a str`, `redirect_uri: &'a str`, `scopes: &'a [String]`, `code_challenge: Option<&'a str>`.
- `TokenExchangeRequest<'a>`: `code: &'a SecretString`, `code_verifier: Option<&'a SecretString>`, `redirect_uri: &'a str`.
- `RefreshTokenRequest<'a>`: `refresh_token: &'a SecretString`.
- `RevokeTokenRequest<'a>`: `token: &'a SecretString`, `token_type_hint: &'a str`.
- `OAuthTokenResponse` (`Clone`; `Debug` redacts `access_token`, `refresh_token`, `id_token` as `"[redacted]"`): `access_token: SecretString`, `refresh_token: Option<SecretString>`, `id_token: Option<SecretString>`, `token_type: String`, `scopes: Vec<String>`, `access_token_expires_at: Option<IsoDateTime>`, `provider_account_id: Option<String>`, `provider_account_label: Option<String>`; `new(access_token)` defaults `token_type = "Bearer"`.

`#[async_trait] pub trait OAuthConnectionProvider: Send + Sync`:

- `provider_id() -> &str`, `display_name() -> &str`, `default_scopes() -> &[String]`, `supports_pkce() -> bool`, `supports_revocation() -> bool`.
- `build_authorization_url(&AuthorizationRequest) -> Result<String, OAuthProviderError>`.
- `async exchange_code(&TokenExchangeRequest) -> Result<OAuthTokenResponse, OAuthProviderError>`.
- `async refresh_token(&RefreshTokenRequest) -> Result<OAuthTokenResponse, OAuthProviderError>`.
- `async revoke_token(&RevokeTokenRequest) -> Result<(), OAuthProviderError>`.

Adapters must never log, print, or return token values, client secrets, or
PKCE verifiers inside error messages.

`StandardOAuth2Config` (`Clone`; `Debug` redacts `client_secret`): fields
`provider_id`, `display_name`, `client_id`, `client_secret: SecretString`,
`authorization_endpoint`, `token_endpoint`, `revocation_endpoint: Option<String>`,
`userinfo_endpoint: Option<String>`, `default_scopes: Vec<String>`,
`supports_pkce: bool` (default `true`), `timeout: Duration` (default 10 s).
Builders: `new(...)`, `with_default_scopes`, `with_revocation_endpoint`,
`with_userinfo_endpoint`, `without_pkce`, `with_timeout`.

`StandardOAuth2Provider::new(config) -> Result<Self, OAuthProviderError>`:

- Validates non-empty `provider_id` and `client_id`; every configured endpoint
  must parse as an absolute `http`/`https` URL with a host.
- Builds a `reqwest::Client` with `timeout(config.timeout)`,
  `connect_timeout(config.timeout.min(DEFAULT_HTTP_TIMEOUT))`,
  `redirect(reqwest::redirect::Policy::none())`, and `rustls` TLS.
- **RFC 6749 form-encoded requests:** `url::form_urlencoded::Serializer` body
  with `Content-Type: application/x-www-form-urlencoded` and
  `Accept: application/json`; `client_id`/`client_secret` are sent in the form
  body; `code_verifier` sent on exchange when present (the service supplies it
  only when `provider.supports_pkce()` is true).
  - Exchange: `grant_type=authorization_code`, `code`, `redirect_uri`, `client_id`, `client_secret`, optional `code_verifier`.
  - Refresh: `grant_type=refresh_token`, `refresh_token`, `client_id`, `client_secret`.
  - Revoke (RFC 7009): `token`, `token_type_hint`, `client_id`, `client_secret`; when `revocation_endpoint` is `None` returns `Ok(())` (and `supports_revocation()` is `false`).
  - Authorization URL: `response_type=code`, `client_id`, `redirect_uri`, `state`, optional `scope` (space-joined), optional `code_challenge` + `code_challenge_method=S256`.
- **Response body cap:** every token, revocation, and userinfo HTTP response
  body is read through `read_body_capped`, capped at `MAX_RESPONSE_BODY_BYTES =
  1_048_576` bytes (1 MiB). A declared `Content-Length` above the cap is
  rejected before reading a single byte, and every streamed chunk is counted so
  a chunked response cannot bypass the cap; an oversized body returns
  `OAuthProviderError::InvalidResponse` (`oauth provider response body exceeds
  1048576 bytes`) without echoing secrets.
- **Response handling:** non-2xx token responses parse optional `error`,
  sanitize it to ≤ 64 chars of `[A-Za-z0-9_-]`, map `invalid_grant` →
  `OAuthProviderError::InvalidGrant`, `access_denied` →
  `AuthorizationDenied`, everything else → `TokenEndpoint { status, code }`.
  Non-2xx revocation → `RevocationFailed { status }`. Non-JSON token body →
  `InvalidResponse`. Transport errors pass through `redact_secret` to replace
  occurrences of `client_secret` with `[redacted]`.
- **Token response parsing:** requires trimmed non-empty `access_token`; reads
  `refresh_token`, `id_token`, `token_type`, `scope` (split on whitespace),
  `expires_in` (number or numeric string → absolute expiry), `provider_account_id`
  from `sub` or `account_id` (string/number, ≤ 255 chars), `account_label`. If
  `provider_account_id` is still missing and a `userinfo_endpoint` is configured,
  performs a Bearer-authenticated GET and reads id from `sub`/`id`/`user_id`,
  label from `name`/`login`/`email`/`username`.
- Custom `Debug` prints `config` only (which redacts `client_secret`).

`FakeOAuthProvider` (`Debug, Clone`) — deterministic in-memory test adapter:

- `new(provider_id)`: display name `"Fake {PROVIDER_ID_UPPERCASE}"`, default
  scopes `["read"]`, PKCE and revocation enabled.
- Builders: `with_default_scopes`, `without_pkce`, `without_revocation`.
- Test controls: `issue_code()`, `issue_code_for_challenge(&str)`,
  `issue_code_with(Option<&str>, Option<&str>, &[String])`,
  `inject_exchange_failure()`, `inject_refresh_failure()`,
  `inject_permanent_refresh_failure()`, `clear_failures()`,
  `revoked_tokens() -> Vec<String>`, `pending_codes() -> usize`.
- Authorization URL `https://fake-oauth.invalid/{provider}/authorize` with
  `response_type=code`, `state`, `redirect_uri`, optional `scope`, optional
  `code_challenge`/`code_challenge_method=S256`.
- Issues single-use codes (`fake-code-{counter}`), validates PKCE S256 when the
  code is bound to a challenge (`PkceMismatch` on missing/wrong verifier),
  rotates refresh grants, issues tokens `fake-access-{provider}-{counter}` /
  `fake-refresh-{provider}-{counter}` / `fake-id-{provider}-{counter}` with a
  3600 s expiry, and records revoked tokens.

`OAuthProviderRegistry` (`Clone, Default`; `Debug` prints `provider_ids` only)
backed by `BTreeMap<String, Arc<dyn OAuthConnectionProvider>>`: `new`,
`register(Arc<dyn ...>) -> &mut Self` (replaces same slug), `get(provider_id)`,
`contains(provider_id)`, `ids()` (sorted), `all()` (sorted), `len()`, `is_empty()`.

### 3.6 `OAuthConnectionService` Orchestration

All methods below are available on `#[cfg(feature = "postgres")]`.
`OAuthConnectionService` custom `Debug` prints registry, keyring (redacted),
config, and `audit_registered` bool.

Construction: `OAuthConnectionService::new(registry, keyring: Arc<OAuthTokenKeyring>, config)`,
optional `.with_audit(Arc<AuditRegistry>)`, accessors `registry()`, `keyring()`,
`config()`, and static
`connection_has_scopes(&OAuthConnectionDto, &[String]) -> bool` (case-insensitive
subset check).

Audit action constants (re-exported under `postgres`):

- `AUDIT_AUTHORIZATION_STARTED = "oauth.connection.authorization_started"`
- `AUDIT_CONNECTED = "oauth.connection.connected"`
- `AUDIT_REFRESHED = "oauth.connection.refreshed"`
- `AUDIT_REFRESH_FAILED = "oauth.connection.refresh_failed"`
- `AUDIT_REVOKED = "oauth.connection.revoked"`
- `AUDIT_KEYRING_ROTATED = "oauth.keyring.rotated"`

`AuthorizationStart { authorization_url: String, expires_at: IsoDateTime }`.

`DecryptedOAuthTokens` (`Debug` redacts `access_token`, `refresh_token`,
`id_token`): `access_token: SecretString`, `refresh_token: Option<SecretString>`,
`id_token: Option<SecretString>`, `token_type: String`, `scopes: Vec<String>`,
`access_token_expires_at: Option<IsoDateTime>`, `key_id: String`.

`RevokeOutcome { connection: OAuthConnectionDto, remote_revoked: bool }`.
`CallbackOutcome { connection: OAuthConnectionDto, return_to: Option<String> }`
(returned by `complete_callback_outcome`).

Methods:

1. **`start_authorization(account_id, user_id, provider_id, redirect_uri, return_to: Option<&str>, scopes: Option<&[String]>) -> Result<AuthorizationStart, OAuthError>`**
   - Requires registered provider (`ProviderNotRegistered`).
   - Validates redirect URI: absolute `http`/`https`, host present, no
     username/password, and **fails closed** when `allowed_redirect_origins` is
     empty; the URI origin (`url.origin().ascii_serialization()`) must match an
     allowed entry (trailing `/` trimmed on both sides) — else
     `InvalidRedirectUri`.
   - Validates `return_to` (trimmed): non-empty, starts `/`, not `//`, not `/\`,
     no control characters, length ≤ 2048, not `javascript:`/`data:` — else
     `InvalidReturnTo`.
   - Scopes: explicit list or provider defaults, trimmed, case-insensitively
     deduplicated.
   - Generates raw state + hash and PKCE pair; encrypts verifier with
     `TokenEnvelopeAad::new(account_id, state_id, provider_id, EnvelopePurpose::PkceVerifier)`;
     expiry `now + config.clamped_state_ttl_secs()`.
   - Builds `AuthorizationRequest` with challenge only when
     `provider.supports_pkce()`.
   - Inserts `oauth_states` row inside `with_tenant_tx`.
   - Audits `AUDIT_AUTHORIZATION_STARTED` with `{ provider, scopes, returnTo, stateExpiresAt }`.
2. **`complete_callback(account_id, user_id, provider_id, raw_state, code) -> Result<OAuthConnectionDto, OAuthError>`**
   - Phases: locked state consumption (§3.4) → PKCE decrypt → provider
     `exchange_code` outside transaction → locked upsert (§3.3), with
     `provider_account_id` required from the token response (otherwise
     `Provider(InvalidResponse)`).
   - Audits `AUDIT_CONNECTED` with `{ provider, providerAccountId, status, scopes }`.
   - `complete_callback_outcome(...) -> Result<CallbackOutcome, OAuthError>` runs
     the same flow and also returns the persisted validated `return_to`.
3. **`get_decrypted_tokens(account_id, connection_id) -> Result<DecryptedOAuthTokens, OAuthError>`**
   - Loads row `FOR UPDATE`; revoked → `Revoked`; decrypts access (required),
     refresh, and id tokens under their respective purpose-specific AADs.
4. **`refresh_connection(account_id, connection_id) -> Result<OAuthConnectionDto, OAuthError>`**
   - Revoked → `Revoked`; missing refresh token → `InvalidRequest("oauth connection has no refresh token")`.
   - Calls provider `refresh_token`. On `error.is_permanent()` calls
     `mark_refresh_failed`: the UPDATE sets `status = 'error'`,
     `last_error_code = provider_error_code(error)` guarded by
     `AND status <> 'revoked'`; if 0 rows are affected (a concurrent revoke
     already won) it returns `Err(OAuthError::Revoked)` and the row stays
     revoked. Otherwise it audits `AUDIT_REFRESH_FAILED` with
     `{ provider, errorCode }` and returns `OAuthError::Provider(error)`.
     Static error codes: `access_denied`, `invalid_grant`, `pkce_mismatch`,
     sanitized endpoint `code` or `token_endpoint_error`, `revocation_failed`,
     `transport_error`, `invalid_response`, `injected_failure`.
   - On success `store_refreshed_tokens` re-encrypts the fresh tokens under the
     same `connection_id` AAD and passes any preserved refresh/id envelope
     through `preserve_token` (re-encrypted under `active_key_id` when
     `needs_rotation` is true). Its UPDATE is guarded by
     `AND status <> 'revoked'`; 0 rows affected returns `Err(OAuthError::Revoked)`
     instead of resurrecting a revoked connection. On success it sets
     `status='active'`, clears `last_error_code`, updates `last_refreshed_at`,
     and audits `AUDIT_REFRESHED`.
5. **`start_scope_upgrade(account_id, user_id, connection_id, additional_scopes, redirect_uri, return_to) -> Result<AuthorizationStart, OAuthError>`**
   - Loads connection (`Revoked` if revoked), merges existing + additional
     scopes (deduped), and calls `start_authorization` for the same provider.
6. **`revoke_connection(account_id, connection_id) -> Result<RevokeOutcome, OAuthError>`**
   - If not already revoked and provider supports revocation, picks the refresh
     token envelope first, else the access token envelope, decrypts it under
     its AAD, and calls provider `revoke_token` with hint `refresh_token` /
     `access_token`. Remote failures are logged via `tracing::warn!` and do not
     prevent local wipe.
   - Local transaction sets `status = 'revoked'`,
     `revoked_at = COALESCE(revoked_at, now())`, wipes all three ciphertext
     columns to `NULL`, clears `last_error_code` — satisfying the revoked-row
     CHECK constraint in one statement. Audits `AUDIT_REVOKED` with
     `{ provider, remoteRevoked }`.
7. **Key rotation:** `rotate_account_keys` / `rotate_connection_key` (§3.3).
8. **`list_connections(account_id) -> Result<Vec<OAuthConnectionDto>, OAuthError>`** — ordered `provider ASC, created_at ASC`; selects only metadata and `has_*_token` boolean presence flags, never ciphertext.
9. **`get_connection(account_id, connection_id) -> Result<OAuthConnectionDto, OAuthError>`** — `NotFound("oauth connection", id)` when absent.
10. **`settings_page_props(account_id, can_manage) -> Result<ConnectionsSettingsPageProps, OAuthError>`** — lists connections and maps registered adapters to `OAuthProviderDto` (`connected = any non-revoked connection for that provider`).

`OAuthProviderError` (`Debug, Clone, PartialEq, Eq, thiserror::Error`) variants:
`Transport(String)`, `InvalidResponse(String)`, `AuthorizationDenied`,
`InvalidGrant`, `TokenEndpoint { status: u16, code: Option<String> }`,
`RevocationFailed { status: u16 }`, `PkceMismatch`, `Injected(String)`.
`is_permanent() -> bool` is true for `AuthorizationDenied`, `InvalidGrant`,
`PkceMismatch`, and `TokenEndpoint { code: Some(_), .. }` whose code is in the
closed RFC 6749 allowlist (case-insensitive): `invalid_grant`,
`invalid_client`, `unauthorized_client`, `access_denied`, `invalid_scope`.
Transient or unknown codes (`server_error`, `temporarily_unavailable`,
`slow_down`, `invalid_request`, `code: None`), `Transport`, `InvalidResponse`,
`RevocationFailed`, and `Injected` stay retryable (`false`).

`OAuthError` variants: `ProviderNotRegistered { provider: String }`,
`Provider(#[from] OAuthProviderError)`, `InvalidRequest(String)`,
`InvalidRedirectUri`, `InvalidReturnTo`, `NotFound(&'static str, String)`,
`InvalidState`, `StateReplayed`, `StateExpired`, `StateMismatch`, `Revoked`,
`Crypto(String)`, `Database(String)`. `From<laravel::Error>` and
`From<CryptoError>` map into `Database` / `Crypto` respectively.

### 3.7 Secret Redaction Matrix

No variant and no `Display` string may ever contain a raw access token, refresh
token, ID token, `client_secret`, or PKCE `code_verifier`.

| Surface | Guarantee |
|---|---|
| `SecretString` | `Debug` prints `"[redacted]"`; no `Display`, no `Serialize`; `Drop` zeroizes; constant-time `PartialEq`. Access requires explicit `expose_secret()`. |
| `OAuthTokenKeyring::Debug` | Prints `active_key_id`, `key_ids`, `key_material: "[redacted]"`; never key bytes. |
| `OAuthTokenKeyring::Drop` | Zeroizes active and previous key arrays. |
| `StandardOAuth2Config::Debug` / `StandardOAuth2Provider::Debug` | `client_secret` shown as `"[redacted]"`. |
| `OAuthTokenResponse::Debug` | `access_token`, `refresh_token`, `id_token` shown as `"[redacted]"` (or `Some("[redacted]")`). |
| `DecryptedOAuthTokens::Debug` | All three token fields shown as `"[redacted]"`. |
| `OAuthConnectionService::Debug` | Delegates to redacted keyring/registry/config; prints only `audit_registered` bool. |
| `OAuthProviderRegistry::Debug` | Prints provider slug keys only. |
| `OAuthProviderError` | Transport strings pass through `redact_secret(..., client_secret)`; token endpoint `error` sanitized to ≤ 64 chars of `[A-Za-z0-9_-]`; no tokens or verifiers are interpolated. |
| `OAuthError::Display` | Static/structural messages only; never embeds token values (DB error strings come from the driver, and HTTP responses never echo them). |
| Audit events | `AUDIT_*` metadata contains only provider, scopes, status, returnTo, state expiry, provider account id/label, error code, target id, and rotation counters — never tokens, ciphertext, or secrets. |
| `OAuthPrivacyHook::export` | Metadata-only: id, provider, provider account id/label, status, scopes, token type, timestamps, and `has_access_token`/`has_refresh_token`/`has_id_token` booleans. No ciphertext, no plaintext tokens, no key id, no PKCE data. |
| `OAuthAuditHook` | Records the `AuditEvent` verbatim; service emits only the metadata above. |
| HTTP responses | Handlers return static error messages from `map_oauth_error`; success bodies return `OAuthConnectionDto` metadata (with `has_*` flags) or `authorizationUrl`/`expiresAt`; never tokens, ciphertext, or PKCE verifiers. |

### 3.8 HTTP Routes

Defined in `crates/kit-oauth/src/http.rs`, registered by
`register_web_routes(route: &mut Router)`. Container prerequisite:
`OAuthConnectionService` must be bound by the host before serving.
Mount behind authentication, CSRF, and tenant-resolution middleware inserting
`ActorContext` and `TenantContext`.

| Method | Path | Permission | Handler behavior |
|---|---|---|---|
| `GET` | `/settings/connections` | `integrations.read` | `render_page(ConnectionsSettingsPageProps)` (Inertia component `Settings/Connections`), `canManage` from `integrations.manage`. |
| `GET` | `/oauth/connections` | `integrations.read` | JSON `{ "providers": [...], "connections": [...] }` (same data as page props minus `canManage`). |
| `POST` | `/oauth/connections/{provider}/authorize` | `integrations.manage` | JSON body with `redirectUri`/`redirect_uri` (required, else `422 "redirect_uri is required"`), optional `returnTo`/`return_to`, optional `scopes` (array; non-empty trimmed strings, otherwise treated as absent). Invalid body → `400 "invalid request body"`. Always returns JSON `{ "authorizationUrl": "...", "expiresAt": "..." }` (no Inertia redirect). |
| `GET` | `/oauth/connections/{provider}/callback` | `integrations.manage` | Query `error` present → `400 "oauth authorization was denied"`. Missing `state` or `code` → `400 "missing oauth state or code"`. On success: Inertia request (`x-inertia` header) → `303 See Other` to the validated `return_to` persisted with the authorization state, falling back to `config.route_prefix` when none was stored; JSON → `{ "connection": <OAuthConnectionDto> }`. |
| `POST` | `/oauth/connections/{id}/refresh` | `integrations.manage` | Invalid UUID → `422 "invalid connection id"`. Inertia → `303` to `config.route_prefix`; JSON → `{ "connection": <dto> }`. |
| `POST` | `/oauth/connections/{id}/revoke` | `integrations.manage` | Same UUID/redirect behavior; JSON → `{ "connection": <dto>, "remoteRevoked": <bool> }`. |
| `DELETE` | `/oauth/connections/{id}` | `integrations.manage` | Alias for the same `revoke` handler. |

Context gate (`require_context`):

- Missing `ActorContext` or `actor.user_id.is_none()` → `401 { "error": "authentication required" }`.
- Missing `TenantContext` → `403 { "error": "tenant context required" }`.
- `tenant.user_id != user_id` → `403 { "error": "tenant context mismatch" }`.
- `actor.active_account_id != Some(tenant.account_id)` (including `None`) → `403 { "error": "tenant context mismatch" }`.
- Missing required permission → `403 { "error": "forbidden" }`.

Error mapping (`map_oauth_error`, static messages only):

| Error | Status | Message |
|---|---|---|
| `ProviderNotRegistered` | `503` | `oauth provider is not configured` |
| `Provider(AuthorizationDenied)` | `400` | `oauth authorization was denied` |
| `Provider(_)` | `502` | `oauth provider request failed` |
| `InvalidRequest(_)` | `422` | `invalid oauth request` |
| `InvalidRedirectUri` | `422` | `invalid oauth redirect uri` |
| `InvalidReturnTo` | `422` | `invalid oauth return path` |
| `NotFound(_, _)` | `404` | `oauth connection not found` |
| `InvalidState` | `400` | `invalid oauth state` |
| `StateReplayed` | `409` | `oauth state was already used` |
| `StateExpired` | `400` | `oauth state has expired` |
| `StateMismatch` | `400` | `oauth state does not match` |
| `Revoked` | `409` | `oauth connection is revoked` |
| `Crypto(_)` / `Database(_)` | `500` | `internal oauth error` |

### 3.9 `OAuthAuditHook` & `OAuthPrivacyHook`

`OAuthAuditHook` (`Debug, Clone, Default`, `new()`, `recorded() -> Vec<AuditEvent>`)
implements `AuditHook` with `name() == "oauth"`; `record` clones the event into an
in-memory `Arc<Mutex<Vec<AuditEvent>>>`. `OAuthConnectionService::audit` emits
`AuditEvent { action, metadata, account_id: Some(account_id), actor_id,
target_type: Some("oauth_connection"), target_id }`; dispatch failures are
logged with `tracing::warn!` and never fail the operation.

`OAuthPrivacyHook` (`Debug, Clone, Copy, Default`, `const fn new()`), implements
`PrivacyHook` with `module_id() == "oauth"`:

- **`export(&PrivacySubject)`:** without `subject.account_id` returns
  `{ "connections": [] }`. Otherwise reads every `oauth_connections` row for the
  account ordered `created_at ASC` and returns camelCase metadata objects:
  `id`, `provider`, `providerAccountId`, `providerAccountLabel`, `status`,
  `scopes`, `tokenType`, `accessTokenExpiresAt`, `lastRefreshedAt`, `revokedAt`,
  `createdAt`, `hasAccessToken`, `hasRefreshToken`, `hasIdToken`. Timestamps are
  strings or `null`; **no ciphertext, plaintext tokens, or key ids**.
- **`delete(&PrivacySubject)`:** without `account_id` returns
  `records_affected: 0`. Otherwise deletes all `oauth_states` and
  `oauth_connections` rows for the account, returning the sum of rows affected.
- **`anonymize(&PrivacySubject)`:** without `account_id` returns
  `records_affected: 0`. Otherwise deletes `oauth_states` for the account and
  updates every `oauth_connections` row for the account:
  `status = 'revoked'`, `revoked_at = COALESCE(revoked_at, now())`, all three
  `*_encrypted` columns `NULL`, `provider_account_label = NULL`,
  `connected_by_user_id = NULL`, `last_error_code = NULL`,
  `metadata = '{}'::jsonb`, `updated_at = now()` (provider slug,
  `provider_account_id`, and `scopes` are retained), returning the sum of rows
  affected.
- DB errors map to `PrivacyError::HookFailed { module_id: "oauth", operation, message }`; `postgres`-disabled builds return `"postgres feature is disabled"`.

### 3.10 `ts-rs` Exports & DTOs

`OAUTH_TYPE_FILES: [&str; 4]` (alphabetical):

1. `ConnectionsSettingsPageProps.ts`
2. `OAuthConnectionDto.ts`
3. `OAuthConnectionStatusDto.ts`
4. `OAuthProviderDto.ts`

`export_oauth_types(out_dir: &Path) -> Result<Vec<String>, ExportError>`
creates `out_dir`, exports all 4 files, and writes the **`oauth.ts`** barrel
(never `index.ts`, coexisting with `kit-core`'s `index.ts`). Header:
`// @generated by kit-oauth — DO NOT EDIT MANUALLY.`; each line is
`export type { <Name> } from './<Name>';` (extensionless). Returns the sorted
list of 5 filenames including `oauth.ts`. Output is byte-for-byte deterministic,
contains **zero `bigint`**, zero `access_token`, and zero `client_secret`.

DTOs (`crates/kit-oauth/src/dto.rs`):

- `OAuthConnectionStatusDto` enum (`#[serde(rename_all = "snake_case")]`): `Active` (`"active"`), `Expired` (`"expired"`), `Revoked` (`"revoked"`), `Error` (`"error"`); `from_db(&str) -> Option<Self>`, `const fn as_db_str(self) -> &'static str`.
- `OAuthProviderDto` (`camelCase`): `provider`, `displayName`, `defaultScopes`, `supportsPkce`, `supportsRevocation`, `connected`.
- `OAuthConnectionDto` (`camelCase`): `id: String`, `provider`, `providerAccountId`, `providerAccountLabel: Option<String>`, `status: OAuthConnectionStatusDto`, `scopes`, `tokenType`, `accessTokenExpiresAt: Option<IsoDateTime>`, `lastRefreshedAt: Option<IsoDateTime>`, `lastErrorCode: Option<String>`, `revokedAt: Option<IsoDateTime>`, `connectedByUserId: Option<String>`, `createdAt`, `updatedAt`, `hasAccessToken`, `hasRefreshToken`, `hasIdToken`.
- `ConnectionsSettingsPageProps` (`camelCase`): `providers: Vec<OAuthProviderDto>`, `connections: Vec<OAuthConnectionDto>`, `canManage: bool`; `impl InertiaPage { const COMPONENT: &'static str = "Settings/Connections"; }`.

---

## 4. Environment Variables

Every environment variable actually read by the source, verified by grep across
`crates/kit-notifications/**` and `crates/kit-oauth/**`:

| Variable | Read by | Behavior |
|---|---|---|
| `OAUTH_ENCRYPTION_KEY` | `kit_oauth::crypto::build_keyring_from_env(&Env)` (`crates/kit-oauth/src/crypto.rs`) | Standard base64-encoded 32-byte active AES-256-GCM key. Trimmed; empty treated as unset. Malformed base64 or wrong decoded length → `CryptoError::InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_KEY" }`. Fail closed on partial config: if either `OAUTH_ENCRYPTION_KEY_ID` or `OAUTH_ENCRYPTION_PREVIOUS_KEYS` is set without this key → `InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_KEY" }`. Returns `Ok(None)` only when all three OAuth vars are unset/blank. |
| `OAUTH_ENCRYPTION_KEY_ID` | same | Optional active key id; defaults to `"k1"` when unset/blank (with an active key). Must match `^[A-Za-z0-9._-]{1,64}$` else `CryptoError::InvalidKeyId`. Setting it without `OAUTH_ENCRYPTION_KEY` fails closed with `InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_KEY" }`. |
| `OAUTH_ENCRYPTION_PREVIOUS_KEYS` | same | Optional comma-separated `key_id:base64` entries kept for decrypting pre-rotation envelopes. Entries trimmed; empty entries skipped. Missing `:` → `InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS" }` (never echoes the raw entry). Previous key id equal to the active key id → `InvalidKeyId(key_id)`; invalid previous key id → `InvalidKeyId`; bad base64/length → `InvalidKeyMaterial { label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS" }`. |
| `KIT_PG_PORT` | Integration tests only: `crates/kit-notifications/tests/postgres_notifications.rs:45` and `crates/kit-oauth/tests/postgres_oauth.rs:62` (`std::env::var("KIT_PG_PORT").unwrap_or_else(|_| "55453".to_owned())`) | TCP port of the local PostgreSQL 17 instance; default `55453`. Not read by library code. |

Additional non-secret test-only constants (hard-coded, not env vars):

- Test databases: `kit_notifications_test` (notifications suite) and `kit_oauth_test` (OAuth suite) on `127.0.0.1:$KIT_PG_PORT`.
- Test credentials/roles: superuser `postgres:postgres` (schema reset), `migrator_admin:migrator_pass` (migrations, `BYPASSRLS`), `app_user:app_pass` (runtime, `NOBYPASSRLS`).
- `kit-notifications` reads **no** environment variables in library source.
- `OAuthConfig` is not populated from environment by the provider (defaults only); a host may load its own env via `laravel::config::Env` before (`config.set(...)`), but no env var names are defined for it in code.

---

## 5. Post-Remediation Verification Outputs

All figures below were measured after the review remediation pass on branch
`feat/p2-notifications-oauth` against PostgreSQL 17 on `127.0.0.1:55453`
(`KIT_PG_PORT=55453`) in this worktree.

### 5.1 `cargo clippy -p kit-notifications -p kit-oauth --all-targets -- -D warnings`

- Exit status: **`0`**
- Clippy diagnostics: **0 errors, 0 clippy warnings**
- Manifest warnings (expected until Wave 2.2): 2
  `cargo::unused_workspace_dependencies`:
  - `unused workspace dependency kit-oauth (Cargo.toml:37:1)`
  - `unused workspace dependency kit-notifications (Cargo.toml:36:1)`

### 5.2 `KIT_PG_PORT=55453 cargo test -p kit-notifications -p kit-oauth --locked -- --test-threads=1`

- Exit status: **`0`**
- Totals: **56 passed; 0 failed; 0 ignored**

| Package / target | Passed | Failed | Ignored | Post-remediation wall time |
|---|---|---|---|---|
| `kit-notifications` lib (`src/lib.rs`) | 4 | 0 | 0 | — |
| `kit-notifications` `tests/postgres_notifications.rs` | 8 | 0 | 0 | `1.15s` |
| `kit-notifications` doc-tests | 0 | 0 | 0 | `0.00s` |
| `kit-oauth` lib (`src/lib.rs`) | 32 | 0 | 0 | `0.05s` |
| `kit-oauth` `tests/postgres_oauth.rs` | 12 | 0 | 0 | `1.61s` |
| `kit-oauth` doc-tests | 0 | 0 | 0 | `0.00s` |

Totals by crate: `kit-notifications` **12 passed** (4 lib + 8
`postgres_notifications` + 0 doc-tests); `kit-oauth` **44 passed** (32 lib + 12
`postgres_oauth` + 0 doc-tests); combined **56 passed; 0 failed; 0 ignored**.

> Wall times are non-deterministic run to run (an independent re-run in this
> worktree observed `0.06s` for the `kit-oauth` lib and `1.60s` for
> `postgres_oauth` with identical counts and exit `0`).

Test distribution:

- `kit-notifications` lib (4): `exports::tests::exports_are_deterministic_bigint_free_and_coexist_with_core`, `service::tests::action_url_validation_rejects_dangerous_schemes_and_allows_safe_urls`, `service::tests::category_and_channel_validation`, `service::tests::cursor_roundtrip_and_rejection`.
- `kit-notifications` `postgres_notifications` (8):
  1. `provider_boots_registers_contracts_and_types_export_coexist`
  2. `rls_enforces_tenant_and_user_isolation`
  3. `dispatch_dedup_pagination_and_read_state`
  4. `broadcast_failure_preserves_notification_and_delivers_external_channels`
  5. `preferences_crud_and_external_channel_enforcement`
  6. `broadcasting_auth_enforces_membership_permission_and_tenant_context`
  7. `http_routes_enforce_rbac_and_inertia_redirects`
  8. `privacy_hook_exports_anonymizes_and_deletes`
- `kit-oauth` lib (32): `adapter.rs` 4, `crypto.rs` 11, `dto.rs` 2, `error.rs` 2, `exports.rs` 2, `http.rs` 3, `provider.rs` 2, `service.rs` 6.
- `kit-oauth` `postgres_oauth` (12):
  1. `scenario_01_boot_migrations_and_rls_metadata`
  2. `scenario_02_fake_provider_lifecycle`
  3. `scenario_03_standard_provider_against_axum_mock`
  4. `scenario_04_state_and_pkce_failure_modes`
  5. `scenario_05_key_rotation_and_aad_tampering`
  6. `scenario_06_rls_dual_role_isolation`
  7. `scenario_07_privacy_hooks`
  8. `scenario_08_http_routes_rbac`
  9. `scenario_09_mixed_key_rotation_and_preserved_tokens`
  10. `scenario_10_concurrent_first_time_upsert`
  11. `scenario_11_revoked_connection_is_never_resurrected`
  12. `scenario_12_http_account_guard_and_return_to`

New regression tests added in the remediation pass (verbatim):

- `crates/kit-notifications/tests/postgres_notifications.rs`: `broadcast_failure_preserves_notification_and_delivers_external_channels`.
- `crates/kit-oauth/tests/postgres_oauth.rs`: `scenario_09_mixed_key_rotation_and_preserved_tokens`, `scenario_10_concurrent_first_time_upsert`, `scenario_11_revoked_connection_is_never_resurrected`, `scenario_12_http_account_guard_and_return_to`.
- `crates/kit-oauth/src/adapter.rs`: `oversized_provider_body_is_rejected_by_length_and_by_streaming`.
- `crates/kit-oauth/src/crypto.rs`: `env_keyring_rejects_partial_config_and_key_id_collisions`, `envelope_header_key_ids_must_be_valid`, `previous_key_entry_without_separator_never_echoes_raw_secret`.
- `crates/kit-oauth/src/error.rs`: `is_permanent_allowlists_rfc6749_codes`, `is_permanent_leaves_transient_codes_retryable`.
- `crates/kit-oauth/src/service.rs`: `empty_redirect_allowlist_rejects_every_redirect_uri`.

### 5.3 Forbidden-Dependency Audit

Command:

```sh
cargo tree -p kit-notifications -p kit-oauth --locked \
  | grep -E '(^| )(native-tls|openssl-sys|ring|openssl) v' \
  || echo ZERO_FORBIDDEN_DEPS
```

Output: **`ZERO_FORBIDDEN_DEPS`** (exit `0` via the `||` fallback).

### 5.4 Unsafe Audit

Command:

```sh
grep -rn 'unsafe' crates/kit-notifications/src/ crates/kit-oauth/src/ || echo ZERO_UNSAFE
```

Output (only the two `forbid` attributes, no `unsafe` blocks):

```text
crates/kit-notifications/src/lib.rs:8:#![forbid(unsafe_code)]
crates/kit-oauth/src/lib.rs:20:#![forbid(unsafe_code)]
```

### 5.5 Forbidden-Path Diff

Command:

```sh
git diff --stat -- tools/kit-cli templates/vue-shell crates/kit-core \
  crates/kit-auth crates/kit-tenancy crates/kit-billing
```

Output: **empty** (exit `0`, 0 files changed). `git status --short` over the same
paths is also empty.

### 5.6 Cross-Family Review Summary

- **Initial review (`p2-review-01`):** `antigravity / gemini-helium` (`thought_level: xhigh`) returned `CHANGES_REQUIRED` with `4` Blockers, `6` Majors, and `12` Minors.
- **Remediation:** All `4` Blockers, all `6` Majors, and the scoped Minors were fixed in `crates/kit-notifications` and `crates/kit-oauth` with dedicated regression tests (listed in §5.2).
- **Re-check (`p2-recheck-01`):** `antigravity / gemini-helium` (`thought_level: high`) returned **`APPROVE`** (`0` Blockers, `0` Majors; all `4` Blockers and `6` Majors `PASS`), flagging one non-blocking Minor (`fetch_userinfo` bypassing `read_body_capped`).
- **Final polish:** `StandardOAuth2Provider::fetch_userinfo` (`crates/kit-oauth/src/adapter.rs`) was switched from `response.json().await` to `read_body_capped` + `serde_json::from_slice` so all HTTP responses from OAuth providers share the `1_048_576`-byte cap.

---

## 6. Wave 2.2 Integration Caveats

Concrete checklist for wiring `kit-notifications` and `kit-oauth` into
`tools/kit-cli` and `templates/vue-shell`:

1. **Migrations order (PostgreSQL 17):**
   - Register `kit_notifications::migrations()` (`2026_12_20_000030_create_notifications_tables`,
     `2026_12_20_000031_create_notifications_rls`) and `kit_oauth::migrations()`
     (`2026_12_20_000040_create_oauth_tables`,
     `2026_12_20_000041_create_oauth_rls`) **after** the framework/tenancy
     migrations (`000000..000011`). The conditional `accounts`/`users` foreign
     keys in `000031` and `000041` only install when those tables already exist
     at migration time; running notifications/OAuth before tenancy silently
     skips the FKs and forces a later manual migration.
   - Both table migrations use bare `CREATE TABLE` / `CREATE POLICY` (not
     `IF NOT EXISTS`) and assume a fresh schema; do not re-run them over an
     existing database.
   - Grant runtime access to `app_user` is conditional on the role existing;
     migrate via the `admin` (`migrator_admin`) connection, serve via
     `app_user`.
2. **Notifications provider wiring:**
   - Add `kit_notifications::NotificationsServiceProvider` to the provider list
     (it composes `KitCoreServiceProvider`, deduplicated by `TypeId`).
   - Bind a channel authorizer for `/broadcasting/auth`:
     `app.instance(ChannelAuthorizerService::new(Arc::new(PostgresMembershipAuthorizer)))`
     (or `ChannelAuthorizerService::from_authorizer(PostgresMembershipAuthorizer)`)
     so `authorize_notifications_channel` uses the DB `app_account_role`
     membership check. Without it, channel authorization **fails closed**
     (`Ok(false)` plus a `tracing::warn!`); there is no fallback.
   - Register the broadcast channel pattern on the broadcast router:
     `register_broadcast_channels(&mut channels)` (adds
     `channels.private("account.{account_id}.notifications", authorize_notifications_channel)`).
     The service provider does **not** do this automatically.
   - Register external channel adapters on the container's
     `ExternalNotificationChannelRegistry` before boot/routing if any external
     delivery is wanted (`in_app` and `auth_mail` registration is rejected; zero
     external channels is the default). A post-commit broadcast failure does not
     fail `dispatch`: inspect `DispatchOutcome.broadcast_error` and continue
     using the committed notification and external deliveries.
   - Note `publish_notification_created` uses the Laravel broadcasting driver;
     configure the `reverb` broadcasting connection (see the notifications test
     for `laravel::config::broadcasting::Reverb` + `Channels` setup) and wire
     the frontend Echo client to subscribe to
     `private-account.{accountId}.notifications` (logical name
     `account.{accountId}.notifications`, event `notification.created`) with
     the `/broadcasting/auth` endpoint authorizing `private-account.*`.
   - Mount `kit_notifications::register_web_routes(&mut web_router)` inside the
     authenticated + CSRF + tenant-resolution web group (middleware must insert
     `ActorContext` and `TenantContext`). Routes are hard-coded under
     `/notifications`; changing `NotificationsConfig::route_prefix` only updates
     the nav href and redirect targets, so keep the prefix aligned or add route
     aliases.
3. **OAuth provider and service wiring:**
   - Add `kit_oauth::OAuthServiceProvider` to the provider list.
   - Service provider binds only `OAuthProviderRegistry` (empty) and
     `OAuthConfig`; it does **not** bind `OAuthConnectionService` or the
     keyring. In `kit-cli`'s `src/modules/registered.rs`, build the keyring from
     env (`kit_oauth::build_keyring_from_env(env)`); fail closed at boot if it
     returns `Ok(None)` or an error when OAuth routes are enabled. Register host
     adapters (`StandardOAuth2Config`/`StandardOAuth2Provider` or
     `FakeOAuthProvider` for local/dev) into the resolved
     `OAuthProviderRegistry`, then bind:
     `OAuthConnectionService::new(registry, Arc::new(keyring), config).with_audit(Arc::new(audit_registry))`
     (resolve `AuditRegistry` from the container) as an instance before serving
     routes.
   - Set `OAUTH_ENCRYPTION_KEY`, `OAUTH_ENCRYPTION_KEY_ID`, and (during
     rotation) `OAUTH_ENCRYPTION_PREVIOUS_KEYS` in the deployment secret store;
     add placeholders to `.env.example` without real secrets (never commit
     `.env*`). Partial keyring env config (key id or previous keys without
     `OAUTH_ENCRYPTION_KEY`) and a previous key reusing the active key id both
     fail closed at boot.
   - Configure `OAuthConfig.allowed_redirect_origins` with explicit origins:
     the redirect URI check is fail-closed, so the default empty list rejects
     every authorization start with `InvalidRedirectUri`.
   - Mount `kit_oauth::register_web_routes(&mut web_router)` inside the
     authenticated + CSRF + tenant-resolution web group. Routes are hard-coded
     (`/settings/connections`, `/oauth/connections/...`); `callback_base_path`
     is not read by handlers in this wave. Decide whether the callback route
     should also require `integrations.manage` (it currently does).
4. **Cross-module RBAC `RoleCatalog`:**
   - Register the new module permissions in the generated role catalog:
     `notifications.read`, `notifications.manage`, `integrations.read`,
     `integrations.manage`.
   - Recommended grants: `member` gets `notifications.read`,
     `notifications.manage`, `integrations.read` but **not**
     `integrations.manage` (connection mutation reserved for owners/admins,
     matching the existing Phase 1 pattern of excluding `member` from
     `billing.manage`). Verify against `kit-tenancy::RoleCatalog` conventions.
5. **TypeScript exports:**
   - Extend `tools/kit-cli`'s deterministic `export_types` to call
     `kit_notifications::export_notifications_types(dir)` (7 DTOs +
     `notifications.ts`) and `kit_oauth::export_oauth_types(dir)` (4 DTOs +
     `oauth.ts`) alongside core/auth/tenancy/billing exports.
   - Both barrels are extensionless (`export type { Name } from './Name';`
     in both `notifications.ts` and `oauth.ts`) and neither writes `index.ts`,
     so all six barrels (`index.ts`, `auth.ts`, `tenancy.ts`, `billing.ts`,
     `notifications.ts`, `oauth.ts`) coexist in
     `templates/vue-shell/resources/js/types/generated/`.
   - Add page-specific type modules (e.g. `types/notifications.ts`,
     `types/oauth.ts`) re-exporting from the generated barrels instead of
     duplicating DTOs; keep zero `bigint` in generated output.
6. **Vue pages and routes:**
   - Build Inertia pages for `Notifications/Index` (`NotificationsIndexPageProps`),
     `Notifications/Preferences` (`NotificationsPreferencesPageProps`), and
     `Settings/Connections` (`ConnectionsSettingsPageProps`), matching the
     existing `Auth/MagicLink.vue` / `Billing/Overview.vue` patterns.
   - Page contract component names must match verbatim:
     `Notifications/Index`, `Notifications/Preferences`,
     `Settings/Connections`.
   - Mutations from Inertia pages must send the `x-inertia` header to receive
     `303 See Other` redirects: notifications read/read-all/preferences redirect
     to `/notifications` or `/notifications/preferences`; the OAuth callback
     redirects to the validated `return_to` persisted with the authorization
     state (falling back to `/settings/connections`); refresh and revoke
     redirect to `/settings/connections`. The OAuth
     `POST /oauth/connections/{provider}/authorize` route always returns JSON
     (`authorizationUrl`, `expiresAt`) and must be navigated client-side.
   - Wire Reverb Echo on the frontend: subscribe to
     `private-account.{accountId}.notifications`, listen for
     `notification.created` (`NotificationBroadcastPayload`: `notificationId`,
     `accountId`, `userId`, `category`, `kind`, `title`, `body`, `actionUrl`,
     `payload`, `unreadCount`, `createdAt`), and refresh the unread count /
     list accordingly.
7. **Crate boundary caveats / follow-ups:**
   - `kit-notifications` and `kit-oauth` intentionally add no edits to
     `kit-core`, `kit-auth`, `kit-tenancy`, or `kit-billing`; any shared
     helpers needed by both (`ActorContext`, `TenantContext`, `with_tenant_tx`,
     `account_private_channel`, `PrivacyHook`, `AuditHook`, `ExportError`)
     come from existing `kit-core` exports.
   - Adding `kit-notifications`/`kit-oauth` as dependencies of a consumer crate
     resolves the two expected `cargo::unused_workspace_dependencies` manifest
     warnings.
   - OAuth `OAuthProviderRegistry::register` replaces any adapter with the same
     slug (last write wins) and iterates keys alphabetically; provider order in
     `/settings/connections` is `provider_id` ascending.
   - `OAuthPrivacyHook::export` is account-scoped (not user-filtered) and its
     `delete`/`anonymize` wipe account-wide connections/states; confirm this
     matches the account-level privacy semantics expected by the aggregator.
   - `NotificationsPrivacyHook` `export`/`anonymize`/`delete` are
     `(account_id, user_id)` scoped; other users in the same account are
     unaffected.
