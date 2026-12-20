# Phase 2 — P2-Api-Mcp: API Keys, Bearer Auth, Rate Limiting & MCP Server

Status: `Verified & Approved — Gemini Helium cross-family review PASS (0 Blockers, 0 Majors)`
Branch: `feat/p2-api-mcp` · Base: `main` @ `39db89f` · Remediation HEAD: `f479b9d` · Date: `2026-12-20`
Related: [PRODUCT.md](../../PRODUCT.md) (§3, §5) · [ARCHITECTURE.md](../../ARCHITECTURE.md) (§5) · [Phase 0 crates audit](../phase-0/02-crates-audit.md) · [Phase 1 core contracts](../phase-1/01-core-contracts.md)
Source of truth: `crates/kit-api/**`, `crates/kit-mcp/**`, workspace `Cargo.toml` / `Cargo.lock`.

> **Accuracy note.** Behavioural claims below are backed by the crate source at `f479b9d`.
> Verification counts and verbatim `PROOF ...` lines in §4 are the recorded outputs of the live
> PostgreSQL 17 run against `f479b9d` (`KIT_PG_PORT=55483`, exit `0`, 135/135 tests passed).

---

## 1. Upstream Recheck — Build First-Party vs Adopt

Both candidate crates were re-audited against the locally unpacked registry sources and
[`docs/phase-0/02-crates-audit.md`](../phase-0/02-crates-audit.md) before implementation. Both are
rejected in favour of first-party crates (`kit-api`, `kit-mcp`) built on `kit-core`, `laravel-rust`,
and `kit-tenancy`.

### 1.1 `laravel-sanctum 0.4.1` — rejected (Build-in-House)

Metadata verified: MIT, `laravel-rust = "0.4"`, edition 2024, zero forbidden dependencies
(`sha2`, `subtle`, `crc32fast`, `hex`; features `mysql`/`postgres`/`sqlite` with no default).

Exact rejection reasons:

1. **Hard UUIDv7 blocker.** `PersonalAccessToken { id: i64, tokenable_id: i64 }`
   (`personal_access_token.rs:18,21,90,114`), `HasApiTokens: Model<Key = i64>`
   (`has_api_tokens.rs:30`), and the migration `personal_access_tokens` uses `table.id()` plus
   `table.morphs("tokenable")`, which renders `tokenable_id` as `bigint`
   (`2019_12_14_000001_create_personal_access_tokens_table.rs:6-7`,
   `blueprint.rs:109,398,444-445`). See audit §4.9 / §8.
2. **ASCII-digit-only bearer parser.** `is_valid_bearer_token` accepts an `id|token` form only when
   the id is all ASCII digits (`guard.rs:116-122`), so a UUID-keyed token could never be parsed.
   Our key format (`krk_{live|test}_{12_hex}_{64_hex}`) is non-numeric by design.
3. **Session outranks bearer → scope widening.** The guard resolves session/`ActingAs` users before
   consulting the bearer token (`guard.rs:175-199`), and a session-authenticated request receives
   `TransientToken` with `*` abilities (`abilities.rs:22-36`). A request carrying both a session
   cookie and a scoped bearer token is therefore authorized at `*`.
4. **Maximally privileged default.** `create_token()` initializes `abilities: vec!["*"]`
   (`has_api_tokens.rs:60-67`); the convenient creation path is the widest grant.
5. **Unthrottled `last_used_at` SQL UPDATE.** Every bearer-authenticated request runs
   `access_token.update().last_used_at(...)` when `config.last_used_at` is enabled
   (`guard.rs:222-227`; default on in `config.rs:65-66`), creating write amplification and lock
   contention under load.
6. **Zero rate limiting.** The crate ships no per-key or per-account throttling and no atomic
   dual-bucket limiting; `kit-api` needs key + account fixed-window limits with response headers.
7. **Stateful domain matching weakness (low).** `stateful.rs:105-149` strips scheme
   case-sensitively and wildcard `matches_pattern` ignores scheme and matches `/`/`@`, so
   `*.example.com/*` matches attacker-controlled paths.

### 1.2 `laravel-mcp 0.5.0` — rejected (Build-in-House)

Metadata verified: MIT, `laravel-rust = "0.4"`, edition 2024, zero forbidden deps, zero AI/LLM SDKs.

Exact rejection reasons:

1. **HIGH — unconditional loopback origin bypass.** `origin_allowed` returns `true` for
   `localhost`, `127.0.0.1`, and `[::1]` on any port for `http`/`https`, in every environment
   (`src/middleware.rs:61-63`), so a browser page on loopback can drive the endpoint regardless of
   `allowed_origins`. Our implementation has **no loopback bypass**.
2. **HIGH — unauthenticated default web routes.** Registered web routes carry only default MCP
   middleware; authentication must be attached by the app explicitly
   (`registrar.rs:32-35,86-94`, cited as `registrar.rs:142` in audit §4.10). Our routes are
   explicitly mounted behind `kit-api` bearer auth and rate limiting.
3. **MEDIUM — no JSON Schema argument validation on `tools/call`.** `call_tool` looks up the tool
   and invokes it without validating incoming `arguments` against `tool.schema()`
   (`src/server/methods.rs:450-468,534-550`). Our dispatcher validates first.
4. **Transitive dependency bloat.** Pulls `serde_norway`, `sha1`, `mime_guess`, `regex`,
   `indexmap`, and `serde_json` with `features = ["preserve_order"]` (`Cargo.toml`), none required
   for a server-side Streamable HTTP MCP endpoint.
5. **Tight coupling required.** The security posture we require cannot be bolted on cleanly from
   outside: `kit-api` bearer authentication/rate limiting (`AuthenticateApiKey`, rate limit
   headers), `kit_core::controls::{Authorizer, EntitlementChecker}` fail-closed gates, and
   `AuditRegistry` event emission with redacted metadata all live inside the dispatcher.
6. **Upstream status.** `laravel-mcp 0.5.0` contains no reference to upstream proposal `#1142`;
   it is an independent port of PHP `laravel/mcp` v1.3.0, and `#1142` remains unmerged.

### 1.3 Upstream `laravel/rust-framework` proposals

`#1267` (OpenAPI / API resources) and `#1142` (MCP servers) remain unshipped in the pinned
`laravel-rust = "=0.4.0"` (audit §4.9/§4.10; `ARCHITECTURE.md` §5/§7). Neither is depended on; both
`kit-api` and `kit-mcp` are workspace members pinned to `laravel-rust = "=0.4.0"` with committed
`Cargo.lock`.

---

## 2. `crates/kit-api` — Architecture & Security Model

### 2.1 Workspace integration, features & dependencies

- Workspace member `crates/kit-api`; `default = ["postgres"]`; `postgres` enables
  `kit-core/postgres` and `laravel-rust/database-postgres`. The root workspace dependency
  `laravel-rust` has `default-features = false, features = ["inertia"]`, so no DB driver leaks into
  DB-free crates.
- `#![forbid(unsafe_code)]` at `src/lib.rs`; `[lints] workspace = true`.
- Dependencies: `kit-core`, `laravel-rust`, `ts-rs`, `uuid` (v7 + serde), `jiff`, `serde`,
  `serde_json`, `thiserror`, `async-trait`, `tracing`, `http`, `sha2`, `hex`, `subtle = "2"`,
  `getrandom = "0.4"`. Dev: `tokio`, `tempfile`, `kit-tenancy`. Zero forbidden TLS/OpenSSL deps and
  zero AI SDKs.
- Public modules (`src/lib.rs`): `dto`, `exports`, `hooks`, `http`/`middleware`/`provider`
  (`postgres` gated as applicable), `key`, `openapi`, `principal`, `rate_limit`, `service`;
  shared `ApiError` enum maps to generic client responses (`401`/`403`/`404`/`409`/`429`/`500`)
  without leaking prefixes, hashes, plaintexts, or DB details.

### 2.2 Key format, entropy, hashing & secret redaction

- Plaintext shape `krk_{live|test}_{12_hex}_{64_hex}`: 6 random bytes (48 bits) in the visible
  prefix (`KEY_PREFIX_RANDOM_BYTES = 6`) and 32 random bytes (256 bits) in the secret
  (`KEY_SECRET_BYTES = 32`), generated with `getrandom::fill`; `KEY_PREFIX_LEN = 21`,
  `PLAINTEXT_KEY_LEN = 86`.
- Only the prefix and lowercase-hex SHA-256 digest of the full plaintext are persisted.
  `hash_api_key` computes SHA-256; `verify_key_hash` decodes a 64-char lowercase hex digest and
  compares via `subtle::ConstantTimeEq::ct_eq`.
- `SecretApiKey` has redacted `Debug` (`"[redacted]"`) and deliberately implements neither
  `Display` nor `Serialize`; `GeneratedApiKey`/`CreatedApiKey` `Debug` also redact the secret.
  Plaintext is exposed only through `expose_secret()` at the single creation response boundary.
  `POST /settings/api-keys` returns `201 Created` with `CreatedApiKeyResponseDto`
  (`plaintextKey` shown once); list/page/export APIs never include it or the hash.
- `parse_api_key` enforces exact length, lowercase env and hex, and prefix consistency.

### 2.3 Scope grammar & key name rules

- `validate_scope`: rejects empty, `"*"`, whitespace/control/non-printable characters; requires at
  least two dot-separated segments; each segment starts with a lowercase ASCII letter and continues
  with `[a-z0-9_-]` (hyphen allowed only in non-first segments). Effectively
  `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_-]*)+$`.
- `validate_scopes`: requires non-empty list, validates each, deduplicates and sorts into a
  `BTreeSet<String>`.
- `validate_key_name`: trims, rejects empty, more than `120` characters (`MAX_KEY_NAME_CHARS`), or
  any control character.

### 2.4 PostgreSQL 17 schema, RLS & `SECURITY DEFINER` resolver

Embedded via `laravel::db::migrations!(pub fn migrations = "database/migrations")` and registered by
`ApiServiceProvider` (`#[cfg(feature = "postgres")]`).

- `2026_12_19_000050_create_api_keys_tables.rs`:
  - `api_keys` (UUID PK from UUIDv7, `account_id`, `created_by_user_id`, `name`,
    `environment IN ('live','test')`, `key_prefix UNIQUE` CHECK
    `^krk_(live|test)_[0-9a-f]{12}$`, `key_hash UNIQUE` CHECK `^[0-9a-f]{64}$`, `scopes JSONB`
    non-empty array CHECK, optional `rate_limit_per_minute > 0`, `expires_at`, `last_used_at`,
    `revoked_at`, `revoked_by_user_id`, `created_at`, `updated_at`).
  - Indexes: `(account_id, created_at DESC)`, `(created_by_user_id)`, partial
    `(account_id) WHERE revoked_at IS NULL`.
  - `api_key_rate_limits` keyed `(bucket_key, window_start_epoch, window_secs)` with CHECKs and
    `(account_id, updated_at)` index.
- `2026_12_19_000051_create_api_keys_rls.rs`:
  - `ENABLE` + `FORCE ROW LEVEL SECURITY` on both tables; `tenant_isolation` policies using
    `account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid` for
    `USING` and `WITH CHECK`.
  - `api_resolve_key_by_prefix(p_key_prefix TEXT)` is `LANGUAGE sql STABLE SECURITY DEFINER`
    with `SET search_path = pg_catalog, public`, returning one row by prefix before tenant GUC
    binding; `REVOKE ALL ... FROM PUBLIC`, then `GRANT EXECUTE` + table DML to `app_user` only if
    the role exists.
  - Conditional foreign keys added only when `public.accounts` / `public.users` exist
    (`fk_api_keys_account_id` and `fk_api_key_rate_limits_account_id` `ON DELETE CASCADE`;
    `fk_api_keys_created_by_user_id` `ON DELETE CASCADE`; `fk_api_keys_revoked_by_user_id`
    `ON DELETE SET NULL`), preserving migration ordering independence from `kit-tenancy`.

### 2.5 Live principal resolution, intersection & anti-escalation

- `PostgresAccountPrincipalResolver` (default guard `"web"`) resolves the key creator's live
  membership and RBAC permission set inside a tenant transaction; `StaticPrincipalResolver` serves
  tests/embedding. Fields checked: `user_id` and `account_id` must match the key row.
- Effective bearer permissions are
  `intersect_permissions(actor_live_perms, key_scopes)` — sorted intersection that strips `*`
  even when either side contains it.
- Anti-escalation at creation (`ApiKeyService::create_key`): requires `api_keys.manage`, validates
  name/scopes, and rejects any requested scope the actor does not currently hold; validates
  `rate_limit_per_minute` `1..=max_key_limit` and future `expires_at`; stores only hash/prefix.
- `AuthenticatedApiKey` builds a strictly account-scoped `ActorContext` with
  `is_platform_admin = false` invariant (principal's flag is never propagated); `TenantContext`
  binds the key's account/user/role.
- `AuthenticateApiKey` trusts only the `Authorization: Bearer` token; session cookies and
  pre-existing `ActorContext`/`TenantContext` extensions are ignored/overwritten (no session
  widening). It rejects missing/multiple/malformed `Authorization` headers, invalid
  `x-account-id` (`400`), mismatched cross-tenant `x-account-id` (`403`), revoked/expired keys,
  unknown/non-member owners (`403`), and live-demoted owners (live permission intersection shrinks
  on every call).
- `last_used_at` is updated only when older than `last_used_throttle_secs` (default 60s) via a
  conditional update guarded by `revoked_at IS NULL`.

### 2.6 Rate limiting

- `RateLimitConfig` defaults: `default_key_limit = 60`, `max_key_limit = 600`,
  `account_limit = 300`, `window_secs = 60`; `validate()` rejects zero limits/window and
  `default_key_limit > max_key_limit`.
- Two fixed-window buckets per request: per-key (`key:<id>`) with optional override clamped to
  `max_key_limit`, and per-account (`acct:<id>`); the tighter remaining quota decides the reported
  decision.
- `InMemoryRateLimiter`: checks both buckets before incrementing either; intended for
  tests/single-process use only.
- `PostgresRateLimiter`: single tenant-scoped transaction increments both buckets with conditional
  `WHERE request_count < limit`; if the second bucket is exhausted it aborts via `RollbackDenied`
  so the per-key increment is rolled back (a denied request never burns key quota).
- Headers attached on success and denial: `X-RateLimit-Limit`, `X-RateLimit-Remaining`,
  `X-RateLimit-Reset` (epoch seconds); denial returns `429 Too Many Requests` JSON
  `{"error":"rate limit exceeded","retryAfter":N}` plus `Retry-After`. Header insertion uses
  lowercase names internally (`x-ratelimit-*`, `retry-after`).
- `AuthenticateApiKey` runs rate limiting after bearer authentication; backend errors return a
  generic `500`.

### 2.7 OpenAPI 3.1 builder & `GET /api/openapi.json`

- `OpenApiRegistry` / `build_openapi_document` emit deterministic OpenAPI `3.1.0` with `info`,
  `paths`, and `components.securitySchemes.bearerAuth` (`type: http`, `scheme: bearer`,
  `bearerFormat: API Key`) plus `ErrorResponse` / `RateLimitErrorResponse` schemas.
- Paths, methods, responses, and headers are `BTreeMap`-backed so registration order never changes
  output bytes. Protected routes (`requires_auth`) get `security: [{"bearerAuth":[]}]`,
  `x-required-scopes`, and default `401`/`403`/`429` responses (429 includes rate limit headers).
- `register_api_routes` mounts `GET /api/openapi.json` returning the registry document (`200`).

### 2.8 Web routes, provider & audit/privacy hooks

- `register_web_routes`: `GET /settings/api-keys` (Inertia `Settings/ApiKeys`, requires actor +
  tenant + `api_keys.read`), `POST /settings/api-keys` (`201` JSON creation response, requires
  `api_keys.manage`), `DELETE /settings/api-keys/{id}` (`303` redirect for `X-Inertia` requests,
  otherwise `200` JSON with revoked `apiKey`). Unauthenticated → `401`; missing tenant → `403`;
  insufficient permission → `403`.
- `ApiServiceProvider`: composes `KitCoreServiceProvider` (dedup proven), registers migrations,
  `ModuleDescriptor("api", version, [])`, permissions `api_keys.read` / `api_keys.manage`,
  navigation `api.keys` → `/settings/api-keys`, page contract `Settings/ApiKeys`, audit/privacy
  hooks, `OpenApiRegistry` info and `/api/openapi.json` route spec, binds `ApiConfig`, and resolves
  the provider at boot.
- `ApiAuditHook` records `AuditEvent`s in memory and logs only `action`, `event_id`, and
  `account_id` — never metadata (scopes, prefixes) or secrets/hashes. Service emits
  `api_key.created` and `api_key.revoked` with key metadata only (no plaintext/hash).
- `ApiPrivacyHook`: export returns key metadata only for the subject's account/user (no `key_hash`,
  no plaintext); delete removes the user's keys and their `key:*` rate-limit buckets; anonymize
  sets `revoked_at = COALESCE(revoked_at, now())` and scrubs `name` to `"Redacted API Key"`.
  Without `account_id` operations return empty/no-op reports.

### 2.9 `ts-rs` exports

- `API_TYPE_FILES` = exactly 5 files: `ApiKeyDto.ts`, `ApiKeyEnvironment.ts`,
  `ApiKeysPageProps.ts`, `ApiScopeOptionDto.ts`, `CreatedApiKeyResponseDto.ts`, plus an
  alphabetical `api.ts` barrel (never `index.ts`).
- `ApiKeysPageProps` fields (camelCase): `keys`, `availableScopes`, `environments`,
  `defaultEnvironment`, `canManage`, `defaultRateLimitPerMinute`, `maxRateLimitPerMinute`;
  component constant `"Settings/ApiKeys"`.
- Exported output is deterministic, contains zero `bigint` and zero `keyHash`/`key_hash`, and
  coexists with `kit-core`'s `export_core_types` (`index.ts` + `api.ts` side by side, no cross
  imports).

---

## 3. `crates/kit-mcp` — Architecture & Protocol Spec

### 3.1 Workspace integration, features & dependencies

- Workspace member `crates/kit-mcp`; `default = ["postgres"]`; `postgres` enables
  `kit-core/postgres`, `kit-api/postgres`, `laravel-rust/database-postgres`.
  `#![forbid(unsafe_code)]`, `[lints] workspace = true`.
- Dependencies: `kit-core`, `kit-api`, `laravel-rust`, `uuid`, `jiff`, `serde`, `serde_json`,
  `thiserror`, `async-trait`, `tracing`, `http`. Dev: `tokio`, `kit-tenancy`.
- **Zero AI/LLM SDK dependencies** (audit for `openai|anthropic|rig-core|langchain|ollama|mistral|gemini|llm`
  returns `ZERO_AI_SDK`); the host app defines tools and the agent runtime speaks wire protocol.

### 3.2 Streamable HTTP & JSON-RPC 2.0 protocol

- `POST /mcp` (configurable `McpConfig::endpoint_path`, default `DEFAULT_ENDPOINT_PATH = "/mcp"`);
  `GET` and `DELETE` return `405 Method Not Allowed` with `Allow: POST`.
- Body cap defaults to `DEFAULT_MAX_BODY_BYTES = 1_048_576` (1 MiB); oversize → HTTP `413`
  with JSON-RPC `INVALID_REQUEST`. Invalid JSON/envelope → `400`/`PARSE_ERROR`.
- `SUPPORTED_PROTOCOL_VERSIONS = ["2025-06-18", "2025-03-26", "2024-11-05"]`;
  `DEFAULT_PROTOCOL_VERSION = "2025-06-18"`; `initialize` negotiates a supported requested version
  or falls back to default and advertises `{tools, resources}` capabilities and server name/version.
- Notifications (no `id`) always yield HTTP `202 Accepted` with no body, regardless of method.
- Methods: `initialize`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/read`;
  unknown method → JSON-RPC `METHOD_NOT_FOUND` `-32601` with HTTP `200`.
- Error codes: standard `-32700`/`-32600`/`-32601`/`-32602`/`-32603` plus server
  `UNAUTHORIZED -32001`, `FORBIDDEN -32003`, `RATE_LIMITED -32029`. Handler diagnostics are logged
  server-side and never echoed to clients.

### 3.3 Strict Origin validation

- `validate_origin(option, allowed_origins)`: a **missing** `Origin` is allowed (CLI/non-browser
  agents); a present origin must normalize and exactly match an allowlist entry.
- Rejects blank/whitespace/control characters, wildcard `*` in request or allowlist (wildcard
  entries are ignored), non-`http`/`https` schemes, userinfo (`@`), path/query/fragment, invalid
  or zero port, empty host.
- **Zero unconditional loopback bypass:** `localhost`, `127.0.0.1`, and `[::1]` are rejected
  unless explicitly listed in `allowed_origins`. Default `allowed_origins` is empty, so every
  browser-originated request is rejected until configured.
- Normalization lowercases scheme/host and strips default ports (`http:80`, `https:443`); mismatch
  returns HTTP `403` JSON-RPC `FORBIDDEN` before auth/body handling.

### 3.4 Typed registries & JSON Schema validation

- `McpTool` / `McpResource` traits expose descriptors (`required_scopes`, optional
  `required_entitlement`; resource includes `uri`, `mime_type`).
- `McpRegistry::register_tool` rejects blank names, duplicate names, non-object `input_schema`, and
  empty/`*`/malformed `required_scopes` (reusing `kit_api::validate_scopes`).
  `register_resource` rejects blank URI/name, duplicate URIs, and invalid scopes.
- `McpCallContext` carries the authenticated `ApiKeyAuthContext`, `TenantContext`, and
  `ActorContext` exactly as bearer auth resolved them.
- `schema::validate_arguments`: dependency-free validator covering `type`, `required`,
  `properties`, `additionalProperties: false`, `enum`, nested objects, and array `items`, with
  recursion bound `MAX_DEPTH = 16`. Error messages name the failing path but never echo argument
  values, so secrets are not reflected back. Validation runs before any tool handler executes;
  failures return `400`/`INVALID_PARAMS` and audit `mcp.tool.failed` (`reason: "invalid_arguments"`).

### 3.5 Control boundaries & audit emission

- `McpServer` holds `Arc<dyn Authorizer>` (default `ActorPermissionAuthorizer`) and optional
  `Arc<dyn EntitlementChecker>`, plus optional `AuditRegistry`.
- `evaluate_access` runs `Authorizer::authorize` per required scope; `Forbidden` → audit reason
  `missing_scope`, backend error → internal denial (`authorization_error`). If an entitlement is
  required and no checker is wired, it **fails closed** with `missing_entitlement`; `Ok(false)` →
  `missing_entitlement`, `Err` → internal `entitlement_error`.
- Both **list filtering** and **call/read execution** use the same gate: in `tools/list` /
  `resources/list`, entries the caller cannot access are omitted; denial at call/read time returns
  `403` JSON-RPC `FORBIDDEN` and is audited.
- Server-wide gates (`McpConfig::required_permission` / `required_entitlement`) apply to
  `tools/list`, `tools/call`, `resources/list`, `resources/read` (not `initialize`/`ping`).
- Audit events (metadata redacted — tool/resource name, key id/prefix, reason, `isError`,
  `durationMs`; never raw args/tokens/hashes): `mcp.tool.called`, `mcp.tool.denied`,
  `mcp.tool.failed`, `mcp.resource.read`, `mcp.resource.denied`, `mcp.resource.failed`.

### 3.6 Provider & transport wiring

- `McpServiceProvider` composes `KitCoreServiceProvider` and `ApiServiceProvider`, registers
  `ModuleDescriptor("mcp", version, ["api"])`, binds `McpConfig` and an empty `McpRegistry`
  (`postgres`), and registers `POST /mcp` in `OpenApiRegistry` with responses
  `200/202/400/401/403/405/413/429`; `boot()` validates config and resolves the registry.
- `register_mcp_routes` / `register_mcp_routes_default` mount `POST /mcp` behind
  `.middleware((McpOriginMiddleware::from_container(), auth))` plus `GET`/`DELETE` 405 handlers.
  Because `laravel-rust-http`'s tuple middleware wraps in reverse order,
  `McpOriginMiddleware` executes **outermost before `AuthenticateApiKey`**, rejecting disallowed,
  duplicate, or non-visible-ASCII `Origin` headers with `403` before auth, DB lookups, or
  rate-limit consumption. It resolves allowed origins from `McpServer` or `McpConfig` and fails
  closed to an empty allowlist if neither is bound.
- **Bounded streaming before buffering.** `mcp_post` extracts raw `http::Request<Body>`
  (bypassing Axum's `FromRequest for Request`, which calls unbounded `load_input()`).
  `handle_mcp_post_parts` strictly checks `Origin` → `Content-Length` (rejecting
  duplicate/malformed with `400` and oversized with `413` JSON-RPC `-32600`) → auth/tenant/actor
  equality (`call_context`: verifying `actor.active_account_id`, `actor.user_id`,
  `tenant.account_id`, and `tenant.user_id` all match `api_key`) → bounded
  `axum::body::to_bytes(body, max_body_bytes)`.
- **API hardening in `kit-api` (`f479b9d`).** `extract_requested_account` inspects
  `get_all(header)` so duplicate or non-visible-ASCII `x-account-id` values return `400`
  (`"invalid account header"`). `api_keys` enforces cross-column
  `CHECK (key_prefix LIKE 'krk_' || environment || '_%')` (`23514`). `GeneratedApiKey` and
  `StoredApiKey` redact `key_hash` in `Debug`, both limiters reject
  `key_limit_override == Some(0)` before touching buckets, `InMemoryRateLimiter` prunes expired
  buckets, `revoke_key` emits `api_key.revoked` only on the active→revoked transition, and
  OpenAPI `x-required-scopes` are sorted and deduplicated.
- **Middleware-level auth rejection:** `kit-api`'s `AuthenticateApiKey` runs before JSON-RPC
  dispatch, so missing/invalid/revoked/expired keys return HTTP `401` with body
  `{"error":"invalid api key"}` and `WWW-Authenticate: Bearer realm="mcp"` (when constructed with
  `.with_realm("mcp")`). No JSON-RPC payload or audit event is produced at that layer.
  `handle_mcp_post` also re-checks request extensions (`ApiKeyAuthContext`, `TenantContext`,
  `ActorContext`) and returns a JSON-RPC `401` if any required binding is absent or mismatched.

---

## 4. Verification Evidence (from commit `f479b9d`)

All counts and `PROOF` lines below are the verified outputs recorded against `f479b9d` on live
PostgreSQL 17 (`postgres:17-alpine` on `127.0.0.1:55483`).

### 4.1 Tests

Command:
`KIT_PG_PORT=55483 cargo test -p kit-api -p kit-mcp --locked -- --nocapture --test-threads=1`
Exit status: `0`

| Target | Result |
|---|---|
| `kit-api` library unit tests | `48 passed; 0 failed; 0 ignored` (0.04s) |
| `kit-api` `tests/postgres_api.rs` | `6 passed; 0 failed; 0 ignored` (1.78s) |
| `kit-mcp` library unit tests | `71 passed; 0 failed; 0 ignored` (0.02s) |
| `kit-mcp` `tests/postgres_mcp.rs` | `10 passed; 0 failed; 0 ignored` (1.55s) |
| Doc-tests | `0 passed; 0 failed; 0 ignored` |
| **Total** | **135 passed; 0 failed; 0 ignored** |

Verbatim `PROOF` lines (`crates/kit-api/tests/postgres_api.rs`):

```text
PROOF test_01 RLS forced on 2 tables, unscoped app_user rows=0, cross-tenant INSERT=42501, cross UPDATE/DELETE=0, resolver SECURITY DEFINER search_path pinned, PUBLIC EXECUTE revoked, app_user NOBYPASSRLS and DML-only, env/prefix CHECK 23514, 4 FKs present
PROOF test_02 exact krk format, Debug redaction, SHA-256 at rest, list omits hash, last_used throttle/backdate, expired 401, revoked 401 + revoked_by_user_id
PROOF test_03 create_key validation/anti-escalation, intersection={"account.read", "api_keys.read", "members.read"}, session overwritten (admin=false), demotion intersection={"account.read", "members.read"}, removal 403, cross-tenant 403, malformed header 400
PROOF test_04 key1 200/rem 1->0 then 429 key scope + Retry-After, key2 200 then 429 account scope + Retry-After, PG key2 request_count=1 (rolled back), account=3, tenant B 200, direct scope=Account
PROOF test_05 OpenAPI 3.1 bearerAuth/registered routes/x-required-scopes/401-403-429, GET Inertia props canManage=true limit=60/600, POST 201 one-time plaintext, DELETE Inertia 303 + JSON 200, unauth 401/403
PROOF test_06 audit recorded 4 created + 1 revoked with zero plaintext/hash, privacy export=2 records metadata-only, anonymize revoked+redacted 2, delete removed user A keys and key:<id> buckets leaving B intact, ts-rs deterministic 6 files + core coexistence
```

Verbatim `PROOF` lines (`crates/kit-mcp/tests/postgres_mcp.rs`):

```text
PROOF 01 unauthenticated POST /mcp -> 401 Unauthorized with WWW-Authenticate: Bearer realm="mcp" (generic error body, no JSON-RPC dispatch, no audit)
PROOF 02 malformed/unknown/revoked/expired keys -> 401 Unauthorized (no key material echoed); a healthy key -> 200 OK
PROOF 03 wrong-scope key -> 403 (-32003) on tools/call and resources/read, audit mcp.tool.denied/mcp.resource.denied reason=missing_scope, entries omitted from tools/list and resources/list
PROOF 04 entitlement `mcp.pro` absent -> 403 (-32003) with audit reason=missing_entitlement and kit.gated omitted from tools/list
PROOF 05 Tenant A key + x-account-id: Tenant B -> 403 Forbidden; tenant-scoped tool returned 5 of 5 Tenant A keys and 0 of 2 Tenant B keys; app_user without GUC saw 0 rows
PROOF 06 privileged tool 200 OK before owner->member demotion of the key creator, 403 (-32003) on the very next POST /mcp; tools/list no longer advertises kit.privileged
PROOF 07 disallowed origin and loopback origins (localhost/127.0.0.1/[::1]) -> 403 when not allowlisted; missing Origin -> 200 OK; allowlisted https://app.example.test -> 200 OK
PROOF 08 POST /mcp with a 2/min key -> 200 with X-RateLimit-Limit=2, X-RateLimit-Remaining=1 then 0 and X-RateLimit-Reset; third call -> 429 with Retry-After=30 while another key still gets 200
PROOF 09 GET /mcp and DELETE /mcp -> 405 Method Not Allowed with Allow: POST; a 1.1 MB body (declared Content-Length or chunked stream) -> 413 Payload Too Large (-32600)
PROOF 10 initialize negotiated 2025-03-26 and fell back to 2025-06-18; ping 200; notifications/initialized 202 Accepted with empty body; tools/list ["kit.tenant_api_keys", "kit.echo", "kit.privileged"]; tools/call 200 with mcp.tool.called audit carrying no raw args, hash, or bearer; invalid args -32602; resources/read 200 with mcp.resource.read audit
```

### 4.2 Clippy

Command: `cargo clippy -p kit-api -p kit-mcp --all-targets -- -D warnings`
Exit status: `0` (only the pre-existing workspace manifest warning `unused workspace dependency
kit-mcp` until the Wave 2.2 app integration consumes the crate).

### 4.3 Static audits & hygiene

- Forbidden dependency audit (`native-tls`, `openssl-sys`, `ring`, `openssl`):
  `ZERO_FORBIDDEN_DEPS`.
- AI SDK audit (`openai|anthropic|rig-core|langchain|ollama|mistral|gemini|llm`):
  `ZERO_AI_SDK`.
- Unsafe audit: `ZERO_UNSAFE` (`#![forbid(unsafe_code)]` in both crates).
- Container cleanup: test container `p2-api-mcp-pg-55483` removed; `LEFTOVER_CONTAINERS=` empty.

---

## 5. Wave 2.2 Integration Notes (`P2-Integrate`)

1. **Providers & bindings.** Register `ApiServiceProvider` and `McpServiceProvider` in the app
   provider list; bind `ApiKeyService` and `McpServer` (with `McpConfig`/`McpRegistry`), and add
   `kit_api::migrations()` after `kit-tenancy`'s migrations so conditional FKs attach to existing
   `accounts`/`users` tables.
2. **Routes.**
   - Mount `kit_api::register_web_routes` behind web authentication, CSRF protection, and tenant
     middleware (the handlers require matching `ActorContext` + `TenantContext`).
   - Mount `kit_api::register_api_routes` (`GET /api/openapi.json`) publicly or behind the app's
     preferred auth policy.
   - Mount `kit_mcp::register_mcp_routes_default(router, AuthenticateApiKey::new(api_service).with_realm("mcp"))`
     (or `register_mcp_routes`) **outside CSRF** so bearer API clients work, with
     `McpOriginMiddleware` outermost followed by `AuthenticateApiKey` bearer auth and rate
     limiting.
3. **TS contracts.** Run `kit_api::export_api_types` into the shared TS contracts directory next
   to `kit_core::export_core_types`; `api.ts` coexists with `index.ts`.
4. **Frontend.** Build the `Settings/ApiKeys` Inertia page consuming `ApiKeysPageProps` (including
   `canManage`, `defaultRateLimitPerMinute`, `maxRateLimitPerMinute`, `availableScopes`,
   `defaultEnvironment`), with one-time plaintext display after `POST /settings/api-keys`.
5. **Entitlements.** Wire a real `EntitlementChecker` (for example `PostgresEntitlementChecker`
   from `kit-billing`) into `McpServer::with_entitlements` when billing is enabled; leaving it
   unset fails closed for entitlement-gated tools.
6. **Workspace dependency warning.** The `unused workspace dependency kit-mcp` warning clears
   automatically once the generated app/CLI template depends on `kit-mcp`.
7. **Rate limiter deployment.** `InMemoryRateLimiter` is for single-process/tests only;
   multi-process deployments MUST use `PostgresRateLimiter` (atomic single-transaction dual bucket).
8. **Global `SpoofMethods` middleware.** In `laravel-rust-http 0.4.0`, global `SpoofMethods`
   reads `application/x-www-form-urlencoded` POST bodies up to `LimitBody` (2 MiB default) before
   routing; `application/json` skips this path. Clients calling `POST /mcp` should send
   `Content-Type: application/json`.

---

## 6. Known Tradeoffs & Follow-ups

- **`kit-mcp` workspace dependency warning** is transient until Wave 2.2 template integration.
- **OpenAPI generator** is intentionally minimal (deterministic JSON building, no proc-macro or
  route reflection); follow-up can add request/response schema builders if the API surface grows.
- **MCP surface** implements tools + resources only (no prompts/completions/subscriptions/OAuth
  server); upstream `#1142` remains unshipped in `laravel-rust 0.4.0` and should be rechecked
  before any future migration.
- **Rate limit buckets** are fixed-window (not sliding/token-bucket); the atomic denial rollback
  preserves quota but window-boundary bursts remain possible.
- **Oversized valid-origin authenticated MCP POST.** `McpOriginMiddleware` rejects disallowed
  origins outermost with 0 rate-limit quota consumed, whereas an authenticated request carrying an
  allowed `Origin` and an oversized `Content-Length`/body consumes 1 rate-limit token inside
  `AuthenticateApiKey` before `mcp_post` returns `413`.
- **`to_bytes` stream errors.** Any `axum::body::to_bytes` error (including client disconnect or
  malformed chunk framing, not solely `LengthLimitError`) maps to `413` JSON-RPC `-32600`.
- **Privacy delete** removes `key:*` buckets for the user's keys but leaves account-scoped
  `acct:*` buckets until expiry; those contain no PII and expire with the window.

### 6.1 Independent Cross-Family Review Outcome (Gemini Helium)

- **Round 1** (`antigravity / gemini-helium`, `thought_level: xhigh`, reviewing `39db89f..a5c7638`):
  `VERDICT: CHANGES_REQUIRED` — **0 Blockers, 2 Majors, 8 Minors**.
  - **Major #1:** unbounded request body buffering before `max_body_bytes` in `kit-mcp`.
  - **Major #2:** `Origin` validation failed open on non-visible-ASCII headers and ignored
    duplicate `Origin` headers.
  - **Minors #1–#8:** `Origin` ordering vs auth middleware, strict `x-account-id` parsing,
    `key_hash` `Debug` redaction, `key_limit_override == Some(0)` rejection, `McpConfig` doc
    alignment, context equality checks + `register_web_routes` doc, hardening bundle (bucket
    pruning, whitespace rejection, log redaction, DB env/prefix `CHECK`, single-fire
    `api_key.revoked` audit, `McpError` mapping, sorted OpenAPI `x-required-scopes`), and
    regression tests in `postgres_api.rs` / `postgres_mcp.rs`.
- **Remediation commit:** `f479b9d` (`fix(kit-api,kit-mcp): remediate cross-family review findings`).
- **Round 2 re-review** (`antigravity / gemini-helium`, `thought_level: xhigh`, reviewing
  `f479b9d`): **`VERDICT: PASS (0 Blockers, 0 Majors)`** — all **10/10** prior items confirmed
  `RESOLVED`. Non-blocking doc/framework caveats captured in §5.8 and §6 above.
