# Deploying to Fly.io & GCP Cloud Run

Playbook for running a stateless `laravel-rust-kit` OCI image (`laravel-rust = "=0.7.0"`, PostgreSQL `17+`) on **Fly.io** or **Google Cloud Run**, with separate `migrator_admin` release migrations vs `app_user` runtime connections, keyless GCS (`IamSignBlobSigner`), S3 SSE/KMS/StorageClass, CDN assets (`ASSET_URL`), `/ready` probes, and `OTEL_*` / opt-in `SENTRY_*` observability.

Related: [Self-hosting and deployment](./self-hosting-and-deployment.md) · [VPS Docker Compose](./deploy-docker-vps.md) · [Engineering patterns](../PATTERNS.md)

---

## 1. Shared Stateless Architecture

Both platforms run the same hardened `Dockerfile` image (`uid=10001(app)`, pure-Rust `rustls` + `aws-lc-rs`, listening on `0.0.0.0:8000` with `serve --host 0.0.0.0 --port 8000`):

- **No local disk dependency:** set `SESSION_DRIVER=database`, `CACHE_STORE=database`, `QUEUE_CONNECTION=database`, and `STORAGE_DRIVER=s3` or `gcs`.
- **Single-writer scheduler:** scale web (`serve`) and `queue:work` horizontally; run **exactly one** `schedule:work` instance.
- **Least-privilege DB split:** run migrations via a release command / Cloud Run Job using `DATABASE_ADMIN_URL` (`migrator_admin`, `BYPASSRLS`), and keep all serving/worker processes on `DATABASE_URL` (`app_user`, `NOBYPASSRLS NOINHERIT`).
- **Fail-closed secrets:** never bake `.env` into the image. Inject `APP_KEY`, `DATABASE_URL`, mail credentials, billing keys, `BILLING_PII_KEY` + `BILLING_PII_HASH_KEY`, and `OAUTH_ENCRYPTION_KEY` from the platform secret store.
- **Production guards:** set `APP_ENV=production`, `APP_DEBUG=false`, `LOG_CHANNEL=stderr`, and a real `https://` `APP_URL` (loopback hosts abort boot).

---

## 2. Database: Managed PostgreSQL 17 & Dual Roles

Whether using Fly Postgres, Cloud SQL for PostgreSQL 17, or another managed PG 17 provider, provision both roles once as the database admin user:

```sql
CREATE ROLE migrator_admin LOGIN PASSWORD 'CHANGE_ME_STRONG' NOSUPERUSER BYPASSRLS;
CREATE ROLE app_user       LOGIN PASSWORD 'CHANGE_ME_STRONG' NOSUPERUSER NOBYPASSRLS NOINHERIT;
REVOKE migrator_admin FROM app_user;
CREATE DATABASE kit_app OWNER migrator_admin;
```

Run the initial migration with `DATABASE_ADMIN_URL`, then apply least-privilege grants (`app_user` gets `SELECT, INSERT, UPDATE, DELETE` on application tables, **zero** access to `public.migrations`, and `ALTER DEFAULT PRIVILEGES FOR ROLE migrator_admin`). See [self-hosting §4](./self-hosting-and-deployment.md#4-postgresql-17-dual-role-setup) for the exact SQL block.

Verify after provisioning that `app_user` cannot read `public.migrations` (`SQLSTATE 42501`) and cannot `UPDATE`/`DELETE`/`TRUNCATE` `kit_audit_events`.

---

## 3. Object Storage & CDN Assets

### 3.1 Keyless GCS on Cloud Run / GKE (`IamSignBlobSigner`)

Prefer keyless Workload Identity over static service-account JSON keys:

- `crates/kit-storage/src/gcs.rs` ships `IamSignBlobSigner`, which signs V4 URLs via `https://iamcredentials.googleapis.com` (`:signBlob`) using the attached runtime service account — no private key touches disk or environment variables.
- Grant the runtime service account `roles/iam.serviceAccountTokenCreator` on itself (for `:signBlob`) and bucket-scoped object access (`roles/storage.objectAdmin` on the target bucket only).
- Environment configuration when using `STORAGE_DRIVER=gcs`:
  - `STORAGE_DRIVER=gcs`
  - `STORAGE_GCS_BUCKET=<your-bucket>`
  - `STORAGE_GCS_ENDPOINT=https://storage.googleapis.com` (default)
  - `STORAGE_GCS_URL_STYLE=path_style` (or `virtual_hosted_style` / `custom_endpoint`)
  - Leave `STORAGE_GCS_SERVICE_ACCOUNT_JSON`, `STORAGE_GCS_CLIENT_EMAIL`, and `STORAGE_GCS_PRIVATE_KEY` unset in keyless `IamSignBlobSigner` mode (or use `STORAGE_GCS_BEARER_TOKEN` / `STORAGE_GCS_ACCESS_TOKEN` when injecting short-lived tokens).

### 3.2 S3-compatible storage with SSE, KMS & StorageClass

For AWS S3, Cloudflare R2, or MinIO, set `STORAGE_DRIVER=s3` plus:

| Env var | Purpose |
|---|---|
| `STORAGE_S3_BUCKET`, `STORAGE_S3_REGION` | Bucket name and region (default `us-east-1`) |
| `STORAGE_S3_ACCESS_KEY_ID`, `STORAGE_S3_SECRET_ACCESS_KEY` | Access credentials (optional `STORAGE_S3_SESSION_TOKEN` for STS) |
| `STORAGE_S3_ENDPOINT`, `STORAGE_S3_PATH_STYLE` | Custom endpoint / `true` for MinIO or R2 |
| `STORAGE_S3_SSE` | Upload encryption: `AES256`, `aws:kms`, or `aws:kms:dsse` (SigV4-signed on `PUT` only; invalid value fails boot) |
| `STORAGE_S3_KMS_KEY_ID` | Optional KMS key id/ARN (requires `aws:kms` or `aws:kms:dsse`) |
| `STORAGE_S3_BUCKET_KEY` | Optional `true`/`false` S3 Bucket Key header (requires `aws:kms` or `aws:kms:dsse`) |
| `STORAGE_S3_STORAGE_CLASS` | Optional upload storage class (e.g., `STANDARD_IA`, `INTELLIGENT_TIERING`) |

All four encryption/storage-class headers are signed exclusively on `PUT` requests; `GET`, `HEAD`, and `DELETE` stay unchanged. Tune `STORAGE_SIGNED_URL_TTL_SECS` (default `900`, `1..=604800`) and `STORAGE_MAX_UPLOAD_BYTES` (default `10485760`).

### 3.3 CDN for built Vite assets (`ASSET_URL`)

Upload `public/build/` (and `public/landing/assets/` when using `--landing`) to your CDN bucket/edge with immutable cache headers, then set `ASSET_URL` (for example `ASSET_URL=https://cdn.example.com`). Leaving `ASSET_URL` empty serves compiled assets directly from `APP_URL`.

---

## 4. Fly.io Deployment

### 4.1 Secrets

```bash
fly secrets set \
  APP_KEY="base64:..." \
  DATABASE_URL="postgres://app_user:...@<pg-host>:5432/kit_app" \
  DATABASE_ADMIN_URL="postgres://migrator_admin:...@<pg-host>:5432/kit_app" \
  BILLING_PII_KEY="base64:..." \
  BILLING_PII_HASH_KEY="base64:..." \
  POSTMARK_TOKEN="..."
```

Set `DATABASE_ADMIN_URL` **only** if your release command reads it; for tighter isolation, pass it exclusively to a CI migration job instead of leaving it mounted in runtime machines.

### 4.2 `fly.toml` example

```toml
app = "my-app"
primary_region = "gru"

[build]
  dockerfile = "Dockerfile"

[deploy]
  release_command = "/usr/local/bin/my-app migrate --database admin --force"

[env]
  APP_NAME = "My Product"
  APP_ENV = "production"
  APP_DEBUG = "false"
  APP_URL = "https://app.example.com"
  APP_LOCALE = "pt_BR"
  APP_FALLBACK_LOCALE = "en"
  ASSET_URL = ""
  LOG_CHANNEL = "stderr"
  LOG_LEVEL = "info"
  SESSION_DRIVER = "database"
  CACHE_STORE = "database"
  QUEUE_CONNECTION = "database"
  MAIL_MAILER = "postmark"
  POSTMARK_MESSAGE_STREAM = "outbound"
  SERVER_IDLE_TIMEOUT = "75"
  # Trust Fly's internal proxy network; narrow headers so clients cannot spoof Host.
  TRUSTED_PROXIES = "172.16.0.0/12,fdaa::/16"
  TRUSTED_FORWARDED_HEADERS = "X-Forwarded-For,X-Forwarded-Proto"

[processes]
  app = "serve --host 0.0.0.0 --port 8000"
  worker = "queue:work"
  scheduler = "schedule:work"

[http_service]
  internal_port = 8000
  force_https = true
  auto_stop_machines = "off"
  min_machines_running = 1
  processes = ["app"]

  [[http_service.checks]]
    grace_period = "10s"
    interval = "15s"
    method = "GET"
    timeout = "3s"
    path = "/ready"

[[vm]]
  size = "shared-cpu-1x"
  memory = "512mb"
```

Keep `scheduler` at count `1` (`fly scale count app=2 worker=1 scheduler=1`). The `Dockerfile` `HEALTHCHECK` probes `/up` for liveness; Fly's `[[http_service.checks]]` routes traffic only to machines passing `/ready`.

Deploy with:

```bash
fly deploy
```

> [!NOTE]
> Fly Proxy terminates TLS and streams SSE responses cleanly; avoid setting `auto_stop_machines` on `worker` or `scheduler`.

---

## 5. GCP Cloud Run Deployment

### 5.1 Build & push image

Build with your Artifact Registry tag (after vendoring `vendor/` if the app uses `--kit-path`):

```bash
gcloud builds submit --tag "<region>-docker.pkg.dev/<project>/<repo>/my-app:<sha>"
```

### 5.2 Separate migration job (`migrator_admin`)

Never attach `DATABASE_ADMIN_URL` to the public Cloud Run service. Create a dedicated Cloud Run Job holding only `DATABASE_ADMIN_URL` from Secret Manager:

```bash
gcloud run jobs create my-app-migrate \
  --image "<region>-docker.pkg.dev/<project>/<repo>/my-app:<sha>" \
  --region "<region>" \
  --set-cloudsql-instances "<project>:<region>:<instance>" \
  --set-secrets "DATABASE_ADMIN_URL=my-app-db-admin-url:latest" \
  --command "/usr/local/bin/my-app" \
  --args "migrate,--database,admin,--force"

gcloud run jobs execute my-app-migrate --wait
```

### 5.3 Serving container (`app_user`)

Deploy the HTTP service with a dedicated least-privilege runtime service account, `DATABASE_URL` pointing at `app_user` (via Unix socket `/cloudsql/...` or Private IP), and Secret Manager bindings:

```bash
gcloud run deploy my-app \
  --image "<region>-docker.pkg.dev/<project>/<repo>/my-app:<sha>" \
  --region "<region>" \
  --service-account "my-app-runtime@<project>.iam.gserviceaccount.com" \
  --set-cloudsql-instances "<project>:<region>:<instance>" \
  --port 8000 \
  --allow-unauthenticated \
  --set-env-vars "APP_ENV=production,APP_DEBUG=false,APP_URL=https://app.example.com,LOG_CHANNEL=stderr,SESSION_DRIVER=database,CACHE_STORE=database,QUEUE_CONNECTION=database,SERVER_IDLE_TIMEOUT=75,TRUSTED_PROXIES=*,TRUSTED_FORWARDED_HEADERS=X-Forwarded-For,X-Forwarded-Proto" \
  --set-secrets "APP_KEY=my-app-key:latest,DATABASE_URL=my-app-db-url:latest,POSTMARK_TOKEN=my-app-postmark-token:latest"
```

- **Probes:** configure Cloud Run **startup probe** on `GET /up` (`:8000`) and **readiness / traffic checks** on `GET /ready` (`:8000`). Do not point liveness restarts at `/ready`.
- **Proxy trust:** Cloud Run sits behind Google's managed edge and accepts external traffic only through it; set `TRUSTED_PROXIES=*` with `TRUSTED_FORWARDED_HEADERS=X-Forwarded-For,X-Forwarded-Proto` (never include `X-Forwarded-Host`).
- **Workers & scheduler:** run `queue:work` as a Cloud Run worker pool (or separate internal service/job) and `schedule:work` as a single always-on instance (or trigger scheduled commands via Cloud Scheduler jobs without duplicating `schedule:work`).
- **SSE streaming:** Cloud Run supports HTTP/1.1 streaming responses for `/chat` SSE automatically; keep request timeout generous enough for long streams.

---

## 6. Observability: `OTEL_*` & Opt-In `SENTRY_*`

- **OpenTelemetry (traces only, OTLP/HTTP protobuf):** stays disabled until `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` is set. Configure:
  - `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` — full collector traces URL.
  - `OTEL_EXPORTER_OTLP_TRACES_HEADERS` — optional auth headers (percent-encode literal `%` as `%25`).
  - `OTEL_SERVICE_NAME` — service identifier (falls back to `APP_NAME`).
  - Standard `OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_EXPORTER_OTLP_HEADERS`, `OTEL_SDK_DISABLED`, and `OTEL_TRACES_EXPORTER` are also honoured. Logs go to `stderr` (`LOG_CHANNEL=stderr`); metrics are collected separately.
- **Opt-in Sentry & Analytics (LGPD consent-gated):** configure `SENTRY_DSN`, `SENTRY_ENVIRONMENT`, `SENTRY_TRACES_SAMPLE_RATE` (`0.0`–`1.0`), `ANALYTICS_PROVIDER` (`none`/`plausible`/`posthog`/`umami`), `ANALYTICS_SCRIPT_URL`, `ANALYTICS_SITE_ID`, and `CONSENT_POLICY_VERSION` (`2026-12`). All remain **off** until the visitor sets explicit consent (`kit_consent=granted|true|1`); see [PATTERNS.md §8](../PATTERNS.md#8-opt-in-lgpd-telemetry--sentry-consent-gate).
- **Uptime monitoring:** point external checks at `GET /status?format=json` (always HTTP `200`; inspect `overall: "operational"` vs `"degraded"`) and alert on `503` from `/ready`, webhook lag, or failed queue jobs (retryable in `/admin/jobs`).
