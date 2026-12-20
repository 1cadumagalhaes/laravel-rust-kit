# Phase 1 — Authentication Module Reference (`kit-auth`)

Source of truth: `Cargo.toml`, `crates/kit-auth/**`, `docs/phase-0/02-crates-audit.md` (§4.1–§4.2, §5–§6)
at branch `phase1/auth`. Every symbol is re-exported from the crate root via `pub use <module>::*` in
`crates/kit-auth/src/lib.rs`, and migrations are embedded via
`laravel::db::migrations!(pub fn migrations = "database/migrations")` (rebuilt via `build.rs`
`cargo:rerun-if-changed=database/migrations`).

---

## 1. Overview & `AuthServiceProvider` Composition

`kit-auth` implements native email/password authentication, e-mail verification, password reset,
TOTP MFA with recovery codes, session management, WebAuthn passkeys, magic links, and OAuth 2.0
social identity login on `laravel-rust =0.4.0` without wrapping `laravel-fortify` or
`laravel-passkey`. Every user and passkey identifier is a UUIDv7 (`kit_core::UserId`, `PasskeyId`);
`i64` auth identifiers are never used.

Crate manifest (`crates/kit-auth/Cargo.toml`):

- Features: `default = ["postgres"]`, `postgres = ["kit-core/postgres", "laravel-rust/database-postgres"]`,
  `sqlite = ["kit-core/sqlite", "laravel-rust/database-sqlite"]`, `ses = ["laravel-rust/ses"]`.
- Pure-Rust crate-specific dependencies: `hmac = "0.13"`, `subtle = "2"`, `base64 = "0.23"`,
  `url = "2"`, `totp-rs = { version = "6", default-features = false, features = ["alloc"] }`,
  `qrcode = { version = "0.15", default-features = false }`, `webauthn-rs-core = "=0.6.3"`,
  `webauthn-rs-proto = "=0.6.3"`, `serde_cbor_2 = "0.13"`, `getrandom = "0.4"`.
- Zero `openssl-sys`, `native-tls`, `boring`, `minijinja`, `md-5`, `laravel-fortify`, or
  `laravel-passkey`.
- Error boundary: `AuthError::into_laravel(self)` preserves HTTP status codes and safe non-secret
  public messages (avoiding `laravel-rust 0.4.0`'s blanket `From<E>` defaulting to `500` with raw
  error text).

### 1.1 `AuthServiceProvider` Lifecycle & Nested Composition

`pub struct AuthServiceProvider` (`Debug`, `Clone`, `Default`) implements
`laravel::foundation::ServiceProvider`:

- Builders: `new()`, `with_config(AuthConfig)`, `with_mail_settings(AuthMailSettings)`,
  `with_mailer(Arc<dyn AuthMailer>)`, `with_social_client_resolver(Arc<dyn SocialClientResolver>)`,
  `ignore_migrations()`, `ignore_routes()`.
- `providers(&self, providers: &mut Providers)`: adds `KitCoreServiceProvider` and
  `KitMailSmtpServiceProvider`. `Providers::expand` deduplicates by `TypeId`, so nested providers
  boot exactly once per application even when multiple modules add `KitCoreServiceProvider`.
- `config(&self, config: &mut Config, _env: &Env)`: stores `self.config` and calls
  `configure_auth_mail` (defaulting to `AuthMailSettings::log("auth@example.test")` when unset).
  Any mail configuration error is captured in `mail_config_error: Arc<Mutex<Option<AuthError>>>`
  so `boot()` fails closed instead of silently falling back at runtime.
- `register(&self, app: &mut Registrar)`:
  1. Adds `crate::migrations()` unless `ignore_migrations()`.
  2. Registers `ModuleDescriptor` (`auth`, `0.1.0`, no dependencies), all five
     `auth_permissions()`, the `auth.security` `NavItemDto`, all five `PageContractDef`s, and
     `AuthPrivacyHook`.
  3. Binds instances: `AuthConfig`, `AuthUserProvider`, `AuthMailService` (falling back to a
     non-sending `FallbackLogMailer` only if `mail_settings` failed in `register`; `boot()` still
     aborts before any request is served), `TotpService`, `SessionService`, `PasswordAuthService`,
     `PasskeyService`, `MagicLinkService`, and `SocialAuthService`.
  4. Registers feature-gated `web` routes (unless `ignore_routes()`), prefixed by normalized
     `route_prefix` (trimmed, leading `/` when non-empty).
- `boot(&self, app: &Container) -> laravel::Result<()>`: **fail-closed** — validates
  `AuthConfig`, returns any deferred `mail_config_error`, re-validates `mail_settings`, and verifies
  that an `AuthMailDriver::Custom(name)` mailer is present in `app.config().mail.mailers` before
  the app accepts traffic.

### 1.2 Required Host Application Wiring

Because only the host's `with_auth` and `with_middleware` callbacks can reach the guard and Inertia
pipeline, every host application must wire:

```rust
use kit_auth::{AuthConfig, AuthServiceProvider, AuthUserProvider};
use laravel::Application;

let app = Application::configure()
    .with_auth(|auth, _config| {
        auth.session::<AuthUserProvider>();
        auth.discover("kit_auth");
    })
    .with_middleware(|middleware| {
        middleware.web().append(laravel::inertia::middleware(HandleInertiaRequests));
    })
    .with_providers(|providers| {
        providers.add(AuthServiceProvider::new().with_config(auth_config));
    })
    .create();
```

- `auth.session::<AuthUserProvider>()` binds the UUIDv7 session guard backed by `users`
  (excluding anonymized rows).
- `auth.discover("kit_auth")` enables discovery of `#[laravel::auth::page(verify_email)]` on
  `kit_auth::password::verify_email`.
- `web().append(laravel::inertia::middleware(..))` is required because page handlers render via
  `laravel::inertia`.

### 1.3 `AuthConfig` Toggles & Complete Route Table

All 8 feature toggles default to `true`. Note: `PasskeyConfig::default()` has empty `rp_id` and
`allowed_origins`, so `AuthConfig::default().validate()` fails closed until passkeys are configured
or disabled with `.with_passkeys(false)`.

Additional `AuthConfig` fields: `route_prefix: String` (default `""`), `home_redirect: String`
(default `"/dashboard"`), `login_rate_limit_per_min: u32` (default `5`, must be `> 0`), and nested
`passkey: PasskeyConfig`, `magic_link: MagicLinkConfig`, `totp: TotpConfig`,
`social: SocialAuthConfig`.

| Toggle (`AuthConfig`) | Method | Path (`{prefix}` prepended) | Handler | Middleware (`web` group) |
| --- | --- | --- | --- | --- |
| `email_password` | `GET` | `/login` | `password::show_login` | — |
| `email_password` | `POST` | `/login` | `password::login` | — |
| `email_password` | `GET` | `/register` | `password::show_register` | — |
| `email_password` | `POST` | `/register` | `password::register` | — |
| `email_password` | `POST` | `/logout` | `password::logout` | `Authenticate` |
| `email_password` | `PUT` | `/user/password` | `password::update_password` | `Authenticate` |
| `email_verification` | `POST` | `/email/verification-notification` | `password::send_verification_email` | `Authenticate` |
| *(always mounted)* | `GET` | `/email/verify/{id}/{hash}` | `password::verify_email` | `Authenticate`, `ValidateSignature` |
| `password_reset` | `POST` | `/forgot-password` | `password::request_password_reset` | — |
| `password_reset` | `POST` | `/reset-password` | `password::reset_password` | — |
| `totp_mfa` | `GET` | `/two-factor-challenge` | `totp::show_mfa_challenge` | — |
| `totp_mfa` | `POST` | `/two-factor-challenge` | `totp::verify_mfa_challenge` | — |
| `totp_mfa` | `POST` | `/user/two-factor-authentication` | `totp::enable_totp` | `Authenticate` |
| `totp_mfa` | `POST` | `/user/confirmed-two-factor-authentication` | `totp::confirm_totp` | `Authenticate` |
| `totp_mfa` | `DELETE` | `/user/two-factor-authentication` | `totp::disable_totp` | `Authenticate` |
| `totp_mfa` | `POST` | `/user/two-factor-recovery-codes` | `totp::regenerate_codes` | `Authenticate` |
| `session_management` | `GET` | `/user/sessions` | `sessions::list_sessions` | `Authenticate` |
| `session_management` | `DELETE` | `/user/sessions/{id}` | `sessions::revoke_session_handler` | `Authenticate` |
| `session_management` | `DELETE` | `/user/sessions` | `sessions::revoke_other_sessions_handler` | `Authenticate` |
| `passkeys` | `POST` | `/user/passkeys/options` | `passkeys::registration_options` | `Authenticate` |
| `passkeys` | `POST` | `/user/passkeys` | `passkeys::store_passkey` | `Authenticate` |
| `passkeys` | `DELETE` | `/user/passkeys/{id}` | `passkeys::delete_passkey_handler` | `Authenticate` |
| `passkeys` | `POST` | `/passkeys/login/options` | `passkeys::login_options` | — |
| `passkeys` | `POST` | `/passkeys/login` | `passkeys::login_passkey` | — |
| `magic_links` | `GET` | `/auth/magic-link` | `magic_link::show_request_page` | — |
| `magic_links` | `POST` | `/auth/magic-link` | `magic_link::send_magic_link` | — |
| `magic_links` | `GET` | `/auth/magic/{token}` | `magic_link::show_magic_link` | `ValidateSignature` |
| `magic_links` | `POST` | `/auth/magic/{token}` | `magic_link::consume_magic_link` | `ValidateSignature` |
| `social_login` | `GET` | `/auth/social/{provider}/redirect` | `social::redirect_to_provider` | — |
| `social_login` | `GET` | `/auth/social/{provider}/callback` | `social::handle_callback` | — |
| `social_login` | `DELETE` | `/user/social/{provider}` | `social::unlink_provider_handler` | `Authenticate` |
| *(always mounted)* | `GET` | `/settings/security` | `provider::show_security_settings` | `Authenticate` |

**`GET /email/verify/{id}/{hash}` caveat.** The verification route is registered unconditionally
because `laravel-rust` requires the handler marked with `#[laravel::auth::page(verify_email)]` to
have a mounted route at boot whenever the session guard's user type implements `MustVerifyEmail`.
When `email_verification` is `false`, `verify_email` returns HTTP `404` (`AuthError::NotFound`) at
the handler level rather than omitting the route. All other toggles omit their routes completely.

---

## 2. Architectural Decision: Clean Native `laravel::auth` Handlers vs Wrapping `laravel-fortify 0.7.0`

`kit-auth` implements clean native handlers directly on `laravel::auth` instead of wrapping
`laravel-fortify 0.7.0` or `laravel-passkey 0.5.0`. Every defect below was verified against the
locally unpacked crates.io source trees (`~/.cargo/registry/src/index.crates.io-*/`) and cross-referenced
with `docs/phase-0/02-crates-audit.md` §4.1–§4.2:

| Defect | Upstream source citation | Impact | `kit-auth` resolution |
| --- | --- | --- | --- |
| MiniJinja / `AuthMailer` bypass | `laravel-fortify-0.7.0/Cargo.toml:99` (`minijinja` feature), `src/http/mod.rs:421-426` (`mail::to(&user).queue(ResetPasswordEmail { url: url?, token }).await`), `src/provider.rs:469` (`verification.send_link(&user).await`) | Pulls MiniJinja and sends framework mail structs directly, bypassing `kit_core::mail::AuthMailer` | Zero `minijinja`; all auth mail flows through `AuthMailService` / `kit_core::mail::AuthMailer` |
| Account enumeration on forgot/reset | `laravel-fortify-0.7.0/src/http/mod.rs:293-298` (`INVALID_USER` vs `INVALID_TOKEN`) and `:414-434` (`INVALID_USER` vs `RESET_LINK_SENT` / `RESET_THROTTLED`) | Distinct statuses reveal whether an email address is registered | Constant `GENERIC_RESET_MESSAGE` / `GENERIC_INVALID_RESET_MESSAGE`, dummy HMAC on missing user, redacted mail-error logging |
| Non-transactional recovery-code race | `laravel-fortify-0.7.0/src/two_factor.rs:96-117` (`decrypted.replace(&code, ...)` then `store::save` with no transaction or row lock) | Two concurrent requests can spend the same one-time recovery code | Keyed HMAC rows in `user_recovery_codes`, spent atomically via `UPDATE ... WHERE used_at IS NULL RETURNING id` |
| Non-user-scoped `md5(code)` TOTP replay key | `laravel-fortify-0.7.0/src/two_factor.rs:266-269` (`fortify.2fa_codes.{md5(code)}`) | Pulls `md-5` and omits `user_id`, causing cross-user false rejections when 6-digit codes collide in the same step | Zero `md-5`; per-user key `kit_auth:totp:{user_id}:{step}` with dynamic window-derived TTL |
| 80-bit default TOTP secret | `laravel-fortify-0.7.0/src/features.rs:81-89` (`secret_length: 16` at line 87) | 16 Base32 chars ≈ 80 bits of entropy | Enforces `secret_length >= 26` (≥130 bits), defaults to `32` Base32 chars |
| Unconditional `i64`-only `laravel-passkey 0.5.0` dependency | `laravel-fortify-0.7.0/Cargo.toml:64-65`, `laravel-passkey-0.5.0/src/passkey.rs:13-24` (`id: i64`, `user_id: i64`), `src/user.rs:31` (`TryFrom<i64> + TryInto<i64>`) | Hard UUIDv7 blocker; cannot disable the dependency when linking `laravel-fortify` | Direct `webauthn-rs-core =0.6.3` wrapper with UUIDv7 `PasskeyId` and `UserId` |

Additionally, `laravel-rust-fortify 0.4.0` remains rejected (lib-name collision `E0464` with
`laravel-fortify 0.7.0`, duplicate 2FA migration filename, older `digest 0.10` dependency tree, and
unverified Postgres support; see `docs/phase-0/02-crates-audit.md` §2.3–§2.5, §4.3).

---

## 3. PostgreSQL 17 UUIDv7 Schema & `P1-Tenancy` Interoperability

All five migrations live in `crates/kit-auth/database/migrations/` and use `CREATE TABLE IF NOT EXISTS`
plus `ADD COLUMN IF NOT EXISTS` so `kit-auth` and `P1-Tenancy` can run in either order against the
shared `users` table. Zero `i64` user or passkey IDs exist anywhere.

| Migration file | Tables / changes | Key columns & constraints | Notes / `P1-Tenancy` interop |
| --- | --- | --- | --- |
| `2026_12_19_000001_create_auth_users_table.rs` | `users` (base + additive `ALTER`), `user_recovery_codes` | Base `users`: `id UUID PK`, `email TEXT UNIQUE NOT NULL`, `name TEXT NOT NULL`, `created_at TIMESTAMPTZ`. Additive columns: `password_hash TEXT`, `remember_token TEXT`, `email_verified_at TIMESTAMPTZ`, `two_factor_secret TEXT`, `two_factor_confirmed_at TIMESTAMPTZ`, `locale TEXT DEFAULT 'en'`, `timezone TEXT DEFAULT 'UTC'`, `is_platform_admin BOOLEAN DEFAULT FALSE`, `updated_at TIMESTAMPTZ`, `anonymized_at TIMESTAMPTZ`. `user_recovery_codes`: `id UUID PK`, `user_id UUID FK -> users ON DELETE CASCADE`, `code_hash BYTEA NOT NULL`, `used_at TIMESTAMPTZ`, `created_at TIMESTAMPTZ`, `UNIQUE (user_id, code_hash)` | Minimal base columns match `P1-Tenancy` regardless of migration order; partial index `user_recovery_codes_user_idx (user_id) WHERE used_at IS NULL` |
| `2026_12_19_000002_create_auth_sessions_table.rs` | `sessions`, `password_reset_tokens` | `sessions`: `id TEXT PK`, `user_id UUID FK -> users ON DELETE CASCADE`, `ip_address TEXT`, `user_agent TEXT`, `payload TEXT NOT NULL`, `last_activity TIMESTAMPTZ NOT NULL`. `password_reset_tokens`: `id UUID PK`, `user_id UUID FK -> users ON DELETE CASCADE`, `email TEXT NOT NULL`, `token_hash BYTEA UNIQUE NOT NULL`, `expires_at TIMESTAMPTZ NOT NULL`, `used_at TIMESTAMPTZ`, `created_at TIMESTAMPTZ` | Hand-written `sessions` table instead of `laravel::session_table!`, which creates a `BIGINT` `user_id`. Indexes: `sessions_user_id_idx`, `sessions_last_activity_idx`, `password_reset_tokens_user_idx`, partial `password_reset_tokens_expiry_idx` |
| `2026_12_19_000003_create_social_identities_table.rs` | `user_social_identities` | `id UUID PK`, `user_id UUID FK -> users ON DELETE CASCADE`, `provider TEXT NOT NULL`, `provider_user_id TEXT NOT NULL`, `email TEXT`, `email_verified BOOLEAN DEFAULT FALSE`, `last_login_at TIMESTAMPTZ`, `created_at`/`updated_at TIMESTAMPTZ`, `UNIQUE (provider, provider_user_id)` | **Identity-only:** zero OAuth access tokens, refresh tokens, or provider credentials stored. Index: `user_social_identities_user_idx` |
| `2026_12_19_000004_create_user_passkeys_table.rs` | `user_passkeys` | `id UUID PK`, `user_id UUID FK -> users ON DELETE CASCADE`, `name TEXT NOT NULL`, `credential_id TEXT UNIQUE NOT NULL`, `user_handle TEXT NOT NULL`, `aaguid TEXT NOT NULL`, `credential JSONB NOT NULL`, `sign_count BIGINT DEFAULT 0 CHECK (sign_count >= 0)`, `backup_eligible BOOLEAN DEFAULT FALSE`, `backup_state BOOLEAN DEFAULT FALSE`, `last_used_at TIMESTAMPTZ`, `created_at`/`updated_at TIMESTAMPTZ` | Uses `JSONB` (not `json` like `laravel-passkey 0.5.0`) and UUIDv7 `id`/`user_id`. Index: `user_passkeys_user_idx` |
| `2026_12_19_000005_create_magic_link_tokens_table.rs` | `magic_link_tokens` | `id UUID PK`, `user_id UUID FK -> users ON DELETE CASCADE`, `account_id UUID`, `email TEXT NOT NULL`, `token_hash BYTEA NOT NULL`, `expires_at TIMESTAMPTZ NOT NULL`, `used_at TIMESTAMPTZ`, `requested_ip INET`, `created_at`/`updated_at TIMESTAMPTZ` | Follows P0-B §5.4 with `user_id` FK and nullable `account_id UUID` (no hard tenancy FK so auth stays decoupled). Indexes: unique `magic_link_tokens_hash_idx`, `magic_link_tokens_user_idx`, partial `magic_link_tokens_account_idx`, partial `magic_link_tokens_expiry_idx` |

---

## 4. Module Contract (`auth`), Permissions, `AuditHook` & `PrivacyHook`

### 4.1 Module Identity, Permissions, Navigation & Page Contracts

- `AUTH_MODULE_ID = "auth"`, `AUTH_MODULE_VERSION = "0.1.0"`.
- `auth_permissions() -> Vec<PermissionDef>`:
  - `PERMISSION_SESSIONS_MANAGE = "auth.sessions.manage"` — View and revoke authentication sessions.
  - `PERMISSION_PASSKEYS_MANAGE = "auth.passkeys.manage"` — Register and remove passkeys.
  - `PERMISSION_MFA_MANAGE = "auth.mfa.manage"` — Enable, confirm, and disable TOTP MFA.
  - `PERMISSION_PROFILE_UPDATE = "auth.profile.update"` — Update profile, email, and password.
  - `PERMISSION_SOCIAL_MANAGE = "auth.social.manage"` — Link and unlink social login providers.
- Navigation item: `NavItemDto::new("auth.security", "auth", "Security", "{prefix}/settings/security", "shield", Some("auth.sessions.manage"), 90)`.
- `PageContractDef` registrations (`module_id = "auth"`):
  - `Auth/Login` → `LoginPageProps`
  - `Auth/Register` → `RegisterPageProps`
  - `Auth/MagicLink` → `MagicLinkPageProps`
  - `Auth/MfaChallenge` → `MfaChallengePageProps`
  - `Settings/Security` → `SecuritySettingsPageProps`
- `AuthUser::to_actor_context(&self) -> ActorContext` sets `user_id`, `name`, `email`,
  `email_verified_at`, `LocaleContext::new(self.locale, "en", self.timezone)`, and
  `is_platform_admin`. `AuthUser`'s custom `Debug` redacts `password_hash`, `remember_token`, and
  `two_factor_secret`.

### 4.2 Audit Helpers & Action Catalog

Helpers in `crates/kit-auth/src/audit.rs`: `build_audit_event(...)`,
`dispatch_audit(registry, ...)`, and `dispatch_audit_from_app(...)` (returns
`AuditError::HookFailed { hook: "audit-registry", .. }` instead of panicking when no application
context is active).

All 25 public constants in `kit_auth::permissions::audit_actions`:

| Constant | Action string | Constant | Action string |
| --- | --- | --- | --- |
| `LOGIN` | `auth.login` | `MFA_RECOVERY_CODES_REGENERATED` | `auth.mfa_recovery_codes_regenerated` |
| `LOGOUT` | `auth.logout` | `PASSKEY_REGISTERED` | `auth.passkey_registered` |
| `LOGIN_FAILED` | `auth.login_failed` | `PASSKEY_AUTHENTICATED` | `auth.passkey_authenticated` |
| `REGISTER` | `auth.register` | `PASSKEY_FAILED` | `auth.passkey_failed` |
| `EMAIL_VERIFIED` | `auth.email_verified` | `PASSKEY_DELETED` | `auth.passkey_deleted` |
| `PASSWORD_RESET_REQUESTED` | `auth.password_reset_requested` | `MAGIC_LINK_REQUESTED` | `auth.magic_link_requested` |
| `PASSWORD_RESET_COMPLETED` | `auth.password_reset_completed` | `MAGIC_LINK_CONSUMED` | `auth.magic_link_consumed` |
| `PASSWORD_UPDATED` | `auth.password_updated` | `SOCIAL_LOGIN` | `auth.social_login` |
| `MFA_ENABLED` | `auth.mfa_enabled` | `SOCIAL_LINKED` | `auth.social_linked` |
| `MFA_CONFIRMED` | `auth.mfa_confirmed` | `SESSION_REVOKED` | `auth.session_revoked` |
| `MFA_DISABLED` | `auth.mfa_disabled` | `SESSIONS_OTHERS_REVOKED` | `auth.sessions_others_revoked` |
| `MFA_VERIFIED` | `auth.mfa_verified` | `MFA_RECOVERY_CODE_USED` | `auth.mfa_recovery_code_used` |
| `MFA_FAILED` | `auth.mfa_failed` | | |

Note: `social.rs:32` also defines a module-private constant
`const SOCIAL_UNLINKED_ACTION: &str = "auth.social_unlinked";` emitted by
`SocialAuthService::unlink_provider` (not yet re-exported in `audit_actions`).

### 4.3 `AuthPrivacyHook`

`AuthPrivacyHook` implements `kit_core::PrivacyHook` for `module_id = "auth"`
(`crates/kit-auth/src/privacy.rs`):

- **`export` (zero-secret guarantee):** returns `user`, `social_identities`, `passkeys`, and
  `sessions`. Explicitly **excluded** columns:
  - `users`: `password_hash`, `remember_token`, `two_factor_secret` (only boolean
    `two_factor_enabled` and `two_factor_confirmed_at` are exported).
  - `user_recovery_codes`: table omitted entirely (`code_hash` never exported).
  - `user_passkeys`: `credential_id`, `user_handle`, `credential` JSONB omitted (only `id`, `name`,
    `aaguid`, `sign_count`, `backup_eligible`, `backup_state`, `last_used_at`, `created_at`).
  - `sessions`: `payload` and full `id` omitted; only `id_prefix` (first 8 Unicode scalar values +
    `"..."`), `ip_address`, `user_agent`, and `last_activity` are exported.
  - `magic_link_tokens` and `password_reset_tokens`: omitted entirely.
- **`anonymize` (single transaction):** updates `users` (`email = deleted-{user_id}@anonymized.invalid`,
  `name = 'Deleted User'`, nulls `password_hash`, `remember_token`, `two_factor_secret`,
  `two_factor_confirmed_at`, sets `anonymized_at = now()`), then deletes all rows for `user_id` from
  `sessions`, `user_recovery_codes`, `user_passkeys`, `user_social_identities`,
  `magic_link_tokens`, and `password_reset_tokens`. Anonymized users are excluded from login and
  `AuthUserProvider` lookups (`anonymized_at IS NULL`).
- **`delete` (single transaction):** deletes all rows for `user_id` across `magic_link_tokens`,
  `password_reset_tokens`, `user_passkeys`, `user_social_identities`, `user_recovery_codes`,
  `sessions`, and finally `users`, returning total `records_affected` with `retained_reason: None`.

---

## 5. Authentication Flows & Security Controls (OWASP ASVS 5.0.0)

ASVS references cite OWASP ASVS **5.0.0 chapters only** (numeric clause IDs omitted offline,
consistent with `docs/phase-0/02-crates-audit.md` §4).

### 5.1 Email/Password, Verification & Password Reset (`password.rs`)

*ASVS: Authentication, Session Management, Cryptography, Validation & Business Logic.*

- **Registration:** validates `name` (`<= 255` bytes), normalized email, and password (`>= 8`
  chars, `<= hash::MAX_PASSWORD_BYTES`, matching optional `password_confirmation`). Hashes via
  `laravel::hash::make`, logs the user in, regenerates session/CSRF, emits `REGISTER`, and sends a
  temporary signed verification URL when `email_verification` is enabled (`EMAIL_VERIFY_TTL_SECS = 3600`).
- **Login:** rate-limited per `login:{ip}|{email}` (`login_rate_limit_per_min`, default `5/min`).
  `check_login` executes a throw-away `hash::make` when the user or hash is missing to equalize
  timing. If `totp_mfa` is enabled and `user.has_confirmed_totp()`, regenerates the session and
  stores `MFA_PENDING_USER_KEY` + `MFA_PENDING_REMEMBER_KEY` without logging in yet. Otherwise calls
  `auth.login(&user).remember(remember)` and `session.regenerate()`.
- **Update password (`PUT /user/password`):** verifies `current_password` against stored hash; in a
  single transaction updates `password_hash` and rotates `remember_token` (256-bit CSPRNG); updates
  in-memory `user.password_hash`/`remember_token` and calls `auth.login(&user)` so the session
  guard's password-hash fingerprint matches the new hash; then revokes every other session via
  `SessionService::revoke_other_sessions`.
- **Email verification:** `email_verification_hash(email)` computes lowercase hex SHA-256 of the
  normalized email (no plaintext email in route params or audit metadata). `verify_email` compares
  both `id` and `hash` with `subtle::ConstantTimeEq::ct_eq` under `Authenticate` +
  `ValidateSignature`.
- **Password reset (`POST /forgot-password`, `POST /reset-password`):**
  - Dual rate limit: `password_reset:ip:{ip}` and `password_reset:email:{email}` (`login_rate_limit_per_min`).
  - Anti-enumeration: always returns `GENERIC_RESET_MESSAGE` on request and `400`
    `GENERIC_INVALID_RESET_MESSAGE` on invalid/expired/replayed/unknown reset.
  - Missing accounts perform a dummy CSPRNG + HMAC-SHA256 computation to equalize timing.
  - Reset links use static `laravel::config().app.url` (never `Host`/`X-Forwarded-Host`), preventing
    Host header poisoning.
  - Previous unused tokens for the user are invalidated inside the same transaction as inserting the
    new keyed `HMAC-SHA256(APP_KEY, raw_token)` (`PASSWORD_RESET_TTL_SECS = 3600`).
  - `AuthError::Mail` failures log a redacted `tracing::warn!` and still return the generic OK
    response so mail errors cannot act as an existence oracle.
  - Consumption runs in **one transaction**: tries `all_app_key_bytes()` (`APP_KEY` +
    `APP_PREVIOUS_KEYS`) with `UPDATE password_reset_tokens SET used_at = now() WHERE token_hash = ... AND email = ... AND used_at IS NULL AND expires_at > now() RETURNING user_id`, updates `password_hash`, rotates `remember_token`, and deletes all `sessions` rows for the user.

### 5.2 TOTP MFA & Recovery Codes (`totp.rs`)

*ASVS: Authentication, Cryptography, Validation & Business Logic.*

- Uses `totp-rs = "6"` (SHA-1, 6 digits, 30 s step) and `qrcode = "0.15"` (inline 192 px SVG, quiet
  zone 4).
- `TotpConfig` validates `secret_length >= 26` (≥130 bits; default `32` Base32 chars), non-empty
  `issuer`, and `recovery_code_count >= 1` (default `8`).
- Secret is encrypted at rest with `laravel::crypt::encrypt_string` (`APP_KEY`, decryptable via
  `APP_PREVIOUS_KEYS`). `TotpSetup`'s custom `Debug` redacts `secret`, `otpauth_url`, and
  `recovery_codes`, printing only `[svg; N bytes]` for `qr_code_svg`.
- **Per-user replay defense:** `verify_code` compares in constant time across
  `[step - window, step + window]` (`window` capped at `MAX_WINDOW = 10`) and reserves
  `kit_auth:totp:{user_id}:{step}` via `laravel::cache::add` with dynamic window-derived TTL
  `((window * 2 + 2) * 30).max(120)` seconds.
- **Recovery codes:** `generate_recovery_code` builds 20-character codes formatted as
  `XXXXX-XXXXX-XXXXX-XXXXX` (4 groups × 5 chars, 100 bits entropy) from a 32-character unambiguous
  alphabet (`ABCDEFGHJKLMNPQRSTUVWXYZ23456789`). A compile-time assertion
  `const _: () = assert!(256 % RECOVERY_ALPHABET.len() == 0);` guarantees uniform unbiased byte
  mapping. Stored as keyed `HMAC-SHA256(APP_KEY, normalized_code)` in `user_recovery_codes` and
  consumed atomically via `UPDATE ... WHERE user_id = ... AND code_hash = ... AND used_at IS NULL RETURNING id`
  across `all_app_key_bytes()`.
- Challenge endpoint (`POST /two-factor-challenge`) rate-limits per pending user (`mfa:{user_id}`),
  clears pending session keys on success, calls `auth.login(&user).remember(remember)`, and
  regenerates the session.

### 5.3 Session Management (`sessions.rs`)

*ASVS: Session Management, Access Control.*

- `list_for_user(user_id, current_session_id)` queries `sessions` ordered by `last_activity DESC`
  and marks `is_current`.
- `revoke_session(user_id, session_id, audit)` enforces ownership inside SQL
  (`DELETE FROM sessions WHERE id = {session_id} AND user_id = {uid}`); handler returns `404` when
  missing or owned by another user.
- `revoke_other_sessions(user_id, current_session_id, audit)` deletes all rows where `id <> current`.
- `revoke_all_sessions(user_id)` purges all user sessions (used on password reset).
- Audit metadata records only `session_id_prefix` (first 8 chars), never a full bearer session ID.

### 5.4 Native OAuth 2.0 Social Identity Login (`social.rs`)

*ASVS: Authentication, Access Control, Validation & Business Logic.*

- Built on `laravel::auth::social` for **identity authentication only**, strictly separated from
  external API OAuth connections (zero access/refresh tokens persisted).
- Supports static config plus optional dynamic per-provider/per-tenant `SocialClientResolver`.
- `resolve_client_with_redirect` defaults missing `redirect` URIs consistently across both
  `/redirect` and `/callback` to `{prefix}/auth/social/{provider}/callback`.
- State and PKCE S256 CSRF protection are enforced by `laravel::auth::social` (`pending.redirect()`
  and `pending.user().await`).
- Pure `decide_social_link` safe account-linking policy matrix:

| Existing identity owner | Current session user | Local account owns provider verified email | `provider_verified_email` | `allow_verified_email_auto_link` | Decision |
| --- | --- | --- | --- | --- | --- |
| `owner` | `None` or `owner` | — | — | — | `LoginExistingLinked { user_id: owner }` |
| `owner` | `other != owner` | — | — | — | `RejectAlreadyLinkedToOtherUser` (`409`) |
| `None` | `current` | — | — | — | `LinkToAuthenticatedUser { user_id: current }` |
| `None` | `None` | `Some((owner, true))` | non-empty | `true` | `AutoLinkVerifiedEmail { user_id: owner }` |
| `None` | `None` | `Some((owner, true))` | non-empty | `false` | `RejectUnsafeEmailLink` (`403`) |
| `None` | `None` | `Some((owner, false))` | non-empty | any | `RejectUnsafeEmailLink` (`403`, blocks pre-hijack) |
| `None` | `None` | `None` | non-empty | any | `CreateNewUser { verified_email }` |
| `None` | `None` | any | `None` or blank | any | `RejectUnsafeEmailLink` (`403`) |

- **`DELETE /user/social/{provider}`:** runs inside a transaction with `SELECT ... FROM users WHERE id = {uid} AND anonymized_at IS NULL FOR UPDATE` to serialize concurrent unlinks. Returns `404` if not linked and `409 Conflict` if unlinking would leave zero sign-in methods (no `password_hash`, no other `user_social_identities`, and no `user_passkeys`).

### 5.5 Build-in-House Passkeys (`passkeys.rs`)

*ASVS: Authentication, Cryptography, Session Management.*

- Built directly on `webauthn-rs-core =0.6.3` with UUIDv7 `PasskeyId`/`UserId`.
- `build_relying_party` calls `PasskeyConfig::validate()`, which fails closed on empty/wildcard
  `rp_id` or origins, credentials/paths/queries/fragments in origins, non-HTTPS origins (unless
  `allow_insecure_localhost` for `localhost`/`127.0.0.1`/`[::1]`), zero `timeout_ms`, or any origin
  host that does not match `rp_id` or a subdomain of `rp_id`. Request `Host`/`X-Forwarded-Host`
  headers are never consulted.
- Deterministic keyed user handle: `HMAC-SHA256(key, "kit-auth:passkey-user-handle:" || uuid)`.
  `verify_user_handle` checks every key in `all_app_key_bytes()` in constant time so handles survive
  `APP_KEY` rotation.
- Registration enforces `AttestationConveyancePreference::None`,
  `UserVerificationPolicy::Required`, `require_resident_key(true)`,
  `exclude_credentials` (existing user passkeys), and `[ES256, RS256]`; extracts AAGUID from CBOR
  `attestationObject` `authData` bytes 37..53 when the `AT` flag (`0x40`) is set.
- Both registration (`POST /user/passkeys`) and login (`POST /passkeys/login`) consume session
  ceremony state once via `session.pull(...)`; `RegistrationSessionState` and
  `AuthenticationSessionState` redact `state` and `user_handle` in `Debug`.
- **Sign-count regression defense:** `finish_authentication` locks the row with
  `SELECT ... FROM user_passkeys WHERE credential_id = {credential_id} FOR UPDATE`, verifies user
  ownership (when user-bound), active non-anonymized owner, and user handle (if present), then
  enforces `is_valid_sign_count_transition`: `0 -> 0` is accepted (synced passkeys), while any
  regression (`5 -> 4`) or stuck non-zero counter (`5 -> 5`) is rejected with
  `AuthError::PasskeyCounterRegression`.
- `POST /passkeys/login` enforces a per-IP rate limit of `10/min` (`kit_auth:passkey:login:ip:{ip}`).
  On success, calls `auth.login(&user)` and `session.regenerate()`.

### 5.6 Build-in-House Magic Links (`magic_link.rs`)

*ASVS: Authentication, Cryptography, Session Management, Validation & Business Logic.*

Follows the Phase 0 validated design (`docs/phase-0/02-crates-audit.md` §5):

- `MagicLinkConfig` defaults: `token_ttl_secs = 900`, `signed_url_ttl_secs = 960` (validated
  `signed_url_ttl_secs >= token_ttl_secs` so the DB expiry is authoritative under clock skew),
  `ip_rate_limit_per_min = 10`, `email_rate_limit_per_min = 5`.
- **`POST /auth/magic-link`:** CSRF-protected; rate-limits by `kit_auth:magic:ip:{ip}` and
  `kit_auth:magic:email:{normalized}`. Missing accounts execute a dummy CSPRNG + `hmac_sha256` and
  return `GENERIC_MAGIC_LINK_MESSAGE`. Found accounts run a transaction starting with
  `SELECT id FROM users WHERE id = {uid} FOR UPDATE` (serializing concurrent requests so two live
  tokens cannot coexist), invalidate prior unused tokens, and insert a new 32-byte URL-safe Base64
  token stored solely as `HMAC-SHA256(APP_KEY, raw_token)` (email intentionally excluded from lookup
  hash). Sends a static `APP_URL`-signed URL via `sign_app_url` (preventing `Host`/`X-Forwarded-Host`
  poisoning); `AuthError::Mail` logs a redacted `tracing::warn!` without leaking account existence.
  Audit metadata records `email_hash` (SHA-256) rather than plaintext email.
- **`GET /auth/magic/{token}` (anti-prefetch):** guarded by `ValidateSignature`. Renders an
  HTML-escaped confirmation `<form method="post">` (or `Auth/MagicLink` in `confirm` mode for
  Inertia visits). Performs **zero `magic_link_tokens` writes** (note: `laravel::session::csrf_token()`
  creates a guest session cookie row if the client does not yet hold one, which is framework CSRF
  state, not token consumption).
- **`POST /auth/magic/{token}`:** guarded by `ValidateSignature` + `web` CSRF middleware. Loops over
  `all_app_key_bytes()` (`APP_KEY` + `APP_PREVIOUS_KEYS`) executing atomic
  `UPDATE magic_link_tokens SET used_at = now(), updated_at = now() WHERE token_hash = {hash} AND used_at IS NULL AND expires_at > now() RETURNING user_id, account_id, email`.
  Invalid/expired/replayed tokens return `403` `GENERIC_MAGIC_LINK_INVALID`. Success calls
  `auth.login(&user)` and `session.regenerate()`.

---

## 6. Transactional Auth Mail Wiring (`mail.rs`)

`kit-auth` consumes `kit_core::mail::AuthMailer` and `kit-mail-smtp` directly:

- `AuthMailSettings` supports `log(from)`, `smtp(from, SmtpConfig)`, `resend(from, api_key)`,
  `ses(from, region)`, and `AuthMailDriver::Custom(name)` via `AuthMailConfig`, plus
  `with_from_name(name)`. Custom `Debug` redacts `resend_api_key` and delegates `smtp` to
  `SmtpConfig`'s redacted `Debug`.
- `configure_auth_mail(config: &mut laravel::config::Config, settings: &AuthMailSettings)`
  validates settings, sets `config.mail.from`, registers the mailer (`log`, `smtp`, `resend`,
  `ses`), verifies `Custom(name)` already exists in `config.mail.mailers` (failing closed with
  `AuthError::InvalidConfig`), and calls `smtp.apply_default_from(&mut config.mail)` for SMTP so
  RFC 5322 `From:` and SMTP `MAIL FROM` remain DMARC-aligned.
- `AuthMailService` wraps `Arc<dyn AuthMailer>` (or builds `LaravelAuthMailer::from_config`),
  mapping delivery failures to `AuthError::Mail`.
- **Production queueing note:** current handlers call `AuthMailService::send_*` inline (sufficient
  for synchronous stub tests), which ties request latency to the mail provider. Production
  deployments requiring strict timing parity on anti-enumerating paths (`forgot-password`,
  `magic-link`) should back `AuthMailer` with an asynchronous queue (`PendingQueue` / worker) so
  provider round-trip latency cannot distinguish found from missing accounts.

---

## 7. TypeScript / Inertia DTO Contracts (`dto.rs`)

- `PasskeyId(pub Uuid)` is `#[serde(transparent)]` with a **hand-written `ts_rs::TS` impl**
  (`name()`/`inline()` return `"string"`), matching `kit-core`'s `UserId`/`AccountId`/`IsoDateTime`
  so `cargo clippy` and `cargo test` emit zero `ts-rs` parse warnings and DTO fields need no
  `#[ts(inline)]`.
- All DTOs use `#[serde(rename_all = "camelCase")]` (except `MagicLinkPageMode`: `snake_case`).
- `pub const AUTH_TYPE_FILES: [&str; 9]` (alphabetical):
  1. `LoginPageProps.ts`
  2. `MagicLinkPageMode.ts`
  3. `MagicLinkPageProps.ts`
  4. `MfaChallengePageProps.ts`
  5. `PasskeyDto.ts`
  6. `RegisterPageProps.ts`
  7. `SecuritySettingsPageProps.ts`
  8. `SessionDto.ts`
  9. `SocialProviderDto.ts`
- `export_auth_types(out_dir: &Path) -> Result<Vec<String>, ExportError>` creates `out_dir`,
  exports all 9 `.ts` files via `ts_rs::Config::new().with_out_dir(out_dir)`, writes a
  deterministic extensionless barrel `index.ts`
  (`export type { Name } from './Name';` — avoiding `TS5097` under strict `tsc`/`vue-tsc`), and
  returns the sorted list of all 10 written filenames.
- `InertiaPage::COMPONENT` mappings:
  - `LoginPageProps` → `"Auth/Login"`
  - `RegisterPageProps` → `"Auth/Register"`
  - `MagicLinkPageProps` → `"Auth/MagicLink"`
  - `MfaChallengePageProps` → `"Auth/MfaChallenge"`
  - `SecuritySettingsPageProps` → `"Settings/Security"`

---

## 8. Verification Summary & Known Limitations

### 8.1 Dependency Hygiene

- Zero `openssl-sys`, `native-tls`, `boring`, `minijinja`, `md-5`, `laravel-fortify`, or
  `laravel-passkey` in `kit-auth`'s dependency graph.
- `cargo check -p kit-auth --features ses` — exit `0`.
- `cargo clippy --workspace --all-targets -- -D warnings` — exit `0`.

### 8.2 Verified Test Suite (83 passed in `kit-auth`, 164 workspace total, 0 failed, 0 ignored)

Integration suites run against PostgreSQL 17 on `127.0.0.1:55442`, a local plaintext SMTP stub on
port `11026`, and a local mock OAuth 2.0 server on `127.0.0.1:18012` (`crates/kit-auth/tests/support/mod.rs`).

| Suite | Passed | Failed | Ignored | Scope |
| --- | ---: | ---: | ---: | --- |
| `kit-auth` unit (`src/*.rs`) | 32 | 0 | 0 | `magic_link` (4), `passkeys` (7), `password` (8), `sessions` (2), `social` (3), `totp` (8) |
| `tests/unit_contracts.rs` | 15 | 0 | 0 | `AuthConfig`/sub-config validation, redaction, `AuthError` mapping, `export_auth_types` determinism, `AuthMailSettings` |
| `tests/pg_auth_core.rs` | 10 | 0 | 0 | Provider wiring, toggle route gating, register/login/logout, email verify + disabled `404`, reset anti-enumeration & atomic revocation, `update_password`, privacy hook export/delete, TOTP/replay/recovery codes, sessions |
| `tests/pg_passkeys.rs` | 9 | 0 | 0 | ES256 registration/login, UUIDv7 rows, single-use challenges, duplicate credential rejection, origin/RP-ID mismatch, sign-count regression, ownership delete |
| `tests/pg_magic_links.rs` | 9 | 0 | 0 | Anti-enumeration + dual rate limit, anti-prefetch GET, single-use POST + session regeneration, replay/tampering `403`, expired URL/row, mail-failure parity, `APP_PREVIOUS_KEYS` rotation, CSRF rejection, `X-Forwarded-Host` ignored (static `APP_URL`) + hashed audit email |
| `tests/pg_social_and_mail.rs` | 8 | 0 | 0 | OAuth2 mock redirect/callback, state/PKCE, identity-only storage, linking policy matrix, `DELETE /user/social/{provider}` last-method protection, SMTP stub delivery |
| **Total (`kit-auth`)** | **83** | **0** | **0** | |

### 8.3 Cross-Family Review Summary

Cross-family review completed with **D1 (Gemini Helium)** and **D2 (DeepSeek Flash)**: all **15**
review findings were resolved in Wave E1 (including handler-level `404` for disabled email
verification, fail-closed `boot()` for unregistered `AuthMailDriver::Custom`, `update_password`
guard session refresh, password-reset static `APP_URL` + dual rate limit + redacted mail-error
logging, `TotpSetup` `otpauth_url` redaction + dynamic replay TTL + unbiased 32-char recovery
alphabet, passkey origin-host/`rp_id` matching + per-IP login rate limit, magic-link `FOR UPDATE`
serialization, and social `DELETE /user/social/{provider}` with consistent `redirect_uri`).
Wave E2 re-check (DeepSeek Flash) returned **`APPROVE`**, followed by polish fixes for static
`APP_URL` signing on magic-link and verification URLs (`sign_app_url`), `route_prefix` validation,
SHA-256 `email_hash` in magic-link audit metadata, and doc comment parity.

### 8.4 Known Limitations

- **Plaintext SMTP stub in tests:** `tests/support/mod.rs` tests SMTP delivery over plaintext on port
  `11026`; live STARTTLS / implicit-TLS relay handshakes remain deferred.
- **Inline synchronous mail delivery:** request handlers invoke `AuthMailService::send_*` inline
  rather than queueing asynchronously; production deployments should wire a queued `AuthMailer` to
  eliminate network-latency side channels on anti-enumerating flows.
- **`GET /email/verify/{id}/{hash}` handler-level `404`:** route stays registered even when
  `email_verification = false` due to `#[laravel::auth::page(verify_email)]` boot requirements.
- **Serialized integration tests:** `crates/kit-auth/tests/support/mod.rs` uses a process-wide
  `TEST_LOCK` mutex to serialize tests sharing fixed ports (`55442`, `11026`, `18012`) and the
  shared test schema.
