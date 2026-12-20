# Example: Full SaaS with Multi-Billing, API Keys, and MCP

A runnable full-stack setup: all 11 first-party modules, all four billing
providers, SMTP mail, a custom tenant-scoped domain module with PostgreSQL 17
row-level security, API keys, OpenAPI, MCP, and raw-body billing webhooks.

Related: [README.md](../../README.md) · [Phase 2 API/MCP reference](../phase-2/05-api-mcp.md) · [Phase 2 integration report](../phase-2/06-integration.md) · [Phase 3 matrix report](../phase-3/03-matrix-integration.md) · [Lean internal tool example](./lean-internal-tool.md) · [Upgrading a customized app](./upgrading-customized-app.md)

> [!WARNING]
> **Polar.sh does not pay out sellers registered in Brazil.** If your merchant
> entity is registered in Brazil, omit `polar` from `--billing-providers`
> (for example `--billing-providers stripe,abacate_pay,woovi` or
> `--billing-providers abacate_pay,woovi`), leave every `POLAR_*` variable
> unset, and set `BILLING_MERCHANT_COUNTRY=BR`. Use `abacate_pay` and/or
> `woovi` for Brazilian entities. The four-provider example below assumes a
> merchant that is not Brazilian.

## 1. Prerequisites and generation

- Rust 1.99+ with Cargo; Node.js 24; Docker with Compose v2 (PostgreSQL 17);
  `curl` (and `jq` if you want to slice JSON in the optional commands).

Build `kit-cli` from this repository:

```bash
export KIT_ROOT=/absolute/path/to/laravel-rust-kit
(cd "$KIT_ROOT" && cargo build -p kit-cli --locked)
export PATH="$KIT_ROOT/target/debug:$PATH"
```

Generate the full app (Vue is the default frontend):

```bash
kit-cli new saas-app \
  --frontend vue \
  --account-mode both \
  --modules auth,tenancy,billing,storage,privacy,notifications,oauth,api,mcp,flags,admin \
  --billing-providers stripe,abacate_pay,polar,woovi \
  --mail-driver smtp \
  --kit-path "$KIT_ROOT"
```

Add `--dry-run` to print the plan without writing files, and `--json` for
machine-readable output. The same command works with `--frontend react`
(`*.tsx` pages, `tsc --noEmit`) or `--frontend svelte` (`*.svelte` pages,
`svelte-check --tsconfig ./tsconfig.json`); all three run the same backend,
routes, probes, and `npm run check` (`npm run typecheck && npm run build`).

`src/modules/registered.rs` (managed by `kit-cli`, never edit it) wires the
installed module providers, the four billing adapter providers, SMTP, and the
route groups. `.kit/manifest.json` records (excerpt; `kitVersion`, `managedFiles`,
and `scaffoldFiles` are also present):

```json
{
  "schemaVersion": 1,
  "appName": "saas-app",
  "appSlug": "saas-app",
  "frontend": "vue",
  "accountMode": "both",
  "mailDriver": "smtp",
  "billingProviders": ["abacate_pay", "polar", "stripe", "woovi"],
  "installedModules": [
    "admin", "api", "auth", "billing", "flags", "mcp",
    "notifications", "oauth", "privacy", "storage", "tenancy"
  ]
}
```

The generated `src/policies/registered.rs` and `src/modules/registered.rs` are
tracked in `managedFiles`, which also records every generated
`resources/js/types/generated/*.ts` DTO (`index.ts` plus the module barrels for the
11 installed modules); all other source files are owned by your application.

## 2. Environment configuration

Copy the template and edit it locally. `.env` is already listed in the
generated `.gitignore`; never commit it or any `.env*` secret file.

```bash
cp .env.example .env
```

Every variable below exists in `templates/vue-shell/.env.example` (uncomment
the commented storage lines). Values are placeholders to replace:

```dotenv
# --- Core: APP_KEY and DATABASE_URL are mandatory; compose.yaml refuses to start without them ---
APP_KEY=base64:REPLACE_WITH_KEY_GENERATE_SHOW
DATABASE_URL=postgres://postgres:local-dev-only@127.0.0.1:55444/kit_app

# --- SMTP (kit-mail-smtp). Local Mailpit example: host 127.0.0.1:1025, TLS none ---
MAIL_MAILER=smtp
SMTP_HOST=127.0.0.1
SMTP_PORT=1025
SMTP_TLS=none
MAIL_FROM_ADDRESS=hello@example.test

# --- Billing. `sandbox` or `live`; ISO-3166-1 alpha-2 merchant country ---
BILLING_ENVIRONMENT=sandbox
BILLING_MERCHANT_COUNTRY=US
# Required together (standard-base64 32-byte keys) so AppBillingAdaptersProvider binds BillingService.
BILLING_PII_KEY=REPLACE_WITH_STANDARD_BASE64_32_BYTES
BILLING_PII_HASH_KEY=REPLACE_WITH_STANDARD_BASE64_32_BYTES

STRIPE_API_KEY=sk_test_REPLACE
STRIPE_WEBHOOK_SECRET=whsec_REPLACE

ABACATEPAY_API_KEY=REPLACE
ABACATEPAY_WEBHOOK_SECRET=REPLACE
ABACATEPAY_WEBHOOK_PUBLIC_KEY=REPLACE

POLAR_ACCESS_TOKEN=REPLACE
POLAR_WEBHOOK_SECRET=REPLACE

WOOVI_APP_ID=REPLACE
WOOVI_WEBHOOK_HMAC_SECRET=REPLACE

# --- OAuth connections (kit-oauth) ---
# Standard base64 32-byte AES-256-GCM key; allowed origins are comma-separated.
OAUTH_ENCRYPTION_KEY=REPLACE_WITH_STANDARD_BASE64_32_BYTES
OAUTH_ALLOWED_REDIRECT_ORIGINS=https://app.example.test

# --- API / MCP (kit-mcp) ---
# Exact origins allowed to call POST /mcp from a browser (comma-separated).
MCP_ALLOWED_ORIGINS=https://app.example.test

# --- Storage (kit-storage): local driver needs a >= 32-byte signing secret ---
STORAGE_DRIVER=local
STORAGE_LOCAL_SIGNING_SECRET=REPLACE_WITH_AT_LEAST_32_BYTES
```

Notes on the values:

- Generate `APP_KEY` with `cargo run -- key:generate --show` (it returns a
  `base64:...` value). Generate each of `BILLING_PII_KEY`, `BILLING_PII_HASH_KEY`,
  and `OAUTH_ENCRYPTION_KEY` with `openssl rand -base64 32` (standard base64,
  no `base64:` prefix, decoding to exactly 32 bytes). For the local storage
  signing secret use at least 32 bytes, for example `openssl rand -hex 32`.
- `compose.yaml` additionally requires `POSTGRES_PASSWORD` for the PostgreSQL
  service; it is a Compose interpolation variable (not an application variable
  listed in `.env.example`). Export it before any compose command:
  `export POSTGRES_PASSWORD=local-dev-only`. Keep all real credentials out of
  version control.
- `APP_KEY` has no zero-byte or hard-coded fallback. `compose.yaml` enforces
  `${APP_KEY:?APP_KEY must be set}`, so a Compose deployment fails at container
  boot; a bare binary started with a missing or malformed `APP_KEY` still serves,
  but `Application::encrypter()` returns `Err` and every encrypted cookie/session
  route fails closed with HTTP `500` and `0` `Set-Cookie` headers (so a login
  cannot mint a session). `DATABASE_URL` has no local-socket fallback either:
  `compose.yaml` enforces `${DATABASE_URL:?DATABASE_URL must be set}` at
  container boot, while the bare binary serves `/up` (`200`) and fails closed on
  `/ready` (`503 {"status":"degraded","database":"unavailable"}`).
- `BILLING_PII_KEY` and `BILLING_PII_HASH_KEY` must be set together: generated
  apps bind `BillingService` only when both keys are provided (leaving both empty
  omits `BillingService` registration instead of running billing without
  encryption, so `/billing*` and `/webhooks/billing/*` fail DI resolution; setting
  only one fails closed at boot). Both are standard base64 (not
  `base64:`-prefixed). `BILLING_PII_KEY_ID` is an optional crate-level variable
  read by `kit-billing` (default `k1`), not listed in `.env.example`.
- Billing provider configuration fails closed in `boot()` when a webhook
  secret/key is configured without its primary credential (`STRIPE_API_KEY`,
  `ABACATEPAY_API_KEY`, `POLAR_ACCESS_TOKEN`, `WOOVI_APP_ID`). Fill each
  provider's complete set or leave its variables empty to keep it disabled.
- `OAUTH_ENCRYPTION_KEY` is standard base64 (32 bytes); leave all OAuth key
  variables empty to keep OAuth connections disabled. `OAUTH_ALLOWED_REDIRECT_ORIGINS`
  is a comma-separated origin allowlist.
- `MCP_ALLOWED_ORIGINS` accepts exact origins only (scheme, host, optional
  port; no path, wildcard, or trailing text). There is no loopback bypass, so
  add your local browser origin explicitly if the browser will call `/mcp`.
  Requests with no `Origin` header (CLI/curl) are allowed.
- `SMTP_TLS` is one of `starttls`, `implicit_tls`, or `none`; any other value
  fails closed at boot with a non-zero exit. For production
  use your provider's host, port, TLS mode, and `SMTP_USERNAME` /
  `SMTP_PASSWORD`. Locally, `docker compose --profile dev up -d mailpit`
  starts Mailpit on `127.0.0.1:1025` (web UI `127.0.0.1:8025`), matching the
  `none` / `1025` defaults in `.env.example`.
- For Brazilian entities, omit `polar` at generation time and leave all
  `POLAR_*` variables unset (see the warning above).

## 3. Start, migrate, build, and check

```bash
cd saas-app
export POSTGRES_PASSWORD=local-dev-only

# PostgreSQL 17 on 127.0.0.1:55444; compose.yaml fails closed unless
# APP_KEY, DATABASE_URL, and POSTGRES_PASSWORD are set in the environment or .env.
docker compose up -d postgres

# Optional local SMTP catcher for the credentials above.
docker compose --profile dev up -d mailpit

# Apply all framework + module migrations in one database. This is the
# migrator connection; production keeps runtime traffic on the least-privilege
# `app_user` role (see the self-hosting guide linked below).
cargo run -- migrate --force

npm ci --no-audit --no-fund
npm run check
cargo check --all-targets

kit-cli status --app . --json
kit-cli doctor --app . --json
```

With all 11 modules installed at `kitVersion 0.1.0`, the unified migration run
applies all 26 migrations in one pass. `npm run check` runs the frontend
typecheck (`vue-tsc`, `tsc`, or `svelte-check` depending on the chosen
frontend) and Vite build. `kit-cli status --json` must report
`managedFilesClean: true` and the 11 installed modules, and `kit-cli doctor
--json` must report `"healthy": true` with `errorCount: 0` across its six checks
(`manifest_valid`, `module_dependencies`, `managed_files_integrity`,
`scaffolds_present`, `generated_types_sync`, `env_example_present`). `doctor` is
read-only: it never locks or writes, so it is safe to run on any checkout.

## 4. Replace the sample `Projects` module with your own domain

The sample `Projects` domain is a complete example you can delete or copy:

| Sample file | Purpose |
|---|---|
| `src/modules/projects.rs` | Sample module: provider, navigation/page contract, DTOs, handlers, `with_tenant_tx` queries |
| `database/migrations/2026_12_20_000080_create_projects_table.rs` | PostgreSQL 17 migration with `ENABLE` + `FORCE ROW LEVEL SECURITY`, `tenant_isolation` policy, revoked `PUBLIC`, conditional `app_user` grant and FKs |
| `resources/js/pages/Projects/Index.vue` (`.tsx` for React, `.svelte` for Svelte) | Sample Inertia page |
| `resources/js/types/projects.ts` | Hand-authored TypeScript types matching `ProjectDto` / `ProjectsIndexPageProps` |

Note that the sample `projects.rs` uses plain `Serialize` / `Deserialize` and a
hand-maintained `resources/js/types/projects.ts`. For your own domain module,
derive `ts_rs::TS` on the DTOs and export them into
`resources/js/types/generated/` so the Rust and TypeScript contracts stay in
sync.

Below, replace `Projects` with a tenant-scoped `Clients` domain.

### 4.1 Migration with fail-closed RLS

Delete the sample `2026_12_20_000080_create_projects_table.rs` (or keep it and
use the next timestamp) and add
`database/migrations/2026_12_20_000081_create_clients_table.rs`:

```rust
//! Product-owned `clients` table, following the kit tenancy rules.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE clients (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            created_by_user_id UUID,
            name TEXT NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 120),
            status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX idx_clients_account_created ON clients (account_id, created_at DESC)")
        .statement()
        .await?;
    tx.query("ALTER TABLE clients ENABLE ROW LEVEL SECURITY;")
        .statement()
        .await?;
    tx.query("ALTER TABLE clients FORCE ROW LEVEL SECURITY;")
        .statement()
        .await?;
    tx.query(
        "CREATE POLICY tenant_isolation ON clients
            USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
            WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);",
    )
    .statement()
    .await?;
    tx.query("REVOKE ALL ON clients FROM PUBLIC;")
        .statement()
        .await?;
    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON clients TO app_user;
            END IF;
        END
        $$;",
    )
    .statement()
    .await?;
    tx.query(
        "DO $$
        BEGIN
            IF to_regclass('public.accounts') IS NOT NULL THEN
                IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_clients_account_id') THEN
                    ALTER TABLE clients
                        ADD CONSTRAINT fk_clients_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE;
                END IF;
            END IF;
            IF to_regclass('public.users') IS NOT NULL THEN
                IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'fk_clients_created_by_user_id') THEN
                    ALTER TABLE clients
                        ADD CONSTRAINT fk_clients_created_by_user_id
                        FOREIGN KEY (created_by_user_id) REFERENCES users(id) ON DELETE SET NULL;
                END IF;
            END IF;
        END
        $$;",
    )
    .statement()
    .await?;

    Ok(())
}
```

`src/app.rs` registers `laravel::db::migrations!` for `database/migrations`, so
no provider needs to register this file.

### 4.2 Tenant-scoped Rust module and `ts-rs` export

Add `ts-rs = "12.0.1"` under `[dependencies]` in `Cargo.toml` (the version
pinned by the kit workspace). Then add `src/modules/clients.rs`:

```rust
//! Product-owned Clients domain.

use kit_core::inertia::NavItemDto;
use kit_core::provider::KitCoreServiceProvider;
use kit_core::registries::{NavigationRegistryExt, PageContractDef, PageContractRegistryExt};
use kit_core::tenancy::{AccountId, ActorContext, TenantContext, UserId, with_tenant_tx};
use laravel::container::Registrar;
use laravel::db;
use laravel::foundation::{Providers, ServiceProvider};
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::Router;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

pub const MODULE_ID: &str = "clients";
pub const COMPONENT_INDEX: &str = "Clients/Index";
pub const PERMISSION_READ: &str = "account.read";
pub const PERMISSION_MANAGE: &str = "account.update";
pub const ROUTE_PREFIX: &str = "/clients";
const MAX_NAME_CHARS: usize = 120;
const LIST_LIMIT: i64 = 200;

#[derive(Debug, Default, Clone, Copy)]
pub struct ClientsServiceProvider;

impl ServiceProvider for ClientsServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
    }

    fn register(&self, app: &mut Registrar) {
        app.navigation().register(NavItemDto::new(
            MODULE_ID,
            MODULE_ID,
            "Clients",
            ROUTE_PREFIX,
            "users",
            Some(PERMISSION_READ.to_owned()),
            21,
        ));
        app.page_contracts().register(PageContractDef::new(
            COMPONENT_INDEX,
            "ClientsIndexPageProps",
            MODULE_ID,
        ));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ClientDto.ts")]
pub struct ClientDto {
    pub id: String,
    pub account_id: String,
    pub name: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ClientsIndexPageProps.ts")]
pub struct ClientsIndexPageProps {
    pub clients: Vec<ClientDto>,
    pub can_manage: bool,
}

#[derive(Debug, Clone, db::FromRow)]
struct ClientRow {
    id: String,
    account_id: String,
    name: String,
    status: String,
    created_at: String,
    updated_at: String,
}

impl From<ClientRow> for ClientDto {
    fn from(row: ClientRow) -> Self {
        Self {
            id: row.id,
            account_id: row.account_id,
            name: row.name,
            status: row.status,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

pub fn register_web_routes(route: &mut Router) {
    route.get(ROUTE_PREFIX, list_clients);
    route.post(ROUTE_PREFIX, create_client);
}

struct RouteContext {
    account_id: AccountId,
    user_id: UserId,
    can_manage: bool,
}

fn require_context(request: &Request, permission: &str) -> Result<RouteContext, Response> {
    let Some(actor) = request.extension::<ActorContext>() else {
        return Err(error_json(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    if !actor.is_authenticated() {
        return Err(error_json(StatusCode::UNAUTHORIZED, "authentication required"));
    }
    let Some(user_id) = actor.user_id else {
        return Err(error_json(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    let Some(tenant) = request.extension::<TenantContext>() else {
        return Err(error_json(StatusCode::FORBIDDEN, "active account required"));
    };
    if tenant.user_id != user_id || actor.active_account_id != Some(tenant.account_id) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    if !actor.has_permission(permission) {
        return Err(error_json(StatusCode::FORBIDDEN, "forbidden"));
    }
    Ok(RouteContext {
        account_id: tenant.account_id,
        user_id,
        can_manage: actor.has_permission(PERMISSION_MANAGE),
    })
}

async fn list_clients(request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_READ) {
        Ok(context) => context,
        Err(response) => return response,
    };
    match clients_for_account(context.account_id).await {
        Ok(clients) => laravel::inertia::render(
            COMPONENT_INDEX,
            ClientsIndexPageProps { clients, can_manage: context.can_manage },
        )
        .into_response(),
        Err(error) => internal_error(&error),
    }
}

async fn create_client(request: Request) -> Response {
    let context = match require_context(&request, PERMISSION_MANAGE) {
        Ok(context) => context,
        Err(response) => return response,
    };
    let Ok(input) = request.parse::<Map<String, Value>>() else {
        return error_json(StatusCode::BAD_REQUEST, "invalid request body");
    };
    let name = input.get("name").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return error_json(StatusCode::UNPROCESSABLE_ENTITY, "name must be 1-120 characters");
    }
    match insert_client(context.account_id, context.user_id, name.to_owned()).await {
        Ok(client) => {
            if request.header("x-inertia").is_some() {
                laravel::http::Redirect::to(ROUTE_PREFIX)
                    .status(StatusCode::SEE_OTHER)
                    .into_response()
            } else {
                Json(json!({ "client": client }))
                    .into_response()
                    .with_status(StatusCode::CREATED)
            }
        }
        Err(error) => internal_error(&error),
    }
}

async fn clients_for_account(account_id: AccountId) -> laravel::Result<Vec<ClientDto>> {
    let rows = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "SELECT id::text AS id, account_id::text AS account_id, name, status, \
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at \
             FROM clients \
             ORDER BY clients.created_at DESC, clients.id DESC \
             LIMIT {LIST_LIMIT}"
        )
        .select_as::<ClientRow>()
        .await
    })
    .await?;
    Ok(rows.into_iter().map(ClientDto::from).collect())
}

async fn insert_client(
    account_id: AccountId,
    user_id: UserId,
    name: String,
) -> laravel::Result<ClientDto> {
    let client_id = uuid::Uuid::now_v7();
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let row = with_tenant_tx(account_id, async move |tx| {
        db::query!(
            tx,
            "INSERT INTO clients (id, account_id, created_by_user_id, name) \
             VALUES ({client_id}, {account_uuid}, {user_uuid}, {name}) \
             RETURNING id::text AS id, account_id::text AS account_id, name, status, \
                       to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at, \
                       to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS updated_at"
        )
        .insert_returning_as::<ClientRow>()
        .await
    })
    .await?
    .ok_or_else(|| {
        laravel::abort_with(StatusCode::INTERNAL_SERVER_ERROR, "client insert returned no row")
    })?;
    Ok(ClientDto::from(row))
}

fn error_json(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn internal_error(error: &laravel::Error) -> Response {
    tracing::error!(error = %error, "clients request failed");
    error_json(StatusCode::INTERNAL_SERVER_ERROR, "internal clients error")
}
```

Extend the user-owned `src/bin/export_types.rs` so the new DTOs land in
`resources/js/types/generated/`:

```rust
use std::path::Path;

use ts_rs::{Config, TS};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/js/types/generated");
    let written = app::modules::registered::export_module_types(&out_dir)?;
    println!("wrote {} files to {}", written.len(), out_dir.display());

    let config = Config::new().with_out_dir(out_dir.as_path());
    app::modules::clients::ClientDto::export(&config)?;
    app::modules::clients::ClientsIndexPageProps::export(&config)?;
    Ok(())
}
```

### 4.3 Wire only user-owned files

Wiring belongs in the source-owned files, **never** in the managed
`src/modules/registered.rs` or `src/policies/registered.rs`:

- `src/modules/mod.rs`: replace `pub mod projects;` with `pub mod clients;`.
- `src/modules/product.rs`: swap
  `crate::modules::projects::ProjectsServiceProvider` for
  `crate::modules::clients::ClientsServiceProvider` (the generated
  `AppProductServiceProvider` adds `KitCoreServiceProvider` plus the product
  provider).
- `src/routes/web.rs`: replace `crate::modules::projects::register_web_routes(route);`
  with `crate::modules::clients::register_web_routes(route);` so `/clients` is
  mounted inside the authenticated/tenant web group.
- Delete the sample files you replaced: `src/modules/projects.rs`, the
  `2026_12_20_000080_create_projects_table.rs` migration, the sample
  `Projects/Index` page, and `resources/js/types/projects.ts`.

Add `resources/js/pages/Clients/Index.vue` (or `.tsx` / `.svelte`), importing
`ClientsIndexPageProps` and `ClientDto` from
`@/types/generated/ClientsIndexPageProps` and `@/types/generated/ClientDto`.
The list handler renders `Clients/Index` with `clients` and `can_manage`;
`POST /clients` answers an Inertia request with `303 See Other` back to
`/clients` and a programmatic JSON caller with `201 {"client": {...}}`.
`with_tenant_tx` binds `app.current_account_id` for the RLS policy, so rows
from other accounts are invisible even to the table owner.

After editing, run:

```bash
cargo run --bin export_types
npm run check
cargo check --all-targets
```

## 5. API keys, OpenAPI, and MCP

### 5.1 Create an API key (shown once)

1. Start the app (`cargo run -- serve --host 127.0.0.1 --port 18014`), sign in
   as an account `owner` or `admin` (these roles hold `api_keys.manage`;
   `member` only has `api_keys.read`), and open `/settings/api-keys`.
2. Create a key with a name, environment (`live` or `test`), requested scopes
   (must be a subset of the actor's current permissions), optional per-key
   rate-limit override (1 to `max_key_limit`, default 600; default limit 60
   requests/minute) and optional expiry.
3. `POST /settings/api-keys` returns `201` with the one-time plaintext field
   `plaintextKey`, shaped `krk_{live|test}_{12_hex}_{64_hex}` (for example
   `krk_test_0123456789ab_<64 lowercase hex characters>`). Copy it now: only
   the visible prefix and its SHA-256 hash are stored, and the plaintext is
   never shown in list/export responses again. Effective permissions on every
   request are the intersection of the actor's current permissions and the
   key's scopes, so a member demotion narrows an existing key immediately.

```bash
export API_KEY='krk_test_REPLACE_WITH_THE_PLAINTEXT_KEY'
```

### 5.2 OpenAPI document

`GET /api/openapi.json` is mounted publicly and returns the deterministic
OpenAPI `3.1.0` document with the `bearerAuth` security scheme and the
registered paths (including `/mcp`):

```bash
curl -s http://127.0.0.1:18014/api/openapi.json
# expect openapi 3.1.0, components.securitySchemes.bearerAuth.scheme = "bearer",
# and a "/mcp" path (use `| jq` if installed to inspect the JSON)
```

### 5.3 MCP checks (`POST /mcp`)

`POST /mcp` is mounted outside the web CSRF group. The middleware order is
`McpOriginMiddleware` first, then `AuthenticateApiKey` (realm `mcp`), then
`PostgresRateLimiter` (atomic per-key and per-account fixed-window buckets),
with the entitlement checker wired when `billing` is installed. Send
`Content-Type: application/json`.

**Missing bearer -> `401`** with `WWW-Authenticate: Bearer realm="mcp"`:

```bash
curl -i -s -X POST http://127.0.0.1:18014/mcp \
  -H 'Content-Type: application/json' \
  --data '{"jsonrpc":"2.0","id":1,"method":"ping"}'
# HTTP/1.1 401 Unauthorized
# www-authenticate: Bearer realm="mcp"
# {"error":"invalid api key"}
```

The request is rejected before JSON-RPC dispatch, audit, or rate-limit quota
consumption.

**Disallowed `Origin` -> `403` JSON-RPC `-32003`** without consuming quota:

```bash
curl -i -s -X POST http://127.0.0.1:18014/mcp \
  -H 'Content-Type: application/json' \
  -H 'Origin: https://evil.example.test' \
  -H "Authorization: Bearer $API_KEY" \
  --data '{"jsonrpc":"2.0","id":2,"method":"ping"}'
# HTTP/1.1 403 Forbidden
# {"jsonrpc":"2.0","id":null,"error":{"code":-32003,"message":"origin not allowed"}}
```

`McpOriginMiddleware` runs outermost, before bearer authentication and the rate
limiter, so disallowed, duplicate, or non-visible-ASCII `Origin` headers are
rejected without spending a rate-limit token (the PostgreSQL bucket rows are
unchanged). Missing `Origin` is allowed; an allowlisted origin must match
`MCP_ALLOWED_ORIGINS` exactly. Loopback origins are not special.

**Allowed `Origin` + valid bearer -> `200`**:

```bash
curl -i -s -X POST http://127.0.0.1:18014/mcp \
  -H 'Content-Type: application/json' \
  -H 'Origin: https://app.example.test' \
  -H "Authorization: Bearer $API_KEY" \
  --data '{"jsonrpc":"2.0","id":3,"method":"ping"}'
# HTTP/1.1 200 OK
# {"jsonrpc":"2.0","id":3,"result":{}}
```

`initialize` negotiates `2025-06-18`, `2025-03-26`, or `2024-11-05` (falling
back to `2025-06-18`); notifications such as `notifications/initialized` return
`202 Accepted` with an empty body; `tools/list` starts as an empty list because
the generated app registers no tools until your provider adds them to the
`McpRegistry`. Successful responses carry `X-RateLimit-Limit`,
`X-RateLimit-Remaining`, and `X-RateLimit-Reset`.

**Rate limiting -> `429`**: each response reports remaining quota; when either
the per-key (default 60/minute, overridable up to 600) or per-account (300/min)
bucket is exhausted, `PostgresRateLimiter` returns `429 Too Many Requests` with
`Retry-After` and JSON `{"error":"rate limit exceeded","retryAfter":N}`. To see
it quickly, create a key with a per-key override of `2` in `/settings/api-keys`
and send three `ping` requests: the third is `429`, while another key or account
still gets `200`. A denied request never spends the other bucket's quota.

## 6. Billing webhooks outside CSRF

These four raw-body endpoints are registered on the public router, outside the
web session and CSRF middleware:

- `POST /webhooks/billing/stripe`
- `POST /webhooks/billing/abacate-pay`
- `POST /webhooks/billing/polar`
- `POST /webhooks/billing/woovi`

Send the provider's exact raw request bytes and signature headers (do not let a
client re-encode the JSON). Responses are:

- `200 OK` with `{"ok":true,"duplicate":false,"eventId":"<id>"}` for a new
  event; a replayed event returns `200` with `"duplicate":true` and
  `"eventId":null`. A delivery whose row is stuck at `status='failed'` (for
  example the earlier `502` below) is different: the provider's own retry
  atomically claims that row `FOR UPDATE SKIP LOCKED`, resets it to `pending`,
  re-reconciles, and answers `200` with `"duplicate":false` again — retries
  recover instead of deduplicating away.
- `401 Unauthorized` for an invalid, expired, or environment-mismatched
  signature (`invalid webhook signature`, `expired webhook timestamp`,
  `webhook environment mismatch`).
- `400 Bad Request` for malformed payloads or an invalid billing request.
- `503 Service Unavailable` with `{"error":"billing provider is not configured"}`
  when `BillingService` is bound (both `BILLING_PII_*` keys set) while that
  specific provider's own credential variables are all empty. A partial provider
  configuration instead fails closed at boot.

```bash
# Raw-body route: {} with no valid signature is handled outside CSRF.
# Expect 401 (configured provider, bad signature) or 503 (provider not configured),
# never a CSRF 403.
curl -i -s -X POST http://127.0.0.1:18014/webhooks/billing/stripe \
  -H 'Content-Type: application/json' --data-binary '{}'

# Contrast: a web form endpoint such as POST /login is CSRF-protected.
# Without the session CSRF token this returns 403.
curl -i -s -X POST http://127.0.0.1:18014/login \
  -H 'Content-Type: application/x-www-form-urlencoded' \
  --data 'email=owner%40example.test&password=invalid'
```

The same contrast holds for `POST /mcp`: it is outside CSRF and answers `401`
(no bearer) or `200` (valid bearer), whereas `POST /login` without a token
answers `403`.

## 7. Production handoff

Before deploying containers or moving to another host:

- Follow [docs/guides/self-hosting-and-deployment.md](../guides/self-hosting-and-deployment.md)
  for the multi-stage Docker build, running migrations as the migrator role
  while serving as the least-privilege `app_user`, `--kit-path` vendoring
  (local path dependencies must be vendored/replaced for a portable build),
  and rotation of `APP_KEY`, billing PII, OAuth encryption, and provider
  secrets.
- Keep `.env` out of Git and inject secrets from your deployment secret store.
- See [docs/guides/customization-and-upgrades.md](../guides/customization-and-upgrades.md)
  when upgrading the generated app or adding more modules later.
