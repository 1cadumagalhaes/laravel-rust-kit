# Self-hosting and deployment

Production self-hosting for a `laravel-rust-kit` application with **no mandatory vendor**: the
artifact is one OCI image with a statically-known process contract, one PostgreSQL 17 database, and
environment variables. It runs on a single VPS, Docker Swarm, Kubernetes, Fly.io or Cloud Run without
Laravel Cloud, Vercel, Redis, or any managed platform.

Verified against `main` (`v1.3` + UX Waves 1–3 + Wave 4 Analytics, full 3-shell parity):
`laravel-rust = "=0.7.0"`, `mimalloc 3`, PostgreSQL 17, Debian trixie runtime,
`uid=10001(app)`. Historical container size/timing benchmarks below come from
[`docs/phase-2/06-integration.md`](../phase-2/06-integration.md) and
[`docs/phase-3/03-matrix-integration.md`](../phase-3/03-matrix-integration.md) unless noted.

Related: [VPS Docker Compose playbook](./deploy-docker-vps.md),
[Fly.io & Cloud Run playbook](./deploy-fly-and-cloud-run.md),
[engineering patterns](../PATTERNS.md),
[customization and upgrades](./customization-and-upgrades.md),
[supported vs deferred capabilities](./supported-vs-deferred.md), [ARCHITECTURE.md](../../ARCHITECTURE.md).

Environment variables are marked **[.env.example](../../templates/vue-shell/.env.example)** when that
file lists them, **[compose]** when `templates/vue-shell/compose.yaml` consumes them, and **[crate]**
when they exist only in `crates/**` (or in `tools/kit-cli/src/ops.rs` for a generated provider) and
therefore must be added to your own secret store.

---

## 1. Deployment model

One image, several process types, chosen by the container command:

| Process | Command | Serves traffic | Healthcheck |
|---|---|---|---|
| HTTP | `serve --host 0.0.0.0 --port 8000` | yes, `:8000` | `GET /up` |
| Queue worker | `queue:work` | no | none (no HTTP listener) |
| Scheduler | `schedule:work` | no | none |
| Reverb (optional) | `reverb:start --host 0.0.0.0 --port 8080` | WebSocket `:8080` | none (no HTTP `/up`) |

The image's `ENTRYPOINT` is the application binary and `CMD` is
`["serve", "--host", "0.0.0.0", "--port", "8000"]`, so the plain container runs the web tier and
every other tier overrides the command. Migrations are **never** run at container start: they are a
deliberate deployment step (§4).

Scale horizontally on `serve` and `queue:work`; run exactly **one** `schedule:work`. Overlapping
schedulers duplicate cron work, and the schedule API is a single-writer surface. Nothing in the
image depends on the host filesystem except `/app/storage`, which you may mount or leave on the
container's ephemeral disk when using object storage.

---

## 2. The hardened multi-stage `Dockerfile`

`templates/vue-shell/Dockerfile` (also shipped for React and Svelte) has five stages. Every base
image is pinned by digest, so a rebuilt tag cannot change the toolchain underneath you.

| Stage | Base (digest-pinned) | Purpose |
|---|---|---|
| `frontend` | `node:24-slim@sha256:57701ab7…2c0202` | `npm ci` → `npm run build` |
| `chef` | `lukemathwalker/cargo-chef:latest-rust-1-slim-trixie@sha256:180306e1…c0fa6` | Rust toolchain carrier |
| `planner` | `chef` | `cargo chef prepare --recipe-path recipe.json` |
| `builder` | `chef` | `cargo chef cook --release --locked` then the real release build |
| `runtime` | `debian:trixie-slim@sha256:353279db…33747` | `ca-certificates` + `curl`, non-root, binary only |

Layer order is the whole point:

1. `.npmrc` (`ignore-scripts=true`, `audit=true`) is copied **first**, then
   `package.json package-lock.json`, then `npm ci`. Editing a component never re-installs node
   modules.
2. `resources`/`public` are copied **after** `npm ci` in `frontend`, and are **absent** from
   `builder` entirely, so a view or asset edit never invalidates `cargo chef cook`.
3. `cargo chef cook --release --locked --recipe-path recipe.json` rebuilds only the dependency
   graph; the real `cargo build --release --locked --bin <app_slug>` runs after `src`, `database`
   and `Cargo.toml`/`Cargo.lock` are copied.
4. The builder logs pre/post-strip sizes and `ldd` for both, then `strip`s into `/app/<app_slug>`.
5. The runtime stage installs only `ca-certificates` and `curl`, creates
   `groupadd --gid 10001 app` / `useradd --uid 10001 --gid 10001 --create-home --shell
   /usr/sbin/nologin app`, owns `/app/storage`, copies the binary to
   `/usr/local/bin/<app_slug>`, and runs as `USER app`.

`kit-cli new` rewrites the `kit-app` placeholder in the `Dockerfile` to your `appSlug` (binary name,
`COPY`, `strip`, `ENTRYPOINT`, `CMD`), and for `--frontend svelte` additionally patches the frontend
COPY line to `COPY tsconfig.json vite.config.ts components.json svelte.config.js ./`. `compose.yaml`
is copied verbatim, so its `image: kit-app:local` tag and `kit-app-postgres-data` volume name stay as
they are.

### 2.1 Measured results

| Metric | Value |
|---|---|
| Runtime image | Vue `209.78 MiB` (`219,969,732 B`) · React `209.82 MiB` (`220,016,722 B`) · Svelte `209.89 MiB` (`220,086,138 B`) |
| Cold build, `--no-cache` | `149.9 s` (Vue, full Phase 2 app) · `149.17 s` (React) · `163.96 s` (Svelte) |
| Cached rebuild (1-line view edit) | `11.6 s` → **`-92.3%`**, **`12.9×`** faster; `npm ci`, `npm run build` and `cargo chef cook` all `CACHED`, release link `5.59 s` |
| Binary | pre-strip `74,560,040 B` (`71.11 MiB`) → post-strip `54,282,992 B` (`51.76 MiB`, `-27.2%`) |
| `ldd` | `linux-vdso.so.1`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `ld-linux-x86-64.so.2` — **zero `libssl`, zero `libcrypto`** (pure-Rust `rustls` + `aws-lc-rs`) |
| Container user | `uid=10001(app) gid=10001(app) groups=10001(app)` |
| Graceful stop | `docker stop -t 10` → `ExitCode=0`, `OOMKilled=false`, `0` panics |

Build-log notes that are **not** errors:

- `cargo chef cook` may warn about an `unused dependency kit-billing-stripe`. That is expected: the
  recipe is synthesized from `Cargo.toml` alone, so a dependency the current feature set and module
  selection do not compile in is reported as unused by the synthetic build.
- `stat`/`ldd` output for the pre-strip binary appears before `strip`; read the second `stat` line
  for the shipped size.

---

## 3. Vendoring kit crates for `--kit-path` apps

The template repo ships `vendor/` containing only `.gitkeep`, and the `Dockerfile` copies it into
`planner` and `builder` (`COPY vendor ./vendor`). That directory is the hook for vendored kit
sources; it does not build anything by itself, and it is intentionally empty because the embedded
templates cannot know where your checkout lives.

Two facts make this necessary:

1. Generated apps depend on `kit-core` and `kit-*` as `{ version = "0.1.0" }` unless you pass
   `--kit-path`, and this workspace is `publish = false`, so those versions do not resolve from
   crates.io.
2. With `--kit-path`, dependencies are absolute path deps (`{ path = "/srv/laravel-rust-kit/crates/kit-billing" }`),
   which exist on your laptop and not inside a Docker build context.

Until the `kit-*` crates are published, an app generated with `--kit-path` must vendor them into the
build context before `docker build`:

```shell
# 1. Copy the kit crates next to the app and drop the path references.
mkdir -p vendor/crates
cp -R /srv/laravel-rust-kit/crates/kit-* vendor/crates/

# 2. Synthesize a workspace root for the vendored crates. It must contain ONLY crates/kit-*
#    (exclude tools/kit-cli, which is a binary and pulls the whole workspace in).
cat > vendor/Cargo.toml <<'TOML'
[workspace]
members = ["crates/kit-*"]
TOML

# 3. Rewrite every path dependency to the vendored copy.
#    `kit-core`, `kit-auth`, `kit-tenancy`, `kit-billing`, `kit-mail-smtp`, `kit-billing-stripe`,
#    `kit-billing-abacatepay`, `kit-billing-polar`, `kit-billing-woovi`, and the rest.
#    Path deps may be absolute (/srv/laravel-rust-kit/crates/kit-x) or relative (../../crates/kit-x).
sed -i 's#"path *= *"[^"]*/crates/kit-\([a-z-]*\)"#"path = "vendor/crates/kit-\1"#g' Cargo.toml

# 4. Resolve a lockfile that contains no repository paths.
cargo generate-lockfile
grep -c '/srv/laravel-rust-kit' Cargo.toml   # must print 0
```

Then build normally; `COPY vendor ./vendor` in `planner`/`builder` makes the crates part of the
build context and `cargo build --release --locked` compiles them from source. The Phase 3 smoke did
exactly this and resolved `513` packages with zero repo-path references remaining in `Cargo.toml`.

Keep `vendor/` out of version control (`.dockerignore` and `.gitignore` already exclude build
artifacts; add `vendor/crates/` if you vendor in-place) or commit it deliberately as a reproducible
snapshot — either is fine, but do not mix the two within one repository.

---

## 4. PostgreSQL 17 dual-role setup

The runtime connects as a least-privilege role; migrations run as a separate owner role that exists
on a connection the request path never uses.

| Role | Attributes | Purpose |
|---|---|---|
| `migrator_admin` | `LOGIN NOSUPERUSER BYPASSRLS`; owns schema `public`, every table and the `SECURITY DEFINER` helpers | DDL, and explicit audited platform-admin reads |
| `app_user` | `LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT`; `USAGE` on `public`, DML only, no membership in `migrator_admin` | every `serve`/`queue:work`/`schedule:work` connection |

```sql
-- Step 1 — run as a bootstrap superuser (or the managed provider's admin role) exactly once.
CREATE ROLE migrator_admin LOGIN PASSWORD 'change-me' NOSUPERUSER BYPASSRLS;
CREATE ROLE app_user       LOGIN PASSWORD 'change-me' NOSUPERUSER NOBYPASSRLS NOINHERIT;
REVOKE migrator_admin FROM app_user;

CREATE DATABASE kit_app OWNER migrator_admin;
\connect kit_app
GRANT USAGE, CREATE ON SCHEMA public TO migrator_admin;
```

```shell
# Step 2 — apply the schema as the owner, so every table and the migrations ledger exist.
DATABASE_ADMIN_URL=postgres://migrator_admin:...@db:5432/kit_app \
  cargo run -- migrate --database admin --force
```

```sql
-- Step 3 — run again as the superuser: read/write rows, nothing else.
\connect kit_app
GRANT USAGE ON SCHEMA public TO app_user;
REVOKE ALL ON ALL TABLES IN SCHEMA public FROM PUBLIC;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO app_user;

-- `public.migrations` is framework state, not application data.
REVOKE ALL ON TABLE public.migrations FROM app_user;

-- Tables created by later migrations inherit the same grant.
ALTER DEFAULT PRIVILEGES FOR ROLE migrator_admin IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO app_user;
```

Re-run step 3 (or rely on the default privileges) after any migration that creates a table outside
`migrator_admin`'s ownership.

Two DSNs, two purposes:

```shell
DATABASE_URL=postgres://app_user:...@db:5432/kit_app          # [.env.example] runtime
DATABASE_ADMIN_URL=postgres://migrator_admin:...@db:5432/kit_app # [.env.example] migrations
```

`DATABASE_URL` configures the default `postgres` connection with **no local-socket fallback**:
`compose.yaml` enforces `${DATABASE_URL:?DATABASE_URL must be set}` at container boot, while the
bare binary serves `/up` (`200`) and fails closed on `/ready`
(`503 {"status":"degraded","database":"unavailable"}`). `DATABASE_ADMIN_URL` is optional and, when
non-empty, registers the named `admin` connection (`src/config/database.rs`). Deploy step:

```shell
DATABASE_ADMIN_URL=... cargo run -- migrate --database admin --force
cargo run -- migrate:status --database admin
```

Least privilege is testable, and both the Phase 3 smoke and the Phase 4 adversarial suite tested it:
as `app_user`, `SELECT`, `INSERT`, `UPDATE` and `DELETE` on the framework ledger `public.migrations`
(and `UPDATE`/`DELETE` on the append-only `kit_audit_events`) all fail with `SQLSTATE 42501`;
`SET ROLE migrator_admin` and `CREATE TABLE` fail the same way; unscoped reads return `0` rows on
every RLS table. See
[customization and upgrades §6](./customization-and-upgrades.md#6-postgresql-17-dual-role-migration-procedure)
for the migrate-time workflow and the RLS template for new tables.

### 4.1 Verified isolation and privilege proofs (PostgreSQL 17)

The adversarial suite (`crates/kit-integration-tests/tests/phase4_security_audit_health.rs`,
`phase4_replay_storage.rs`) runs against a real PostgreSQL 17 cluster as `app_user`, and these are the
verified numbers worth quoting in a review:

- **RLS coverage and cross-tenant isolation:** in `v1.3` full SaaS, all **`26`** `ENABLE` + `FORCE ROW LEVEL SECURITY` tables (**`23`** tenant-scoped + **`3`** platform/public: `billing_public_leads`, `contact_submissions`, `kit_email_templates`) are verified under `app_user` (`15` tables in the core tenancy + billing + projects + chat + contact stack). Bidirectional checks on tenant tables report **`0`**
  unscoped rows and **`0`** cross-tenant rows in either direction (including `role_has_permissions`,
  which is reached through the `roles` join). A cross-tenant `INSERT` fails with `SQLSTATE 42501`, a
  cross-tenant `UPDATE`/`DELETE` affects `0` rows, and a nested cross-tenant `with_tenant_tx` inside an
  active tenant transaction is refused.
- **Connection-pool interleaving:** **`640`** interleaved transactions (**`32`** concurrent Tokio tasks
  × **`20`** iterations) multiplexed over **`4`** `app_user` connections produced **`0`** GUC leaks
  across `projects`, `storage_objects` and `billing_customers`; after the join an unscoped query
  returns `0` rows and an empty `app.current_account_id` setting.
- **`app_user` privilege audit:** `rolsuper=false`, `rolbypassrls=false`, `rolinherit=false`, it owns
  `0` public tables, holds `0` non-DML grants, and gets `SQLSTATE 42501` on `SELECT`/`INSERT`/
  `UPDATE`/`DELETE` against `public.migrations` — the framework ledger is `migrations`, not
  `_migrations`.
- **Append-only audit:** `UPDATE`, `DELETE` and `TRUNCATE` on `kit_audit_events` all fail with
  `SQLSTATE 42501` (`6` rejections across the three statements) **for both `app_user` and
  `migrator_admin`**, with the row count unchanged. Secret material written through the audit hook is
  scrubbed to `[redacted]` / `[redacted-pem]`, and an organization `owner` holding a `*` wildcard — or
  a caller spoofing `x-actor-id`/`x-platform-admin`/`x-actor-permissions` — is refused with `403` on
  `/admin/audit` and the six admin mutation routes.

What this does **not** say: RLS is not a substitute for backups, and none of it was measured against
managed PostgreSQL providers (only a local `postgres:17-alpine` server). See
[Phase 4 production readiness](../phase-4/02-production-readiness.md) for the full scorecard.

### 4.2 `compose.yaml` fail-closed variables

`docker compose config` fails when a mandatory value is missing — there is deliberately no zero-byte
or weak default:

| Variable | Status | Notes |
|---|---|---|
| `APP_KEY` | **mandatory** (`:?`) | `cargo run -- key:generate --show` → `base64:...` (32 bytes); compose refuses to start without it, and the binary itself fails closed per request (§5.4) |
| `DATABASE_URL` | **mandatory** (`:?`) | runtime DSN |
| `POSTGRES_PASSWORD` | **mandatory** (`:?`) | compose's own Postgres |
| `APP_ENV` [compose] | default `production` | |
| `APP_DEBUG` [compose] | default `false` | never `true` in production |
| `APP_URL` [.env.example] | default `http://127.0.0.1:18014` | must be a real HTTPS origin in production, see §5 |
| `SESSION_DRIVER` [.env.example, compose] | default `database` | |
| `CACHE_STORE` [.env.example, compose] | default `database` | |
| `QUEUE_CONNECTION` [.env.example, compose] | default `database` | |
| `LOG_CHANNEL` [compose] | hard-wired to `stderr` | container-friendly |
| `POSTGRES_PORT` [compose] | default `55444` | published on `127.0.0.1` only |
| `APP_PORT` [compose] | default `18014` | published on `127.0.0.1` only |
| `MAILPIT_SMTP_PORT` / `MAILPIT_UI_PORT` [compose] | `1025` / `8025` | `--profile dev` only |

Extra services are profiles, not defaults: `--profile dev` adds Mailpit, `--profile workers` adds
`queue:work` and `schedule:work`. Reverb is deliberately absent and documented as a commented block
in `compose.yaml` (§8).

---

## 5. Production guards

### 5.1 `APP_URL`

When `APP_ENV=production`, `TenancyServiceProvider` validates the configured `APP_URL` and refuses to
boot on a loopback or unspecified host:

```text
APP_URL must be configured to a non-localhost URL when APP_ENV=production
```

Rejected authorities include `localhost` and any `*.localhost`/trailing-dot form, `127.0.0.1`,
`127.1` (and any `127.*` with 2–4 numeric octets), `0.0.0.0`, `[::1]` (including the expanded
`[0:0:0:0:0:0:0:1]` and `[0::1]`), `[::]`, and IPv4-mapped loopback/unspecified forms. Userinfo,
whitespace, control characters, `?` and `#` are rejected at any `APP_ENV`. The URL must also start
with `https://`, `http://`, or a single `/` path.

Production containers therefore set a real origin and are probed with a matching `Host` header:

```shell
APP_URL=https://app.example.com
curl --resolve app.example.com:8000:127.0.0.1 https://app.example.com:8000/up
```

### 5.2 `APP_BASE_PATH` and `INERTIA_SSR`

- `APP_BASE_PATH` [crate] resolves views, translations and compiled assets. The template sets it from
  the environment when present, otherwise from `CARGO_MANIFEST_DIR`. In the image it is left to the
  compiled default, so `resources/views` and `public/` resolve from `/app`.
- `INERTIA_SSR` [.env.example] is `false` by default; the release image ships no SSR bundle. Leave it
  off unless you add a Node SSR sidecar and the `bootstrap/ssr` output to the image.

### 5.3 Fail-closed startup validation

The process prefers to refuse to boot over running with a half-configured security surface. Every row
below except the last two aborts with a non-zero exit before the listener binds:

| Configuration | Failure mode |
|---|---|
| `SMTP_TLS` set to anything other than `starttls`, `implicit_tls` or `none` | boot fails (`unsupported SMTP_TLS`; the generator-side message is `invalid SMTP_TLS`) |
| `OAUTH_ENCRYPTION_KEY` missing or malformed while `OAUTH_ENCRYPTION_KEY_ID`/`OAUTH_ENCRYPTION_PREVIOUS_KEYS` are set | boot fails; there is no unencrypted fallback |
| `BILLING_PII_KEY` / `BILLING_PII_HASH_KEY` partial or malformed | boot fails with `invalid billing PII configuration` naming the missing half |
| A provider webhook secret set without that provider's API credential | boot fails with every offending provider named (`STRIPE_WEBHOOK_SECRET is set but STRIPE_API_KEY is missing`, …) |
| `APP_ENV=production` with a loopback or unspecified `APP_URL` | boot fails (§5.1) |
| `DATABASE_URL` unset | **not** a startup abort on the bare binary: `/up` serves `200`, while `/ready` fails closed with `503 {"status":"degraded","database":"unavailable"}` (no local-socket fallback); `compose.yaml` enforces `${DATABASE_URL:?...}` at container boot |
| `APP_KEY` missing or malformed | **not** a startup abort: the app serves, but every encrypted cookie/session route fails closed with HTTP `500` and **zero** `Set-Cookie` headers (§5.4) |

### 5.4 `APP_KEY`: lazy, fail-closed encryption

`templates/vue-shell/src/app.rs` resolves the encrypter lazily, and `laravel-rust 0.7.0` has no
hard-coded or zero-byte fallback. With `APP_KEY` missing or malformed, `serve` still starts, but `Application::encrypter()` returns
`Err(...)` (`KeyError::Missing` when unset), and every encrypted
cookie/session route answers HTTP `500` with **`0` `Set-Cookie` headers** — a login attempt cannot
even mint a session. `compose.yaml` additionally enforces `${APP_KEY:?APP_KEY must be set}`, so a
Compose deployment fails at container boot instead. Either way there is no path that ships a
zero-byte secret.

### 5.5 Language: `APP_LOCALE` and `APP_FALLBACK_LOCALE`

The image ships its translations next to its views: the `Dockerfile` runtime stage copies the
`lang` directory from the build context (`COPY lang ./lang`), and `APP_BASE_PATH` resolves to the
image's `/app`, so the server reads `/app/lang`. `templates/vue-shell/lang/pt_BR.json` maps the
English server strings to Brazilian Portuguese and is the file that makes `APP_LOCALE=pt_BR`
meaningful.

`templates/vue-shell/src/http/middleware/localize.rs` sets the language for each `web` request,
right after `bridge_auth_middleware` (so the actor and the session exist) and before anything
renders. The first non-empty source wins:

1. `actor.locale.locale` — the locale saved in the signed-in user's row, changed on
   `Settings/Appearance`.
2. The session `locale` key — no kit code writes it; a deployment can pin a visitor's language
   without asking them to sign in.
3. `Accept-Language`, negotiated against the application's languages by
   `Request::preferred_locale()`.
4. `APP_LOCALE`.

`pt-BR`, `pt-br` and `pt_br` all normalize to the `pt_BR` file. The chosen language reaches the
server flashes (appearance and profile status, password-reset and magic-link status) through
`laravel::lang::get!`, which returns the English text unchanged when the current language has no
file or no line for it. `en` therefore stays byte-identical to the strings the pages and tests
already assert, and `APP_FALLBACK_LOCALE` covers a text a `pt_BR` file does not translate yet.

To add a language, drop `lang/<tag>.json` into the application, list the tag in
`AVAILABLE_LOCALES` (`crates/kit-auth/src/provider.rs`) so it can be saved, and rebuild the image.

### 5.6 Reverse proxies and the idle timeout

Trusted proxies are opt-in, in `templates/vue-shell/src/app.rs`:

| Variable | Default | Behaviour |
|---|---|---|
| `TRUSTED_PROXIES` | unset | Comma-separated IPs, CIDR networks, or `*`. Unset or empty trusts **nobody** and the kernel strips `X-Forwarded-*`, so `request.ip()` is the socket peer. |
| `TRUSTED_FORWARDED_HEADERS` | `X-Forwarded-For`, `X-Forwarded-Proto` | Headers the trusted proxies may set. Empty uses the default; names outside `Forwarded`, `X-Forwarded-For/Host/Port/Prefix/Proto` are dropped with a warning, because the framework panics on them. |
| `SERVER_IDLE_TIMEOUT` | `75` | Seconds the server waits for a request's next byte before closing the connection; `0` waits forever. Keep it above the idle timeout of the proxy in front of the application. |

`TRUSTED_PROXIES` is parsed with `try_trust_proxies`, so a malformed entry logs
`TRUSTED_PROXIES is invalid; trusting no proxies` and the application still boots, trusting nobody.
The default forwarded-header set deliberately excludes `X-Forwarded-Host`, so a client behind the
proxy cannot choose the host that signed URLs and `APP_URL` checks use. Add it explicitly only when
the proxy overwrites it on every request.

---

## 6. Health probes

| Probe | Route | Behaviour |
|---|---|---|
| Liveness | `GET /up` | Answered by the kernel **before routing**. Never touches the database. Returns `200` while the process is alive. The `Dockerfile` `HEALTHCHECK` (`--interval=10s --timeout=3s --start-period=10s --retries=3`) curls it on `127.0.0.1:8000`. |
| Readiness | `GET /ready` | `SELECT 1` against the pool. `200 {"status":"ready","database":"ok"}` or `503 {"status":"degraded","database":"unavailable"}`. |

Map liveness to your orchestrator's restart policy and readiness to its load-balancer membership.
Because `/ready` is the only probe that touches PostgreSQL, a brief database blip removes the pod
from rotation instead of restarting a perfectly healthy process. Do **not** point an orchestrator's
restart probe at `/ready`.

Both branches are verified: with a reachable database `/up` and `/ready` return `200` (`/ready` with
`{"status":"ready","database":"ok"}`); with an unreachable or unconfigured database `/up` still
returns `200` while `/ready` returns `503` with `{"status":"degraded","database":"unavailable"}`.

---

## 7. Mail drivers

`MAIL_MAILER` [.env.example] selects the transactional auth-mail path. All transports are pure Rust
(`rustls` + `aws-lc-rs`), so no OpenSSL is linked.

| `MAIL_MAILER` | Needed variables | Notes |
|---|---|---|
| `log` (default) | `MAIL_FROM_ADDRESS` | Writes the message to the log; local development and Mailpit-free demos. |
| `smtp` | `SMTP_HOST`, `SMTP_PORT`, `SMTP_TLS`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_EHLO_NAME` | `SMTP_TLS` ∈ `starttls` (default when unset), `implicit_tls`, `none`; any other value fails closed at boot with a non-zero exit (§5.3). Credentials are only sent when `SMTP_USERNAME` is set. Port `587` default. Delivered by `kit-mail-smtp`. |
| `resend` | `RESEND_API_KEY` | Boot fails with `resend driver requires an API key` when the key is empty. |
| `ses` | `AWS_REGION` (default `us-east-1`) | **Requires the `ses` Cargo feature.** Without it the framework substitutes an explicit "SES unavailable" transport, so boot succeeds and every send fails — see below. |
| `postmark` | `POSTMARK_TOKEN`, `POSTMARK_MESSAGE_STREAM` (default `outbound`), `POSTMARK_BASE_URL` (default `https://api.postmarkapp.com`), `POSTMARK_TIMEOUT_SECS` (default `10`, `1..=300`) | Pure-Rust HTTP driver in `kit_core::mail_postmark` (`POST /email`). Redirects are disabled (`Policy::none`) and tokens are redacted in `Debug` and error bodies. `POSTMARK_TOKEN` and `POSTMARK_MESSAGE_STREAM` are in `.env.example`; `POSTMARK_BASE_URL` is emitted commented by `kit-cli new --mail-driver postmark`; `POSTMARK_TIMEOUT_SECS` is `[crate]`-supported. |

Shared: `MAIL_FROM_ADDRESS` [.env.example], `MAIL_FROM_NAME` [.env.example]. `MAIL_FROM_NAME` is used
as the SMTP sender name; when it is unset the SMTP `MAIL FROM` name falls back to `APP_NAME`.
An unknown `MAIL_MAILER` value fails boot with an unsupported-mailer error (expected `log`, `smtp`, `resend`, `ses`, or `postmark`).

If you pick `ses`, add the feature to the dependency line — the generated template enables only
`database-postgres` and `inertia`:

```toml
laravel-rust = { version = "=0.7.0", features = ["database-postgres", "inertia", "ses"] }
```

The SES transport authenticates through the AWS SDK credential chain (role, profile, or environment),
so there is no `AWS_*` secret to place in `.env` beyond the region. Verify with a real message before
go-live: the failure mode without the feature is a send-time error, not a boot-time one.

The runtime transport is selected by `MAIL_MAILER`. `MAIL_DRIVER` in `src/config/kit.rs` is the
compiled record of what the generator was asked for and is not consulted by the mailer, so keep the
two in sync whenever you change transports — otherwise `src/config/kit.rs` documents a driver the
deployment does not use.

---

## 8. Storage drivers

`STORAGE_DRIVER` [.env.example, commented] ∈ `local`, `s3`, `gcs`, `custom`. `custom` must be supplied
programmatically and fails closed if selected via the environment.

The driver is built **only** when at least one of the twenty `STORAGE_*` driver keys is present —
`STORAGE_DRIVER` plus three `STORAGE_LOCAL_*`, seven `STORAGE_S3_*` and nine `STORAGE_GCS_*`. Setting
only `STORAGE_SIGNED_URL_TTL_SECS`/`STORAGE_MAX_UPLOAD_BYTES` leaves storage disabled and the
application boots. Once a driver key is present, any malformed value fails boot instead of falling
back to a default.

| Variable | Default | Constraint |
|---|---|---|
| `STORAGE_DRIVER` | `local` | `local`, `s3`, `gcs`, `custom` |
| `STORAGE_SIGNED_URL_TTL_SECS` | `900` | `1..=604800` |
| `STORAGE_MAX_UPLOAD_BYTES` | `10485760` | `> 0` |
| `STORAGE_ROUTE_PREFIX` | `/storage` | must start with `/`, no whitespace |
| `STORAGE_LOCAL_ROOT` | `storage/app/private` | |
| `STORAGE_LOCAL_SIGNING_SECRET` | none | **required** for `local`; **≥ 32 bytes** |
| `STORAGE_LOCAL_BASE_URL` | `APP_URL`, then `http://localhost` | absolute prefix for signed links |
| `STORAGE_S3_BUCKET` / `STORAGE_S3_REGION` | — / `us-east-1` | bucket required |
| `STORAGE_S3_ACCESS_KEY_ID` / `STORAGE_S3_SECRET_ACCESS_KEY` | — | required |
| `STORAGE_S3_PATH_STYLE` | `false` | `true` for MinIO/R2-style endpoints |
| `STORAGE_S3_ENDPOINT` | AWS default | |
| `STORAGE_S3_SESSION_TOKEN` | none | temporary credentials |
| `STORAGE_S3_SSE` | none | Server-side encryption for uploads: `AES256`, `aws:kms` or `aws:kms:dsse` (case-insensitive); any other value fails boot. Sent as the SigV4-signed `x-amz-server-side-encryption` header on `PUT` only. |
| `STORAGE_S3_KMS_KEY_ID` | none | KMS key id or ARN, signed as `x-amz-server-side-encryption-aws-kms-key-id` on `PUT`. **Requires** `STORAGE_S3_SSE=aws:kms` (or `aws:kms:dsse`); a key id without it fails boot, and so does a blank value supplied in code. |
| `STORAGE_S3_BUCKET_KEY` | `false` | `true` adds the signed `x-amz-server-side-encryption-bucket-key-enabled: true` header on `PUT`; **requires** `STORAGE_S3_SSE=aws:kms` (or `aws:kms:dsse`) or boot fails. |
| `STORAGE_S3_STORAGE_CLASS` | none | e.g. `STANDARD_IA`, `INTELLIGENT_TIERING`, signed as `x-amz-storage-class` on `PUT`; a blank value supplied in code (`S3Config`) fails `validate()`, while a blank env var is ignored (treated as unset). |
| `STORAGE_GCS_BUCKET` | — | required |
| `STORAGE_GCS_ENDPOINT` | `https://storage.googleapis.com` | |
| `STORAGE_GCS_URL_STYLE` | `path_style` | `path_style`, `virtual_hosted_style`, `custom_endpoint` |
| `STORAGE_GCS_SERVICE_ACCOUNT_JSON` | none | inline JSON **or** a file path; wins over the client-email pair |
| `STORAGE_GCS_CLIENT_EMAIL` + `STORAGE_GCS_PRIVATE_KEY` (or `STORAGE_GCS_PRIVATE_KEY_PEM`) | none | `\n` escapes are expanded |
| `STORAGE_GCS_BEARER_TOKEN` / `STORAGE_GCS_ACCESS_TOKEN` | none | either one → `Authorization: Bearer` |

All `STORAGE_*` names above except `STORAGE_ROUTE_PREFIX` are `[.env.example]` (driver keys commented out;
`STORAGE_SIGNED_URL_TTL_SECS` and `STORAGE_MAX_UPLOAD_BYTES` uncommented) and `[crate]`-enforced.

S3 encryption and storage class are live in `kit-storage`: the four `x-amz-*` headers above are signed
into the `PUT` that writes an object and into no other request, so `GET`, `HEAD` and `DELETE` are
unchanged. Leave all four unset and an upload carries exactly the headers it carried before they
existed, which keeps a bucket with default encryption, or a policy that mandates `AES256`, working
as it did.

Keyless GCS: instead of a service-account key, `IamSignBlobSigner` signs V4 URLs through
`https://iamcredentials.googleapis.com` (`:signBlob`) using the workload's own identity — the
recommended mode on GKE/Cloud Run, where no private key ever exists on disk.

Signed links: `POST /storage/objects/signed-download` and `POST /storage/objects/signed-upload` mint
URLs on the authenticated surface (they require `storage.read` / `storage.write`). The public
download/upload endpoints (`GET`/`PUT /storage/signed`) are mounted outside session auth and CSRF
(§10) because the URL signature **is** the authorization.

Verified privacy behaviour under `app_user` (Phase 4 adversarial storage suite):

- A second tenant sees `0` objects on `GET /storage/objects` (with and without `?prefix=`), and gets
  `404` on signed-download, delete-by-key and delete-by-id; a direct `with_tenant_tx` read returns `0`
  rows. Cross-tenant access is a `404`, never a `403` that would confirm the object exists.
- A valid anonymous signed `GET` returns `200` with `cache-control: private, no-store` and
  `x-content-type-options: nosniff`. A tampered `sig`, `expires` or `key`, a wrong HTTP method
  (`PUT` on a download URL) and an expired HMAC URL all return `403`.
- Path traversal is rejected with `400` — six traversal keys plus a signed-URL traversal attempt.
- Active content is never rendered inline: `image/svg+xml` is served with
  `content-disposition: attachment` and `nosniff`. Uploads above `STORAGE_MAX_UPLOAD_BYTES` return
  `413`.
- `DELETE` returns `204` and removes both the blob and the database row; a subsequent signed fetch is
  `404`.

---

## 9. Reverb WebSockets (optional)

Reverb ships behind an optional Cargo feature and is **not** in the generated application. Enable it
deliberately:

```toml
# Cargo.toml — add the feature to the existing dependency line
laravel-rust = { version = "=0.7.0", features = ["database-postgres", "inertia", "reverb"] }
```

```shell
cargo run -- reverb:start --host 0.0.0.0 --port 8080
```

`reverb:start` refuses to start without its credentials and exposes `--host`, `--port`, `--path` and
`--debug` (default listen `0.0.0.0:8080`).

| Variable | Source | Purpose |
|---|---|---|
| `BROADCAST_CONNECTION` [.env.example] | default `log` | set to `reverb` to broadcast |
| `REVERB_APP_ID` [compose] | — | mandatory for `reverb:start` |
| `REVERB_APP_KEY` [compose] | — | client-side key |
| `REVERB_APP_SECRET` [compose] | — | server-side signing secret |

`compose.yaml` documents the service shape: a `workers`-profile container with
`command: ["reverb:start", "--host", "0.0.0.0", "--port", "8080"]`, `healthcheck: { disable: true }`
(the Reverb listener has no `/up`) and the three `REVERB_*` variables.

Channel authorization is a normal HTTP route, generated into `src/modules/registered.rs` when the
`notifications` module is installed:

```text
POST /broadcasting/auth        # web group: session and the CSRF check apply
private-account.{account_id}.notifications
```

The pattern `account.{account_id}.notifications` is authorized by
`kit_notifications::authorize_notifications_channel`, which requires membership of the account and
the `notifications.read` permission: member `200` with an auth signature, non-member `403`,
unauthenticated `403`.

If you run Reverb behind a proxy, forward WebSocket upgrades on `/app` and keep the HTTP auth
endpoint on the same origin as `APP_URL`.

---

## 10. Billing webhooks, public routes, `/mcp`, and edge security

### 10.1 Routes mounted outside CSRF

`register_public_routes` is wired with `routing.routes(...)`, i.e. **before** the `web` group, so
these handlers run without session, without `PreventRequestForgery` and without the Inertia
middleware:

| Route | Why it is public |
|---|---|
| `POST /webhooks/billing/stripe` | provider signature (`STRIPE_WEBHOOK_SECRET`) |
| `POST /webhooks/billing/abacate-pay` | provider signature/HMAC |
| `POST /webhooks/billing/polar` | provider signature (`POLAR_WEBHOOK_SECRET`) |
| `POST /webhooks/billing/woovi` | RSA public keys and/or HMAC |
| `GET`/`PUT /storage/signed` | URL signature (`storage/objects/*` stays authenticated) |
| `GET /api/openapi.json` | public contract (`openapi: 3.1.0`) |
| `POST /mcp` | bearer API key + origin allowlist |

Each webhook handler verifies the raw bytes and its own signature; a body that reaches the handler
without a valid signature is rejected before any state change. Because the routes bypass CSRF,
**the edge must not strip or rewrite** `Stripe-Signature`, `x-openpix-signature`,
`Authorization`, or `Content-Type`, and the proxy must pass the request body through byte-for-byte
(no JSON re-encoding).

### 10.2 Billing environment

| Variable | Level | Meaning |
|---|---|---|
| `BILLING_ENVIRONMENT` | [.env.example] | `sandbox` or `live`; invalid values fail boot |
| `BILLING_MERCHANT_COUNTRY` | [.env.example] | ISO-3166-1 alpha-2, uppercased |
| `STRIPE_API_KEY`, `STRIPE_WEBHOOK_SECRET` | [.env.example] | |
| `STRIPE_API_BASE_URL` | [crate] | optional override |
| `ABACATEPAY_API_KEY`, `ABACATEPAY_WEBHOOK_SECRET`, `ABACATEPAY_WEBHOOK_PUBLIC_KEY` | [.env.example] | |
| `ABACATEPAY_API_BASE_URL` | [crate] | optional override |
| `POLAR_ACCESS_TOKEN`, `POLAR_WEBHOOK_SECRET` | [.env.example] | |
| `POLAR_API_BASE_URL` | [.env.example] | optional override; defaults per environment |
| `POLAR_WEBHOOK_TOLERANCE_SECS` | [.env.example] | default `300` |
| `POLAR_ALLOW_LEGACY_UTF8_WEBHOOK_SECRET` | [.env.example] | `false`; opt-in for pre-2026-09-08 UTF-8 (non-base64) secrets |
| `WOOVI_APP_ID`, `WOOVI_WEBHOOK_PUBLIC_KEYS_PEM`, `WOOVI_WEBHOOK_HMAC_SECRET`, `WOOVI_WEBHOOK_AUTH_HEADER` | [.env.example] | |
| `WOOVI_API_BASE_URL` | [.env.example] | optional override |
| `WOOVI_PUBLIC_KEY_REFRESH_COOLDOWN_SECS` | [.env.example] | default `30` |
| `WOOVI_ENSURE_SAME_TAX_ID` | [.env.example] | `false`; `true` flips `pix_tax_id_policy` to Required |

`WOOVI_WEBHOOK_PUBLIC_KEYS_PEM` is a `||`-delimited list of PEM blocks; each entry has its literal
`\n` sequences expanded, so a one-line secret-store value works. When it is empty the module fetches
and caches `GET /api/v1/webhook/public-keys` instead.

**Fail-closed partial configuration.** The generated billing provider collects errors and fails boot
with all of them joined. Setting a webhook secret without the provider's API credential is an error,
not a warning:

- `STRIPE_WEBHOOK_SECRET is set but STRIPE_API_KEY is missing`
- `ABACATEPAY webhook configuration is set but ABACATEPAY_API_KEY is missing`
- `POLAR_WEBHOOK_SECRET is set but POLAR_ACCESS_TOKEN is missing`
- `Woovi webhook configuration is set but WOOVI_APP_ID is missing`
- `invalid billing PII configuration: …`

> [!WARNING]
> **Polar.sh does not pay out sellers registered in Brazil.** For a Brazilian entity use AbacatePay
> or Woovi. A Polar-only deployment for a BR merchant will collect money it cannot withdraw.

### 10.3 Webhook durability, retry and scheduled reconciliation

Every delivery lands in `billing_webhook_events`, whose `UNIQUE (provider, environment, dedup_key)`
constraint is what makes a provider retry idempotent. The lifecycle is explicit:

| Row state | Next delivery for the same `dedup_key` |
|---|---|
| absent | Inserted, reconciled, then `status='processed'`; answers `200 {"ok":true,"duplicate":false,"eventId":"<id>"}` |
| `processed` or `ignored` | Deduplicated without re-reconciling: `200 {"ok":true,"duplicate":true,"eventId":null}`, and `attempts` is **not** incremented |
| `pending` (another worker is in flight) | Deduplicated idempotently, same `200 duplicate:true` response |
| `failed` | **Recovered.** The HTTP provider path atomically claims the row with `UPDATE ... WHERE id = (SELECT id ... AND status = 'failed' FOR UPDATE SKIP LOCKED) RETURNING id`, resets `status='pending', error=NULL`, re-reconciles, and answers `200 {"ok":true,"duplicate":false,"eventId":"<id>"}` |

A webhook that answered `502` because the provider API was transiently `503` therefore recovers on the
provider's own retry, without operator intervention and without double-granting entitlements. When the
provider gives up instead, the sweep below is the backstop.

Pair the webhook endpoints with a periodic reconciliation sweep that re-reads pending entities through
each provider's `reconcile_payment` / `reconcile_subscription` path. The sweep stays necessary because
provider retry windows are finite:

- **Woovi** retries for roughly **42.5 minutes** (8 attempts, `10 * 2^attempt` seconds) and sends
  **no signed timestamp header**, so replay protection cannot rely on clock skew — dedupe by the
  provider event id (`billing_webhook_events` has `UNIQUE (provider, environment, dedup_key)`).
- **Polar** auto-disables a webhook endpoint after **10 consecutive failed deliveries**. A sweep is
  the only thing that recovers state delivered while the endpoint was disabled.

Run the sweep every 5–15 minutes from `schedule:work` and alert on: endpoints disabled upstream, rows
stuck `pending` or `failed` beyond the provider's retry window, and any `reconcile_*` call failing
repeatedly with a `BillingError::Provider`.

### 10.4 `/mcp` hardening

Ordering is the security property. `register_mcp_routes` mounts
`McpOriginMiddleware::from_container()` **outermost**, before `AuthenticateApiKey` and before any
rate-limit accounting:

1. **Origin check.** Zero `Origin` headers are allowed (server-to-server clients); a duplicate header,
   non-ASCII value, or an origin outside the allowlist is rejected with `403` and a JSON-RPC error
   `{"code":-32003,"message":"origin not allowed"}`. There is **no loopback bypass** — a request from
   `http://localhost` is rejected unless it is listed.
2. **Bearer authentication** (`AuthenticateApiKey`, realm `mcp`; no bearer → `401` with
   `WWW-Authenticate: Bearer realm="mcp"`).
3. **`PostgresRateLimiter`** — quota is consumed only by requests that passed steps 1–2, so a hostile
   page cannot burn a caller's quota. Over-quota → `429` with `Retry-After`.
4. **Bounded body** — `MCP_MAX_BODY_BYTES` caps the streamed read (`413` beyond it).

| Variable | Default | Notes |
|---|---|---|
| `MCP_ALLOWED_ORIGINS` | empty | comma-separated exact origins (`https://app.example.com`); wildcards, paths, userinfo, backslashes and blank entries are rejected at boot. Empty means "reject every browser origin". |
| `MCP_MAX_BODY_BYTES` | `1048576` | module default 1 MiB; must be `> 0` |

### 10.5 Privacy variables

| Variable | Default | Notes |
|---|---|---|
| `PRIVACY_EXPORT_URL_TTL_SECS` | `900` | `1..=604800` |
| `PRIVACY_EXPORT_RETENTION_SECS` | `604800` | must be ≥ the URL TTL |
| `PRIVACY_ALLOW_SELF_DELETION` | `true` | accepts only `true`/`false` |

DSAR data is tenant-scoped like everything else: verified under `app_user`, a second tenant sees `0`
rows across `privacy_consents`, `privacy_export_requests` and `privacy_deletion_requests`, and a
download of another tenant's export answers `404`.

### 10.6 Content-Security-Policy

`security_headers` sets the policy on every response:

```text
default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.bunny.net;
img-src 'self' data: https:; font-src 'self' data: https://fonts.bunny.net; connect-src 'self';
frame-ancestors 'self'; base-uri 'self'; form-action 'self'; object-src 'none'
```

Production is `script-src 'self'` and `connect-src 'self'` with **no nonce and no `'unsafe-inline'`** when telemetry is unconfigured. When `SENTRY_DSN` or `ANALYTICS_*` is validly configured, `security_headers.rs` automatically appends only the exact deduplicated `https://<host>[:<port>]` origins returned by `TelemetryConfig::csp_sources()` (never wildcards and never Sentry DSN userinfo) to `script-src` and `connect-src`. Only when
`APP_DEBUG=true` does the middleware mint a per-request CSPRNG nonce and register it with
`laravel::view::use_csp_nonce`, so Vite's dev client and React Fast Refresh inline scripts carry
`nonce="…"` (and `style-src`/`connect-src` additionally allow `http://127.0.0.1:5174` and
`ws://127.0.0.1:5174`, the Vite dev server). Deploying with `APP_DEBUG=true` therefore both loosens
the policy and assumes a dev server that production does not run. Keep it `false`, and set HSTS (and
the redirect from `:80`) at the edge — the application does not terminate TLS.

### 10.7 OpenTelemetry

Traces only, OTLP/HTTP protobuf. The SDK turns itself on when
`OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` is set.

| Variable | Level | Notes |
|---|---|---|
| `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` | [.env.example, commented] | full traces URL; unset keeps the SDK off |
| `OTEL_EXPORTER_OTLP_TRACES_HEADERS` | [.env.example, commented] | per-key merge, percent-decoded — a literal `%` must be `%25` |
| `OTEL_SERVICE_NAME` | [.env.example] | falls back to `OTEL_RESOURCE_ATTRIBUTES[service.name]`, then `APP_NAME` |

`OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_EXPORTER_OTLP_HEADERS`, `OTEL_SDK_DISABLED` and
`OTEL_TRACES_EXPORTER` are also honoured by the framework. **Metrics and logs are not exported** by
this pipeline — collect them separately (structured logs already go to `stderr` via `LOG_CHANNEL`),
and note that the optional Reverb server is uninstrumented.

### 10.8 `v1.3` launch, legal, telemetry, auth, and AI chat variables

All variables below match `templates/vue-shell/.env.example` and the application source (`templates/vue-shell/src/config/telemetry.rs`, `templates/vue-shell/src/http/handlers/public_pages.rs`, `templates/vue-shell/src/modules/chat.rs`, `crates/kit-auth/src/config.rs`, `crates/kit-core/src/mail_postmark.rs`):

| Variable | Level | Default | Notes |
|---|---|---|---|
| `ASSET_URL` | [.env.example] | empty | Optional CDN origin for built Vite assets; empty serves from `APP_URL`. |
| `AUTH_REGISTRATION_ENABLED` | [.env.example] | `true` | Turns public self-service registration on/off; non-boolean values fail closed (`AuthConfig::registration_enabled_from_env`). Exposed as `registrationEnabled` in Inertia shell props. |
| `POSTMARK_TOKEN` | [.env.example] | empty | Postmark server token (`X-Postmark-Server-Token`) when `MAIL_MAILER=postmark`. |
| `POSTMARK_MESSAGE_STREAM` | [.env.example] | `outbound` | Postmark message stream (`outbound`, `broadcast`, etc.). |
| `POSTMARK_BASE_URL` | [crate] | `https://api.postmarkapp.com` | Optional Postmark API origin override (commented out when emitted by `kit-cli new --mail-driver postmark`). |
| `POSTMARK_TIMEOUT_SECS` | [crate] | `10` | HTTP request timeout in seconds (`1..=300`). |
| `LEGAL_COMPANY_NAME` | [.env.example] | `APP_NAME` | Operating legal entity displayed on `/terms` and `/privacy`. |
| `LEGAL_CONTACT_EMAIL` | [.env.example] | `privacy@example.com` | Privacy/DPO and legal contact email used on `/terms`, `/privacy`, and `/contact`. |
| `LEGAL_UPDATED_AT` | [.env.example] | `2026-12-27` | Effective revision date shown on `/terms` and `/privacy`. |
| `SENTRY_DSN` | [.env.example] | empty | Validated `https://` Sentry DSN; withheld until explicit `kit_consent` opt-in. Its host origin (userinfo stripped) is added automatically to CSP `connect-src`. |
| `SENTRY_ENVIRONMENT` | [.env.example] | `APP_ENV` / `production` | Environment tag sent to Sentry when consented and configured. |
| `SENTRY_TRACES_SAMPLE_RATE` | [.env.example] | `0.0` | Clamped to `0.0..=1.0`; `NaN`/`inf`/invalid values become `0.0`. |
| `ANALYTICS_PROVIDER` | [.env.example] | `none` | `none`, `ga4` (alias `google_analytics`), `posthog`, `plausible`, `umami`, or `custom`; unknown values normalize to `none`. |
| `ANALYTICS_SCRIPT_URL` | [.env.example] | empty | Validated `https://` script URL (no embedded credentials). Optional for `ga4` (defaults to `https://www.googletagmanager.com/gtag/js?id=<SITE_ID>`), `plausible` (`https://plausible.io/js/script.js`), `posthog` (derived from `ANALYTICS_API_HOST`), and `custom`; required for `umami`. |
| `ANALYTICS_SITE_ID` | [.env.example] | empty | GA4 measurement ID (`G-` + `4..=32` alphanumeric chars), PostHog project key, Plausible domain, Umami website ID, or optional custom identifier. |
| `ANALYTICS_API_HOST` | [.env.example] | empty | Strict `https://<host>[:<port>]` origin (no path, query, fragment, userinfo, or wildcard). Used for PostHog EU/US/self-hosted derivation (`https://eu.i.posthog.com`, `https://us.i.posthog.com`, or custom), GA4/Plausible/Umami/Custom collect endpoints, and automatic CSP `connect-src`. |
| `CONSENT_POLICY_VERSION` | [.env.example] | `2026-12` | Policy version stamped onto the shared `telemetry` Inertia prop and `GET /telemetry/config.json`. |
| `AI_CHAT_ENABLED` | [.env.example] | `false` | Opt-in flag (`1`/`true`/`yes`) for `LaravelAiChatResponder`; also requires compiling with `--features ai`, otherwise falls back to zero-key `WorkspaceChatResponder`. |
| `AI_PROVIDER` | [.env.example, commented] | unset | Optional provider name (e.g. `openai`) for `LaravelAiChatResponder`. |
| `AI_MODEL` | [.env.example, commented] | unset | Optional model id for `LaravelAiChatResponder`. |

Note on `/telemetry/config.json`: `GET /telemetry/config.json` (`templates/vue-shell/src/http/handlers/public_pages.rs`) returns the same consent-gated `TelemetryPublicDto` as the shared Inertia prop with `cache-control: no-store` and `vary: cookie` so non-Inertia pages and lazy analytics loaders can inspect `enabled`, `configured`, and resolved provider URLs/origins without caching across consent states. When `ANALYTICS_PROVIDER` or `SENTRY_DSN` is configured, `security_headers.rs` automatically derives exact `https://<host>[:<port>]` origins for `script-src` and `connect-src`: `ga4` allows the script origin plus `https://analytics.google.com`, `https://region1.google-analytics.com`, `https://www.google-analytics.com`, and `ANALYTICS_API_HOST`; `posthog` allows the resolved asset script origin plus API host origin; `plausible`, `umami`, and `custom` allow their configured script and API host origins; Sentry adds its DSN origin to `connect-src` with userinfo stripped.

Note on `/status`: `GET /status` (`templates/vue-shell/src/http/handlers/status.rs`) returns HTTP `200` with component health (`app`, `database`, `cache`, `mail`) in Inertia or JSON (`?format=json` / `Accept: application/json`). `check_mail_readiness` inspects `from` email shape plus `SMTP_HOST` (or `MAIL_HOST`) for `smtp`, `RESEND_API_KEY` for `resend`, and `POSTMARK_TOKEN` for `postmark`.

---

## 11. Key-rotation procedures

Two independent keyrings exist. Both support a previous-key set so a rotation is a rolling operation
rather than a flag day.

### 11.1 Billing PII (`crates/kit-billing`)

| Variable | Level | Purpose |
|---|---|---|
| `BILLING_PII_KEY` | [.env.example] | standard-base64 **32-byte** AES-256-GCM key for payer PII |
| `BILLING_PII_HASH_KEY` | [.env.example] | standard-base64 **32-byte** HMAC-SHA256 key for the blind index |
| `BILLING_PII_KEY_ID` | [crate] | key id, defaults to `k1` |
| `BILLING_PII_PREVIOUS_KEYS` | [crate] | comma-separated `key_id:base64` entries, decrypt-only |

Both key variables are set **or neither**. One alone fails boot with
`invalid billing PII configuration` naming the missing half. Generated apps require both keys set
for `BillingService` to be bound: leaving both empty boots without registering `BillingService`
(it does not run billing without encryption), so `/billing*` and `/webhooks/billing/*` fail DI
resolution.

Rotation order:

1. Generate a new 32-byte AES key. Keep the existing HMAC key.
2. Set `BILLING_PII_KEY` to the new value, `BILLING_PII_KEY_ID` to a new id (e.g. `k2`), and
   `BILLING_PII_PREVIOUS_KEYS=k1:<old-base64>`.
3. Deploy. New writes use `k2`; existing envelopes are still decryptable through the keyring.
   There is no automatic re-wrap sweep in this crate: re-encrypt a row by rewriting it through
   application code, and only then is the old key unused.
4. After you confirm no stored envelope still carries `k1`, drop `k1` from
   `BILLING_PII_PREVIOUS_KEYS`.

> [!WARNING]
> Rotating `BILLING_PII_HASH_KEY` changes every HMAC blind-index value. Lookups by hashed tax id
> (deduplication and payer search) will miss existing rows and may insert duplicates. Rotate the
> hash key only with a planned re-index/backfill, never as a routine step.

### 11.2 OAuth connection tokens (`crates/kit-oauth`)

| Variable | Level | Purpose |
|---|---|---|
| `OAUTH_ENCRYPTION_KEY` | [.env.example] | standard-base64 32-byte AES-256-GCM active key; **mandatory when `APP_ENV=production`** for apps with the `oauth` module |
| `OAUTH_ENCRYPTION_KEY_ID` | [.env.example] | defaults to `k1` |
| `OAUTH_ENCRYPTION_PREVIOUS_KEYS` | [.env.example] | comma-separated `key_id:base64` for pre-rotation envelopes |
| `OAUTH_ALLOWED_REDIRECT_ORIGINS` | [.env.example] | comma-separated origins allowed as redirect targets |

All three keyring variables empty = OAuth connections disabled. Setting the key id or previous keys
**without** the active key fails boot; there is no unencrypted fallback.

Rotation order:

1. Generate a new 32-byte key; set `OAUTH_ENCRYPTION_KEY` to it and bump `OAUTH_ENCRYPTION_KEY_ID`
   (e.g. `k2`), moving the old key into `OAUTH_ENCRYPTION_PREVIOUS_KEYS=k1:<old-base64>`.
2. Deploy and verify the process boots (a partial keyring fails at boot, not at first use).
3. Re-encrypt stored connections with the framework API, per account or per connection:
   ```rust
   // OAuthConnectionService is registered by the generated AppOAuthProvider in src/modules/registered.rs.
   let service = laravel::resolve::<OAuthConnectionService>().await?;
   // whole account
   let report = service.rotate_account_keys(account_id).await?;
   // or one connection
   let report = service.rotate_connection_key(account_id, connection_id).await?;
   tracing::info!(
       scanned = report.connections_scanned,
       connections = report.connections_rotated,
       tokens = report.tokens_rotated,
       "oauth keyring rotation"
   );
   ```
   Each call rewrites every stale envelope (access, refresh, id token) in one transaction per
   account with `FOR UPDATE`, and emits the audit event `oauth.keyring.rotated`. It is idempotent:
   envelopes already on the active key return `Ok(None)` and are not rewritten.
4. Only after `connections_rotated == 0` for the whole tenant set, remove `k1` from
   `OAUTH_ENCRYPTION_PREVIOUS_KEYS` and redeploy.

Never trust the recorded `key_id` when auditing: a partially-failed rotation can leave a row holding
envelopes under two different keys, which is exactly why the rotation API checks each column's own
header.

---

## 12. Production launch checklist

**Secrets and keys**

- [ ] `APP_KEY` generated with `key:generate --show` and stored in the secret manager (never in git). Never ship a zero-byte or default key: `compose.yaml` refuses to boot without it, and the binary fails closed per request with `500` / `0` `Set-Cookie` headers (§5.4).
- [ ] `DATABASE_URL`, `DATABASE_ADMIN_URL`, SMTP/Resend/SES/Postmark, billing and storage credentials come
      from the secret manager, not from a committed `.env` (`.env*` is git- and docker-ignored).
- [ ] `BILLING_PII_KEY` + `BILLING_PII_HASH_KEY` set together when billing is active (leaving both absent omits `BillingService`, so `/billing*` and `/webhooks/billing/*` fail DI resolution).
- [ ] `OAUTH_ENCRYPTION_KEY` set (32-byte base64) if the `oauth` module is compiled in.
- [ ] `MCP_ALLOWED_ORIGINS` lists exactly the browser origins that may call `/mcp`.

**Database**

- [ ] PostgreSQL 17 with `migrator_admin` (`BYPASSRLS`, owner) and `app_user`
      (`NOBYPASSRLS NOINHERIT`, DML only, no `migrations` ledger access).
- [ ] Migrations applied as `migrate --database admin --force`; `migrate:status` clean.
- [ ] Every tenant table has `ENABLE` + `FORCE ROW LEVEL SECURITY` and the fail-closed policy.
- [ ] Restore-from-backup drill completed once; PITR window documented (RLS does not protect a
      backup you cannot restore).

**Configuration**

- [ ] `APP_ENV=production`, `APP_DEBUG=false`.
- [ ] `APP_LOCALE` and `APP_FALLBACK_LOCALE` chosen, and the image ships `lang/` (§5.5).
- [ ] `TRUSTED_PROXIES` set when a load balancer or ingress fronts the application, and
      `TRUSTED_FORWARDED_HEADERS` narrowed to the headers it actually sets (§5.6).
- [ ] `APP_URL` is a real HTTPS origin (boot refuses loopback/unspecified hosts).
- [ ] `LOG_CHANNEL=stderr`, `SESSION_DRIVER`/`CACHE_STORE`/`QUEUE_CONNECTION` point at
      persistent stores.
- [ ] `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` set if you collect traces (remember: traces only).

**Processes**

- [ ] Web tier scaled, `queue:work` running, exactly one `schedule:work`.
- [ ] Liveness `/up`, readiness `/ready`, both wired to the right orchestrator action.
- [ ] Graceful shutdown verified: `docker stop -t 10` exits `0`.

**Edge**

- [ ] TLS terminated in front of the app; HTTP redirects to HTTPS; HSTS enabled.
- [ ] CSP left at the production default (`script-src 'self'`), no nonce leakage from a debug deploy.
- [ ] Webhook paths reachable from each provider's egress, body passed through byte-for-byte, and
      signature headers not stripped.
- [ ] Replay protection relies on provider event ids, not timestamps (Woovi sends none).
- [ ] Reconciliation cron scheduled and alerting on disabled endpoints / stuck `pending` or `failed` events (provider retries are finite; see §10.3).

**Mail and storage**

- [ ] `MAIL_MAILER` matches the compiled `MAIL_DRIVER`; a test message delivered from production.
- [ ] `STORAGE_DRIVER` explicit; signed-URL TTL and upload cap chosen; GCS in keyless
      `IamSignBlobSigner` mode where the platform allows it.

**Operations**

- [ ] Log and trace collection verified end to end; alerting on `5xx` rate, `ready` failures, queue
      depth and webhook lag.
- [ ] Key-rotation drill rehearsed for both keyrings (billing PII and OAuth) in staging.
- [ ] Rollback artifact retained: previous image tag plus pre-migration database snapshot.
