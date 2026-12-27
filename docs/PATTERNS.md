# Engineering Patterns (`laravel-rust-kit`)

Concise reference for the core architectural, security, contract, and product patterns used across `laravel-rust-kit` (`laravel-rust = "=0.7.0"`, Rust edition `2024`, PostgreSQL `17+`, `mimalloc 3`).

Related: [ARCHITECTURE.md](../ARCHITECTURE.md) · [Self-hosting and deployment](./guides/self-hosting-and-deployment.md) · [Customization and upgrades](./guides/customization-and-upgrades.md) · [Supported vs deferred](./guides/supported-vs-deferred.md)

---

## 1. Module Anatomy & Core Registries

Every reusable crate under `crates/kit-*` and every source-owned product module under `src/modules/` wires itself through native `laravel::foundation::ServiceProvider` and registers capabilities into five shared registries exposed by `kit-core`:

| Primitive | Defined in | Purpose |
|---|---|---|
| `ServiceProvider` | `laravel::foundation::ServiceProvider` | Declares dependent providers (`providers()`) and registers container bindings, navigation, page contracts, audit hooks, and privacy hooks (`register()`). |
| `PageContractDef` | `crates/kit-core/src/registries.rs` | Declares `(component, props_type, module_id)` so `kit-cli` and Inertia shells share one contract between Rust handlers and frontend pages. |
| `NavigationRegistry` | `crates/kit-core/src/registries.rs` | Collects `NavItemDto` entries with optional `required_permission`; `HandleInertiaRequests` calls `registry.visible_for(&actor)` on every request. |
| `AuditRegistry` | `crates/kit-core/src/extensions.rs` | Registers secondary audit hooks invoked after append-only `kit_audit_events` writes (secret/token/PEM values scrubbed before persistence). |
| `PrivacyRegistry` | `crates/kit-core/src/extensions.rs` | Registers per-module DSAR export and deletion/anonymization hooks consumed by `kit-privacy`. |

In generated apps:

- `src/modules/registered.rs` is **kit-managed** (SHA-256 tracked in `.kit/manifest.json`) and lists installed module providers.
- `src/modules/mod.rs`, `src/modules/product.rs`, `src/modules/projects.rs`, and `src/modules/chat.rs` are **source-owned** — edit them freely; `kit-cli upgrade` never overwrites them.
- Optional module tables read from another module (such as `WorkspaceChatResponder` inspecting `projects`, `billing_subscriptions`, `billing_payments`, `notifications`, and `feature_flags`) must run in **separate** `with_tenant_tx` transactions so a missing table never aborts a shared PostgreSQL transaction with `SQLSTATE 25P02`.

---

## 2. PostgreSQL 17 Row-Level Security (RLS) Patterns

All runtime connections run as `app_user` (`LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT`). Migrations run as `migrator_admin` (`BYPASSRLS`, owns schema and tables) via `DATABASE_ADMIN_URL` and `migrate --database admin --force`. Full SaaS deploys **26 `ENABLE + FORCE ROW LEVEL SECURITY` tables** (`23` tenant-scoped + `3` platform/public; `15` in the core tenancy + billing + projects + chat + contact stack).

### 2.1 Tenant-scoped data: `with_tenant_tx`

Every query on a tenant-owned table runs inside `kit_core::tenancy::with_tenant_tx(account_id, async |tx| { ... })` (`crates/kit-core/src/tenancy.rs`). It executes transaction-local `set_config('app.current_account_id', ..., true)` so the setting clears automatically on commit/rollback and never leaks across pooled connections. Nested `with_tenant_tx` calls for a different tenant fail closed.

Use both RLS and explicit user filtering when records are private to one member within a shared organization (for example `chat_conversations` and `chat_messages` filter by both `account_id` and `user_id`).

### 2.2 Cross-tenant platform admin: `with_platform_admin_tx`

Platform administration uses `kit_admin::db::with_platform_admin_tx(&actor, async |tx| { ... })` (`crates/kit-admin/src/db.rs`):

- Checks `actor.is_authenticated()` and `actor.is_platform_admin` **before** opening a transaction. An organization `owner` holding `*` is always refused (`403`).
- Inspects `app.current_account_id` and refuses to elevate inside an active tenant transaction.
- Sets **both** transaction-local GUCs:
  - `app.platform_admin = 'true'` (checked by admin `SECURITY DEFINER` read helpers from `2026_12_20_000071_create_admin_read_helpers`).
  - `app.is_platform_admin = 'true'` (checked by module-owned RLS policies such as `billing_public_leads`, `contact_submissions`, and `kit_email_templates`).

Authorization checks (`require_platform_admin(&actor, permission)`) run before query parsing on every admin route. `kit-admin` enforces **15 distinct `admin.*` permissions** (`admin.access`, `admin.users.{read,manage}`, `admin.accounts.read`, `admin.billing.{read,manage}`, `admin.flags.{read,manage}`, `admin.audit.read`, `admin.jobs.{read,manage}`, `admin.leads.{read,export}`, `admin.mail.{read,manage}`). Read permissions never imply mutate/export permissions.

### 2.3 Public and anonymous tables with `FORCE ROW LEVEL SECURITY`

Three non-tenant tables still enforce `ENABLE + FORCE ROW LEVEL SECURITY` so an unscoped `app_user` query never leaks rows:

| Table | Migration | `INSERT` | `SELECT` / `UPDATE` / `DELETE` |
|---|---|---|---|
| `billing_public_leads` | `crates/kit-billing/database/migrations/2026_12_27_000023_create_public_pwyw_leads.rs` | Public (`WITH CHECK (true)`) | `SELECT` and `UPDATE` require platform admin **or** matching `download_token_hash = NULLIF(current_setting('app.public_lead_token_hash', true), '')`. `DELETE` is platform-admin only. Webhook lookup uses `SECURITY DEFINER` function `billing_find_public_lead_for_webhook(...)` with locked `search_path = pg_catalog, public, pg_temp`. |
| `contact_submissions` | `templates/vue-shell/database/migrations/2026_12_27_000095_create_contact_submissions_table.rs` | Public only when `status = 'new'` | `SELECT`, `UPDATE`, and `DELETE` require `app.is_platform_admin = 'true'` or `app.platform_admin = 'true'`. **Callers inserting as `app_user` must omit `RETURNING`**, otherwise the `SELECT` policy rejects the write. Stores salted SHA-256 `ip_hash` (never raw IPs). |
| `kit_email_templates` | `crates/kit-admin/database/migrations/2026_12_27_000072_create_email_templates_table.rs` | Platform admin only | Platform admin has full CRUD via `FOR ALL`. Runtime readers (`app_user`) can `SELECT` only rows where `enabled = TRUE`; disabled drafts stay invisible and all non-admin writes are denied. |

---

## 3. Rust → TypeScript Contract Workflow (`ts-rs 12.0.1`)

All Inertia page props and API DTOs derive `ts_rs::TS` in Rust and are exported deterministically by `kit-cli`:

```bash
cargo run -p kit-cli -- export-types --out templates/vue-shell/resources/js/types/generated
```

Contract invariants verified across all three shells (`vue-shell`, `react-shell`, `svelte-shell`):

- **`136` generated `.ts` files** per shell (including `index.ts` and module barrels).
- **`0` `bigint` occurrences** — monetary amounts and safe counters serialize as JSON numbers within JS safe integer bounds.
- **Byte-for-byte parity** across Vue (TypeScript `~6.0.3` with `vue-tsc`), React (TypeScript `~7.1.2`), and Svelte (TypeScript `~7.1.2`): combined SHA-256 `15f595a52fbfe2f9788a46c63424cb1947eb6ca494c7ee49e732b1dc6680213e`.
- Generated files are recorded in `.kit/manifest.json` under `managedFiles`. Never hand-edit `resources/js/types/generated/*.ts`; extend props in a shell-local wrapper type (such as `ExtendedShellProps` or `TelemetryPublicDto` shared by `HandleInertiaRequests`) or regenerate via `export-types`.

---

## 4. Inertia v3 `303` Form Validation & Native Localization

### 4.1 `303 See Other` validation pattern

Browser and Inertia form submissions (such as `POST /contact` in `templates/vue-shell/src/http/handlers/contact.rs` and `POST /checkout/public` in `crates/kit-billing/src/http.rs`) follow two clean paths:

- **Inertia / browser requests:** on validation error, attach `laravel::inertia::ValidationErrors` via `request.inertia().with_errors(errors)` and return `Redirect::to(...).status(StatusCode::SEE_OTHER)` (`303`). On success, flash a `FlashMessageDto` and redirect `303`. External checkout redirects from Inertia receive `409 Conflict` with `X-Inertia-Location: <url>` so the browser performs a full navigation.
- **Pure JSON API requests (`Accept: application/json` without `X-Inertia`):** return `422 Unprocessable Entity` with `{ message, errors }` (or `400`/`429` as appropriate).

### 4.2 Native `laravel::lang::get!` localization

`templates/vue-shell/src/http/middleware/localize.rs` runs on every `web` request right after `bridge_auth_middleware`. Resolution order (first non-empty wins):

1. `actor.locale.locale` (saved on the signed-in user row).
2. Session key `locale`.
3. `Accept-Language` header (`Request::preferred_locale()`).
4. `APP_LOCALE` (with `APP_FALLBACK_LOCALE` for missing keys).

Tags normalize to the `lang/<tag>.json` filename convention (`pt-BR`, `pt-br`, and `pt_br` all resolve to `lang/pt_BR.json`). Server flashes and backend messages use `laravel::lang::get!`, which returns the English string verbatim when no translation exists. The Dockerfile copies `lang/` into the runtime image (`/app/lang`).

---

## 5. Pay What You Want (PWYW) & Guest Checkout

`kit-billing` supports both authenticated and anonymous one-time PWYW flows across all four adapters (`stripe`, `polar`, `abacate_pay`, `woovi`):

- **Authenticated `$0` instant grant (`crates/kit-billing/src/service.rs`):** when an active catalog price has `pricing_mode = 'pay_what_you_want'` and allows `0`, `create_checkout` skips PSP HTTP calls and payer tax-ID checks, atomically records a succeeded payment with `external_id = "pwyw_zero:{pay_row_id}"`, and grants the plan's entitlements immediately. Paid amounts never grant entitlements on redirect; only verified webhook reconciliation grants them.
- **Guest PWYW (`/checkout/public`):** `register_public_billing_routes` exposes `GET /checkout/public`, `POST /checkout/public` (rate-limited at 10 req/min/IP), and `GET /checkout/public/thanks/{token}`. Submissions insert into `billing_public_leads` with a SHA-256 `download_token_hash`; returning to `/checkout/public/thanks/{token}` sets `app.public_lead_token_hash` transaction-locally to read only that row.
- **Webhook hijack defense:** tenant checkouts (`create_checkout`) unconditionally strip any caller-supplied `public_lead_id` key from PSP metadata before calling a provider.
- **Platform Admin leads & formula-safe CSV (`/admin/leads`, `/admin/leads/export.csv`):** reading requires `admin.leads.read`; exporting requires the separate `admin.leads.export` permission and appends an `admin.leads.exported` audit event. `sanitize_csv_cell` (`crates/kit-admin/src/service.rs`) prefixes cells starting with `=`, `+`, `-`, `@`, `\t`, or `\r` (including after leading control chars, Unicode whitespace, or UTF-8 BOM `\u{FEFF}`) with `'`, then quotes per RFC 4180.

---

## 6. Pluggable `ChatResponder` & Opt-In AI

The source-owned chat module (`templates/vue-shell/src/modules/chat.rs`) provides private per-user conversations inside the active tenant with dual modes (`assistant` and `support`) and SSE streaming via `laravel::http::sse::EventStream`:

- **`ChatResponder` trait & `ChatResponderRegistry`:** registered in the container by `ChatServiceProvider`. Swap implementations by registering your own `Arc<dyn ChatResponder>`.
- **Default `WorkspaceChatResponder`:** requires **zero external API keys**. Reads live context from optional tables (`projects`, `billing_subscriptions`, `billing_payments`, `notifications`, `feature_flags`), respecting `billing.read` before exposing billing metrics.
- **Opt-in `LaravelAiChatResponder`:** compiles `laravel-rust/ai` **only** when built with `--features ai` (default features exclude it) and activates only when `AI_CHAT_ENABLED` is truthy (`1`, `true`, `yes`; defaults to `false`). Optional `AI_PROVIDER` and `AI_MODEL` select the backend and model. If the feature is absent, the provider errors, or the completion is empty, it logs a warning (never the key or prompt) and degrades cleanly to `WorkspaceChatResponder`.

---

## 7. Multi-Driver Mail & XSS-Proof Email Templates

### 7.1 Five mail drivers

`MAIL_MAILER` selects the runtime transport across five built-in drivers (`crates/kit-core/src/mail.rs`):

| Driver | Implementation | Key env vars |
|---|---|---|
| `log` (default) | `laravel::mail` log driver | `MAIL_FROM_ADDRESS`, `MAIL_FROM_NAME` |
| `smtp` | `kit-mail-smtp` (`lettre` + `rustls` + `aws-lc-rs`) | `SMTP_HOST`, `SMTP_PORT`, `SMTP_TLS` (`starttls`/`implicit_tls`/`none`), `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_EHLO_NAME` |
| `resend` | `laravel::mail` Resend transport | `RESEND_API_KEY` |
| `ses` | `laravel::mail` SES transport (requires Cargo feature `ses`) | `AWS_REGION` + AWS credential chain |
| `postmark` | `kit_core::mail_postmark::PostmarkTransport` (pure-Rust HTTP, redirects disabled, token redacted in `Debug` and error bodies) | `POSTMARK_TOKEN`, `POSTMARK_MESSAGE_STREAM`, `POSTMARK_BASE_URL`, `POSTMARK_TIMEOUT_SECS` |

`AuthMailConfig::validate` rejects control characters (`\r`, `\n`, `\0`) in `from_address` and `from_name` to prevent header injection, and payload `Debug` impls redact verification, reset, magic-link, and invitation URLs.

### 7.2 `kit_email_templates` editor & safe renderer

`crates/kit-admin/src/mail_templates.rs` manages **5 canonical template keys** (`welcome`, `verify_email`, `password_reset`, `magic_link`, `pwyw_delivery`) across **2 locales** (`en`, `pt-BR`) = **10 built-in defaults**, with overrides stored in `kit_email_templates` (`UNIQUE (template_key, locale)`).

- Allowed placeholders (`ALL_ALLOWED_VARIABLES`): `app_name`, `user_name`, `action_url`, `plan_name`, `amount_display`, `expires_in`, `support_email`.
- Admin endpoints: `GET /admin/mail` (`admin.mail.read`), `POST /admin/mail/preview` (`admin.mail.read`), `PUT /admin/mail/{key}/{locale}` (`admin.mail.manage`, audited `admin.mail_template.updated`), `POST /admin/mail/test` (`admin.mail.manage`, audited `admin.mail_template.test_sent`).
- **XSS-proof markdown rendering:** raw HTML is escaped via `escape_html`, links pass through `sanitize_url` (rejects non-`https://`/`http://` schemes, credentials, and whitespace/control characters), and substituted variable values are escaped before insertion.

---

## 8. Opt-In LGPD Telemetry & Sentry Consent Gate

`templates/vue-shell/src/config/telemetry.rs` enforces privacy-by-default telemetry:

- Everything defaults **off** (`ANALYTICS_PROVIDER=none`, `SENTRY_DSN` empty, `SENTRY_TRACES_SAMPLE_RATE=0.0`, `CONSENT_POLICY_VERSION=2026-12`).
- `TelemetryConfig::from_env()` strictly validates `SENTRY_DSN` (`https://` with userinfo and numeric/non-empty project path), clamps `SENTRY_TRACES_SAMPLE_RATE` to `0.0..=1.0` (rejecting `NaN`/`inf`), validates `ANALYTICS_SCRIPT_URL` (`https://` without userinfo), and accepts only `none`, `plausible`, `posthog`, or `umami` for `ANALYTICS_PROVIDER` (`plausible` and `umami` also require `ANALYTICS_SITE_ID`).
- `HandleInertiaRequests` checks the `kit_consent` cookie (`granted`, `true`, or `1`) via `has_telemetry_consent_cookie`. Until **both** explicit consent is granted **and** a subsystem is validly configured, the shared `telemetry` prop returns `enabled: false` with every DSN, script URL, and site ID omitted (`null` / `none` / `0.0`).
- Frontend `ConsentBanner` LGPD opt-in UI is shipped across Vue, React, and Svelte (`templates/{vue,react,svelte}-shell/resources/js/components/privacy/ConsentBanner.*`), mounted in `AppLayout`, `AuthLayout`, and `PublicLayout`. It reads the shared `telemetry` prop and sets the `kit_consent` cookie on explicit opt-in.

---

## 9. Theme Studio & Landing Scheme Bridge

All three frontend shells share the same **6 personality style packs** and **8 CSS token axes** (`templates/vue-shell/resources/js/composables/useTheme.ts`, `templates/vue-shell/resources/css/app.css`, validated server-side in `crates/kit-auth/src/provider.rs`):

- **6 style packs (`style`):** `default`, `precision`, `editorial`, `forest`, `brutal`, `soft`.
- **8 `<html data-*>` token axes:**
  1. `data-theme` (`preset`): `default`, `zinc`, `emerald`, `amber`, `rose`
  2. `data-radius`: `sharp`, `compact`, `default`, `soft`, `pill`
  3. `data-shadow`: `flat`, `subtle`, `elevated`, `brutal`
  4. `data-border`: `subtle`, `crisp`, `strong`
  5. `data-font`: `instrument`, `editorial`, `system`, `mono`
  6. `data-density`: `compact`, `comfortable`, `spacious`
  7. `data-sidebar`: `tinted`, `canvas`, `inverted`
  8. `data-icon-stroke`: `thin`, `regular`, `bold`

**Landing page scheme bridge (`--landing`):** `templates/landing` uses the separate `[data-lp-theme="precision|editorial|playful"]` attribute namespace so brand tokens never collide with user presets (`[data-theme="*"]`). `src/config/landing.rs` parses and allowlists `data-lp-theme` and `data-default-scheme` from the compiled `public/landing/index.html` and stamps them onto the Inertia root `<html>`. Manual light/dark/system changes synchronize bidirectionally between the static landing page and the app shell via `localStorage['lrk-landing:scheme']`, falling back to the shell key (`vue-shell:theme`, `react-shell:theme`, `svelte-shell:theme`) and then `data-default-scheme`.
