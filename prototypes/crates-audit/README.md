# Phase 0 crates audit — `laravel-rust` ecosystem compile matrix

Compile/test harness for ten ecosystem crates pinned against `laravel-rust = "=0.4.0"` (`edition = "2024"`).

## Run

```sh
prototypes/crates-audit/scripts/run-matrix.sh
```

The script runs `cargo check --locked --no-default-features --features <features>` and
`cargo test --locked --no-default-features --features <features>` for every cell, logs under
`target/matrix-logs/`, prints a markdown table, and exits 0 when all matrix cells pass (or 1 if
any cell fails unexpectedly; `incompatible/*` negative proofs are scanned without `--locked` and
stay informational). It also runs `cargo check` / `cargo test` inside each `incompatible/<name>/`
Cargo project.

## Feature switches

- Per-crate features: `fortify`, `passkey`, `rust-fortify`, `permission`, `activitylog`,
  `package-tools`, `query-builder`, `cashier`, `sanctum`, `mcp`.
- Database features: `pg` (`laravel-rust/database-postgres` plus each crate's `postgres` feature)
  and `sqlite` (`laravel-rust/database-sqlite` plus each crate's `sqlite` feature).
- `ses`: forwards `laravel-rust/ses`, verifying the `ses` mail transport compiles on
  `laravel-rust = "=0.4.0"` (exercised by the `baseline-pg-ses` cell via `pg,ses`).
- `combined-postgres`: `pg` plus all ten crates in one dependency graph.

## Behavioral test suites

- `tests/magic_link.rs`: hardened magic-link flow on `laravel-rust 0.4.0` — temporary signed
  routes with `ValidateSignature`, `PreventRequestForgery`/`session::csrf_token` on the `web`
  group, keyed HMAC-SHA256 token hashes with constant-time comparison, atomic `Mutex`-backed
  single-use consumption (UUIDv7-formatted `account_id`, token-only HMAC-SHA256, HTML-escaped
  attributes), prefetch safety, tampered GET/POST, wrong/missing CSRF, expiry, and replay rejection
  (5 tests).
- `tests/mail_drivers.rs`: built-in mailer set (`failover`, `log`, `resend`, `ses`), Resend
  defaults and key redaction, SES config builder, custom lowercase driver registration, and
  `mail::fake()` recording — zero network calls (5 tests).

## Findings (pinned versions)

All ten pinned versions exist on crates.io (`yanked = false`, `rust-version = "1.99"`) and resolve
in one graph on `laravel-rust 0.4.0` with no duplicate `laravel-rust` or `laravel-rust-*` versions.

| Crate | Published features | `laravel-rust` requirement | lib name |
| --- | --- | --- | --- |
| `laravel-fortify 0.7.0` | `mysql`, `postgres`, `sqlite` | `0.4` (default-features off, `database`) | `laravel_fortify` |
| `laravel-passkey 0.5.0` | `mysql`, `postgres`, `sqlite` | `0.4` (default-features off, `database`) | `laravel_passkey` |
| `laravel-rust-fortify 0.4.0` | `inertia`, `passkeys`, `sqlite` (no `postgres`/`mysql`) | `0.4` (default-features off, `database`) | `laravel_fortify` |
| `spatie-laravel-permission 0.1.7` | `redis` | `>=0.3.0, <1.0` (renamed dep `laravel`, `database`) | `spatie_permission` |
| `spatie-laravel-activitylog 0.2.6` | none | `>=0.3.0, <1.0` (renamed dep `laravel`, `database`) | `spatie_activitylog` |
| `spatie-laravel-package-tools 0.1.10` | `database`, `default`, `sqlite` | `>=0.3.0, <1.0` (renamed dep `laravel`, no `database` feature) | `spatie_package_tools` |
| `spatie-laravel-query-builder 0.1.3` | none | `>=0.3.0, <1.0` (renamed dep `laravel`, `database`) | `spatie_query_builder` |
| `laravel-cashier 0.6.0` | `default` (`intl`), `intl`, `mysql`, `pdf`, `postgres`, `sqlite` | `0.4` (default-features off, `database`) | `laravel_cashier` |
| `laravel-sanctum 0.4.1` | `mysql`, `postgres`, `sqlite` | `0.4` (default-features off, `database`) | `laravel_sanctum` |
| `laravel-mcp 0.5.0` | none | `0.4` (default-features off) | `laravel_mcp` |

### Integration notes

- **Lib-name collision:** `laravel-fortify 0.7.0` and `laravel-rust-fortify 0.4.0` both publish
  `[lib] name = "laravel_fortify"`. Linking both without aliasing fails Cargo/rustc resolution
  (`E0464 multiple candidates for rmeta dependency laravel_fortify`). This harness aliases
  `laravel-rust-fortify` as `rust-fortify = { package = "laravel-rust-fortify", ... }`, which
  makes `combined-postgres` link both.
- **`laravel-rust-fortify 0.4.0` Postgres gap:** it exposes only `inertia`, `passkeys` and `sqlite`
  features (no `postgres`/`mysql`); its `sqlite` feature only forwards `laravel-rust/database-sqlite`.
  The `pg,rust-fortify` cell enables `laravel-rust/database-postgres` at the harness level and
  compiles/tests anyway; the `sqlite,rust-fortify` cell exercises its declared `sqlite` feature.
- **No incompatible crates:** every target crate unifies on `laravel-rust 0.4.0`, so no
  `incompatible/<crate>/` negative proof is required. `run-matrix.sh` still scans that directory
  if one is added later.
