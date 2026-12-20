# Phase 2 — Storage & Privacy Module Reference (Wave 2.2)

Source of truth: `Cargo.toml`, `Cargo.lock`, `crates/kit-storage/**`, `crates/kit-privacy/**`, and
`crates/kit-core/src/storage.rs` on branch `feat/p2-storage-privacy`. Every symbol, table, column,
constraint, index, route, permission, audit action, environment variable, DTO file, and test count
below is verified directly against the workspace source at commit `2882ebe`.

This document is the technical reference and handoff contract for Wave 2.2 (`kit-storage` +
`kit-privacy`) and the integration guide for the application wiring wave.

---

## 1. Overview & Commit Log

Wave 2.2 ships two new workspace crates with **zero edits** to forbidden paths
(`tools/kit-cli`, `templates/vue-shell`, `crates/kit-core`, `crates/kit-auth`, `crates/kit-tenancy`,
`crates/kit-billing`, `prototypes`):

| Crate | Path | Default Features | Role |
|---|---|---|---|
| `kit-storage` | `crates/kit-storage` | `default = ["postgres"]` (`postgres = ["kit-core/postgres", "laravel-rust/database-postgres"]`) | Private object storage: local filesystem driver, S3-compatible AWS SigV4 driver, custom GCS JSON API + V4 (`GOOG4-RSA-SHA256`) driver, `TenantScopedStorage` composition, PostgreSQL 17 `storage_objects` migrations + fail-closed RLS, `StorageService`, `StoragePrivacyHook`, HTTP routes, and `ts-rs` DTO exports. |
| `kit-privacy` | `crates/kit-privacy` | `default = ["postgres"]` (`postgres = ["kit-core/postgres", "laravel-rust/database-postgres"]`) | Privacy orchestration: `PrivacyRegistry` export fan-out with defense-in-depth sanitizer, private export storage + signed download URLs, deletion/anonymization with `SoleOwnerGuard`, consent lifecycle, `PrivacyModuleHook`, PostgreSQL 17 privacy migrations + fail-closed RLS, HTTP routes, and `ts-rs` DTO exports. |

### 1.1 Commit Log (`39db89f..2882ebe`)

| Commit | Workstream | Summary |
|---|---|---|
| `bae0439` | W2.2-Privacy (`kit-privacy`) | Adds `crates/kit-privacy` (service, sanitizer, sole-owner guard, migrations `000040..000041`, HTTP routes, provider, storage wrapper, deterministic `privacy.ts` exports) and the 6-scenario `postgres_privacy` integration test; adds `kit-privacy` to workspace members/dependencies in `Cargo.toml` and `Cargo.lock`. |
| `56fe021` | W2.2-Storage (`kit-storage`) | Adds `crates/kit-storage` (local, S3 SigV4, GCS V4 drivers, `SharedStorageDriver`, `StorageService`, `StoragePrivacyHook`, migrations `000030..000031`, HTTP routes, provider, deterministic `storage.ts` exports) and `local_driver` / `s3_contract` / `gcs_contract` / `postgres_storage` tests; adds `kit-storage` to workspace members/dependencies in `Cargo.toml` and `Cargo.lock`. |
| `2882ebe` | Cross-crate E2E | Adds `crates/kit-privacy/tests/storage_privacy_e2e.rs` (real `kit-storage` local driver + `kit-privacy` export → signed GET download → tamper/cross-tenant rejection) and the dev-dependency `kit-storage` in `crates/kit-privacy/Cargo.toml`. |
| *(this commit)* | Docs | Adds `docs/phase-2/02-storage-privacy.md` (this handoff document). |

### 1.2 Closed-Scope Compliance

- `git diff --stat 39db89f..2882ebe -- tools/kit-cli templates/vue-shell crates/kit-core crates/kit-auth crates/kit-tenancy crates/kit-billing prototypes` exited `0` with empty output (`0` files changed).
- The only workspace-root change is `Cargo.toml` (workspace `members` and `[workspace.dependencies]` entries for `kit-storage` and `kit-privacy`) plus `Cargo.lock`; `crates/kit-privacy/Cargo.toml` adds `kit-storage` under `[dev-dependencies]` only.
- Both new crates open with `#![forbid(unsafe_code)]`; `rg -n 'unsafe' crates/kit-storage crates/kit-privacy` returns only those two lines.
- No `git push` was executed; no Olorin ledger writes were made by this docs slice.

---

## 2. `kit-storage` Architecture & Drivers

### 2.1 `SharedStorageDriver`, `StorageDriverKind`, `TenantScopedStorage`

`crates/kit-storage/src/shared.rs`:

- `SharedStorageDriver` — cloneable handle wrapping `Arc<dyn StorageDriver>` and **itself implementing** `StorageDriver` (delegating every method to the trait object), so `kit_core::storage::TenantScopedStorage<SharedStorageDriver>` composes without orphan-rule or generic-inference friction.
  - Constructors: `new<D: StorageDriver>(driver: D)`, `from_local(LocalStorageDriver)` (keeps the concrete local driver reachable for signed-URL verification), `from_arc(Arc<dyn StorageDriver>)`.
  - Accessors: `inner() -> Arc<dyn StorageDriver>`, `local_driver() -> Option<&LocalStorageDriver>`.
  - `Debug` prints `SharedStorageDriver(..)` only (no inner secrets).
- `StorageDriverKind` — `#[serde(rename_all = "snake_case")]` enum `Local | S3 | Gcs | Custom`; `as_str()` returns `"local" | "s3" | "gcs" | "custom"`; `FromStr` trims/lowercases and rejects unknown values with `StorageError::Config("unknown STORAGE_DRIVER \`...\` (expected local, s3, gcs, or custom)")`.

`TenantScopedStorage` composition invariants (`crates/kit-core/src/storage.rs`, consumed unchanged):

- All keys live under `tenants/{account_id}/`; `TenantScopedStorage::new(AccountId, driver)` cannot be given an arbitrary invalid segment (`AccountId` newtype; `from_segment` validates).
- Every write/get/exists/delete/size/signed-url key is a tenant-relative path transformed with `tenant_storage_key` (`normalize_object_path(path, false)` first: rejects absolute paths, backslashes, control characters, `..` traversal, and Laravel's reserved `.laravel-storage-` prefix; normalizes redundant segments).
- **`list` and `metadata` return tenant-relative keys**: `list` filters out any object outside the tenant prefix (`strip_prefix(TENANT_STORAGE_ROOT/{id}/)`), `metadata` strips the prefix and **fails closed** with `StorageError::InvalidPath` ("the driver returned a key outside `tenants/{id}/`") when a driver reports a foreign key. A key returned by either is always safe to hand back to `get` or `delete`.
- **Trailing `/` preservation**: `list("dir/")` resolves to `tenants/{id}/dir/` so it never matches `dir2/...`; `list("dir")` resolves to prefix `tenants/{id}/dir` (prefix match).
- `signed_url` is also scoped through the tenant prefix.

### 2.2 Local Driver (`crates/kit-storage/src/local.rs`)

Constants: `META_DIR = ".laravel-storage-meta"`, `LARAVEL_TEMPORARY_PREFIX = ".laravel-storage-"`, `MAX_SIGNED_URL_SECONDS = 604_800`.

- `LocalStorageConfig { root: PathBuf, signing_secret: String, base_url: String }`; `Debug` redacts `signing_secret` as `"<redacted>"`. `LocalStorageDriver::new` rejects a blank signing secret (`StorageError::Config`), creates the root via `create_dir_all`, and canonicalizes it.
- **Path-traversal hardening**: every operation normalizes the key with `normalize_object_path(key, false)`, then `resolve` walks every path component under the canonical root using `tokio::fs::symlink_metadata` (`lstat`) and refuses any component that is a symbolic link (`StorageError::InvalidPath`, "the path traverses a symbolic link").
- **Symlink-escape rejection**: `lstat_file` rejects a symlink at the final path; `put` re-checks the final component immediately before writing; `ensure_parent_dirs` creates each missing parent component with `create_dir` and re-validates it is a real non-symlink directory (an existing non-directory parent is rejected). `list` (`walk`) skips symlinks entirely rather than following or leaking them, skips names starting with `LARAVEL_TEMPORARY_PREFIX` and `META_DIR`, and sorts results by key.
- **Atomic writes**: `put` creates a temp file in the parent directory named `.laravel-storage-tmp-<32 hex chars>` (`create_new(true)`), writes, flushes, `sync_all`s, then `tokio::fs::rename`s onto the destination; on any failure the temp file is removed.
- **Content-type tracking**: stored content types live in `<root>/.laravel-storage-meta/<sha256-hex-of-normalized-key>`; `write_content_type` writes a per-key temp meta file and renames it atomically (or removes the meta file when `content_type` is `None`); reading returns `None` when missing/empty. `ensure_meta_dir` rejects a symlink/non-directory metadata directory.
- **Metadata**: `ObjectMetadata` includes `key`, `size`, `content_type` (from meta dir), `updated` (filesystem mtime as `IsoDateTime`), and `md5_hash` = standard **base64 MD5** of the object bytes (`md5` crate digest encoded with `base64::engine::general_purpose::STANDARD`). `get_stream` streams in 64 KiB chunks.
- **`delete`** removes a real non-symlink file (missing -> `NotFound`) and deletes the meta entry; `exists` maps `NotFound` to `false`; `list` keeps trailing-slash semantics and rejects/returns empty for `META_DIR`.
- **Signed URLs (HMAC-SHA256)**:
  - URL shape: `{base_url}/storage/signed?key=<pct-encoded key (slash kept)>&method=GET|PUT&expires=<unix secs>&sig=<hex>[&content_type=<pct-encoded>]`.
  - Signature payload: `"{METHOD}\n{expires}\n{normalized_key}\n{content_type_or_empty}"`, keyed with the configured `signing_secret`, hex-encoded.
  - TTL must be `1..=604_800` (`validate_ttl` -> `StorageError::ExpirationOutOfRange`); keys resolving under `.laravel-storage-meta` are rejected as reserved.
  - `sign_at(key, options, now_secs)` / `verify_at(method, query, content_type, now_secs)` are deterministic-clock entry points; `signed_url` / `verify_signed_url` use the real clock.
  - Verification: parses query with RFC 3986 percent-decoding (rejects malformed escapes, duplicate query params, missing `key`/`method`/`expires`/`sig`), rejects non-hex signatures, requires the bound method to equal the request method, computes the expected signature and compares in **constant time** (`subtle::ConstantTimeEq`), rejects `now_secs >= expires` ("signed URL has expired"), and when a `content_type` was bound requires the request's trimmed `content-type` to match. Returns `VerifiedLocalSignedRequest { key, method, content_type, expires_at_secs }`.
- `encoding.rs` provides `percent_encode(value, keep_slash)` (RFC 3986 unreserved set; space is `%20`, uppercase hex) and `percent_decode(input)` (`+` stays literal; malformed escapes / non-UTF-8 -> `StorageError::InvalidPath`).

### 2.3 S3-Compatible Driver (`crates/kit-storage/src/s3.rs`)

- `S3Config { endpoint: Option<String>, path_style: bool, region, bucket, access_key_id, secret_access_key, session_token: Option<String> }`; builders `new(bucket, region, access_key_id, secret_access_key)`, `with_endpoint`, `with_path_style`, `with_session_token`. `Debug` redacts `secret_access_key` and `session_token`.
- Config validation rejects empty bucket/region/access key/secret key. Endpoint override (`with_endpoint`) enables MinIO, Cloudflare R2, Backblaze, etc.; default host is `s3.{region}.amazonaws.com`. `path_style == true` uses `{endpoint}/{bucket}/{key}` with `host: endpoint`; virtual-hosted style uses `{bucket}.{endpoint}/{key}` (or `{bucket}.s3.{region}.amazonaws.com`).
- **Pure-Rust AWS SigV4** (`AWS4-HMAC-SHA256`) with `hmac`/`sha2`/`hex`:
  - Canonical query sorted, RFC 3986 percent-encoded; signing key chain `HMAC("AWS4"+secret, date) -> region -> "s3" -> "aws4_request"`; credential scope `{YYYYMMDD}/{region}/s3/aws4_request`.
  - **Header signing** (`send`): signs `host`, `x-amz-content-sha256` (SHA-256 of body bytes, or `EMPTY_SHA256` constant when no body), `x-amz-date`, and `x-amz-security-token` when a session token exists; sends `Authorization: AWS4-HMAC-SHA256 Credential=..., SignedHeaders=..., Signature=...`.
  - **Query presigning** (`presign_at`, deterministic timestamp; `signed_url` uses now): query `X-Amz-Algorithm=AWS4-HMAC-SHA256`, `X-Amz-Credential`, `X-Amz-Date`, `X-Amz-Expires`, `X-Amz-SignedHeaders` (`host`, plus `content-type` for a PUT that binds content type), optional `X-Amz-Security-Token`, payload `UNSIGNED-PAYLOAD`; appends `X-Amz-Signature`. TTL enforced `1..=604_800` (`ExpirationOutOfRange`); same inputs produce identical URLs.
- **Private-only**: no `x-amz-acl`/public ACL header is ever sent; objects remain private.
- **HTTP client**: `reqwest` (`rustls`, `json`, `stream`), no redirect override; errors mapped by `status_error`: `404 -> StorageError::NotFound`, `401 | 403 -> Unauthorized`, other -> `Backend { status, message }` with message truncated to 512 chars.
- Operations:
  - `put` -> `PUT` object; `get` / `get_stream` -> `GET` (stream pipes `bytes_stream`); `exists` -> `HEAD`, 2xx true / 404 false; `metadata` -> `HEAD` reading `content-length`, `content-type`, `etag` (quotes stripped into `md5_hash`), `last-modified` (RFC 3339 or RFC 2822 via `jiff`).
  - **`list`**: `ListObjectsV2` (`GET /?list-type=2&prefix=...` + `continuation-token`), trailing `/` preserved in the requested prefix, XML parsing requires `<ListBucketResult`, reads each `<Contents>` block (`Key`, `Size`, `ETag`, `LastModified`), **unescapes XML entities** (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`, decimal/hex numeric refs), follows `NextContinuationToken` while `IsTruncated` is true, returns objects sorted by key.
  - **`delete`** is idempotent: 2xx and `404` both succeed; other statuses map to `StorageError`.

### 2.4 Custom GCS Driver (`crates/kit-storage/src/gcs.rs`)

- `GcsConfig { bucket, endpoint, auth: GcsAuth, signer: Option<Arc<dyn GcsUrlSigner>>, url_style: GcsUrlStyle }`; default endpoint `https://storage.googleapis.com`; `GcsConfig::new(bucket)` + builders `anonymous`, `bearer_token`, `token_source`, `endpoint`, `signer`, `url_style`. `Debug` redacts auth tokens (`GcsAuth::Bearer` prints `Bearer(<redacted>)`, `GcsStaticToken` prints `GcsStaticToken(<redacted>)`, `SignBlobRequest` bearer redacted, `ServiceAccountRsaSigner` shows only email). `GcsStorageDriver::new` requires non-empty bucket and an endpoint containing `://`.
- `GcsAuth`: `Anonymous` (default / emulators), `Bearer(String)`, `TokenSource(Arc<dyn GcsAccessTokenSource>)`; `GcsAccessTokenSource::access_token()`.
- **Pure-Rust GCS V4 signing** (`GOOG4-RSA-SHA256`) with `rsa 0.10` (`pkcs1v15`):
  - `prepare_v4_signed_url(signer, bucket, object, &GcsV4Request)` builds the canonical request and string-to-sign with scope `{YYYYMMDD}/auto/storage/goog4_request` (`REGION = "auto"`, `SERVICE = "storage"`, `TERMINAL = "goog4_request"`), `X-Goog-Algorithm=GOOG4-RSA-SHA256`, `X-Goog-Credential={client_email}/{scope}`, `X-Goog-Date`, `X-Goog-Expires`, `X-Goog-SignedHeaders`; `GcsV4Prepared::sign` appends `&X-Goog-Signature=<hex>`.
  - **Bare-host-without-port canonicalization rule**: the `host` header in the canonical request is computed by `host_without_port` (strips a numeric `:port` suffix), while the emitted URL keeps the host with its port (e.g. custom endpoint `http://127.0.0.1:14443` signs `host:127.0.0.1` but the URL is `http://127.0.0.1:14443/...`).
  - **`x-goog-content-sha256` support**: when supplied via extra headers, its value replaces the default `UNSIGNED-PAYLOAD` payload line in the canonical request; `content-type` is only allowed on PUT; reserved `X-Goog-*` query keys are rejected; extra headers validate names, reject `host`, and normalize whitespace. Expiry enforced `1..=604_800` (`ExpirationOutOfRange`).
  - URL styles (`GcsUrlStyle`): `PathStyle` (default, `https://storage.googleapis.com/{bucket}/{object}`), `VirtualHostedStyle` (`https://{bucket}.storage.googleapis.com/{object}`), `CustomEndpoint(endpoint)` (bucket stays in path).
- **Signers**:
  - `ServiceAccountRsaSigner` — parses PKCS#8 or PKCS#1 PEM (`from_pem`), parsed key (`from_key`), or service-account JSON (`from_service_account_json` requiring non-empty `client_email` and `private_key`); signs with RSA PKCS#1 v1.5 over SHA-256; exposes `public_key()`.
  - `IamSignBlobSigner` — **keyless** signing through IAM Credentials `POST {base_url}/v1/projects/-/serviceAccounts/{email}:signBlob` (`DEFAULT_IAM_BASE_URL = "https://iamcredentials.googleapis.com"`), sending `{"payload": base64(string_to_sign)}` with a bearer token from a `GcsAccessTokenSource`, decoding `signedBlob`; replaceable `SignBlobTransport` (`ReqwestSignBlobTransport` default). `sign_blob_url()` exposes the endpoint.
- **JSON API** (`GcsStorageDriver`):
  - `put`: `POST {endpoint}/upload/storage/v1/b/{bucket}/o?uploadType=media&name={key}` (content type defaults `application/octet-stream`).
  - `get`: `GET {endpoint}/storage/v1/b/{bucket}/o/{key}?alt=media`; `get_stream`: same URL with `bytes_stream`; `metadata`: object resource JSON (`name`, `size` string or number, `contentType`, `updated`, `md5Hash`); `exists` delegates to `metadata` (404 -> false).
  - `list`: `GET {endpoint}/storage/v1/b/{bucket}/o?prefix=...&maxResults=1000&fields=items(name%2Csize%2CcontentType%2Cupdated%2Cmd5Hash)%2CnextPageToken` with `pageToken` pagination, trailing `/` preserved, results sorted by key.
  - `delete`: idempotent (`404` succeeds). Status mapping: `404 -> NotFound`, `401 | 403 -> Unauthorized`, other -> `Backend` (message truncated 512 chars).
  - `signed_url_at(key, options, timestamp)` deterministic; `signed_url` uses the current time; requires a configured signer else `StorageError::Config`.

### 2.5 `StorageServiceProvider`, Permissions, Navigation, Page Contract, Hook & HTTP Routes

`crates/kit-storage/src/provider.rs`, `config.rs`, `service.rs`, `http.rs`:

- Constants (`config.rs`): `MODULE_ID = "storage"`, `PERM_STORAGE_READ = "storage.read"`, `PERM_STORAGE_WRITE = "storage.write"`, `PERM_STORAGE_DELETE = "storage.delete"`, `STORAGE_PERMISSIONS` (3), `AUDIT_OBJECT_UPLOADED = "storage.object.uploaded"`, `AUDIT_OBJECT_DELETED = "storage.object.deleted"`, `DEFAULT_SIGNED_URL_TTL_SECS = 900`, `DEFAULT_MAX_UPLOAD_BYTES = 10 * 1024 * 1024`, `DEFAULT_ROUTE_PREFIX = "/storage"`.
- `StorageConfig { driver: StorageDriverKind, default_signed_url_ttl_secs: u64, max_upload_bytes: u64, route_prefix: String }`, default `{ Local, 900, 10 MiB, "/storage" }`; `StorageConfig::from_env(&Env)` fails closed on unknown `STORAGE_DRIVER`, TTL `0` or `> MAX_SIGNED_URL_SECONDS`, zero upload cap, malformed integers/booleans, or a route prefix not starting with `/` or containing whitespace; strips trailing `/`.
- `build_driver_from_env(&Env) -> StorageResult<SharedStorageDriver>` constructs the configured driver (Local keeps `SharedStorageDriver::from_local`; `StorageDriverKind::Custom` fails with "the custom storage driver must be supplied programmatically").
- `StorageServiceProvider` (`Debug, Clone, Default`; fields `ignore_migrations`, resolved config, driver slot, config/driver error slots): `new()`, `ignore_migrations()`.
  - `providers()` adds `KitCoreServiceProvider` (deduped by `TypeId`).
  - `config()` runs `StorageConfig::from_env` (falling back to default + recording `config_error`) and `build_driver_from_env` (recording `driver_error`), sets `StorageConfig` in the container.
  - `register()`: migrations (`#[cfg(feature = "postgres")]`, unless `ignore_migrations`), `ModuleDescriptor("storage", CARGO_PKG_VERSION, [])`, the 3 `PermissionDef`s, `NavItemDto("storage", "storage", "Storage", route_prefix, "hard-drive", Some("storage.read"), 50)`, `PageContractDef("Storage/Index", "StorageIndexPageProps", "storage")`, the `StoragePrivacyHook` into `PrivacyRegistry`, `StorageConfig` instance, and a `StorageService` singleton resolving the prebuilt driver + `AuditRegistry` (when registered).
  - `boot()` fails closed when `config_error` is set; resolves `StorageConfig`.
- `StorageService` (`#[derive(Clone)]`; fields driver, config, optional `AuditRegistry`): `new`, `with_audit_registry`, `config`, `driver`, `driver_for(AccountId) -> TenantScopedStorage<SharedStorageDriver>`, `upload`, `list_objects`, `get_metadata`, `get_metadata_by_id`, `signed_download_url`, `signed_upload_url`, `delete_object`, `delete_object_by_id`, `page_props`.
  - `upload`: rejects bodies larger than `max_upload_bytes` (`UploadTooLarge`), normalizes key, `put`s through the tenant-scoped driver, computes hex SHA-256, and upserts `storage_objects` inside `with_tenant_tx` with `ON CONFLICT (account_id, disk, object_key) DO UPDATE` (updating uploader, filename, content type, size, sha256, metadata, `updated_at`) returning the row; best-effort deletes the staged object if the DB write fails. `disk = config.driver.as_str()`. Emits `storage.object.uploaded` with `id`, `key`, `disk`, `sizeBytes`, `contentType`, `sha256Hex`.
  - `list_objects` selects rows for the account ordered `created_at DESC, id DESC` inside `with_tenant_tx` and filters by optional key prefix; `get_metadata` matches `(account_id, disk, object_key)`; `get_metadata_by_id` matches `(account_id, id)`; missing rows -> `StorageServiceError::NotFound`.
  - `signed_download_url` requires the metadata row to exist first, then mints a GET URL with requested/default TTL; `signed_upload_url` normalizes the key, optionally binds `content_type`, mints a PUT URL; both return `SignedUrlDto { url, method, expires_at, content_type }` (`expires_at` computed from the clock).
  - `delete_object` / `delete_object_by_id` delete the `storage_objects` row inside `with_tenant_tx` (`RETURNING`), then delete from the driver tolerating `StorageError::NotFound`, and emit `storage.object.deleted` with `id`, `key`, `disk`.
  - `page_props` returns `StorageIndexPageProps { driver, objects, default_signed_url_ttl_secs, max_upload_bytes, can_write, can_delete }`.
- `StorageServiceError`: `Storage(StorageError)`, `UploadTooLarge { size, max }`, `NotFound(String)`, `InvalidRequest(String)`, `Database(String)`.
- `StoragePrivacyHook` (`module_id = "storage"`): `export` returns `PrivacyExportBundle` records for `storage_objects` uploaded by the subject (`account_id = None` -> empty array), each with `id`, `disk`, `objectKey`, `originalFilename`, `contentType`, `sizeBytes`, `sha256Hex`, `visibility`, `createdAt`, `updatedAt`; `delete`/`anonymize` both call `clear_uploader` -> `UPDATE storage_objects SET uploaded_by_user_id = NULL, updated_at = now() WHERE account_id = ... AND uploaded_by_user_id = ...`, returning `records_affected` and `retained_reason = Some("tenant storage objects and metadata are retained until the account is deleted")` while the account still owns rows.
- **HTTP routes** (`http.rs`):
  - `register_web_routes`: `GET /storage` (`storage.read`, renders `Storage/Index` via `render_page(page_props)`); `GET /storage/objects` (`storage.read`, optional `?prefix=`); `POST /storage/objects` (`storage.write`, raw body with `x-storage-key` header or JSON `{key, contentBase64|content_base64, contentType?, originalFilename?}`; `x-storage-content-type`/`content-type`, `x-storage-original-filename`); `POST /storage/objects/signed-download` (`storage.read`); `POST /storage/objects/signed-upload` (`storage.write`); `DELETE /storage/objects` (`storage.delete`, JSON key); `DELETE /storage/objects/{id}` (`storage.delete`).
  - `register_signed_routes` (mount outside session auth/CSRF): `GET /storage/signed`, `PUT /storage/signed`. Both require the wrapped driver to expose a `LocalStorageDriver` (`local_driver()`), else `403` "signed URLs are unavailable"; verify the query/HMAC and method, serve/accept the body, and respond with `cache-control: private, no-store` and `x-content-type-options: nosniff` (GET also sets `content-type` from stored metadata or `application/octet-stream`; PUT returns `204`).
  - Auth helpers: `401` without an authenticated `ActorContext`, `403` without `TenantContext`, `403` when the permission is missing. Error mapping: `UploadTooLarge` -> `413`, `NotFound` -> `404`, `InvalidRequest`/`InvalidPath` -> `400`, `Unauthorized` -> `403`, `ExpirationOutOfRange` -> `400`, otherwise `500`; signed errors map `NotFound -> 404`, `InvalidPath -> 400`, `Unauthorized -> 403`, `ExpirationOutOfRange -> 400`, else `500`. Response bodies are `{ "error": "<message>" }` and never leak internal messages.

---

## 3. `kit-storage` PostgreSQL 17 Schema, RLS & Contracts

### 3.1 Migrations

1. `2026_12_20_000030_create_storage_objects_table.rs` — creates `storage_objects` and its index.
2. `2026_12_20_000031_create_storage_rls.rs` — fail-closed RLS, `PUBLIC` revocation, conditional `app_user` grant, conditional `accounts`/`users` FKs.

`storage_objects` exact columns/constraints:

| Column | Definition |
|---|---|
| `id` | `UUID PRIMARY KEY` (UUIDv7 from `Uuid::now_v7()`) |
| `account_id` | `UUID NOT NULL` |
| `uploaded_by_user_id` | `UUID` (nullable) |
| `disk` | `TEXT NOT NULL` (`local`/`s3`/`gcs`/`custom`) |
| `object_key` | `TEXT NOT NULL` (tenant-relative normalized key) |
| `original_filename` | `TEXT` |
| `content_type` | `TEXT` |
| `size_bytes` | `BIGINT NOT NULL CHECK (size_bytes >= 0)` |
| `sha256_hex` | `TEXT CHECK (sha256_hex IS NULL OR sha256_hex ~ '^[0-9a-f]{64}$')` |
| `visibility` | `TEXT NOT NULL DEFAULT 'private' CHECK (visibility = 'private')` |
| `metadata` | `JSONB NOT NULL DEFAULT '{}'::jsonb` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| Constraint | `UNIQUE (account_id, disk, object_key)` |
| Index | `CREATE INDEX storage_objects_account_created_idx ON storage_objects (account_id, created_at DESC)` |

Migration `000031` statements (in order):

- `ALTER TABLE storage_objects ENABLE ROW LEVEL SECURITY`
- `ALTER TABLE storage_objects FORCE ROW LEVEL SECURITY`
- `CREATE POLICY tenant_isolation ON storage_objects USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid) WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)`
- `REVOKE ALL ON storage_objects FROM PUBLIC`
- Conditional `DO $$ ... IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN GRANT SELECT, INSERT, UPDATE, DELETE ON storage_objects TO app_user; END IF; $$`
- Conditional FKs inside `DO $$`:
  - If `to_regclass('public.accounts') IS NOT NULL`: `fk_storage_objects_account_id` `FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE CASCADE` (idempotent via `pg_constraint` check).
  - If `to_regclass('public.users') IS NOT NULL`: `fk_storage_objects_uploaded_by_user_id` `FOREIGN KEY (uploaded_by_user_id) REFERENCES users(id) ON DELETE SET NULL` (idempotent via `pg_constraint` check).

With `app.current_account_id` unset/empty, `NULLIF(...,'')::uuid` is `NULL`, so reads return zero rows and writes fail closed for `app_user` (and even the owner due to `FORCE`).

### 3.2 `ts-rs` Contracts & `storage.ts` Barrel

- `STORAGE_TYPE_FILES: [&str; 4]` (alphabetical): `SignedUrlDto.ts`, `StorageDriverKindDto.ts`, `StorageIndexPageProps.ts`, `StorageObjectDto.ts`.
- `export_storage_types(out_dir) -> Result<Vec<String>, ExportError>` exports the 4 files (`ts_rs::Config::new().with_out_dir(out_dir)`) and writes **`storage.ts`** (not `index.ts`) with header `// @generated by kit-storage — DO NOT EDIT MANUALLY.` followed by sorted extensionless `export type { Name } from './Name';` lines; returns the sorted list of 5 filenames.
- DTOs:
  - `StorageDriverKindDto` (`local | s3 | gcs | custom`, snake_case).
  - `StorageObjectDto` (`camelCase`): `id`, `accountId`, `uploadedByUserId: string | null`, `disk`, `objectKey`, `originalFilename`, `contentType`, `sizeBytes` (`#[ts(type = "number")]`), `sha256Hex`, `visibility`, `metadata` (`Record<string, unknown>`), `createdAt`, `updatedAt` (`IsoDateTime`).
  - `SignedUrlDto`: `url`, `method`, `expiresAt`, `contentType`.
  - `StorageIndexPageProps`: `driver`, `objects`, `defaultSignedUrlTtlSecs` (number), `maxUploadBytes` (number), `canWrite`, `canDelete`; implements `InertiaPage` with `const COMPONENT: &'static str = "Storage/Index"`.
- Tests assert byte-for-byte determinism between exports, 5 written files, no `index.ts`, sorted barrel lines, no `.ts` suffix inside the barrel, and **zero `bigint`** in any generated file.

### 3.3 `STORAGE_*` Environment Variables

Read via `StorageConfig::from_env` / `build_driver_from_env`; non-empty trimmed values only (`env_str`). Fail-closed behavior returns `StorageError::Config`.

| Variable | Default | Driver / Section | Validation & fail-closed behavior |
|---|---|---|---|
| `STORAGE_DRIVER` | `local` | Config | `local` \| `s3` \| `gcs` \| `custom` (case-insensitive); unknown value -> `Config` error. `custom` fails in `build_driver_from_env` ("must be supplied programmatically"). |
| `STORAGE_SIGNED_URL_TTL_SECS` | `900` | Config | Integer `1..=604_800` (`MAX_SIGNED_URL_SECONDS`); `0`, above max, or non-integer -> `Config` error. |
| `STORAGE_MAX_UPLOAD_BYTES` | `10485760` (10 MiB) | Config | Integer `> 0`; `0` or non-integer -> `Config` error. |
| `STORAGE_ROUTE_PREFIX` | `/storage` | Config | Must start with `/` and contain no whitespace; trailing `/` trimmed. |
| `STORAGE_LOCAL_ROOT` | `storage/app/private` | Local | Directory created/canonicalized; failure -> `StorageError::Io`. |
| `STORAGE_LOCAL_SIGNING_SECRET` | *(none)* | Local | **Required** for local driver; missing/empty -> `Config` error. Blank also rejected by `LocalStorageDriver::new`. |
| `STORAGE_LOCAL_BASE_URL` | `APP_URL`, then `http://localhost` | Local | Base prefix for signed URLs; trimmed of trailing `/`; empty after trim -> `Config` error at sign time. |
| `STORAGE_S3_BUCKET` | *(none)* | S3 | Required (`"STORAGE_S3_BUCKET" is required`). |
| `STORAGE_S3_REGION` | `us-east-1` | S3 | Must be non-empty after trim (`S3Config::validate`). |
| `STORAGE_S3_ACCESS_KEY_ID` | *(none)* | S3 | Required; blank rejected. |
| `STORAGE_S3_SECRET_ACCESS_KEY` | *(none)* | S3 | Required; blank rejected. |
| `STORAGE_S3_PATH_STYLE` | `false` | S3 | Boolean (`1/true/yes/on` or `0/false/no/off`); anything else -> `Config` error. |
| `STORAGE_S3_ENDPOINT` | AWS default `s3.{region}.amazonaws.com` | S3 | Must contain `scheme://` with non-empty host (`Target` validation) or `Config` error. |
| `STORAGE_S3_SESSION_TOKEN` | *(none)* | S3 | Optional STS token (redacted in `Debug`). |
| `STORAGE_GCS_BUCKET` | *(none)* | GCS | Required; blank rejected by `GcsStorageDriver::new`. |
| `STORAGE_GCS_ENDPOINT` | `https://storage.googleapis.com` | GCS | Must contain `://` (`Config` error otherwise); trailing `/` trimmed. |
| `STORAGE_GCS_URL_STYLE` | `path_style` | GCS | One of `path_style`/`path-style`/`path`, `virtual_hosted_style`/`virtual-hosted-style`/`virtual`, `custom_endpoint`/`custom-endpoint`/`custom`; anything else -> `Config` error. |
| `STORAGE_GCS_SERVICE_ACCOUNT_JSON` | *(none)* | GCS signer | Inline JSON (starts with `{`) or a file path read from disk; must contain non-empty `client_email` and `private_key`; malformed JSON/PEM -> `Config` error. Takes precedence over client-email vars. |
| `STORAGE_GCS_CLIENT_EMAIL` | *(none)* | GCS signer | When set, requires a private key; used with `ServiceAccountRsaSigner::from_pem`. |
| `STORAGE_GCS_PRIVATE_KEY` | *(none)* | GCS signer | PEM (escaped `\n` converted to newlines); required when `STORAGE_GCS_CLIENT_EMAIL` is set. |
| `STORAGE_GCS_PRIVATE_KEY_PEM` | *(none)* | GCS signer | Fallback alias for `STORAGE_GCS_PRIVATE_KEY`. |
| `STORAGE_GCS_BEARER_TOKEN` | *(none)* | GCS API auth | Static bearer token (`GcsAuth::Bearer`); takes precedence over `STORAGE_GCS_ACCESS_TOKEN`. |
| `STORAGE_GCS_ACCESS_TOKEN` | *(none)* | GCS API auth | Alias for `STORAGE_GCS_BEARER_TOKEN`. If neither is set, `GcsAuth::Anonymous`. |

> `build_driver_from_env` re-runs `StorageConfig::from_env`, so malformed config values fail driver construction as well.

---

## 4. `kit-privacy` Architecture & Workflows

### 4.1 Runtime Decoupling via `PrivacyStorage`

`kit-privacy` has **no dependency** on `kit-storage` at runtime (`kit-storage` is only a dev-dependency for tests). `crates/kit-privacy/src/storage.rs` defines `PrivacyStorage(Arc<dyn StorageDriver>)`:

- `new(driver: impl StorageDriver)`, `from_arc(Arc<dyn StorageDriver>)`, `driver() -> &Arc<dyn StorageDriver>`; implements `kit_core::storage::StorageDriver` by delegation.
- Because `SharedStorageDriver` implements `StorageDriver`, hosts compose `PrivacyStorage::new(shared_driver)` and clone it cheaply into `TenantScopedStorage::new(account_id, storage.clone())`.

### 4.2 `PrivacyRegistry` Export Orchestration

`PrivacyService::request_export(account_id, user_id, scope_to_account: bool)` (`crates/kit-privacy/src/service.rs`):

1. Inserts a `privacy_export_requests` row with `status = 'processing'`, `scope = 'account' | 'global'` inside `with_tenant_tx`.
2. Builds `PrivacySubject { user_id, account_id: scope_to_account.then_some(account_id) }` and calls `self.privacy_registry.export_all(&subject)`.
   - On hook error: records `status = 'failed'` with a sanitized error message (`sanitize_error_message`: control chars stripped, max `MAX_ERROR_MESSAGE_CHARS = 500`, secret `key=value`/`key: value` assignments redacted via `is_secret_key`), dispatches `privacy.export.failed`, returns `PrivacyServiceError::Hook(error)`.
3. **Defense-in-depth sanitizer** (`sanitizer.rs`): for every `PrivacyExportBundle`, runs `sanitize_export_value(bundle.records)` and sums removed fields into `redacted_field_count`. Rules:
   - Key normalization strips everything except ASCII alphanumerics and lowercases (`password_hash`, `PasswordHash`, `password-hash` all -> `passwordhash`); empty normalized key is never secret.
   - `EXACT_SECRET_KEYS` (34): `password`, `passwordhash`, `passwordconfirmation`, `passwordreset`, `remembertoken`, `twofactorsecret`, `twofactorrecoverycodes`, `recoverycodes`, `recoverycodehashes`, `tokenhash`, `rawtoken`, `accesstoken`, `refreshtoken`, `idtoken`, `bearertoken`, `csrftoken`, `apikey`, `clientsecret`, `privatekey`, `signingsecret`, `sessionpayload`, `sessionid`, `credentialpublickey`, `credentialid`, `authorization`, `cookie`, `setcookie`, `encryptionkey`, `encryptionkeyid`, `keyhash`, `salts`, `totpsecret`, `otpsecret`, `webhooksecret`.
   - `SECRET_SUFFIXES` (10): `encrypted`, `secret`, `secrets`, `token`, `tokens`, `apikey`, `privatekey`, `password`, `passwordhash`, `credential`.
   - `SECRET_SUBSTRINGS` (3): `password`, `secret`, `apikey`.
   - Safe metadata survives: `two_factor_enabled`, `two_factor_confirmed_at`, `hasTaxId`, `hasPhone`, `hasPayerName`, `has_billing_address`, `email`, `id`, `name`, `provider`, `expiresAt`, `tokenType`, `created_at`, `modules`, etc. Nested objects and arrays are walked recursively; removed keys are dropped and counted (including repeats).
4. **JSON envelope** (`EXPORT_SCHEMA_VERSION = 1`):
   ```json
   {
     "schemaVersion": 1,
     "requestId": "<uuid>",
     "exportedAt": "<RFC3339>",
     "subject": { "userId": "...", "accountId": "...|null", "scope": "account|global" },
     "redactedFieldCount": 0,
     "modules": [{ "moduleId": "auth", "records": { ... } }]
   }
   ```
   Serialized with `serde_json::to_vec`, then `sha256_hex = hex(SHA-256(bytes))`, `size_bytes = bytes.len()`.
5. **Private storage** via `TenantScopedStorage::new(account_id, self.storage.clone())` at tenant-relative key `privacy-exports/{user_id}/{request_id}.json` with content type `application/json` (so the bucket key is `tenants/{account_id}/privacy-exports/...`, never public).
6. **Short-lived signed download URL**: `mint_download_url` clamps TTL to `1..=MAX_SIGNED_URL_SECONDS` and signs a GET URL; `download_expires_at = now + export_url_ttl_secs`; row `expires_at = now + export_retention_secs`. Marks the row `completed` with `storage_object_key`, `sha256_hex`, `size_bytes`, `redacted_field_count`, `modules_exported`, `expires_at`, `completed_at`.
7. Emits `privacy.export.completed` with `request_id`, `scope`, `module_count`, `size_bytes`, `redacted_field_count`, `sha256_hex` (identifiers/counters only).

`issue_export_download_url(account_id, user_id, request_id)`:

- Fetches the row scoped by `(id, user_id)` inside `with_tenant_tx`; missing -> `NotFound`.
- `status`: `completed` proceeds; `expired` -> `ExportExpired` (`410` at HTTP); any other (`pending`/`processing`/`failed`) -> `InvalidInput`.
- Missing `expires_at` or remaining seconds `<= 0`: marks the row `expired` and returns `ExportExpired`.
- TTL = `min(config.export_url_ttl_secs, remaining_seconds)` so a freshly minted URL never outlives the export's remaining retention; mints a GET signed URL for the stored `storage_object_key`.
- Emits `privacy.export.download_url_issued` with `request_id` and `expires_in_seconds`.

List methods return at most `LIST_LIMIT = 100` rows, newest first (`ORDER BY created_at DESC, id DESC`): `list_exports`, `list_deletions`, `list_consents`.

### 4.3 Deletion & Anonymization Workflow

`PrivacyService::request_deletion(account_id, user_id, mode, scope, reason)`:

1. If `!config.allow_self_deletion`, returns `PrivacyServiceError::Forbidden` **before** inserting any request row.
2. Inserts a `privacy_deletion_requests` row with `status = 'processing'` (`reason` normalized via `sanitize_error_message`, empty -> `NULL`).
3. **Sole-owner guard runs BEFORE hooks for `mode = Delete` only**:
   - `SoleOwnerGuard::check_sole_owner(&subject)`.
   - Guard error -> row marked `failed` (sanitized message), `privacy.deletion.failed` emitted, error returned.
   - Non-empty blocks -> `mark_deletion_blocked` sets `status = 'blocked_sole_owner'`, `retention_notices` = one `PrivacyRetentionNoticeDto { module_id: "privacy", reason }` per block, `module_reports = []`, fixed `error_message`, `completed_at`; emits `privacy.deletion.blocked_sole_owner`; returns `PrivacyServiceError::SoleOwnerBlocked(blocks)`. HTTP maps this to **`409 Conflict`** with `{ "error": "...", "blocks": [...] }` in `POST /settings/privacy/deletions`, and to `409` without `blocks` elsewhere.
   - `mode = Anonymize` skips the guard.
4. Dispatches `privacy_registry.delete_all(&subject)` (Delete) or `privacy_registry.anonymize_all(&subject)` (Anonymize). Hook error -> row marked `failed` + `privacy.deletion.failed` (logged, never masking the primary error), returns `Hook`.
5. Retention notices: every report with `retained_reason: Some(reason)` becomes a `PrivacyRetentionNoticeDto` (e.g. billing's `"financial ledger rows preserved for fiscal retention"`, storage's `"tenant storage objects and metadata are retained until the account is deleted"`, privacy's `"consent history retained for compliance proof"`).
6. **Hook-level sole-owner refusal heuristic**: a report is a sole-owner refusal when `records_affected == 0` and `retained_reason` contains `"sole owner"` case-insensitively. If there are notices and **every** notice was a sole-owner refusal, the row is marked `blocked_sole_owner` (with the reports persisted), `privacy.deletion.blocked_sole_owner` is emitted, and `SoleOwnerBlocked` is returned with blocks derived from the notices (`account_name: None`, `member_count: 0`).
7. Otherwise the row finishes with `status = 'completed'` (no notices) or `'retained'` (notices present), storing `module_reports` (`module_id`, `records_affected`, `retained_reason`) and `retention_notices`, clearing `error_message`. Emits `privacy.deletion.completed` with `request_id`, `mode`, `scope`, `status`, `module_count`, `records_affected`, `retention_notice_count`.

`SoleOwnerGuard` (`guard.rs`):

- `SOLE_OWNER_REASON = "user is the sole owner of an organization with active members; transfer ownership or delete the organization first"`.
- `SoleOwnerBlock { account_id: AccountId, account_name: Option<String>, member_count: u64, reason: String }` (`camelCase` JSON: `accountId`, `accountName`, `memberCount`, `reason`); `SoleOwnerBlock::new` fills `SOLE_OWNER_REASON`.
- `NoopSoleOwnerGuard` never blocks (`Ok(Vec::new())`).
- `PostgresSoleOwnerGuard` (`#[cfg(feature = "postgres")]`):
  - Returns `Ok(Vec::new())` when `public.accounts` or `public.account_memberships` is absent (`to_regclass` check).
  - Queries `accounts WHERE kind = 'organization' AND owner_user_id = subject.user_id`, narrowed by `AND id = subject.account_id` when the subject has an account scope.
  - For each owned organization, inside `with_tenant_tx(account_id, ...)` counts `other_members` (`account_memberships WHERE account_id = ... AND user_id <> subject`) and `other_capable` (same plus `role IN ('owner', 'admin')`).
  - Blocks when `other_members > 0 && other_capable == 0`, recording `account_id`, `account_name` (the organization `name`), and `member_count = other_members`.
  - A failing check returns `PrivacyServiceError::Database`, never "no blocks".

### 4.4 Consent Lifecycle

- `RecordConsentInput { purpose, policy_version, source: Option<String>, ip_address: Option<String>, user_agent: Option<String>, metadata: Value }` (`RecordConsentInput::new(purpose, policy_version)` sets empty metadata).
- `record_consent(account_id, user_id, input)`:
  - Validates `purpose` and `policy_version` via `validate_consent_token`: non-empty after trim, `<= MAX_CONSENT_TOKEN_CHARS = 100`, only ASCII alphanumerics plus `.`, `_`, `-`; metadata must be a JSON object (`InvalidInput` otherwise).
  - `source` defaults to `"settings"` (trimmed non-empty value wins).
  - Inside `with_tenant_tx`: selects the active `granted` row for `(account_id, user_id, purpose)` ordered `created_at DESC, id DESC LIMIT 1`.
    - Same `policy_version`: returns the existing row idempotently and emits **no** audit event.
    - Different `policy_version`: withdraws the old row (`status = 'withdrawn'`, `withdrawn_at = now()`, `updated_at = now()`) and inserts a new `granted` row (with the new `policy_version`, `source`, `ip_address`, `user_agent`, `metadata`), emits `privacy.consent.granted`.
    - None: inserts a new `granted` row, emits `privacy.consent.granted`.
  - Audit payload: `consent_id`, `purpose`, `policy_version`.
- `withdraw_consent(account_id, user_id, purpose)`: validates purpose, `UPDATE ... SET status = 'withdrawn', withdrawn_at = now(), updated_at = now() WHERE ... AND status = 'granted' RETURNING ...` inside `with_tenant_tx`; no active row -> `NotFound`; emits `privacy.consent.withdrawn`.
- `list_consents`: full history (granted + withdrawn), newest first, limit 100.
- Database invariants: `CHECK ((status = 'granted' AND withdrawn_at IS NULL) OR (status = 'withdrawn' AND withdrawn_at IS NOT NULL))` and partial unique index `uq_privacy_consents_active (account_id, user_id, purpose) WHERE status = 'granted'`.
- `PrivacyModuleHook` (`module_id = "privacy"`, registered by `PrivacyServiceProvider` into `PrivacyRegistry`):
  - `export`: returns `{ "consents": [...] }` (`[]` when `subject.account_id` is `None`), each entry shaped by `ConsentRow::export_json` with `id`, `purpose`, `policy_version`, `status`, `granted_at`, `withdrawn_at`, `source`, `metadata` — **no `ip_address`/`user_agent` selected**.
  - `delete` / `anonymize`: both call `scrub_consents` -> `UPDATE privacy_consents SET ip_address = NULL, user_agent = NULL, updated_at = now() WHERE user_id = ... AND (ip_address IS NOT NULL OR user_agent IS NOT NULL)`; returns `records_affected` (rows updated) and `retained_reason = Some("consent history retained for compliance proof")` while any consent rows remain for the user.

### 4.5 `PrivacyServiceProvider`, Permissions, Navigation, Page Contract & HTTP Routes

- Constants (`config.rs`): `MODULE_ID = "privacy"`; permissions `privacy.read`, `privacy.export`, `privacy.delete`, `privacy.consent` (`PRIVACY_PERMISSIONS`, 4); audit actions `privacy.export.completed`, `privacy.export.failed`, `privacy.export.download_url_issued`, `privacy.deletion.completed`, `privacy.deletion.blocked_sole_owner`, `privacy.deletion.failed`, `privacy.consent.granted`, `privacy.consent.withdrawn`; `DEFAULT_EXPORT_URL_TTL_SECS = 900`, `DEFAULT_EXPORT_RETENTION_SECS = 7 * 86_400 = 604_800`, `DEFAULT_ROUTE_PREFIX = "/settings/privacy"`, `MAX_EXPORT_URL_TTL_SECS = 604_800`.
- `PrivacyConfig { export_url_ttl_secs, export_retention_secs, route_prefix, allow_self_deletion }`, default `{ 900, 604_800, "/settings/privacy", true }`; `PrivacyConfig::from_env(&Env)` documented in §5.3.
- `PrivacyServiceProvider` (`Debug, Clone, Copy, Default`): `providers()` adds `KitCoreServiceProvider`; `config()` sets `PrivacyConfig::default()`; `register()` adds migrations (`postgres` feature), `ModuleDescriptor("privacy", CARGO_PKG_VERSION, [])`, the four `PermissionDef`s, `NavItemDto(NAV_PRIVACY_SETTINGS = "privacy.settings", "privacy", "Privacy", route_prefix, "shield-check", Some("privacy.read"), 120)`, `PageContractDef("Settings/Privacy", "PrivacySettingsPageProps", "privacy")`, registers `PrivacyModuleHook` in `PrivacyRegistry`, and sets the `PrivacyConfig` instance. It **deliberately does not bind `PrivacyService`** (hosts supply storage, guard, and registries).
- `PrivacyServiceError` (`error.rs`): `InvalidInput(String)`, `NotFound(String)`, `Forbidden(String)`, `ExportExpired(String)`, `SoleOwnerBlocked(Vec<SoleOwnerBlock>)`, `Hook(PrivacyError)`, `Storage(StorageError)`, `Audit(AuditError)`, `Database(String)`, `Config(String)`.
- **HTTP routes** (`http.rs`, authenticated + CSRF + tenant middleware required; helpers answer `401` without authenticated actor, `403` without `TenantContext`, `403` without the exact permission):

| Method | Path | Permission | Behavior |
|---|---|---|---|
| `GET` | `/settings/privacy` | `privacy.read` | Renders `Settings/Privacy` via `page_props(account_id, actor)` (exports, deletions, consents, `allowSelfDeletion`). |
| `GET` | `/settings/privacy/exports` | `privacy.read` | `{ exports }` (subject's recent exports). |
| `POST` | `/settings/privacy/exports` | `privacy.export` | `request_export`; `scope` optional (`account` default, `global`); returns `{ export, downloadUrl, downloadExpiresAt }`. Invalid scope -> `400`. |
| `POST` | `/settings/privacy/exports/{id}/download-url` | `privacy.export` | Parses UUID (`400` invalid); `issue_export_download_url`; returns `{ export, downloadUrl, downloadExpiresAt }`. |
| `GET` | `/settings/privacy/deletions` | `privacy.read` | `{ deletions }`. |
| `POST` | `/settings/privacy/deletions` | `privacy.delete` | `mode` optional (`delete` default, `anonymize`), `scope` optional (`account` default, `global`), optional `reason`; returns `{ deletion }`; `SoleOwnerBlocked` -> `409 Conflict` with `{ error, blocks }`. |
| `GET` | `/settings/privacy/consents` | `privacy.read` | `{ consents }`. |
| `POST` | `/settings/privacy/consents` | `privacy.consent` | Parses `purpose`, `policy_version`/`policyVersion`, optional `source`, `ip_address`/`ipAddress`, `user_agent`/`userAgent`, `metadata`; returns `{ consent }`. |
| `POST` | `/settings/privacy/consents/withdraw` | `privacy.consent` | JSON `{ purpose }`; returns `{ consent }`. |
| `DELETE` | `/settings/privacy/consents/{purpose}` | `privacy.consent` | Withdraws by path purpose; returns `{ consent }`. |

- Error mapping (`privacy_error_response`): `InvalidInput -> 400`, `NotFound -> 404`, `Forbidden -> 403`, `ExportExpired -> 410 Gone`, `SoleOwnerBlocked -> 409`, `Hook`/`Storage`/`Audit`/`Database`/`Config -> 500`; response bodies never echo internal messages.

---

## 5. `kit-privacy` PostgreSQL 17 Schema, RLS & Contracts

### 5.1 Migrations

1. `2026_12_20_000040_create_privacy_tables.rs` — creates `privacy_export_requests`, `privacy_deletion_requests`, `privacy_consents`, indexes, and checks. Module doc: `user_id` deliberately has **no** foreign key so deletion audit rows survive the user row they describe.
2. `2026_12_20_000041_create_privacy_rls.rs` — fail-closed RLS on all three tables, `PUBLIC` revocation, conditional `app_user` grants, conditional `accounts(id)` FKs.

#### `privacy_export_requests`

| Column | Definition |
|---|---|
| `id` | `UUID PRIMARY KEY` (UUIDv7) |
| `account_id` | `UUID NOT NULL` |
| `user_id` | `UUID NOT NULL` (no FK) |
| `scope` | `TEXT NOT NULL CHECK (scope IN ('account', 'global'))` |
| `status` | `TEXT NOT NULL CHECK (status IN ('pending', 'processing', 'completed', 'failed', 'expired'))` |
| `storage_object_key` | `TEXT` |
| `sha256_hex` | `TEXT CHECK (sha256_hex IS NULL OR sha256_hex ~ '^[0-9a-f]{64}$')` |
| `size_bytes` | `BIGINT CHECK (size_bytes IS NULL OR size_bytes >= 0)` |
| `redacted_field_count` | `BIGINT NOT NULL DEFAULT 0 CHECK (redacted_field_count >= 0)` |
| `modules_exported` | `JSONB NOT NULL DEFAULT '[]'::jsonb` |
| `error_message` | `TEXT` |
| `expires_at` | `TIMESTAMPTZ` |
| `completed_at` | `TIMESTAMPTZ` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| Index | `idx_privacy_export_requests_account_user (account_id, user_id, created_at DESC)` |

#### `privacy_deletion_requests`

| Column | Definition |
|---|---|
| `id` | `UUID PRIMARY KEY` (UUIDv7) |
| `account_id` | `UUID NOT NULL` |
| `user_id` | `UUID NOT NULL` (no FK) |
| `mode` | `TEXT NOT NULL CHECK (mode IN ('delete', 'anonymize'))` |
| `scope` | `TEXT NOT NULL CHECK (scope IN ('account', 'global'))` |
| `status` | `TEXT NOT NULL CHECK (status IN ('pending', 'processing', 'completed', 'retained', 'blocked_sole_owner', 'failed'))` |
| `reason` | `TEXT` |
| `module_reports` | `JSONB NOT NULL DEFAULT '[]'::jsonb` |
| `retention_notices` | `JSONB NOT NULL DEFAULT '[]'::jsonb` |
| `error_message` | `TEXT` |
| `completed_at` | `TIMESTAMPTZ` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| Index | `idx_privacy_deletion_requests_account_user (account_id, user_id, created_at DESC)` |

#### `privacy_consents`

| Column | Definition |
|---|---|
| `id` | `UUID PRIMARY KEY` (UUIDv7) |
| `account_id` | `UUID NOT NULL` |
| `user_id` | `UUID NOT NULL` (no FK) |
| `purpose` | `TEXT NOT NULL` |
| `policy_version` | `TEXT NOT NULL` |
| `status` | `TEXT NOT NULL CHECK (status IN ('granted', 'withdrawn'))` |
| `granted_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| `withdrawn_at` | `TIMESTAMPTZ` |
| `source` | `TEXT NOT NULL DEFAULT 'settings'` |
| `ip_address` | `TEXT` |
| `user_agent` | `TEXT` |
| `metadata` | `JSONB NOT NULL DEFAULT '{}'::jsonb` |
| `created_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| `updated_at` | `TIMESTAMPTZ NOT NULL DEFAULT now()` |
| Check | `CHECK ((status = 'granted' AND withdrawn_at IS NULL) OR (status = 'withdrawn' AND withdrawn_at IS NOT NULL))` |
| Partial unique index | `uq_privacy_consents_active (account_id, user_id, purpose) WHERE status = 'granted'` |
| Index | `idx_privacy_consents_account_user_purpose (account_id, user_id, purpose, created_at DESC)` |

### 5.2 RLS, Grants & Conditional FKs

Migration `000041` runs `ENABLE ROW LEVEL SECURITY` **and** `FORCE ROW LEVEL SECURITY` plus `CREATE POLICY tenant_isolation` for each of `privacy_export_requests`, `privacy_deletion_requests`, `privacy_consents` with the same fail-closed predicate:

```sql
USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
```

Then:

- `REVOKE ALL ON privacy_export_requests, privacy_deletion_requests, privacy_consents FROM PUBLIC`.
- Conditional `DO $$ ... IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN GRANT SELECT, INSERT, UPDATE, DELETE ON privacy_export_requests, privacy_deletion_requests, privacy_consents TO app_user; END IF; $$`.
- Conditional FKs inside `DO $$` when `to_regclass('public.accounts') IS NOT NULL` (each idempotent via `pg_constraint`):
  - `fk_privacy_export_requests_account_id` -> `accounts(id) ON DELETE CASCADE`
  - `fk_privacy_deletion_requests_account_id` -> `accounts(id) ON DELETE CASCADE`
  - `fk_privacy_consents_account_id` -> `accounts(id) ON DELETE CASCADE`
- **No `user_id` foreign key** on any privacy table, intentionally, so audit/consent history survives user-row erasure.

### 5.3 `ts-rs` Contracts & `privacy.ts` Barrel

- `PRIVACY_TYPE_FILES: [&str; 11]` (alphabetical): `PrivacyConsentDto.ts`, `PrivacyConsentStatusDto.ts`, `PrivacyDeletionModeDto.ts`, `PrivacyDeletionRequestDto.ts`, `PrivacyDeletionScopeDto.ts`, `PrivacyDeletionStatusDto.ts`, `PrivacyExportRequestDto.ts`, `PrivacyExportStatusDto.ts`, `PrivacyModuleReportDto.ts`, `PrivacyRetentionNoticeDto.ts`, `PrivacySettingsPageProps.ts`.
- `export_privacy_types(out_dir)` exports all 11 files and writes **`privacy.ts`** (header `// @generated by kit-privacy — DO NOT EDIT MANUALLY.`, 11 sorted extensionless `export type` lines); returns the sorted 12 filenames. The lib test additionally asserts every `import type { ... } from "./X"` inside generated files targets a file in `PRIVACY_TYPE_FILES`, determinism between two exports, sorted barrel, and **zero `bigint`**.
- Enums (all snake_case): `PrivacyExportStatusDto` (`pending | processing | completed | failed | expired`), `PrivacyDeletionModeDto` (`delete | anonymize`), `PrivacyDeletionScopeDto` (`account | global`), `PrivacyDeletionStatusDto` (`pending | processing | completed | retained | blocked_sole_owner | failed`), `PrivacyConsentStatusDto` (`granted | withdrawn`), each with `as_str`, `Display`, `FromStr`.
- Structs (all `camelCase`): `PrivacyModuleReportDto` (`moduleId`, `recordsAffected: number`, `retainedReason`), `PrivacyRetentionNoticeDto` (`moduleId`, `reason`), `PrivacyExportRequestDto` (`id`, `accountId`, `userId`, `scope`, `status`, `storageObjectKey`, `sha256Hex`, `sizeBytes: number | null`, `redactedFieldCount: number`, `modulesExported`, `errorMessage`, `expiresAt`, `completedAt`, `createdAt`, `updatedAt`), `PrivacyDeletionRequestDto` (`id`, `accountId`, `userId`, `mode`, `scope`, `status`, `reason`, `moduleReports`, `retentionNotices`, `errorMessage`, `completedAt`, `createdAt`, `updatedAt`), `PrivacyConsentDto` (`id`, `accountId`, `userId`, `purpose`, `policyVersion`, `status`, `grantedAt`, `withdrawnAt`, `source`, `metadata: Record<string, unknown>`, `createdAt`, `updatedAt`), `PrivacySettingsPageProps` (`exports`, `deletions`, `consents`, `allowSelfDeletion`; implements `InertiaPage` with `COMPONENT = "Settings/Privacy"`).

### 5.4 `PRIVACY_*` Environment Variables

Parsed by `PrivacyConfig::from_env(&Env)` (`crates/kit-privacy/src/config.rs`); empty/whitespace values are treated as unset. Any violation returns `PrivacyServiceError::Config`.

| Variable | Default | Validation & fail-closed behavior |
|---|---|---|
| `PRIVACY_EXPORT_URL_TTL_SECS` | `900` | Must parse as `u64` and be in `1..=604_800` (`MAX_EXPORT_URL_TTL_SECS`); `0`, `>604_800`, negative, or non-integer -> `Config` error. |
| `PRIVACY_EXPORT_RETENTION_SECS` | `604_800` (7 days) | Must parse as `u64` and be `>= export_url_ttl_secs` (evaluated after the TTL override); negative or shorter -> `Config` error. Equality is allowed. |
| `PRIVACY_ALLOW_SELF_DELETION` | `true` | Only `true` or `false` (trimmed, case-insensitive); `yes`, `1`, etc. -> `Config` error. `false` causes `request_deletion` to return `Forbidden` before any row write. |
| `PRIVACY_ROUTE_PREFIX` | `/settings/privacy` | Must start with `/`; must not end with `/` unless it is exactly `/`; otherwise `Config` error. |

> **Wiring caveat (verified in code):** `PrivacyServiceProvider::config` sets `PrivacyConfig::default()` and does not call `PrivacyConfig::from_env`, and `http::register_web_routes` hardcodes the `/settings/privacy...` paths. Until the host explicitly applies `PrivacyConfig::from_env` (and registers that value), `PRIVACY_*` variables have no effect; a custom `PRIVACY_ROUTE_PREFIX` currently changes only the navigation link, not the mounted routes.

---

## 6. Verified Quality, Security & Test Matrix

All commands re-run in this worktree at `2882ebe` against PostgreSQL 17 on `127.0.0.1:55451`:

| Check | Result | Evidence |
|---|---|---|
| `cargo clippy -p kit-storage -p kit-privacy --all-targets -- -D warnings` | **exit `0`** | Only the workspace manifest warning `unused workspace dependency \`kit-privacy\` at Cargo.toml:36`. |
| `KIT_PG_PORT=55451 cargo test -p kit-storage -p kit-privacy --locked -- --test-threads=1` | **exit `0`** | **`44 passed; 0 failed; 0 ignored`** (see breakdown below). |
| `cargo tree -p kit-storage -p kit-privacy --locked \| grep -E '(^\| )(native-tls\|openssl-sys\|ring\|openssl) v'` | **exit `1` (zero matches)** | `ZERO_FORBIDDEN_DEPS` — pure-Rust TLS/crypto stack only (`rustls`/`aws-lc-rs`, `rsa`, `hmac`, `sha2`, `md-5`, `subtle`, `getrandom`). |
| `rg -n 'unsafe' crates/kit-storage crates/kit-privacy` | **2 matches only** | `crates/kit-storage/src/lib.rs:4:#![forbid(unsafe_code)]`, `crates/kit-privacy/src/lib.rs:16:#![forbid(unsafe_code)]`. |
| `cargo check --workspace --locked` | **exit `0`** | Workspace members/deps unchanged except the `kit-storage` dev-dependency in `kit-privacy`; same single manifest warning. (Pre-review run at `56fe021` also exited `0`.) |
| Forbidden-path diff (`git diff --stat 39db89f..2882ebe -- tools/kit-cli templates/vue-shell crates/kit-core crates/kit-auth crates/kit-tenancy crates/kit-billing prototypes`) | **empty** | `0` files changed. |

### 6.1 Per-Crate Test Counts (`44` total)

| Crate | Total | Breakdown |
|---|---:|---|
| `kit-privacy` | **29** | `22` lib unit tests + `6` `postgres_privacy` + `1` `storage_privacy_e2e` |
| `kit-storage` | **15** | `11` lib unit tests + `1` `gcs_contract` + `1` `local_driver` + `1` `postgres_storage` + `1` `s3_contract` |
| Doc-tests | **0** | `kit_privacy`: `0 passed`, `kit_storage`: `0 passed` |

Lib unit test inventory:

- `kit-privacy` (22): `config.rs` 4 (`defaults_are_sane`, `from_env_reads_valid_values`, `from_env_fails_closed`, `retention_cannot_be_shorter_than_the_url_lifetime`); `dto.rs` 2; `exports.rs` 1; `guard.rs` 2; `http.rs` 4; `provider.rs` 1; `sanitizer.rs` 5; `service.rs` 3.
- `kit-storage` (11): `dto.rs` 1; `encoding.rs` 2; `exports.rs` 1; `gcs.rs` 4 (`expiration_bounds_are_enforced`, `custom_endpoint_bare_host_rule`, `x_goog_content_sha256_overrides_payload`, `debug_redacts_auth`); `s3.rs` 3 (`xml_entities_are_unescaped`, `list_response_preserves_trailing_slash_and_entities`, `debug_redacts_secrets`).

Integration test inventory:

- `crates/kit-privacy/tests/postgres_privacy.rs` (6, real PG17 + dual-role RLS + HTTP routes):
  1. `scenario_01_rls_is_fail_closed_and_tenant_isolated`
  2. `scenario_02_export_orchestration_sanitizes_and_signs`
  3. `scenario_03_deletion_and_anonymization_statuses`
  4. `scenario_04_sole_owner_guard_blocks_before_hooks`
  5. `scenario_05_consent_lifecycle_and_module_hook`
  6. `scenario_06_http_rbac_provider_boot_and_types`
- `crates/kit-privacy/tests/storage_privacy_e2e.rs` (1): `storage_privacy_e2e_signed_export_download_and_isolation` — real `kit-storage` local driver + `kit-privacy` export over PG17; verifies stored JSON on disk with no secret values, `redacted_field_count = 6`, signed GET through the real `/storage/signed` route returning `cache-control: private, no-store` + `x-content-type-options: nosniff` + `content-type: application/json`, SHA-256 of downloaded bytes equals the recorded digest, tampered `sig` and tampered `key` both `403`, and cross-tenant re-issue/list refused.
- `crates/kit-storage/tests/local_driver.rs` (1): `local_driver_hardening_streaming_listing_and_signed_urls` — traversal/symlink (`lstat`) rejection across all ops, atomic writes leaving no temp files, base64 MD5 metadata, content-type metadata, streaming, trailing-slash prefix isolation, signed URL signing/verification/expiry/tamper, tenant scoping.
- `crates/kit-storage/tests/s3_contract.rs` (1): `s3_driver_contract_sigv4_pagination_presign_and_errors` — Axum mock S3; roundtrip, idempotent delete, status mapping, ListObjectsV2 pagination + XML entity unescaping + trailing slash, deterministic presigned GET/PUT with independent SigV4 signature verification, session token, expiry bounds, virtual-hosted URL shape.
- `crates/kit-storage/tests/gcs_contract.rs` (1): `gcs_v4_signing_and_json_api_contract` — ephemeral RSA key; V4 canonical request/string-to-sign verification, bare-host-without-port rule, `x-goog-content-sha256` override, content-type only for PUT, expiry bounds, keyless `IamSignBlobSigner` with mock transport (`signBlob` URL + bearer), Axum mock JSON API (upload/list/stream/metadata/errors/idempotent delete/pagination), `TenantScopedStorage` isolation, auth redaction.
- `crates/kit-storage/tests/postgres_storage.rs` (1): `postgres_storage_rls_service_http_privacy_provider_and_types` — PG17 schema/RLS metadata, `_migrations` privilege boundary, unscoped reads, service CRUD + audit events + tenant isolation, HTTP RBAC/401/403, raw + JSON upload, signed download/upload roundtrip via `/storage/signed`, wrong method/expiry/missing/malformed rejections, delete by key/id + cross-tenant 404, `StoragePrivacyHook` export/anonymize/delete, provider boot + kit-core dedup, deterministic ts-rs export with zero `bigint`.

### 6.2 Cross-Family Review Ledger

| Review | Reviewer | Scope | Status | Verdict |
|---|---|---|---|---|
| Pending | Independent cross-family reviewer (DeepSeek Flash implementation → Gemini Helium reviewer or vice versa) | `git diff 39db89f..2882ebe` (`crates/kit-storage`, `crates/kit-privacy`) | **Pending** | Will be recorded here after the independent review completes. |

---

## 7. Wave 2.2 Integration Guide & Caveats

### 7.1 Migration Ordering

Unified migration execution order on PostgreSQL 17 (docs/phase-1/06-integration.md §2 plus the two new modules):

| Order | Migration | Source |
|---|---|---|
| 1 | `2026_12_19_000000_create_framework_tables` | `templates/vue-shell` |
| 2–7 | `2026_12_19_000001..000006` | `kit-auth` |
| 8–9 | `2026_12_19_000010..000011` | `kit-tenancy` (`accounts`, `account_memberships`, RBAC) |
| 10–11 | `2026_12_19_000020..000021` | `kit-billing` |
| 12–13 | `2026_12_20_000030..000031` | `kit-storage` (`storage_objects` + RLS + conditional FKs to `accounts`/`users`) |
| 14–15 | `2026_12_20_000040..000041` | `kit-privacy` (privacy tables + RLS + conditional FKs to `accounts`) |

Both crates register their migrations through `ServiceProvider::register` (`app.migrations().add(migrations())`), so ordering is automatic by filename timestamp once the providers are registered. `000031` and `000041` only add their FKs when `public.accounts`/`public.users` already exist, which the tenancy migrations create earlier at `000010`. Run migrations as `migrator_admin` (`migrate --database admin --force`); runtime traffic uses `app_user` (`NOBYPASSRLS NOINHERIT`).

### 7.2 Route Mounting

- `kit_storage::http::register_web_routes` — mount inside the authenticated web router (session + CSRF + tenant resolution middleware) so `ActorContext` and `TenantContext` extensions are present.
- `kit_storage::http::register_signed_routes` — mount **outside CSRF and session auth**: `GET /storage/signed` and `PUT /storage/signed` are authorized solely by the HMAC query signature (`key`, `method`, `expires`, `sig`, optional `content_type`). Do not place them behind a CSRF token requirement or browsers/clients following the minted URL will fail.
- `kit_privacy::register_web_routes` — mount inside the authenticated web router (session + CSRF + tenant middleware); all `POST`/`DELETE` consent/deletion/export endpoints expect CSRF protection and actor/tenant extensions.
- Note both modules hardcode their route paths (`/storage...`, `/settings/privacy...`) in `http.rs`; the configured `route_prefix` is currently used only for the navigation item.

### 7.3 Container Registration

1. Add the crates to the application's `Cargo.toml` (`kit-storage = { workspace = true }`; `kit-privacy = { workspace = true }` when enabled). Register `StorageServiceProvider::new()` (and `PrivacyServiceProvider`) with the application's providers. Both add `KitCoreServiceProvider` internally and deduplicate through `Providers::expand`.
2. `StorageServiceProvider` builds the driver from `STORAGE_*` env (`build_driver_from_env`) and binds a `StorageService` singleton (with the `AuditRegistry` when present). For a `custom` driver, skip the provider's env path or bind `StorageService` manually from a programmatic `SharedStorageDriver::new(driver)` + `StorageService::new(driver, config)`; keep the same `SharedStorageDriver` handle to share with privacy.
3. `PrivacyServiceProvider` does **not** bind `PrivacyService`; in the host's provider `register`/boot, obtain `PrivacyRegistry` and `AuditRegistry` from the container, share the storage handle (`SharedStorageDriver`), and bind:
   ```rust
   let storage = PrivacyStorage::new(shared_driver.clone()); // SharedStorageDriver implements StorageDriver
   let service = PrivacyService::new(
       privacy_registry,
       audit_registry,
       storage,
       Arc::new(PostgresSoleOwnerGuard::new()), // or NoopSoleOwnerGuard for single-user hosts
       privacy_config,                          // ideally PrivacyConfig::from_env(&env)?
   );
   app.instance(service);
   ```
   If the app only needs storage (no privacy), `kit-privacy` is not required; if privacy is enabled without `kit-tenancy`, `PostgresSoleOwnerGuard` safely returns no blocks when the tenancy tables are absent.
4. Register `PostgresSoleOwnerGuard` only when tenancy tables exist; `NoopSoleOwnerGuard` is available for single-user hosts and tests.

### 7.4 `ts-rs` Type Export

- Call `kit_storage::export_storage_types(out_dir)` and `kit_privacy::export_privacy_types(out_dir)` targeting `templates/vue-shell/resources/js/types/generated/` (alongside existing `index.ts`, `auth.ts`, `tenancy.ts`, `billing.ts`).
- Expected new artifacts: `storage.ts` barrel + 4 DTO files (= 5 files) and `privacy.ts` barrel + 11 DTO files (= 12 files). Both barrels are extensionless and deterministic, and zero `bigint` is emitted (`sizeBytes`/`byte` counters use `number`).
- Wave 2.2 has not yet added `kit-storage`/`kit-privacy` to `tools/kit-cli export-types` or to the Vue shell's `types/` barrels/pages; that wiring belongs to the integration wave. The page components `Storage/Index` and `Settings/Privacy` are declared by the page contracts and must be supplied on the frontend side when those modules are installed.

### 7.5 Real Caveats Found While Reading the Code

1. **`kit-storage` integration tests are monolithic**: `local_driver`, `s3_contract`, `gcs_contract`, and `postgres_storage` each expose a single `#[tokio::test]` covering many assertions, as does `storage_privacy_e2e`; failures localize poorly. `kit-privacy`'s `postgres_privacy` has six scenario functions.
2. **S3/GCS are contract-tested against local Axum mocks only** — no live MinIO/R2/Backblaze/GCS runs (SigV4/V4 signatures and RSA/IAM signing are verified in-test, including independent signature recomputation, but real cloud integration is not exercised).
3. **`PrivacyServiceProvider` ignores `PRIVACY_*` env**: `config()` sets `PrivacyConfig::default()` instead of `PrivacyConfig::from_env`; hosts must apply `PrivacyConfig::from_env` themselves, otherwise `PRIVACY_EXPORT_URL_TTL_SECS`, `PRIVACY_EXPORT_RETENTION_SECS`, `PRIVACY_ALLOW_SELF_DELETION`, and `PRIVACY_ROUTE_PREFIX` are ignored. Additionally, `register_web_routes` hardcodes `/settings/privacy...`.
4. **`StorageServiceProvider::boot` only fails closed on `config_error`**, not `driver_error`; a bad `STORAGE_*` driver value (e.g. missing `STORAGE_LOCAL_SIGNING_SECRET` or S3 credentials) surfaces later when resolving `StorageService` from the container.
5. **`StorageService` and privacy routes use hardcoded path prefixes** (`/storage...`, `/settings/privacy...`); `StorageConfig::route_prefix` / `PrivacyConfig::route_prefix` affect only the navigation item.
6. **`request_export` failure bookkeeping is partial**: hook failure marks the row `failed` and emits `privacy.export.failed`, but a storage `put`/signed-URL failure or `mark_export_completed` DB failure propagates via `?` leaving the row in `processing` (no failure status/audit written). Similarly, an audit dispatch failure after a successful export/deletion returns `PrivacyServiceError::Audit` after the state mutation has already committed.
7. **Local signed HTTP routes are local-driver-only**: `/storage/signed` returns `403` ("signed URLs are unavailable") when the configured driver is S3/GCS, because `SharedStorageDriver::local_driver()` is `None`; for cloud drivers the minted presigned URLs point directly at the provider.
8. **`StoragePrivacyHook` does not delete objects**: it clears `uploaded_by_user_id` on the subject's `storage_objects` rows and reports a `retained_reason` while the account retains rows; object bytes and metadata remain until a separate account/object deletion path runs.
9. **GCS env auth is static**: `STORAGE_GCS_BEARER_TOKEN`/`ACCESS_TOKEN` produce a `GcsAuth::Bearer` that never refreshes; programmatic `GcsConfig::token_source` is the only refresh path.
10. **Workspace warning**: `unused workspace dependency \`kit-privacy\`` at `Cargo.toml:36` remains until the application crate wires `kit-privacy`; it is the only manifest warning on clippy/check and does not fail `-D warnings` (warn is emitted by cargo's manifest lint, not rustc).
