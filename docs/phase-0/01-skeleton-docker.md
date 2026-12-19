# Phase 0 — P0-A: Skeleton, PostgreSQL & Docker Validation

Date: 2026-12-19 | Branch: `phase0/skeleton-docker` | Scope: `prototypes/skeleton/**` (upstream `laravel/rust` v0.4.0 skeleton + `cargo-chef` Dockerfile + `compose.yaml` + measured baselines + upstream PR/OTel review)

## 1. Executive Summary & P0-A Verdict

**Verdict: GO for Phase 1**, conditional on the six hardening steps in [§8](#8-pitfalls--phase-1-recommendations).

The upstream `laravel/rust` v0.4.0 skeleton builds, migrates, tests and serves against PostgreSQL inside a reproducible multi-stage Docker image. All P0-A claims were verified against the files on disk and measured runs.

| Signal | Result |
|---|---|
| Upstream pin | `laravel-rust = "=0.4.0"` (exact pin; `Cargo.lock` committed, 435 packages + root) |
| Native tests (PostgreSQL 55432) | `2 passed / 0 failed / 0 ignored` (`tests/api.rs`, `tests/welcome.rs`) |
| Cold Cargo build (debug / release) | `69.878 s` / `249.331 s` |
| Docker build (cold / cached) | `181.11 s` / `21.15 s` (**−88.3%**) |
| Final runtime image | `202,749,624 B` = **`193.36 MiB`** |
| Upstream PRs `#1267`, `#1142`, `#631`, `#309` | All open, all `mergeable_state: dirty` → **unshipped** |
| OpenTelemetry (`opentelemetry` feature) | Traces-only; `cargo check` exit `0`, 0 warnings (`25.782 s` first check) |
| Reverb (`reverb:start`) | Absent by default; optional Cargo feature compiles (`cargo check` exit `0`, `19.3 s`) |

Evidence highlights:

- PostgreSQL was genuinely exercised (no SQLite driver feature; tests auto-created `laravel_1` and wrote to it; `pg_stat_database` counters prove the writes).
- The Docker `cargo-chef` dependency layer caches as designed: a one-line Rust edit rebuilds in `21.15 s` versus `181.11 s` cold.
- The runtime image needs zero `libssl`/`libpq` packages (pure-Rust TLS/Postgres); `ldd` lists only glibc/gcc runtime libraries.
- Two Phase 1 deltas are known up front: upstream ships **React/Inertia** by default (we require **Vue**), and `/up` is a liveness-only kernel endpoint (no DB check).

## 2. Environment, Hardware & Version Pinning

### Host & toolchain

| Component | Version / value |
|---|---|
| Date | `2026-12-19` |
| Host | `12` vCPU, `31 GiB` RAM, Linux x86_64 |
| `rustc` | `1.100.0 (0ef1bc386 2026-11-09)` |
| `cargo` | `1.100.0 (3acc79c0c 2026-11-05)` |
| `docker` | `29.10.2` |
| `buildx` | `0.39.1` |
| `compose` | `5.8.1` |
| `node` (host) | `v24.3.0` |
| `npm` (host) | `11.6.2` |

### Upstream skeleton & exact pin

- Source: `https://github.com/laravel/rust` tag `v0.4.0`, published `2026-12-16T16:15:08Z`; `.git` removed (no nested repo or submodule).
- `prototypes/skeleton/Cargo.toml`: `edition = "2024"`, `rust-version = "1.99"`, package `laravel-rust-skeleton` `0.1.0`, lib name `app`.
- Exact dependency pin:

  ```toml
  laravel-rust = { version = "=0.4.0", features = ["database-postgres", "redis", "sqs"] }
  ```

- `prototypes/skeleton/Cargo.lock`: committed; `[[package]]` entries = `436` (`435` packages + root), including `laravel-rust 0.4.0`.
- Checksums (verified on disk):

  | File | sha256 |
  |---|---|
  | `Cargo.lock` | `3a2080de8e62164f267622ebf8b01b104461b016ef97d7e504612642a95b0297` |
  | `Cargo.toml` | `7fa942ec055861368f6301a909da12c3e0b405556f71617e2530ac909d71771d` |

### Frontend toolchain

- `package.json`: `vite` overridden to `npm:@voidzero-dev/vite-plus-core@8.3.8001`; `vite-plus` `1.8.0`; `dev:vite` = `vp dev`, `build` = `vp build`; `engines.node` = `^22.18.0 || ^24.11.0 || >=26.0.0`.
- `.npmrc` (lines 1–2):

  ```ini
  ignore-scripts=true
  audit=true
  ```

- `vite.config.ts`: `vite-plus` config with `laravel-vite-plugin` (`input: 'resources/js/app.tsx'`), `@inertiajs/vite`, `@vitejs/plugin-react`, `@tailwindcss/vite`.
- `resources/views/app.html` (`583 B`) renders `{{ vite_react_refresh() }}`, `{{ vite(...) }}`, `{{ inertia_head }}` and `{{ inertia }}` via MiniJinja.
- **Discrepancy vs `PRODUCT.md`:** official `laravel/rust` v0.4.0 ships **React 19.3.0** + `@inertiajs/react` `^3.11.0` (with `@types/react`, `@vitejs/plugin-react`) by default, whereas `PRODUCT.md` sets **Vue** as this starter's default frontend. Phase 1 must replace React with Vue/Inertia (`@inertiajs/vue3`); the Docker `frontend` stage pattern remains directly reusable.

## 3. PostgreSQL Setup & Native Test Suite

### Container & configuration

- Isolated `postgres:17-alpine` container `p0a-skeleton-postgres`, bound strictly to `127.0.0.1:55432:5432`, named volume `p0a-skeleton-pgdata`, healthcheck `pg_isready -U postgres -d laravel` (compose: `interval=2s`, `timeout=3s`, `retries=15`, `start_period=5s`).
- No `.env` committed (`prototypes/skeleton/.env` absent on disk; `.dockerignore` excludes `.env` and `.env.*`, keeping `!.env.example`). Variables were passed via process env: `DB_CONNECTION=postgres`, `DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/laravel`, and a generated `APP_KEY`.

### Migrations

- `laravel-rust-skeleton migrate`: exit `0`; **4 migrations ran**:
  - `0001_01_01_000000_create_users_table`
  - `0001_01_01_000001_create_sessions_table`
  - `0001_01_01_000002_create_cache_table`
  - `0001_01_01_000003_create_jobs_table`
- `migrate:status`: all 4 migrations `ran`.
- `\dt` in database `laravel` → **9 tables**: `cache`, `cache_locks`, `failed_jobs`, `job_batch_jobs`, `job_batches`, `jobs`, `migrations`, `sessions`, `users`.
- `pg_stat_database` evidence for `migrate` (database `laravel`):

  | Snapshot | `xact_commit` | `tup_inserted` | `tup_fetched` |
  |---|---|---|---|
  | before | `217` | `0` | `3910` |
  | after | `242` | `444` | `7469` |

### Native test suite

- `cargo test --locked`: compile + run `71.211 s`, exit `0`.
- Warm test-only rerun: `0.478 s`, exit `0`.
- Counts: `tests/api.rs` 1 passed (`GET /api/version` returns `{"laravel": laravel::VERSION}`), `tests/welcome.rs` 1 passed (`GET /` returns 200); lib/main unit tests and doc tests: 0. **Total: `2 passed / 0 failed / 0 ignored`.**

### Proof PostgreSQL (not SQLite) was exercised

- `Cargo.toml` enables only `database-postgres`; no SQLite driver feature is present.
- `src/testing.rs` builds tests with `.for_testing(env!("CARGO_MANIFEST_DIR"))` and `.refresh_database()`.
- The test run auto-created database **`laravel_1`** with 10 tables (including `refreshed_database`), `migrations` = 4 rows, `users` = 0 rows.
- `pg_stat_database` evidence:
  - `laravel_1` after first run: `xact_commit=23`, `xact_rollback=2`, `tup_inserted=476`, `tup_fetched=3729` (base `laravel` rose `xact_commit 256→298`, `tup_fetched 7971→8837`).
  - `laravel_1` after warm rerun: `xact_commit=31`, `xact_rollback=4`, `tup_fetched=4553` (the rollback growth reflects per-test transaction rollbacks).

## 4. Multi-Stage Docker Architecture (`cargo-chef` + Vite)

### Base images (digests verified before build)

| Role | Image | Digest | Verified contents |
|---|---|---|---|
| `chef` / `builder` | `lukemathwalker/cargo-chef:latest-rust-1-slim-trixie` | `sha256:180306e1fe8da9ccc36de463beaf969e4f6d7bd84602fe6741b8f3bfc21c0fa6` | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1`, `cargo-chef 0.1.78`, Debian 13 trixie, glibc `2.41`, binutils `2.44` |
| `frontend` | `node:24-slim` | `sha256:57701ab7c5e907b8a28c043c4ae5dad66156fc2016bc05602f07d688cf2c0202` | `node v24.24.0`, `npm 11.21.3` (satisfies `engines ^24.11.0`) |
| `runtime` | `debian:trixie-slim` | `sha256:353279db7fe205451ab3aaf24621c31ce51c344b72fc8a1e9e8003dc03833747` | Debian 13 trixie, glibc `2.41` (exact match with `builder`) |

### Stages (`prototypes/skeleton/Dockerfile`)

| # | Stage | Line | Base | Actions |
|---|---|---|---|---|
| 1 | `frontend` | `6` | `node:24-slim` | Copy manifests + `resources` + `public` (lines 11–13), `npm ci` (15), `npm run build` (16) → `/app/public/build` |
| 2 | `chef` | `21` | `cargo-chef:latest-rust-1-slim-trixie` | Shared Rust toolchain base |
| 3 | `planner` | `28` | `chef` | Copy `Cargo.toml`, `Cargo.lock`, `build.rs`, `src`, `database` (30–32); `cargo chef prepare --recipe-path recipe.json` (34) |
| 4 | `builder` | `39` | `chef` | `cargo chef cook --release --locked` (42); copy real sources + `resources` + `public` (44–48); `cargo build --release --locked` (50); log `ldd` + pre/post-strip sizes, copy to `/app/laravel-rust-skeleton`, `strip` (53–59) |
| 5 | `runtime` | `64` | `debian:trixie-slim` | Install `ca-certificates` + `curl` (`--no-install-recommends`); create `app` (`uid/gid 10001`); create/chown `/app/storage/app` + `/app/storage/logs`; copy binary, `resources/views`, `public` from builder and `public/build` from frontend (79–82); `USER app` (84); `EXPOSE 8000`; `HEALTHCHECK` (88); `ENTRYPOINT` (91) + `CMD` (92) |

### Dynamic linkage & stripping

- `ldd` inside `builder` — identical pre- and post-strip, and matches host:

  ```
  linux-vdso.so.1
  libgcc_s.so.1
  libm.so.6
  libc.so.6
  ld-linux-x86-64.so.2
  ```

  Pure-Rust TLS and Postgres drivers: **zero** `libssl` or `libpq` runtime packages needed.
- GNU binutils `2.44` `strip`:

  | Artifact | Bytes | MiB |
  |---|---|---|
  | pre-strip | `62,249,184 B` | `59.37 MiB` |
  | post-strip | `43,051,248 B` | `41.06 MiB` |
  | reduction | **−30.8%** | |

### Security & runtime layout

- Non-root runtime user `uid=10001(app) gid=10001(app)` (`nologin` shell); writable `/app/storage/app` and `/app/storage/logs` owned by `app:app`.
- Runtime apt install limited to `ca-certificates` + `curl` with `--no-install-recommends` and lists removed.
- `.dockerignore` excludes: `target/`, `node_modules/`, `public/build/`, `bootstrap/ssr/`; `.env`, `.env.*` (`!.env.example`); `.git`, `.gitignore`, `.agents/`, `.github/`, `.idea/`, `.vscode/`; `storage/logs/*`, `storage/app/*`; local databases (`*.db`, `*.sqlite`, `*.sqlite3`, `*.sqlite3-journal`); editor/OS noise (`*.swp`, `.DS_Store`).

### Compiled Vite assets & views verified in image

| Path | Size | HTTP check (from running container) |
|---|---|---|
| `/app/public/build` (total) | `394,193 B` | — |
| `manifest.json` | `1,199 B` | `200 application/json` |
| `app-Cj7IvhV2.js` | `356,774 B` | `200 text/javascript` |
| `app-Brb7Cy6p.css` | `21,040 B` | `200 text/css` |
| `Welcome-CzgVZW7e.js` | `13,635 B` | — |
| `rolldown-runtime-WkwZ5CU-.js` | `599 B` | — |
| `Error-CNqFv-Dn.js` | `511 B` | — |
| `jsx-runtime-BZi9cxqW.js` | `435 B` | — |
| `favicon.ico` | `15,086 B` | `200 image/x-icon` |
| `/app/resources/views/app.html` (MiniJinja) | `583 B` | — |

### Healthcheck

- `routing.health("/up")` in `src/app.rs:22` registers the kernel-level health endpoint (`foundation/kernel.rs::health()`), handled before routing/middleware; it is **not** listed in `route:list`.
- Returns HTTP `200 text/html`, `212 B`, body `Application up`; returns `503` `Application down` on boot failure. It does **not** check the database by default.
- Docker `HEALTHCHECK` (`--interval=10s --timeout=3s --start-period=10s --retries=3`, `curl -fsS http://127.0.0.1:8000/up`) reached `healthy` in **`5.63 s`**.

### `compose.yaml`

- `postgres` (`postgres:17-alpine`, `127.0.0.1:55432:5432`, volume `p0a-skeleton-pgdata`).
- `app` (`build.context=.`, `target=runtime`, image `p0a-skeleton:0.4.0`, `127.0.0.1:18001:8000`, `depends_on: postgres: service_healthy`).
- Profiled `worker` (`command: ["queue:work"]`) and `scheduler` (`command: ["schedule:work"]`) under `profiles: ["workers"]`, both with `healthcheck: { disable: true }` because non-web processes do not listen on port `8000`. Profile validity confirmed: `docker compose -f prototypes/skeleton/compose.yaml --profile workers config -q` → exit `0`.
- Compose comments document why `reverb:start` is intentionally absent (requires adding `"reverb"` to the `laravel-rust` features).

### Cold build correction note

- The first cold build attempt failed at `197.91 s`: `COPY --from=builder /app/public` in `runtime` failed because `public/` was not copied into `builder`. Fixed by adding `COPY public ./public` to `builder` (now line 48). Every reported cold-build number below comes from the clean corrected run (`181.11 s`).

## 5. Process Entrypoints Verification Matrix

| Entrypoint / invocation | Verified behavior | Exit / signal | Notes |
|---|---|---|---|
| `serve --host 0.0.0.0 --port 8000` (mapped `127.0.0.1:18001:8000`) | `/up` → `200` (`212 B`); `/api/version` → `200` `{"laravel":"0.4.0"}` (`19 B`); `/` → `200` (`1,179 B`, contains `/build/assets/...`, `data-inertia`, `data-page`); process runs as `uid=10001(app)` | SIGTERM via `docker stop -t 10` completed in **`0.83 s`**; `ExitCode=0`, `OOMKilled=false`; log: `Stopping. Waiting up to 20s for the work in progress.` | Default container `CMD` |
| `migrate --force` | One-shot run: `4 migrations ran`; `laravel` has 9 tables | Exit `0` | Idempotent schema setup in container |
| `queue:work --stop-when-empty` | Log: `Processing jobs from 'database:default'. Press Ctrl+C to stop.` | Exit `0` | Flags verified: `--queue`, `--concurrency`, `--sleep`, `--max-jobs`, `--max-time`, `--stop-when-empty` |
| `schedule:list` | Lists `inspire  0 * * * *  2026-12-19 20:00:00` | Exit `0` | |
| `schedule:run` | `No scheduled tasks are due.` | Exit `0` | |
| `schedule:work` | Tick loop ran cleanly; executed `inspire` in `10.8ms` at `20:00:17 UTC` | SIGTERM stop in **`0.75 s`**, exit `0` | |
| `reverb:start` | **Absent** from default skeleton (`--help`/`list` have no `reverb` group) because `Cargo.toml` omits optional feature `reverb = ["dep:laravel_reverb"]`. Non-persisted compile check: `cargo check --features laravel-rust/reverb` → exit `0` in `19.3 s`; `Cargo.lock` unchanged. | N/A (unbuilt feature) | Caveat: first check hit exit `101` due to a stale local `~/.cargo` sparse-index cache for `tokio-tungstenite`/`tungstenite 0.29.0`; cleared those two cache entries and re-ran. Flags from `laravel-rust-reverb-0.4.0/src/reverb/commands.rs`: `--host`, `--port`, `--path`, `--debug`; default listen `0.0.0.0:8080`; refuses start without `REVERB_APP_ID`/`REVERB_APP_KEY`/`REVERB_APP_SECRET` (exit `1`). Upstream exposes `ApplicationBuilder::with_reverb(...)` middleware/config hook; the default skeleton `src/app.rs` does not wire it. |
| Other CLI commands in `list` (74 lines) | Present: `cache:{clear,prune}`, `db:seed`, `event:list`, `feature:purge`, `key:generate --show`, `make:migration`, `migrate:{fresh,status}`, `queue:{clear,continue,failed,flush,forget,pause,prune-batches,restart,retry,retry-batch,work}`, `route:list`, `schedule:{clear-cache,interrupt,list,run,work}`, `schema:dump`, `workflow:{cancel,list,prune,recover,retry,show}`, `inspire`, `list`, `help`. | — | Missing: `about`, `config:*`, `reverb:*` |

### Negative evidence

- A **real queued job dispatch** through the framework (beyond `queue:work --stop-when-empty` startup/exit) was **not** exercised: the skeleton has no generic CLI job-dispatch entrypoint.
- A **live `reverb:start` server** was **not** started; only the non-persisted feature compile check and source-level flag verification were performed.

### Cleanup

- `docker compose -p p0a-skeleton --profile workers down -v --remove-orphans` removed all containers, network `p0a-skeleton_default`, and volume `p0a-skeleton-pgdata`. The `p0a-skeleton:0.4.0` image was retained locally (referenced by `compose.yaml`).

## 6. Measured Build, Test & Image Size Baselines

All numbers are measured on the host in [§2](#2-environment-hardware--version-pinning) with a warm Cargo crates cache unless stated.

| Metric | Raw value | Methodology / command | Notes |
|---|---|---|---|
| Cold Cargo debug build | **`69.878 s`** | `rm -rf target && cargo build --locked` | Cargo 1.100 build-dir layout: `target/debug/build/laravel-rust-skeleton/*/out/laravel_rust_skeleton-*` = `87,475,440 B`; root artifact = `132,208,616 B` |
| No-op Cargo debug build | **`0.568 s`** | `cargo build --locked` on unchanged tree | |
| Comment-only Cargo debug build | **`3.787 s`** | Comment appended to `src/app.rs` | Triggered recompile; revert = `2.133 s` |
| Incremental Cargo debug build (code line) | **`1.535 s`** | Added `let quote = inspiring.quote(); console.line(quote);` in `src/console/inspire.rs` | Revert = `1.585 s` |
| Cold Cargo release build (native) | **`249.331 s`** | `rm -rf target && cargo build --release --locked` | Unstripped binary `62,301,960 B` |
| Native test suite (compile + run, PostgreSQL `55432`) | **`71.211 s`** | `cargo test --locked` | `2 passed / 0 failed / 0 ignored` |
| Native test suite (warm test-only rerun) | **`0.478 s`** | `cargo test --locked` | `2 passed / 0 failed / 0 ignored` |
| Docker cold build | **`181.11 s`** | `docker build --no-cache -t p0a-skeleton:0.4.0 .` | Exit `0`; `p0a-skeleton:0.4.0` |
| Docker cached build | **`21.15 s`** | `docker build -t p0a-skeleton:0.4.0 .` after 1-line edit in `src/console/inspire.rs` | **−88.3%** vs `181.11 s`; see BuildKit cache proof below |
| Docker clean revert rebuild | **`3.03 s`** | Revert edit, rebuild | Every step `CACHED` |
| Final runtime image size | **`202,749,624 B` = `193.36 MiB`** | `docker image inspect p0a-skeleton:0.4.0` (image id `6a85fd6667e0`) | `202.75 MB` decimal; `docker images` reports `53.9 MB` content size |

### Cold Docker build stage breakdown

> BuildKit executes independent stages (`frontend`, `planner`/`builder`, and `runtime` apt installation) in parallel, so individual step durations sum above the `181.11 s` wall-clock total.

| Stage | Step | Time |
|---|---|---|
| `frontend` | `3/7 COPY manifests` | `0.5 s` |
| `frontend` | `npm ci` | `10.2 s` |
| `frontend` | `npm run build` | `2.8 s` |
| `planner` | `1/4 COPY Cargo.*` | `0.4 s` |
| `planner` | `cargo chef prepare` | `0.9 s` |
| `builder` | `2/9 cargo chef cook --release --locked` | `165.0 s` |
| `builder` | `cargo build --release --locked` | `5.7 s` |
| `builder` | `ldd` + `strip` | `0.7 s` |
| `runtime` | `apt-get install curl ca-certificates` | `12.2 s` |
| `runtime` | `useradd 10001` | `1.1 s` |
| `runtime` | `mkdir`/`chown` storage | `0.6 s` |
| `runtime` | export/naming | `2.0 s` |

### Cached-build BuildKit proof

- `#33 [frontend 6/7] RUN npm ci CACHED`
- `#34 [frontend 7/7] RUN npm run build CACHED`
- `#18/#32 [builder 2/9] RUN cargo chef cook --release --locked ... CACHED`
- `#24 cargo build --release --locked`: `11.2 s`
- `#25 ldd+strip`: `2.7 s`

### Image contents (`du -sb` inside image)

| Component | Size |
|---|---|
| Stripped binary `/usr/local/bin/laravel-rust-skeleton` | `43,051,248 B` (`41.06 MiB`) |
| `/app/public/build` | `394,193 B` |
| `/app/resources/views` | `583 B` |
| Remainder | `debian:trixie-slim` base + `ca-certificates` + `curl` |

### Reproduction commands

```bash
# Native Cargo builds
cd prototypes/skeleton
rm -rf target && time cargo build --locked        # cold debug
time cargo build --locked                         # no-op
rm -rf target && time cargo build --release --locked  # cold release

# Native tests against PostgreSQL on 127.0.0.1:55432
export DB_CONNECTION=postgres \
       DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/laravel \
       APP_KEY="base64:$(openssl rand -base64 32)"
time cargo test --locked                          # compile + run
time cargo test --locked                          # warm test-only rerun

# Docker builds (from prototypes/skeleton)
time docker build --no-cache -t p0a-skeleton:0.4.0 .
time docker build -t p0a-skeleton:0.4.0 .
docker image inspect p0a-skeleton:0.4.0 --format '{{.Id}} {{.Size}}'

# Compose config validation
docker compose -f prototypes/skeleton/compose.yaml --profile workers config -q
```

## 7. Upstream `laravel/rust-framework` 0.4.0 Status & OpenTelemetry Ergonomics

### Release check (verified `2026-12-19T19:33Z`)

- `laravel/rust-framework/releases/latest` → **HTTP 404** (repository publishes tags only, no GitHub Releases).
- `laravel/rust/releases/latest` → **`v0.4.0`**, published `2026-12-16T16:15:08Z`.
- `CHANGELOG.md` on `0.x`: `[Unreleased] (compare/v0.4.0...0.x)` followed by `[v0.4.0] - 2026-12-16` — **no `v0.4.1` exists**.
- `0.x` `[Unreleased]` already contains a **breaking signature change** for unique-job dispatch (returns `Option<JobId>` / `Vec<Option<JobId>>` / `Option<ChainDispatched>`), reinforcing the exact `=0.4.0` pin.

### `v0.4.0` highlights relevant to Phase 0/1

- Nested service providers (`#976`) — directly relevant to module registration in our architecture.
- Auth events (`#411`), request guards (`#548`, `#656`), dynamic OAuth client (`#1205`), Reverb middleware (`#1163`).
- Postgres `timestamps_tz` / `soft_deletes_tz` (`#980`).
- CLI `event:list` (`#582`) and `--isolated` (`#1123`).
- Precognition (`#1127`), unique jobs (`#1124`), lowercase ULID breaking change (`#988`).

### Open upstream PRs — full verification (`2026-12-19T19:33Z`)

All four PRs target base `0.x` and **all currently report `mergeable: false` / `mergeable_state: dirty`**.

| PR | Title | State | Author | Diff | Files / Commits / Comments / Reviews / Labels | Created → Updated | Summary & notes |
|---|---|---|---|---|---|---|---|
| [#1267](https://github.com/laravel/rust-framework/pull/1267) | Add API resources, client queries, and OpenAPI documentation | Open, non-draft, not merged | `taylorotwell` | `+5578 / -56` | `57` files / `5` commits / `0` comments / `0` reviews / labels `—` | `2026-12-16T20:13:25Z` → `2026-12-17T21:36:49Z` | `#[laravel::resource]` / `#[laravel::endpoint]`, `ApiQuery<..>`, `Paginator`, Mintlify publishing, `docs/api.md` |
| [#1142](https://github.com/laravel/rust-framework/pull/1142) | Add MCP servers | Open, non-draft, not merged | `pushpak1300` | `+7851 / -1` | `43` files / `2` commits / `1` comment / `0` reviews / `enhancement` | `2026-12-13T08:52:48Z` → `2026-12-15T17:39:49Z` | `mcp` Cargo feature, `rmcp`-based port of `laravel/mcp`, `McpServiceProvider`, `mcp:*` commands; supersedes `#320`/`#321`/`#322`; sole comment: "Interesting" |
| [#631](https://github.com/laravel/rust-framework/pull/631) | Initial implementation of Wayfinder | Open, non-draft, not merged | `ryangjchandler` | `+4295 / -142` | `66` files / `22` commits / `3` comments / `0` reviews / `enhancement` | `2026-12-03T01:03:12Z` → `2026-12-18T11:35:10Z` | `wayfinder` feature generating TS routes + types + `#[wayfinder(shared)]`; feedback asks for per-route return-type and request-body typing |
| [#309](https://github.com/laravel/rust-framework/pull/309) | [Prototype] JSON translations | Open, **draft**, not merged | `taylorotwell` | `+1019 / -70` | `25` files / `1` commit / `8` comments / `0` reviews / `enhancement` | `2026-11-25T21:59:32Z` → `2026-12-18T11:34:49Z` | JSON-only translations keyed by English text, `lang::get!`, `set_locale`, `__("...")`; open objection on missing pluralization (WentTheFox argues for ICU MessageFormat + CLDR categories before authoring translations) |

**Planning implication:** treat all four as **unshipped**. Phase 1/2 must not depend on them; re-check upstream before implementing API/OpenAPI, MCP, Wayfinder or translation modules.

### `opentelemetry` feature ergonomics at `v0.4.0`

- **Feature flag:** single flag `opentelemetry` on `laravel-rust` (no `otel`, `metrics`, or `logs` feature). Crates pulled: `opentelemetry 0.33.1`, `opentelemetry_sdk 0.33.1`, `opentelemetry-otlp 0.33.1` (with `http-proto` + `reqwest-blocking-client`), `opentelemetry-proto` / `opentelemetry-http` / `opentelemetry-semantic-conventions 0.33.1`, `tracing-opentelemetry 0.34.0`, `tracing-subscriber 0.3`.
- **Non-persisted compile check:** `cargo check --features laravel-rust/opentelemetry` → **exit `0`**, `0` warnings / `0` errors, **`25.782 s`** first check (`0.16 s` cached rerun); `--locked` also exit `0`; `Cargo.toml` and `Cargo.lock` sha256 unchanged.
- **Automatic initialization:** `Application::init_logging()` (`laravel-rust-0.4.0/src/foundation/logging.rs`) calls `super::opentelemetry::exporter(self.config())` whenever `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` or `OTEL_EXPORTER_OTLP_ENDPOINT` (with `/v1/traces` appended) is set. Disabled via `OTEL_SDK_DISABLED=true` or `OTEL_TRACES_EXPORTER=none` (the skeleton's `src/testing.rs` sets `OTEL_SDK_DISABLED=true` for tests; `.env.example` ships commented Sentry OTLP endpoint/header examples).
- **Environment variables:**
  - `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` / `OTEL_EXPORTER_OTLP_ENDPOINT`
  - `OTEL_EXPORTER_OTLP_HEADERS` / `OTEL_EXPORTER_OTLP_TRACES_HEADERS` (per-key merge, percent-decoded — a literal `%` must be written `%25`)
  - `OTEL_SERVICE_NAME` (falls back to `OTEL_RESOURCE_ATTRIBUTES[service.name]`, then `APP_NAME`)
  - `OTEL_RESOURCE_ATTRIBUTES`
  - `OTEL_TRACES_SAMPLER` (`always_on|always_off|traceidratio|parentbased_always_on|parentbased_always_off|parentbased_traceidratio`) + `OTEL_TRACES_SAMPLER_ARG`
- **Transport & lifecycle:** **traces-only**, HTTP/protobuf over `reqwest-blocking-client` (no gRPC/tonic). A custom `SdkTracerProvider` set via `logging.tracer_provider(...)` must match `opentelemetry_sdk 0.33` and is constructed before Tokio starts — gRPC providers panic at init. Batch export flushes every `5 s`; final export ≤ `5 s` on shutdown via `LogGuard::drop`.
- **Correlation & propagation:** `X-Request-Id` preserved/generated plus `laravel::http::RequestId` extractor; `laravel::context::add` attaches to logs/errors but is **not** guaranteed as OTel span attributes and is invisible to custom layers — use `tracing::instrument(skip_all, fields(tenant.id = ...))` for reliable span attributes. W3C `traceparent`/`tracestate` propagate across HTTP/jobs/scheduler (`task::spawn` inherits; `tokio::spawn` does not). Ingress trust toggled via `continue_incoming_traces(false)`.

#### OpenTelemetry gotchas

| Gotcha | Detail |
|---|---|
| Reverb has zero spans | `docs/websockets.md` has 0 mentions of OpenTelemetry; broadcasting is uninstrumented |
| Spans below `DEBUG` are dropped | `trace_span!` output is not exported (export floor is `DEBUG`) |
| Field allowlist | `EXPORTED_FIELDS` allowlists 34 fields (`foundation/opentelemetry.rs:135`); SQLx dependency lines are excluded |
| Redaction | Query literals become `?`; URL query values become `REDACTED` |
| Invalid sampler | Crashes startup |
| Global subscriber in tests | Forces `tests/opentelemetry.rs` into an isolated test binary (`required-features = ["opentelemetry"]`) |

## 8. Pitfalls & Phase 1 Recommendations

1. **Dockerfile cache optimization & Phase 1 hardening (`prototypes/skeleton/Dockerfile`, `prototypes/skeleton/compose.yaml`).**
   - Run `npm ci` **before** `COPY resources public` (currently lines 12–13 precede `npm ci` at line 15, so any frontend edit busts the `npm ci` layer).
   - Copy `resources/views` and `public` directly from the build context to `runtime` instead of from `builder`, and stop copying `resources`/`public` into `builder` (lines 47–48) — static, view and frontend edits then never invalidate `cargo chef cook` or `cargo build --release --locked`.
   - Pin `Dockerfile` base images (`node:24-slim`, `lukemathwalker/cargo-chef:latest-rust-1-slim-trixie`, `debian:trixie-slim`) by `@sha256` digest for reproducible builds.
   - Replace the local-only `compose.yaml` default `APP_KEY` zero-byte fallback and `POSTGRES_PASSWORD: postgres` with mandatory environment checks (e.g., `${APP_KEY:?APP_KEY must be set}`) before non-local reuse.
2. **Separate liveness vs readiness.** Keep `/up` as liveness (or wrap it in a lightweight route) and add `/ready` checking the PostgreSQL pool and critical dependencies for orchestration probes; `/up` is kernel-level and does not touch the DB (`src/app.rs:22`).
3. **Frontend swap in the generator.** Official `laravel/rust` v0.4.0 ships React 19 + `@inertiajs/react` + `vite_react_refresh()`; Phase 1 must replace it with Vue/Inertia (`@inertiajs/vue3`), keeping the `frontend` Vite stage pattern (and the cache fix above).
4. **Optional Reverb.** Enable only the optional `"reverb"` Cargo feature when the broadcasting/notifications module is selected; add a profiled `reverb` service requiring `REVERB_APP_ID`/`REVERB_APP_KEY`/`REVERB_APP_SECRET` with `healthcheck: { disable: true }` (or a dedicated TCP check), mirroring `worker`/`scheduler`. Currently `reverb:start` does not exist in the default skeleton.
5. **Observability plan.** Pair `laravel-rust`'s `opentelemetry` feature (traces-only, HTTP/protobuf) with a separate metrics/OTLP-logs pipeline; add explicit `tracing::instrument(skip_all, fields(tenant.id = ...))` middleware for tenant span attributes (do not rely on `laravel::context::add` for span fields); add separate instrumentation for Reverb if WebSocket traces matter.
6. **Pinning hygiene.** Keep the exact `=0.4.0` pin with committed `Cargo.lock` until `laravel-rust` stabilizes pre-1.0 (`0.x` `[Unreleased]` already breaks unique-job dispatch signatures). Do not depend on `0.x` or the open PRs `#1267` / `#1142` / `#631` / `#309` (all unmerged and currently `dirty`).

### Residual P0-A gaps (tracked, not blockers)

- No live `reverb:start` run and no end-to-end queued job dispatch were exercised (see [§5](#5-process-entrypoints-verification-matrix)); both should be covered by a Phase 1 integration test once the relevant modules are selected.
- Cold Docker build is dominated by `cargo chef cook --release --locked` at `165.0 s`; CI should cache the Docker layer/BuildKit cache rather than rebuilding cold.
