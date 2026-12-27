# Deploying to a VPS with Docker Compose & Reverse Proxy

Step-by-step playbook for running a `laravel-rust-kit` application (`laravel-rust = "=0.7.0"`, `mimalloc 3`, PostgreSQL `17+`) on a single Linux VPS using the hardened multi-stage OCI image, Caddy or Nginx TLS termination, dual-role PostgreSQL 17 with automated `pg_dump` backups, and zero-downtime migrations.

Related: [Self-hosting and deployment](./self-hosting-and-deployment.md) · [Fly.io & Cloud Run](./deploy-fly-and-cloud-run.md) · [Engineering patterns](../PATTERNS.md)

---

## 1. Prerequisites & Sizing

- Linux VPS (x86_64 or arm64) with Docker Engine + Compose v2 and a firewall allowing only `22`, `80`, and `443`.
- A DNS `A`/`AAAA` record pointing your domain (matching `APP_URL`) at the VPS.
- For `--kit-path` apps (until `kit-*` crates are published to crates.io), vendor `crates/kit-*` into `vendor/` and rewrite `Cargo.toml` before building the image — see [self-hosting §3](./self-hosting-and-deployment.md#3-vendoring-kit-crates-for---kit-path-apps).

---

## 2. Hardened Multi-Stage Container Image

`templates/{vue,react,svelte}-shell/Dockerfile` uses five digest-pinned stages:

1. **`frontend` (`node:24-slim`):** copies `.npmrc` (`ignore-scripts=true`, `audit=true`), `package.json`, `package-lock.json`, runs `npm ci`, then copies sources and runs `npm run build` (plus `landing/` → `public/landing/` when generated with `--landing`).
2. **`chef` (`lukemathwalker/cargo-chef:latest-rust-1-slim-trixie`):** carries the Rust toolchain.
3. **`planner`:** runs `cargo chef prepare --recipe-path recipe.json`.
4. **`builder`:** runs `cargo chef cook --release --locked`, then `cargo build --release --locked --bin <app_slug>` and `strip`s the binary. Views and frontend assets stay out of this stage so UI edits never invalidate Cargo caching.
5. **`runtime` (`debian:trixie-slim`):** installs only `ca-certificates` and `curl`, runs as non-root `uid=10001(app)`, copies `/usr/local/bin/<app_slug>`, `resources/views`, `lang/`, `public`, and compiled `public/build` (plus `public/landing` with `--landing`). Zero `libssl` / `libcrypto` linkage (pure-Rust `rustls` + `aws-lc-rs`).

Build the release image:

```bash
docker build -t my-app:release .
```

The default `CMD` is `["serve", "--host", "0.0.0.0", "--port", "8000"]`. Reuse the exact same image tag for `queue:work`, `schedule:work` (exactly **one** replica), and optional `reverb:start --host 0.0.0.0 --port 8080` (`--features reverb`).

---

## 3. PostgreSQL 17 Dual-Role Setup & Automated Backups

Keep DDL/ownership strictly separated from request-path traffic:

```sql
-- Run once as the Postgres bootstrap superuser.
CREATE ROLE migrator_admin LOGIN PASSWORD 'CHANGE_ME_STRONG' NOSUPERUSER BYPASSRLS;
CREATE ROLE app_user       LOGIN PASSWORD 'CHANGE_ME_STRONG' NOSUPERUSER NOBYPASSRLS NOINHERIT;
REVOKE migrator_admin FROM app_user;

CREATE DATABASE kit_app OWNER migrator_admin;
\connect kit_app
GRANT USAGE, CREATE ON SCHEMA public TO migrator_admin;
```

Run migrations once using `DATABASE_ADMIN_URL`, then grant least-privilege DML to `app_user`:

```bash
DATABASE_ADMIN_URL='postgres://migrator_admin:CHANGE_ME_STRONG@127.0.0.1:5432/kit_app' \
  docker compose run --rm --no-deps app migrate --database admin --force
```

```sql
\connect kit_app
GRANT USAGE ON SCHEMA public TO app_user;
REVOKE ALL ON ALL TABLES IN SCHEMA public FROM PUBLIC;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO app_user;
REVOKE ALL ON TABLE public.migrations FROM app_user;

ALTER DEFAULT PRIVILEGES FOR ROLE migrator_admin IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO app_user;
```

Verify least privilege: as `app_user`, `SELECT` on `public.migrations` and `UPDATE`/`DELETE`/`TRUNCATE` on `kit_audit_events` must fail with `SQLSTATE 42501`, and unscoped reads across all RLS tables must return `0` rows.

### Automated `pg_dump` backup cron / systemd timer

Create `/usr/local/bin/backup-postgres.sh` (chmod `0700`, owned by `root`) and schedule it daily via a systemd timer or root cron:

```bash
#!/usr/bin/env bash
set -euo pipefail
BACKUP_DIR=/var/backups/postgres
mkdir -p "$BACKUP_DIR"
STAMP=$(date -u +%Y%m%dT%H%M%SZ)

docker exec my-app-postgres-1 \
  pg_dump -U migrator_admin -d kit_app --format=custom --no-owner \
  > "${BACKUP_DIR}/kit_app_${STAMP}.dump"

# Verify archive integrity before pruning old backups.
pg_restore --list "${BACKUP_DIR}/kit_app_${STAMP}.dump" >/dev/null
find "$BACKUP_DIR" -name 'kit_app_*.dump' -mtime +14 -delete
```

Ship encrypted copies off-host (e.g., to S3 or GCS using your object storage bucket) and perform a test restore at least once before launch. RLS does not protect against losing an unbacked-up disk.

---

## 4. Environment & Secret Configuration

Create `/srv/my-app/.env` (`chmod 0600`, never committed to git):

```bash
APP_NAME="My Product"
APP_ENV=production
APP_DEBUG=false
APP_KEY=base64:...                      # from `cargo run -- key:generate --show`
APP_URL=https://app.example.com         # boot fails on localhost/loopback in production
APP_LOCALE=pt_BR
APP_FALLBACK_LOCALE=en

# Optional CDN origin for Vite build assets (empty serves from APP_URL).
ASSET_URL=

# Reverse proxy trust (required behind Caddy/Nginx).
TRUSTED_PROXIES=127.0.0.1,::1,172.16.0.0/12
TRUSTED_FORWARDED_HEADERS=X-Forwarded-For,X-Forwarded-Proto
SERVER_IDLE_TIMEOUT=75

LOG_CHANNEL=stderr
LOG_LEVEL=info

DB_CONNECTION=postgres
DATABASE_URL=postgres://app_user:CHANGE_ME_STRONG@postgres:5432/kit_app
DATABASE_ADMIN_URL=
POSTGRES_PASSWORD=CHANGE_ME_ADMIN_BOOTSTRAP

SESSION_DRIVER=database
CACHE_STORE=database
QUEUE_CONNECTION=database

# Auth & Legal (neutral, parameterized).
AUTH_REGISTRATION_ENABLED=true
LEGAL_COMPANY_NAME="My Company Ltd"
LEGAL_CONTACT_EMAIL=privacy@example.com
LEGAL_UPDATED_AT=2026-12-27

# Optional LGPD-gated telemetry (defaults off).
SENTRY_DSN=
SENTRY_ENVIRONMENT=production
SENTRY_TRACES_SAMPLE_RATE=0.0
ANALYTICS_PROVIDER=none
ANALYTICS_SCRIPT_URL=
ANALYTICS_SITE_ID=
CONSENT_POLICY_VERSION=2026-12

# Optional AI chat (requires `--features ai` at compile time).
AI_CHAT_ENABLED=false
```

`compose.yaml` uses `${APP_KEY:?}`, `${DATABASE_URL:?}`, and `${POSTGRES_PASSWORD:?}` so Compose fails closed immediately if any mandatory secret is missing.

### Mail driver setup

Pick **one** driver for `MAIL_MAILER`:

- **Postmark (`postmark`):** set `MAIL_MAILER=postmark`, `POSTMARK_TOKEN`, `POSTMARK_MESSAGE_STREAM=outbound` (optional `POSTMARK_BASE_URL`, `POSTMARK_TIMEOUT_SECS`). Pure-Rust HTTP transport; redirects disabled and token redacted from logs.
- **SMTP (`smtp`):** set `MAIL_MAILER=smtp`, `SMTP_HOST`, `SMTP_PORT=587`, `SMTP_TLS=starttls` (or `implicit_tls`; invalid values abort boot), `SMTP_USERNAME`, `SMTP_PASSWORD`, and optional `SMTP_EHLO_NAME`.
- **Resend (`resend`):** set `MAIL_MAILER=resend` and `RESEND_API_KEY`.
- **Amazon SES (`ses`):** compile with `laravel-rust` feature `"ses"`, set `MAIL_MAILER=ses` and `AWS_REGION` (default `us-east-1`), and supply AWS credentials via standard SDK env/profile/role.

Keep `MAIL_FROM_ADDRESS` and `MAIL_FROM_NAME` set, and test a real delivery (or use `/admin/mail/test` once logged in as platform admin).

---

## 5. Reverse Proxy TLS Termination (Caddy or Nginx)

Keep the app port bound to `127.0.0.1` only (`APP_PORT=18014` in `compose.yaml`) and terminate TLS at the edge.

### Option A: Caddy (automatic HTTPS)

```caddyfile
app.example.com {
    encode zstd gzip

    header {
        Strict-Transport-Security "max-age=31536000; includeSubDomains; preload"
        -Server
    }

    reverse_proxy 127.0.0.1:18014 {
        header_up Host {host}
        header_up X-Forwarded-For {remote_host}
        header_up X-Forwarded-Proto {scheme}
    }
}
```

### Option B: Nginx

```nginx
server {
    listen 443 ssl http2;
    server_name app.example.com;

    ssl_certificate     /etc/letsencrypt/live/app.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/app.example.com/privkey.pem;
    add_header Strict-Transport-Security "max-age=31536000; includeSubDomains" always;

    client_max_body_size 12m; # slightly above STORAGE_MAX_UPLOAD_BYTES (10 MiB default)

    location / {
        proxy_pass http://127.0.0.1:18014;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_read_timeout 65s;   # keep below SERVER_IDLE_TIMEOUT (75s default)
        proxy_buffering off;      # required for /chat SSE token streaming
    }
}
```

> [!IMPORTANT]
> Never re-encode or buffer JSON on webhook paths (`/webhooks/billing/{stripe,abacate-pay,polar,woovi}`), and do not strip `Stripe-Signature`, `x-openpix-signature`, or `Authorization`. Leave `X-Forwarded-Host` out of `TRUSTED_FORWARDED_HEADERS` unless your proxy unconditionally overwrites it.

---

## 6. Health Checks, Compose Profiles & Systemd

Start the stack with background workers:

```bash
docker compose --profile workers up -d
```

- **Liveness (`GET /up`):** answered by the kernel before routing, never touches PostgreSQL. Wired into the `Dockerfile` `HEALTHCHECK` (`--interval=10s --timeout=3s --start-period=10s --retries=3`).
- **Readiness (`GET /ready`):** runs `SELECT 1` (`200 {"status":"ready","database":"ok"}` or `503 {"status":"degraded","database":"unavailable"}`). Wire load-balancer membership to `/ready`, never container restarts.
- **Public status (`GET /status`):** returns HTTP `200` with component status (`app`, `database`, `cache`, `mail`) as Inertia or JSON (`?format=json` / `Accept: application/json`) so external uptime monitors can inspect `overall: "degraded"` without leaking DSNs or credentials.

Optional systemd unit (`/etc/systemd/system/my-app.service`) for automatic boot recovery:

```ini
[Unit]
Description=My App Docker Compose stack
Requires=docker.service
After=docker.service

[Service]
Type=oneshot
RemainAfterExit=yes
WorkingDirectory=/srv/my-app
ExecStart=/usr/bin/docker compose --profile workers up -d --remove-orphans
ExecStop=/usr/bin/docker compose --profile workers down --timeout 15

[Install]
WantedBy=multi-user.target
```

---

## 7. Zero-Downtime Migration & Rollout Order

Use **expand-and-contract** for schema changes and never run migrations inside the web container entrypoint:

1. **Backup first:** trigger a verified `pg_dump` snapshot.
2. **Pull new image:** `docker build -t my-app:<new-sha> .` (or pull from your registry).
3. **Run additive migrations as `migrator_admin`:**
   ```bash
   DATABASE_ADMIN_URL='postgres://migrator_admin:...@127.0.0.1:5432/kit_app' \
     docker run --rm --network my-app_default \
       -e DATABASE_ADMIN_URL \
       my-app:<new-sha> migrate --database admin --force
   ```
   Wait until `migrate:status --database admin` reports clean. Confirm any new table has `ENABLE + FORCE ROW LEVEL SECURITY` and `app_user` DML grants.
4. **Roll `app`, then `queue:work`, then `schedule:work`:**
   ```bash
   docker compose --profile workers up -d --no-deps --wait app
   docker compose --profile workers up -d --no-deps worker scheduler
   ```
   Old and new containers must remain compatible during the overlap window.
5. **Smoke-check:** verify `GET /up` (`200`), `GET /ready` (`200`), `GET /status?format=json` (`overall: "operational"`), `GET /sitemap.xml`, and `GET /robots.txt`.
6. **Contract later:** remove deprecated columns or policies only in a subsequent release once zero old containers run.
7. **Rollback:** switch back to the previous image tag (`docker compose --profile workers up -d`) and restore from the pre-migration snapshot only if data was mutated destructively.
