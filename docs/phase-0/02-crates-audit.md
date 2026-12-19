# Phase 0 — Crates Audit: `laravel-rust` ecosystem

Status: decision-grade audit (P0-B synthesis of Waves 1A, 2A–2D, 3A) | 2026-12-19
Branch: `phase0/crates-audit` | Harness: `prototypes/crates-audit` (crate `crates-audit 0.1.0`)
See [PRODUCT.md](../../PRODUCT.md), [ARCHITECTURE.md](../../ARCHITECTURE.md) and [ROADMAP.md](../../ROADMAP.md) for scope.
Every claim below is either reproduced by the compile matrix in `prototypes/crates-audit/` or cites a file and line
in a locally unpacked crates.io source tree (`~/.cargo/registry/src/index.crates.io-*/`). Citations use the form
`<crate>-<version>/<path>:<lines>`. No line number, symbol or test count appears here unless it was read directly.

---

## 1. Executive Summary & Pinned Baseline

### 1.1 Pinned baseline

| Item | Pinned value |
| --- | --- |
| Framework crate | `laravel-rust = "=0.4.0"` (`prototypes/crates-audit/Cargo.toml:61`) |
| Edition | `2024` (harness and all ten target crates) |
| MSRV | `rust-version = "1.99"` (verified in all ten `Cargo.toml` files) |
| Local toolchain used for verification | `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)` |
| Snapshot date | 2026-12-19 |
| Branch | `phase0/crates-audit` |
| Lockfile | `prototypes/crates-audit/Cargo.lock` (committed; all matrix runs use `--locked`) |
| Reproducer | `prototypes/crates-audit/scripts/run-matrix.sh` → logs in `target/matrix-logs/` |

### 1.2 Headline findings

1. **All ten target crates exist, are non-yanked, and unify on one `laravel-rust 0.4.0` graph.** No duplicate
   `laravel-rust` or `laravel-rust-*` version appears in the resolved graph (`cargo tree -i laravel-rust` under
   `--features combined-postgres`; `Cargo.lock` contains exactly one `laravel-rust` entry). 16/16 matrix
   cells pass `cargo check` and `cargo test` (including `baseline-pg-ses`, `tests/magic_link.rs` 5/5, and
   `tests/mail_drivers.rs` 5/5).
2. **Hard `i64` UUIDv7 blockers in three crates.** `laravel-passkey 0.5.0` (`Passkey.id`/`user_id: i64`),
   `laravel-sanctum 0.4.1` (`PersonalAccessToken.id`/`tokenable_id: i64`) and `laravel-cashier 0.6.0`
   (`Subscription.id`, `SubscriptionItem.id`/`subscription_id: i64`) cannot carry the unified `Account` UUIDv7
   schema without replacing their models. Neither is fixable by configuration.
3. **CRITICAL — `laravel-cashier 0.6.0` webhook verification fails open.** When `STRIPE_WEBHOOK_SECRET` is unset or
   empty the signature check is skipped entirely (`laravel-cashier-0.6.0/src/webhook.rs:145-154`), and the handler
   has **zero `evt_*` idempotency** (`webhook.rs:234-289`), so an unauthenticated POST matching an existing billable
   `stripe_id` can mutate subscription state and redelivery re-applies it.
4. **`laravel-rust-fortify 0.4.0` cannot coexist with `laravel-fortify 0.7.0`.** Both publish
   `[lib] name = "laravel_fortify"` (`laravel-fortify-0.7.0/Cargo.toml:57-59`,
   `laravel-rust-fortify-0.4.0/Cargo.toml:51-53`) — rustc `E0464` — and both ship the migration
   `2014_10_12_200000_add_two_factor_columns_to_users_table.rs` altering `users`, which aborts application
   startup on the duplicate-name guard (`laravel-rust-database-0.4.0/src/db/migrations.rs:120-132`).
5. **No native SMTP/STARTTLS mail driver in `laravel-rust 0.4.0`.** Drivers are `resend`, `ses` (feature-gated),
   `log`, `failover` and `custom` only (`laravel-rust-core-0.4.0/src/config/mail.rs:125-138`); SMTP absence is
   documented upstream (`laravel-rust-0.4.0/docs/mail.md:34`). Self-hosted SMTP requires a custom `Transport`.
6. **`spatie-laravel-permission 0.1.7` does support UUIDv7** through custom `RoleModel`/`PermissionModel`
   implementations keyed by `PermissionKey` (`src/models.rs:18-53`) — but the bundled models are `i64`-only and the
   `Subject.team_id` field is caller-asserted rather than verified (`registrar.rs:86-96`).
7. **`spatie-laravel-query-builder 0.1.3` has zero SQL injection surface** — request strings never reach column
   identifiers or SQL text; the residual risk is denial of service via unbounded `IN`/`sort`/`include`/`per_page`
   (`request.rs:227-243`, `builder.rs:258-281`).

### 1.3 Verdict tally (details in §8)

| Verdict | Count | Crates |
| --- | ---: | --- |
| **Adopt** | 1 | `spatie-laravel-package-tools 0.1.10` |
| **Wrap** | 6 | `laravel-fortify 0.7.0`, `spatie-laravel-permission 0.1.7`, `spatie-laravel-activitylog 0.2.6`, `spatie-laravel-query-builder 0.1.3`, `laravel-mcp 0.5.0`, Transactional Auth Mail |
| **Build-in-House** | 5 | `laravel-passkey 0.5.0`, `laravel-rust-fortify 0.4.0` (superseded, do not adopt), `laravel-cashier 0.6.0`, `laravel-sanctum 0.4.1`, Magic Links |

Wave 3A's `baseline-pg-ses` matrix cell, `prototypes/crates-audit/tests/magic_link.rs` (5/5 passed) and
`prototypes/crates-audit/tests/mail_drivers.rs` (5/5 passed) are reconciled in §2.1, §5.6 and §6 below.

---

## 2. Compile & Feature Compatibility Matrix

### 2.1 Matrix results (verified — logs in `prototypes/crates-audit/target/matrix-logs/`)

Command per cell: `cargo check --locked --no-default-features --features <features>` then
`cargo test --locked --no-default-features --features <features>`.

| Cell | Features | `cargo check` | `cargo test` | Tests passed | Notes |
| --- | --- | ---: | ---: | ---: | --- |
| `baseline-pg` | `pg` | 0 | 0 | 12/0/0 | framework-only baseline (+ `magic_link` + `mail_drivers`) |
| `baseline-pg-ses` | `pg,ses` | 0 | 0 | 12/0/0 | framework baseline with `laravel-rust/ses` mail transport |
| `baseline-sqlite` | `sqlite` | 0 | 0 | 12/0/0 | framework-only baseline (+ `magic_link` + `mail_drivers`) |
| `laravel-fortify-pg` | `pg,fortify` | 0 | 0 | 15/0/0 | |
| `laravel-passkey-pg` | `pg,passkey` | 0 | 0 | 15/0/0 | |
| `laravel-rust-fortify-pg` | `pg,rust-fortify` | 0 | 0 | 15/0/0 | PG provided by `laravel-rust/database-postgres`, not by the crate |
| `laravel-rust-fortify-sqlite` | `sqlite,rust-fortify` | 0 | 0 | 15/0/0 | exercises the crate's declared `sqlite` feature |
| `spatie-laravel-permission-pg` | `pg,permission` | 0 | 0 | 15/0/0 | |
| `spatie-laravel-activitylog-pg` | `pg,activitylog` | 0 | 0 | 14/0/0 | |
| `spatie-laravel-package-tools-pg` | `pg,package-tools` | 0 | 0 | 15/0/0 | |
| `spatie-laravel-package-tools-sqlite` | `sqlite,package-tools` | 0 | 0 | 15/0/0 | |
| `spatie-laravel-query-builder-pg` | `pg,query-builder` | 0 | 0 | 15/0/0 | |
| `laravel-cashier-pg` | `pg,cashier` | 0 | 0 | 15/0/0 | default `intl` retained |
| `laravel-sanctum-pg` | `pg,sanctum` | 0 | 0 | 14/0/0 | |
| `laravel-mcp-pg` | `pg,mcp` | 0 | 0 | 15/0/0 | crate pulls no DB feature |
| `combined-postgres` | `combined-postgres` (all ten) | 0 | 0 | 41/0/0 | both Fortify crates linked via Cargo rename |

**Result: 16/16 cells return exit 0 for both `cargo check` and `cargo test`; zero cells failed; no
`incompatible/<crate>/` negative-proof project is needed** (`run-matrix.sh` still scans that directory if one is
added). Test suites executed in each cell:

| Suite | Tests | Status |
| --- | --- | --- |
| `prototypes/crates-audit/src/lib.rs` + `tests/smoke.rs` | feature-gated (2–31 per cell) | pass (0 failed) |
| `prototypes/crates-audit/tests/magic_link.rs` | 5 behavioral tests (`5 passed; 0 failed; 0 ignored`) | pass |
| `prototypes/crates-audit/tests/mail_drivers.rs` | 5 driver/extensibility tests (`5 passed; 0 failed; 0 ignored`) | pass |

### 2.2 Crate catalog (published features, dependency requirement, lib name)

| Crate | Published features | `laravel-rust` requirement | `[lib] name` |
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

### 2.3 `laravel_fortify` lib-name collision (`E0464`)

`laravel-fortify 0.7.0` and `laravel-rust-fortify 0.4.0` both publish `[lib] name = "laravel_fortify"`
(`laravel-fortify-0.7.0/Cargo.toml:57-59`, `laravel-rust-fortify-0.4.0/Cargo.toml:51-53`). Linking both without
aliasing fails dependency resolution with `E0464 multiple candidates for rmeta dependency laravel_fortify`.
The harness works around it purely to prove graph compatibility:

```toml
rust-fortify = { package = "laravel-rust-fortify", version = "=0.4.0", optional = true, default-features = false }
```

That rename is a **harness-only compile device**, not a recommendation: co-installing both crates in a product is
rejected on migration grounds as well (§3.2), so the decision in §8 is to adopt at most one of them.

### 2.4 `laravel-rust-fortify 0.4.0` Postgres gap is manifest-only

`Cargo.toml:46-49` exposes exactly `inertia`, `passkeys` and `sqlite`; there is no `postgres`/`mysql` feature and no
SQLite-specific SQL or runtime driver check in `src/`. The `pg,rust-fortify` cell therefore enables
`laravel-rust/database-postgres` at the harness level and compiles and tests clean (15/0/0: 5 baseline/crate + 5 magic-link + 5 mail-driver tests). The declared `sqlite`
feature only forwards `laravel-rust/database-sqlite`. Practical consequence: the crate is not *Postgres-blocked*,
it is *Postgres-untested by its author* — a supply-chain signal, not a technical barrier.

### 2.5 Single `laravel-rust` graph, duplicated transitives

`cargo tree --features combined-postgres -i laravel-rust` reports exactly one `laravel-rust v0.4.0` unifying all ten
crates; `Cargo.lock` contains one `laravel-rust` entry. Cryptographic transitive generations, however, are
duplicated because the ecosystem is mid-migration from the RustCrypto `digest 0.10` family to `0.11`:

| Crate | Versions present in `Cargo.lock` |
| --- | --- |
| `base64` | 0.21.7, 0.23.1 |
| `digest` | 0.10.7, 0.11.3 |
| `hmac` | 0.12.1, 0.13.0 |
| `sha1` | 0.10.7, 0.11.0 |
| `sha2` | 0.10.9, 0.11.3 |
| `getrandom` | 0.2.17, 0.3.4, 0.4.4 |
| `qrcode` | 0.14.1, 0.15.0 |
| `const-oid` | 0.9.6, 0.10.3 |
| `block-buffer` | 0.10.4, 0.12.3 |
| `cpufeatures` | 0.2.17, 0.3.2 |
| `crypto-common` | 0.1.7, 0.2.2 |

The older generation is pulled by `laravel-rust-fortify 0.4.0` (`hmac 0.12`, `sha1 0.10`, `sha2 0.10`,
`getrandom 0.3.4`, `qrcode 0.14`). Dropping that crate from the product graph removes most of the duplication
(§8), leaving `base64 0.21.7` (from `webauthn-rs-core`/`webauthn-rs-proto` under `laravel-passkey 0.5.0`) and
`getrandom 0.2.17` (from `ring 0.17.14` / `rustls-webpki 0.103.17`, inactive in the default Linux graph).
(`laravel-sanctum 0.4.1` pulls neither `base64` nor `getrandom`.)
Consequence for auditors: two copies of the same primitive generation exist in one binary, so an advisory against
`digest 0.10` cannot be dismissed as "only one path".

### 2.6 Reproduction

```sh
prototypes/crates-audit/scripts/run-matrix.sh
# → per-cell cargo check/test, markdown table on stdout; 16 cells,
#   logs at prototypes/crates-audit/target/matrix-logs/<cell>.{check,test}.log,
#   script exits 0 when all matrix cells pass, or 1 if any cell fails unexpectedly (`incompatible/*` stays informational).
```

---

## 3. Cross-Crate Migration Ownership, Table Collisions & UUIDv7 Audit

### 3.1 Consolidated migration / table matrix

"Registration" describes who decides to run the migration: **auto** = the package's service provider registers it
when the provider is installed; **opt-out** = auto but a package API removes it; **app-owned** = the application
must call the package's migration function from its own migration file; **none** = the package ships no schema.

| Crate | Migration file / fn | Registration | Tables / operation | Key columns & types | PK / FK / indexes | Postgres caveats | UUIDv7 `Account` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `laravel-fortify 0.7.0` | `database/migrations/2014_10_12_200000_add_two_factor_columns_to_users_table.rs` (`migrate(tx)`) | **auto** (`provider.rs:494-496`), **opt-out** `Fortify::ignore_migrations()` (`provider.rs:451-458`) | **ALTER** `users` | `two_factor_secret` TEXT, `two_factor_recovery_codes` TEXT, `two_factor_confirmed_at` TIMESTAMP | none added | `.after("password")` is silently omitted on PG (`compile.rs:697-703`) | ✅ compatible — no key assumptions, `users.id` untouched |
| `laravel-passkey 0.5.0` | `database/migrations/2024_01_01_000000_create_passkeys_table.rs:3-16` | **auto**, **opt-out** `ignore_migrations()` (`provider.rs:79-89,134-139`) | **CREATE** `passkeys` | `id` bigserial, `user_id` bigint FK, `name` string, `credential_id` string unique, `credential` json, `last_used_at` timestamp null, timestamps | PK `id`; FK `user_id`→`users(id)` ON DELETE CASCADE; index `user_id` | `credential` is `json`, not `jsonb` (`compile.rs:804`); `timestamps()` = `timestamp without time zone` | ❌ **BLOCKER** — `id`/`user_id` are `i64` |
| `laravel-rust-fortify 0.4.0` | `database/migrations/2014_10_12_200000_add_two_factor_columns_to_users_table.rs:3-11` — **same filename as `laravel-fortify`** | **auto** when `registers_migrations && enabled(TwoFactorAuthentication)` (`fortify.rs:737-739`), **opt-out** `ignore_migrations()` (`:429-431`) | **ALTER** `users` | same three 2FA columns | none added | no `postgres` feature; `sqlite` only (§2.4); column types render via the shared blueprint | ✅ for 2FA columns (no integer assumption in migration or `FortifyUser`); passkeys path delegates to `laravel-rust-passkeys 0.4.0` — **not locally unpacked** (README claims UUID/ULID) |
| `spatie-laravel-permission 0.1.7` | `src/schema.rs:5-7` `migrate()` / `migrate_for::<R>()`; included by the app's `laravel::db::migrations!` | **app-owned / opt-in** — provider registers none (`provider.rs:13-46`) | **CREATE** `permissions`, `roles`, `role_has_permissions`, `model_has_roles`, `model_has_permissions` (`schema.rs:30,39,54,83`) | keys from `PermissionKey` (`i64`/`Uuid`/`Ulid`/`String`), `name`, `guard_name`, `model_type`, optional `team_id` | PK (`permission_id`,`role_id`) on `role_has_permissions`; PKs on pivots include `team_id`+`model_id`+`model_type` when teams on; FKs CASCADE | `role_has_permissions.role_id` FK is **not indexed** (`schema.rs:65`); `timestamps()` = `timestamp without time zone`; migration reads runtime `PERMISSION_TEAMS` (`schema.rs:9-16`) | ✅ **supported via custom `RoleModel`/`PermissionModel`**; bundled models `i64`-only |
| `spatie-laravel-activitylog 0.2.6` | `database/migrations/2026_11_30_000000_create_activity_log.rs:4-20` | **auto** (`provider.rs:33`), **opt-out** `.without_migrations()` (`provider.rs:19`, `package.rs:95-103`) | **CREATE** `activity_log` | `id` bigserial, `log_name` string null, `description` text, `subject_type`/`subject_id`/`causer_type`/`causer_id` string(255) null, `event` string null, `attribute_changes` json, `properties` json, timestamps | PK `id` (incrementing `i64`); indexes on `log_name`, (`subject_type`,`subject_id`), (`causer_type`,`causer_id`), `created_at` | `json` not `jsonb` (`:14-15`, `compile.rs:804`); nullable `timestamp without time zone` vs non-`Option` model fields (`activity.rs:146-148`) | ⚠️ partially — polymorphic `subject_id`/`causer_id` `varchar(255)` accept UUIDv7 (`activity.rs:7-8,111-120`); **PK cannot be UUIDv7** (`activity.rs:126`, `logger.rs:18,57`) |
| `spatie-laravel-package-tools 0.1.10` | — | **none** | none | — | — | — | ✅ n/a |
| `spatie-laravel-query-builder 0.1.3` | — | **none** | none | — | — | — | ✅ n/a |
| `laravel-cashier 0.6.0` | `2019_05_03_000001_create_customer_columns.rs:5`, `…000002_create_subscriptions_table.rs:5`, `…000003_create_subscription_items_table.rs:5`, `2025_06_06_000004_add_meter_id_to_subscription_items_table.rs`, `…000005_add_meter_event_name_to_subscription_items_table.rs` | **auto** (`provider.rs:172-174`), **opt-out** via config (`config.rs:106-109`) | **ALTER** `users`; **CREATE** `subscriptions`, `subscription_items`; **ALTER** `subscription_items` ×2 | `stripe_id`, `pm_type`, `pm_last_four`, `trial_ends_at` on `users`; price id strings and integer `quantity` columns (`000002:11-12`, `000003:10-11`; no money-amount columns); meter id/event columns | PK/FK `i64` throughout | `.after()` is MySQL-only, ignored on PG (`000004:6`, `000005:6`, `blueprint.rs:969-970`) | ❌ **BLOCKER** — `Subscription.id`, `SubscriptionItem.id`, `subscription_id` are `i64` |
| `laravel-sanctum 0.4.1` | `database/migrations/2019_12_14_000001_create_personal_access_tokens_table.rs:6-7` | **auto** (`provider.rs:126-128`), **opt-out** (`:106-109`) | **CREATE** `personal_access_tokens` | `id` bigserial, `tokenable_type` string + `tokenable_id` bigint (`table.morphs`), `name` text, `token` string(64) unique, `abilities` text null, `last_used_at`/`expires_at` timestamp null, timestamps | PK `id`; unique `token`; index `(tokenable_type, tokenable_id)` (`blueprint.rs:473-477`); index `expires_at`; no FK (deliberate morph) | morphs render as `bigint` for the id (`blueprint.rs:109,398,444-445`) | ❌ **BLOCKER** — `tokenable_id` and `id` are `i64` |
| `laravel-mcp 0.5.0` | — | **none** (`README.md:30`) | none | — | — | — | ✅ n/a |

### 3.2 Migration-name collision (startup abort)

`laravel-fortify 0.7.0` and `laravel-rust-fortify 0.4.0` both ship
`database/migrations/2014_10_12_200000_add_two_factor_columns_to_users_table.rs`. The framework's migration
registry rejects duplicate names at startup — `validate()` collects duplicates and returns
`migrations are registered more than once: …`
(`laravel-rust-database-0.4.0/src/db/migrations.rs:120-132`, contract stated at `:50`). Both migrations `ALTER
users`, so even if names were resolved the two would apply the same three columns twice. The lib rename in §2.3
fixes only compilation; the runtime collision is unavoidable. A second, latent collision exists between
`laravel-fortify 0.7.0` (which integrates `laravel-passkey 0.5.0`) and `laravel-rust-fortify 0.4.0`'s `passkeys`
backend: two passkey crates would both want the `passkeys` table.

### 3.3 Inconsistent registration policy

| Policy | Crates |
| --- | --- |
| **Auto-registered, opt-out** | `laravel-fortify`, `laravel-passkey`, `laravel-rust-fortify`, `spatie-laravel-activitylog`, `laravel-cashier`, `laravel-sanctum` |
| **App-owned, opt-in** | `spatie-laravel-permission` (`migrate()` / `migrate_for::<R>()`) |
| **No schema at all** | `spatie-laravel-package-tools`, `spatie-laravel-query-builder`, `laravel-mcp` |

Consequence for the generator: "install module → run migrations" cannot be a single uniform step. Auto-registered
packages migrate as soon as their provider is compiled in, which collides with the product requirement that
installing a module be additive and that disabling it not delete data. The generator must therefore pin the
opt-out call for every auto-registering package it adopts, and emit the app-owned `permission` + `activity_log`
migrations into `database/migrations/` as source-owned files.

Additional trap: `Fortify::ignore_migrations()` suppresses Fortify's own 2FA migration but **does not propagate to
`laravel-passkey`** (`laravel-fortify-0.7.0/src/passkeys.rs:38-49`), so disabling Fortify migrations silently keeps
creating `passkeys`.

### 3.4 `users` table coupling

Three packages `ALTER users` — `laravel-fortify 0.7.0` (2FA columns), `laravel-rust-fortify 0.4.0` (same columns),
`laravel-cashier 0.6.0` (Stripe customer columns) — and `laravel-passkey 0.5.0` FKs to `users(id)` from
`passkeys.user_id`. All four therefore assume a conventional `users` table as the identity table. The unified
`Account` schema required by ARCHITECTURE.md §4 must either keep that table name and key type, or every adopted
package needs its own model/migration override. This is the strongest argument for the §8 split: keep packages
whose users-coupling is column-additive (Fortify, Cashier-lite) and replace the ones whose coupling reaches key
types and FKs (passkey, sanctum, cashier subscriptions).

### 3.5 Tables NOT created by any auth crate

- `sessions` — no auth crate creates it; the session store is the framework's own concern.
- `password_reset_tokens` — reset tokens are **not** persisted in a table; they live in the configured cache
  (`laravel-rust-0.4.0/src/auth/passwords.rs:295-298`). Email verification similarly uses stateless signed URLs
  (`laravel-rust-0.4.0/src/auth/verification.rs:83-85`).

So a "Laravel-shaped" schema expectation (reset-token table, session table) does not hold here; operational
implications: password reset correctness depends on cache durability (`memory` cache = resets lost on restart,
`laravel-rust-core-0.4.0/src/config/cache.rs:17,25`), and session validity depends on the session driver.

### 3.6 PHP schema divergence (activity log)

The Rust port's DDL is not byte-compatible with the PHP package's published stub: Rust uses `varchar(255)`
polymorphic columns plus **NOT NULL** `json`, where the PHP stub uses `bigint` `nullableMorphs` and **nullable**
`json` (`spatie-laravel-activitylog-0.2.6/tests/php_schema.rs:17-21`). An application migrating from PHP Laravel
(and any downstream BI/query tool written against the PHP schema) must expect type and nullability drift. Because
the polymorphic columns are `varchar(255)`, UUIDv7 subject/causer ids fit; because they are *not* `bigint`, the
PHP-compatible-int assumption is what breaks, in the safe direction.

---

## 4. Per-Crate Deep Security, Postgres & License Audit

Severity tags: **CRITICAL** (exploitable without preconditions), **HIGH** (reachable defect with real impact),
**MEDIUM** (defence-in-depth or requires a second mistake), **LOW** (hardening / footgun).
ASVS references name OWASP ASVS **5.0.0 chapters only** — numeric clause IDs are deliberately omitted because they
could not be verified offline (`laravel-rust` and these crates were audited from local sources, not against a live
ASVS document).

### 4.1 `laravel-fortify 0.7.0`

**Metadata & license.** MIT (`LICENSE.md:1-3`, `Copyright (c) Taylor Otwell` & `Copyright (c) Rivervo`), `edition = "2024"`,
`rust-version = "1.99"`, `[lib] name = "laravel_fortify"` (`Cargo.toml:57-59`), features `mysql`/`postgres`/`sqlite`.
Postgres path is exercised by the matrix (check=0, test=0, 15/0/0).

**Crypto & dependency surface.** `totp-rs 6.0.0`, `subtle 2` (constant-time compare), `md-5 0.11` (replay-cache key),
`qrcode 0.15`, and it integrates `laravel-passkey 0.5.0`.

**Schema.** `ALTER users` adding `two_factor_secret` TEXT, `two_factor_recovery_codes` TEXT,
`two_factor_confirmed_at` TIMESTAMP. The `after password` placement clause is **silently dropped on PostgreSQL**
(`compile.rs:697-703`) — cosmetic drift from a PHP schema, not a correctness bug. Registration is auto
(`provider.rs:494-496`) with opt-out `ignore_migrations()` (`:451-458`); see §3.3 for the non-propagation trap.

**ASVS *Session Management* — OK.** Sessions are regenerated on login (`actions.rs:138-140`), registration
(`http/mod.rs:617-620`), successful 2FA (`http/mod.rs:697-699`) and password update (`http/mod.rs:358-360`). A
password reset rotates `remember_token` (`actions.rs:436-437`) and, notably, does **not** call
`destroy_other_sessions`: effective invalidation still happens because the guard fingerprints the password hash
(`laravel-rust-http-0.4.0/src/auth/guard.rs:1136-1142`), so existing rows persist until expiry but stop authenticating. That is acceptable, but it
means "sign out everywhere" is not a real operation with this crate — the admin must plan a separate session-purge
path.

**ASVS *Validation & Business Logic*, CSRF — OK.** CSRF enforcement comes from the `web` middleware group
(`provider.rs:512`) with no exemptions. The read-only `.well-known/passkey-endpoints` route
(`provider.rs:716-735`) is a GET and does not mutate state.

**ASVS *Cryptography* — MEDIUM (TOTP/recovery secrets encrypted, not hashed).** `two_factor_secret` and
`two_factor_recovery_codes` are APP_KEY-encrypted (`fortify.rs:82-104`, `two_factor.rs:78-117`). Encryption is the
correct choice (TOTP verification needs the plaintext), but there is no key-rotation/versioning story: a lost
`APP_KEY` permanently locks every TOTP user out, and there is no re-encryption path. Constant-time comparison is
used for codes (`two_factor.rs:234`, `http/mod.rs:740-753`).

**ASVS *Authentication* — MEDIUM (replay cache omits the user identity).** The replay guard key is
`{md5(code)}.{counter}` (`two_factor.rs:264-290`) — no user id in the key. Two users whose 30-second windows and
codes coincide (rare but possible with a 6-digit code and a shared time step) cause a **false rejection** for the
second user. Fail-closed, so it is availability, not integrity. Aggravating factor: the cache defaults to `memory`
(`laravel-rust-core-0.4.0/src/config/cache.rs:17,25`), so in a multi-process deployment the replay cache is
per-process and the guard is inconsistent across workers.

**ASVS *Authentication* — MEDIUM (secret entropy).** Default TOTP secret is 16 Base32 characters ≈ **80 bits**
(`features.rs:81-89`, `two_factor.rs:240-254`). Recovery codes: 8 codes, each 10 + 10 CSPRNG characters
(`two_factor.rs:163-179`).

**ASVS *Validation & Business Logic* — HIGH (recovery-code single-use race).** Consumption is a read-modify-write
via `String::replace` with **no transaction and no row lock** (`two_factor.rs:96-117`, `http/mod.rs:667-702`): two
concurrent requests can spend the same recovery code. Fix by taking a `SELECT … FOR UPDATE` (or a conditional
`UPDATE … WHERE consumed_at IS NULL`) inside a transaction.

**ASVS *Authentication* — HIGH (account enumeration on forgot/reset).** Distinct errors `INVALID_USER` vs
`INVALID_TOKEN` are returned (`http/mod.rs:293-294,414-438`, `http/responses.rs:38-39`), letting an attacker
enumerate registered emails through the password-reset form.

**ASVS *Access Control* / throttling — MEDIUM.** Built-in login limiter (`config.rs:106-108`), 2FA at 5/min
(`routes.rs:93,260-269`), email verification at 6/min (`routes.rs:331-343`). But the passkey routes are
**overwritten with `None`** (`passkeys.rs:62-66,84`; `config.rs:104-116`), and password reset, password update,
registration, confirm and passkey destroy are unthrottled (`routes.rs:150-177`, `passkeys.rs:128-133`).

**Conditions to adopt** (§8): disable `Feature::Passkeys` while using this crate (because the passkey crate is a
UUIDv7 blocker and would double-install passkey schema), configure all limiters including passkey routes, return
generic reset responses, raise `secret_length >= 26`, make the replay key per-user, put recovery-code consumption in
a transaction, and set `CACHE_STORE=database|redis`.

### 4.2 `laravel-passkey 0.5.0`

**Metadata & license.** MIT (`LICENSE.md:1-3`, `Copyright (c) Taylor Otwell` & `Copyright (c) Rivervo`), `edition = "2024"`, `rust-version = "1.99"`,
features `mysql`/`postgres`/`sqlite`. Matrix: check=0, test=0, 15/0/0 on PG.

**Crypto & dependency surface.** `webauthn-rs-core 0.6.3`, `hmac 0.13`, `sha2 0.11`, `base64 0.23`,
`serde_cbor_2 0.13` — this is the current-generation RustCrypto stack.

**Schema.** `2024_01_01_000000_create_passkeys_table.rs:3-16`: `id` bigserial, `user_id` bigint FK→`users(id)` ON
DELETE CASCADE with an index, `name`, `credential_id` unique, `credential` **`json` not `jsonb`**
(`compile.rs:804`), `last_used_at`, timestamps. Opt-out `ignore_migrations()` (`provider.rs:79-89,134-139`).

**UUIDv7 — BLOCKER.** `Passkey { id: i64, user_id: i64 }` (`src/passkey.rs:13-24`) and the user trait bound is
`TryFrom<i64> + TryInto<i64>` (`src/user.rs:31`). With UUIDv7 accounts the crate cannot represent the owner at all;
this is not a flag or an override, it is the model shape.

**ASVS *Authentication* — OK, strong.** RP ID and origins are static from `APP_URL`/`PASSKEYS_*`
(`config.rs:73-79,94-113`), so `Host`/`X-Forwarded-Host` spoofing cannot redirect the ceremony. Built via
`new_unsafe_experts_only` (`src/webauthn.rs:120-137`), which means **HTTPS enforcement depends on operator
configuration** — the app must not expose the passkey routes over plain HTTP. Origin/RP-ID hashes are verified
inside `webauthn-rs-core` (`core.rs:484-494,532-539`). Challenge is 32 random bytes (`constants.rs:2`), 60-second
timeout (`config.rs:121-127`), and single-use consumption via `session.pull` (`http.rs:160,213`).

**ASVS *Cryptography* — OK.** Signature counter regression is rejected (`core.rs:1184-1204`) inside a
`lock_for_update` transaction (`actions.rs:204-209,236-241`), so cloned authenticators are detected. User
verification is `Required`, credentials are resident/discoverable, and existing credentials are excluded from
re-registration (`actions.rs:63-66,143-166`). Ownership plus a user-handle HMAC binding is enforced
(`actions.rs:212-229`, `user.rs:55-90`), duplicate credential ids are rejected (`actions.rs:103-109`) and deletion
checks ownership (`http.rs:190-206`).

**ASVS *Session Management* / CSRF — OK.** Session regenerated on login (`http.rs:54-77`), CSRF via the `web` group
(`provider.rs:156-158`). Rate limits are standalone and cover all routes **except `destroy`**
(`provider.rs:142-158,185-220`).

**Verdict driver.** Technically the best-engineered WebAuthn path available, and unusable as-is under UUIDv7. §8
proposes a thin project-owned wrapper over `webauthn-rs-core 0.6.3` (~250–350 LoC) reusing exactly these controls
(static config, single-use challenge, counter regression check, resident key + UV required).

### 4.3 `laravel-rust-fortify 0.4.0`

**Metadata & license.** MIT (`LICENSE:3`, `Copyright (c) 2026 Reusser Design`), `edition = "2024"`,
`rust-version = "1.99"`, `[lib] name = "laravel_fortify"` (`Cargo.toml:51-53`), features `inertia`, `passkeys`
(`dep:laravel-passkeys 0.4`), `sqlite` only — the Postgres gap is manifest-only (§2.4).

**Crypto & dependency surface (older generation).** `hmac 0.12`, `sha1 0.10`, `sha2 0.10`, `getrandom 0.3`,
`qrcode 0.14`, `subtle 2`. It is the sole reason the graph carries two `digest`/`hmac`/`sha*`/`qrcode` generations
(§2.5).

**Schema.** Same migration filename and same three columns as §4.1 (`…add_two_factor_columns_to_users_table.rs:3-11`),
auto-registered when `registers_migrations && enabled(TwoFactorAuthentication)` (`fortify.rs:737-739`), opt-out
`ignore_migrations()` (`:429-431`). Collision analysis: §3.2.

**ASVS *Authentication* / interoperability — GOOD (framework delegation).** Login, 2FA and password update delegate
to the framework's `Auth` (`handlers.rs:388-395,504-549`), which destroys other sessions and clears the reset token
(`:396-400`) — strictly stronger session hygiene than §4.1. Password reset uses the framework `Passwords` flow,
avoiding enumeration (`handlers.rs:151-165,201-213`).

**ASVS *Cryptography* — MEDIUM.** TOTP secrets encrypted at rest (`two_factor.rs:37-41,93-105`), constant-time
compare (`totp.rs:131`, `two_factor.rs:215-225`). Replay key is `SHA256("{secret}|{code}")` with TTL
`(2*window+1)*30s` (`totp.rs:120-144`), which **does** bind identity — better than §4.1 — but inherits the `memory`
cache default. Secret is 16 Base32 chars ≈ 80 bits (`totp.rs:99-108`).

**ASVS *Validation & Business Logic* — HIGH (recovery-code race).** Same read-modify-write without transaction or
lock (`handlers.rs:535-537`, `two_factor.rs:240-261`).

**ASVS *Access Control* / throttling.** Login 5/min (`fortify.rs:291`, `pipeline.rs:101-115`), 2FA 5/min
(`handlers.rs:520-529`), verification 6/min (`routes.rs:91-121`), passkeys 10/min (`fortify.rs:304`); password
reset, password update and confirm are unthrottled (`routes.rs:167-194`, `handlers.rs:450-472`). CSRF via the `web`
group (`routes.rs:741-743`).

**UUIDv7.** The 2FA migration and `FortifyUser` make no integer assumption, so this crate is UUIDv7-tolerant for
its own schema. Its `passkeys` feature depends on `laravel-rust-passkeys 0.4.0`, which was **not unpacked locally**
— its UUID/ULID support is README-claimed and unverified (see §8 *Not Verified*).

**Verdict driver.** Superseded by `laravel-fortify 0.7.0` on every axis except session handling, and it cannot
coexist with it. §8: do not adopt.

### 4.4 `spatie-laravel-permission 0.1.7`

**Metadata & license.** MIT (`LICENSE.md`, Spatie bvba, `Cargo.toml:47`), `edition = "2024"`,
`rust-version = "1.99"`, `laravel-rust >=0.3.0,<1.0` (`:85`), `unsafe_code = "forbid"`, optional `redis` (`:54`).
17 tests. Dev/docs surface is SQLite-only (`:50-51,100-101`) — Postgres is compile-verified but not upstream-tested.

**ASVS *Injection* — OK.** No raw SQL; queries go through `laravel::db`, and `insert_or_ignore` compiles to
`ON CONFLICT DO NOTHING` on PG (`user.rs:551`, `compile.rs:1387`), so the crate is PG-portable.

**UUIDv7 — SUPPORTED (the important finding).** Authorization keys are generic over `PermissionKey` for
`i64`/`Uuid`/`Ulid`/`String` (`src/models.rs:18-53`), and the pattern is demonstrated in
`tests/custom_models.rs:33,72-73,241-248`. Caveats: the bundled `Permission`, `Role`, `TeamRole` models are
`i64`-only (`models.rs:145,166,215,254`); `PermissionTo`/`HasRoles` default to `Role` and therefore to `i64`
(`authorization.rs:14,30-32,58-68`, `has_roles.rs:5`). The application must define its own models, enable
`uuid/v7` itself and **assign the primary key explicitly** (`laravel-rust-core-0.4.0/Cargo.toml:226-232`).

**Migration ownership.** App-owned (§3.3): the app calls `migrate()` or `migrate_for::<R>()` from its own migration
file (`src/schema.rs:5-7`); the provider registers nothing (`provider.rs:13-46`).

**ASVS *Access Control* — HIGH (global roles leak across teams).** Team scoping is applied on all user paths
(`user.rs:28-40`, `registrar.rs:116-132`), but roles with `team_id IS NULL` are treated as valid in **every** team
(`registrar.rs:144-149`). A global role granted for one context therefore grants the same permission everywhere —
the exact isolation failure ARCHITECTURE.md §4 forbids.

**ASVS *Access Control* — HIGH (`Subject.team_id` is caller-asserted).** The authorization subject carries a
`team_id` supplied by application code and **not verified** against membership (`registrar.rs:86-96`,
`models.rs:346-391`). Any code path that constructs a `Subject` with a team the user does not belong to gets that
team's permissions.

**ASVS *Access Control* — HIGH (wildcard prefix implication).** `wildcard.rs:29-41`: granting `posts` implies
`posts.edit`, `*` matches any single segment, matching is case-sensitive. Broad grants silently widen; there is no
"exact-only" mode.

**Caching — OK (fail-closed, listing-only).** Cache key `spatie.permission.names` (`config.rs:112`) is a global
**name listing only** and is never consulted for an authorization decision (`registrar.rs:312`); it is refreshed in
`db::after_commit` (`:334,348-357`), so no stale-grant window. Authorization is fail-closed
(`user.rs:381-397`, `middleware.rs:34,73-76,96-110`, `authorization.rs:65-67`).

**ASVS *Validation & Business Logic* — MEDIUM.**
- `migrate()` reads the runtime `PERMISSION_TEAMS` config (`schema.rs:9-16`, `config.rs:128`): the same source tree
  produces different schemas in different environments, and a config flip after migration yields a schema/policy
  mismatch.
- TOCTOU in `find_or_create_permission` and in duplicate global-role creation (`registrar.rs:172-207`) — concurrent
  requests can duplicate rows because there is no unique constraint on the global-role path.
- `role_has_permissions.role_id` FK has no index (`schema.rs:65`) — role→permission lookups scan.
- ~4 queries per `can()` call (`user.rs:112-146,370-378`) — a hot-path N+1 in list views.
- `timestamps()` renders `timestamp without time zone`.

**Conditions to adopt** (§8): custom UUIDv7 `RoleModel`/`PermissionModel`, forbid global roles (require `team_id`
on every grant), verify `Subject` membership in application code before constructing it, adopt a strict wildcard
policy (or none), serialize permission sync, add the missing index, and freeze `PERMISSION_TEAMS=true` before the
first migration.

### 4.5 `spatie-laravel-activitylog 0.2.6`

**Metadata & license.** MIT (`LICENSE.md`, Spatie bvba, `Cargo.toml:33`), `edition = "2024"`,
`rust-version = "1.99"`, `laravel-rust >=0.3.0,<1.0` (`:76`), `unsafe_code = "forbid"`. 23 tests; dev/docs surface
SQLite-only (`:36-37,102-103`).

**Schema & registration.** Table `activity_log`
(`database/migrations/2026_11_30_000000_create_activity_log.rs:4-20`), auto-registered (`provider.rs:33`), opt-out
`.without_migrations()` (`provider.rs:19`, `package.rs:95-103`). `id` is `bigserial` so the **PK cannot be UUIDv7**
(`activity.rs:126`, `logger.rs:18,57`); the polymorphic `subject_id`/`causer_id` are `varchar(255)` and therefore
**UUIDv7-compatible** (`activity.rs:7-8,111-120`); `attribute_changes`/`properties` are `json`, **not `jsonb`**
(`:14-15`, `compile.rs:804`); timestamps are nullable `timestamp without time zone` while the model fields are not
`Option` (`activity.rs:146-148`) — a schema/model nullability mismatch.

**ASVS *Logging & Error Handling* — HIGH (PII over-collection).** Default `log_attributes` is empty
(`log_options.rs:50`), but:
- `log_all()` / `"*"` expands `META.columns` directly, **bypassing `#[serde(skip)]`** (`model.rs:32-49`,
  `log_options.rs:86-88`), and `default_except_attributes` also defaults to empty (`config.rs:22,37`) — so the
  opt-out lists are empty by default and a single `log_all()` persists hashed passwords, tokens, TOTP secrets and
  every other model column into `attribute_changes`.
- `:subject.x` / `:causer.x` / `:properties.x` placeholders bake plaintext values into the persisted `description`
  (`logger.rs:517-566,390-414`), defeating column-level redaction.

**ASVS *Logging & Error Handling* — HIGH (hooks silently unreachable).** The logger binding is transient
(`provider.rs:37-40`) and each event injects a fresh instance (`:58-84`), so `before_logging` / `default_causer`
hooks configured on the provider never reach provider-registered observers (`logger.rs:157-166`). Operators who
"configured" redaction or causer defaults are not actually running them — a silent-failure pattern.

**Tenancy.** No tenant/account column exists (`activity.rs:280-360`); the only extension point is
`ActivityDraft.extra` (`:195-245`). Multi-tenant audit therefore requires either a schema extension (and an opt-out
of the shipped migration) or a parallel table.

**ASVS *Logging & Error Handling* — MEDIUM.** No immutability/append-only guarantee (`logger.rs:38-46`,
`activity.rs:123-149`); deletion is hard `DELETE` only (`clean_after_days=365`, `config.rs:18,35`, `cleanup.rs:20-23`)
with no pseudonymisation — irreconcilable with LGPD erasure requests as shipped. The buffer is off by default
(`config.rs:6-9`, `provider.rs:28,42-48`), and when enabled on a transient logger it can drop entries **silently**
(`logger.rs:63-68,230-291`). `limit`/`offset` are unbounded (`activity.rs:320-329,345-347`) — an admin list view can
be coerced into a full table scan.

**Conditions to adopt** (§8): `.without_migrations()` plus a project-owned migration using `jsonb`, `account_id` and
`timestamps_tz()`; redaction restricted to `ActivityModel` attributes only (never `log_all()`); buffer left off
until loss is characterised; query clamps. Escalate to **Build-in-House** in Phase 2 where UUIDv7 PKs,
tamper-evident chaining or LGPD pseudonymisation become requirements.

### 4.6 `spatie-laravel-package-tools 0.1.10`

**Metadata & license.** MIT (`LICENSE.md`) — but note the copyright holder is **Freek Van der Herten**, not
"Spatie bvba" as in the other three Spatie ports (`Cargo.toml:41`). For licence attribution in generated projects
this difference matters: attribute the individual, not the company.

**Dependencies.** `edition = "2024"`, `rust-version = "1.99"`, `laravel-rust >=0.3.0,<1.0` with default features
**off** and no `database` feature (`:63-66`); optional `database`/`sqlite` (`:45-53`). 9 tests.

**What it is.** A thin `Package<P>` wrapper implementing `ServiceProvider` (`package.rs:145-174`): typed config
sections, register/boot hooks, an `InstallCommand` (`install.rs:12-48`), and a `migrations!` macro that embeds
migration files — which requires the **caller's** `build.rs` to emit `rerun-if-changed` (`package.rs:85-88`) or
changes to embedded migrations are not picked up. Error context preserves the downcastable source error
(`:166-173`).

**Risk profile.** No tables, no global state, no unsafe; a distinct `P` marker type is required per package
(`:23-28`) so two packages cannot alias. Complements `laravel-rust 0.4.0` nested provider composition. Nothing found
in the *Authentication*, *Cryptography*, *Session Management* or *Access Control* chapters — it moves no data.

**Verdict: Adopt** (the only unconditional adopt in this audit).

### 4.7 `spatie-laravel-query-builder 0.1.3`

**Metadata & license.** MIT (`LICENSE.md`, Spatie bvba, `Cargo.toml:34`), `edition = "2024"`,
`rust-version = "1.99"`, `laravel-rust >=0.3.0,<1.0` (`:72`), no features. 24 tests including `proptest`; dev/docs
surface SQLite-only (`:37-38,90-91`).

**Surface.** Zero tables, zero SQL of its own — it wraps `laravel::db::Builder` (`src/lib.rs:16`).

**ASVS *Injection* — ZERO SQL INJECTION FOUND (verified).**
- Request strings never reach identifiers: `AllowedFilter`/`AllowedSort` internal names are set in code
  (`filter.rs:69-133`, `sort.rs:50-88`).
- The framework always quotes identifiers and binds values as placeholders (`expr.rs:14-16`, `compile.rs:26`).
- `FilterOperator::Dynamic` is a closed enum of six operators with bound values (`src/filter/operator.rs:32-34,48-76`,
  `tests/filter_values.rs:195-218`).
- `LIKE` patterns escape `%` and `_` (`column.rs:445-450`).
- Sparse `fields` selections are always validated against the allowlist (`builder.rs:157,179-183,264-274`).
- `disable_invalid_*_query_exception` still ignores unknown names rather than passing them through
  (`builder.rs:161-167,208-213,289-291`).

**Footgun (documented, not a bug).** `From<&str> for AllowedSort` sets `name == internal` (`sort.rs:103-107`), so a
developer who builds an `AllowedSort` from a request string reintroduces injection by hand. The API makes the
unsafe construction the *convenient* one.

**ASVS *Validation & Business Logic* — MEDIUM (denial of service).** Unbounded `IN` lists
(`request.rs:227-243`, `filter.rs:224-247`), repeated `sort`/`include`/`fields` parameters
(`builder.rs:134,174-178,187-225`) and no maximum `per_page` (`builder.rs:258-281`) let a client amplify a single
request into an expensive query.

**ASVS *Logging & Error Handling* — LOW.** `Error::NotAllowed` echoes the allowlist names (`error.rs:6-14`), i.e.
it discloses the schema vocabulary to a probing client.

**Conditions to adopt** (§8): clamp `IN` length, `sort`/`include`/`fields` cardinality and `per_page`; redact
`Error::NotAllowed` in production responses; ban request strings in `AllowedSort::field`.

### 4.8 `laravel-cashier 0.6.0`

**Metadata & license.** MIT (`LICENSE.md:1-22`, Taylor Otwell & Rivervo, `Cargo.toml:45`), `edition = "2024"`,
`rust-version = "1.99"`, `laravel-rust = "0.4"` (`:91-94`).

**Dependency weight.** `default = ["intl"]` pulls `icu_experimental 0.7`, `icu_locale_core 2`, `fixed_decimal 0.7`
(`:54-60,73-89`); optional `pdf` pulls `printpdf 0.13` (`:62,96-98`). Features `postgres`/`mysql`/`sqlite`. Using
`--no-default-features` avoids the ICU subtree and omits `printpdf` (default/adopt costs, not mandatory wrap costs).

**Surface.** Auto-registers migrations (`provider.rs:172-174`, opt-out `config.rs:106-109`) and routes
`/stripe/payment/{id}` and `/stripe/webhook` (`provider.rs:180-186`, opt-out `config.rs:100-103`).

**Schema.** `ALTER users` (`2019_05_03_000001_create_customer_columns.rs:5`), `CREATE subscriptions`
(`…000002:5`), `CREATE subscription_items` (`…000003:5`), plus two `subscription_items` alters; `.after()` is
MySQL-only (`000004:6`, `000005:6`, `blueprint.rs:969-970`).

**UUIDv7 — BLOCKER.** The billable FK side is generic (`where_owned_by`/`create_for` use `owner.billable_key()`,
`subscription.rs:254-256,275-298`; `ignore_migrations()` explicitly allows a hand-written UUID FK migration,
`config.rs:105-106`, `billable.rs:280-286`). What blocks UUIDv7 is the persistence/lookup side: `Subscription.id: i64`
(`src/subscription.rs:53`), `SubscriptionItem.id`/`subscription_id: i64` (`src/subscription_item.rs:17,19`),
`insert_get_id` (`subscription.rs:288-292`), `CustomerModel.owner` (`provider.rs:28`), `owner_details(i64)`
(`provider.rs:192`), `find_owner(i64)` (`billable.rs:136`), and `sync::*` (`sync.rs:12,37`).

**ASVS *Authentication* — CRITICAL (fail-open webhook verification; impact critical, precondition: matching `stripe_id`).** If `STRIPE_WEBHOOK_SECRET` is unset or empty
the signature check is **skipped completely** (`src/webhook.rs:145-154`, `config.rs:29-32`) and the payload is processed. State mutation requires a payload `customer` matching an existing billable `stripe_id` (`webhook.rs:303,372,478,491,530,560`). A
misconfigured deployment accepts forged webhooks that can grant entitlements. This is the single most dangerous
finding in the audit.

**ASVS *Cryptography* — what the webhook verifier does right.** Raw body bytes are used (`:143,147,156`);
verification is constant-time via `Hmac::<Sha256>::verify_slice` (`:203-207`); multiple `v1=` signatures are
supported for secret rotation (`:183,199-208`); default tolerance is 300 s (`config.rs:35`). So the primitive is
correct — only the fail-open gate is wrong.

**ASVS *Validation & Business Logic* — LOW.** `tolerance <= 0` disables the timestamp check entirely (`:215`), and
a duplicate `t=` header silently overwrites the first (`:182`).

**ASVS *Validation & Business Logic* — HIGH (no idempotency).** Zero `evt_*` deduplication or idempotency
(`webhook.rs:234-289`; the only `evt_` string anywhere in the crate is a test fixture at `webhook.rs:612`, and
`process()` at `:234-264` never looks up an event id): Stripe's at-least-once delivery replays every event,
re-running state mutations each time.

**ASVS *Validation & Business Logic* — HIGH (out-of-order corruption).** `subscription.created` / `.updated` /
`.deleted` are applied as blind last-writer-wins state mutations (`webhook.rs:301-489`), inconsistent with the
reconciliation-aware handling of `customer_updated` and friends (`:490-604`). In normal order `.deleted` keeps the
row (`webhook.rs:476-488`) so a redelivered `.created` sees `exists == true` (`:308-311`); the real out-of-order
corruption is a **stale `subscription.updated` arriving after `.deleted`**, which overwrites `stripe_status` and
clears `ends_at = None` (`webhook.rs:405-435`), plus `.created` inserting an active row if `.deleted` arrived
before any local row existed (`:476-488`).

**HTTP client behaviour.** Pinned `STRIPE_VERSION = "2026-08-26.dahlia"` (`lib.rs:107`, `stripe.rs:184`); default
30 s timeout (`laravel-rust-client-0.4.0/src/http/client/pending.rs:444`); `max_network_retries = 0`
(`stripe.rs:85`, and webhooks are explicitly scoped to 3 in `webhook.rs:127,249`); automatic `Idempotency-Key` is
only set on POST when `max_network_retries > 0` (`stripe.rs:186-192`) — i.e. **a caller-level retry without an
explicit key can duplicate** (Cashier does not retry internally by default).

**ASVS *Access Control* — MEDIUM (public payment page).** `GET /stripe/payment/{id}` is unauthenticated and returns
customer name/email plus the PaymentIntent `client_secret` (`payment_page.rs:37-42,61-64,83-84`) to anyone holding a
forwarded or logged PaymentIntent id (`pi_*` ids are high-entropy, not guessable). The redirect host check is
case-sensitive and strips ports (`:140-146`), so `https://Evil.example` and a port-mapped allowlist entry behave
unexpectedly. `resources/views/payment.html:9,11-12` loads Tailwind v2 and EOL Vue 2.6.10 from `cdn.jsdelivr.net`
— a third-party script dependency on a payment page (removable only via `ignore_routes()`, `config.rs:100-103`).

**ASVS *Cryptography* — MEDIUM (money arithmetic).** Amounts are `i64` minor units (`money.rs:13,22,74,108-115`),
but `line_item.rs:81-82,91-96` rounds/converts `taxable_amount` and `unit_amount_decimal` via **`f64`**, which
reintroduces binary floating point into billing totals. (By contrast, `promotion.rs:116-119` is a display percentage
`percent_off() -> Option<f64>`, not minor-unit arithmetic.)

**Verdict driver.** The webhook verifier is worth copying (fixed to fail closed); the crate as a whole is a
UUIDv7 blocker with fail-open auth, no idempotency and an `icu`/`printpdf`/Vue-2-CDN dependency tail. §8:
Build-in-House.

### 4.9 `laravel-sanctum 0.4.1`

**Metadata & license.** MIT (`LICENSE.md:1-22`, Taylor Otwell & Rivervo, `Cargo.toml:45`), `edition = "2024"`,
`rust-version = "1.99"`, `laravel-rust = "0.4"` (`:66-69`), lean dependencies (`sha2 0.11`, `subtle 2`,
`crc32fast 1`, `hex 0.4`), features `mysql`/`postgres`/`sqlite` with no default.

**Schema.** Auto-registers `personal_access_tokens` (`provider.rs:126-128`, opt-out `:106-109`).

**UUIDv7 — BLOCKER.** The migration uses `table.id()` plus `table.morphs("tokenable")`
(`2019_12_14_000001_create_personal_access_tokens_table.rs:6-7`, `blueprint.rs:109,398,444-445`), and the model is
`PersonalAccessToken { id: i64, tokenable_id: i64 }` (`personal_access_token.rs:18,21,90,114`),
`HasApiTokens: Model<Key = i64>` (`has_api_tokens.rs:30`), `Current.tokenable_id: i64` (`:252`). The bearer parser is
**ASCII-digit only** (`guard.rs:116-122`, `personal_access_token.rs:50`), so a UUID-keyed token could not even be
parsed. Unlike permission/cashier, there is no generic key here at all.

**ASVS *Cryptography* — strong.** Tokens are `laravel::str::random(40)` from `getrandom::fill` (~238 bits,
`has_api_tokens.rs:74`, `laravel-rust-core-0.4.0/src/str/random.rs:33,42,150`); stored as SHA-256
(`personal_access_token.rs:135-137`) and omitted from serialization (`#[serde(skip_serializing)]` `:24`); compared
with `subtle::ConstantTimeEq::ct_eq` (`:57`); abilities fail closed when empty (`:125-131,139-143`); expiration is
enforced (`guard.rs:127-151`); there is a prune command (`console.rs:10-49`).

**ASVS *Access Control* — MEDIUM (session outranks bearer).** The guard resolves the session user before the bearer
token (`guard.rs:184-199`), and a session-authenticated request carries `TransientToken` with `*` abilities
(`abilities.rs:33-36`) — so a request that presents both a cookie and a **scoped** bearer token is authorized at
`*`, silently widening the token's scope.

**ASVS *Access Control* — MEDIUM (default abilities).** `create_token()` defaults to `["*"]`
(`has_api_tokens.rs:64,129`): the convenient call is the maximally privileged one.

**ASVS *Access Control* / resilience — MEDIUM.** `last_used_at` issues an unthrottled SQL `UPDATE` on every
**bearer-authenticated** request (`guard.rs:222-227`, default on in `config.rs:65-66`; session requests return early
at `guard.rs:191-194`) — a write amplification and lock contention vector under load. No rate limiting anywhere in
the crate.

**ASVS *Validation & Business Logic* — LOW (stateful domain matching).** `src/http/stateful.rs:105-149` strips
`"https://"`/`"http://"` with case-sensitive `str::replacen` (`:105-107`), while wildcard `matches_pattern` (`:119,124-149`)
ignores scheme and also matches `/` and `@`, so `*.example.com/*` matches `https://evil.com/x.example.com/`.

**Verdict driver.** Excellent token crypto wrapped around an `i64`-only model. §8: Build-in-House bearer-only
`api_tokens` (~200–350 LoC) reusing the random-40/SHA-256/ct_eq/fail-closed-abilities design, with explicit scopes
and no session precedence.

### 4.10 `laravel-mcp 0.5.0`

**Metadata & license.** MIT (`LICENSE.md:1-22`, Taylor Otwell & Rivervo, `Cargo.toml:46`), `edition = "2024"`,
`rust-version = "1.99"`, `laravel-rust = "0.4"` with **no DB feature** (`:70-72`), no features. Zero migrations,
zero SQL, zero PK coupling (`README.md:30`); no AI SDK dependency.

**Protocol surface.** Five MCP versions — `2026-07-28`, `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05`
(`enums.rs:133-198`). Implements tools, resources, prompts, completions, skills, MCP Apps UI and `ToolSearch`
(`max_tool_calls=10`, `max_output_bytes=65_536` — `config.rs:24-29`, `tool_search.rs:32-33,122,167,434-460`).
`subscriptions/listen` is a **stub** (`src/server/methods.rs:429-446`); there is no server-initiated sampling/elicitation and
no OAuth authorization server (`README.md:272`).

**Transports.** Stateless Streamable HTTP — POST-only, GET/DELETE return 405 (`transport.rs:24-60`,
`middleware.rs:369-376`, `registrar.rs:70-95`) — plus stdio (`transport.rs:90-104`).

**ASVS *Access Control* — HIGH (loopback allowlist bypasses origin policy).** `allowed_origins` defaults to empty,
not `*` (`config.rs:21-22,38-40`, `middleware.rs:65-67`), and a **missing** `Origin` header is allowed so CLI clients work
(`middleware.rs:27-29`; a present-but-empty `Origin` is rejected at `middleware.rs:50-53,84-89`). But `localhost`,
`127.0.0.1` and `[::1]` are allowed **unconditionally for `http`/`https` (`:87`) on any port, in every environment**
(`middleware.rs:61-63`). A browser page on a developer's or a container's loopback (same-host port scanning,
`http://localhost:1234` DNS-rebinding style) can therefore drive the MCP endpoint regardless of `allowed_origins`.

**ASVS *Access Control* — HIGH (no auth by default).** Web routes ship without authentication (`registrar.rs:142`);
the app must attach middleware explicitly (`:32-35`). `Tool::should_register` gates listing and invocation as a
**default-allow per-request visibility hook** (`server/mod.rs:695-699`, `context.rs:147-152`, `methods.rs:457-462`,
`primitives.rs:101-104`, `tool_search.rs:75,224`), not a static registration-time policy.

**ASVS *Validation & Business Logic* — MEDIUM (arguments not validated against schema).** `call_tool` does **not**
validate incoming `arguments` against `tool.schema()` (`src/server/methods.rs:450-468,534-550`). Handlers receive arbitrary
JSON; a tool that trusts its own schema contract is exploitable.

**ASVS *Validation & Business Logic* / resilience — MEDIUM.** No rate limiting anywhere. **LOW.** `AddWwwAuthenticateHeader`
interpolates an unescaped value into the header (`middleware.rs:361,365`). **LOW.** 16 MiB request body cap
(`middleware.rs:157`, `transport.rs:16`) is generous for JSON-RPC.

**Upstream status.** The Rust `laravel-mcp-0.5.0` source contains **no reference to upstream proposal `#1142`** —
this is an independent port of the PHP `laravel/mcp` v1.3.0, not an implementation of the proposal.
ARCHITECTURE.md §7 records `#1142` as still open at the 2026-12-19 snapshot, so upstream shape is unsettled.

**Conditions to adopt** (Phase 2, §8): strict origin middleware (drop the unconditional loopback branch), bearer
auth + rate limits on every MCP route, schema-argument validation before dispatch, per-tool policy checks, and a
smaller body cap. Recheck `#1142` before committing.

---

## 5. Magic-Link Design Validation on `laravel-rust 0.4.0`

PRODUCT.md §3 requires email magic links; no audited crate provides them. The question for Phase 0 is therefore
"can the framework primitives carry the flow safely?" — the answer is **yes, with one custom table**, and the design
below is the reference contract for Phase 1.

### 5.1 Verified signing primitives (locally read)

| Capability | Verified location |
| --- | --- |
| `signed_route`, `temporary_signed_route`, `InvalidSignature` re-exports | `laravel-rust-0.4.0/src/url.rs:28-30` |
| `signed_route` implementation | `laravel-rust-http-0.4.0/src/routing/signed.rs:45` |
| `sign_route` / `sign_path` | `signed.rs:104`, `signed.rs:133` |
| `verify()` | `signed.rs:160` |
| Canonical signed payload (`payload()`) | `signed.rs:213-241` |
| Signing key = raw `APP_KEY` string incl. `base64:` prefix | `signed.rs:236-241` |
| Verification accepts current **and** previous keys; only the current key signs | `signed.rs:243-249` (doc at `:236-238`) |
| `ValidateSignature` / `ValidateSignatureIgnoring` | `laravel-rust-http-0.4.0/src/routing/middleware.rs:26,69`; re-exported at `laravel-rust-0.4.0/src/http/middleware.rs:24` |
| `Request::has_valid_signature` | `laravel-rust-http-0.4.0/src/routing/request.rs:194` |
| HMAC-SHA256, lowercase hex output, constant-time `verify_slice` | `laravel-rust-core-0.4.0/src/crypt/hmac.rs:1-13` |

**Signing semantics actually implemented.**

- The payload is `origin + path + "?" + query`, with the origin lowercased, `:80` stripped for `http://` and `:443`
  for `https://`, and the trailing `/` trimmed (`signed.rs:213-241`).
- Relative signing is not supported; a link is bound to the absolute origin.
- `expires` is a Unix-seconds query parameter that is **always covered by the signature** even when the caller
  configured ignore-lists, so a client cannot extend a link's lifetime (`signed.rs:126-128,175-181`).
- Any number of signature/`expires` values other than exactly one is rejected (`signed.rs:191`).
- Expiry check is `unix_seconds(now) <= expires` (`signed.rs:203-206`), i.e. inclusive.
- `ValidateSignature` answers **403** on failure (`laravel-rust-http-0.4.0/src/routing/middleware.rs:53-60`), with
  the `InvalidSignature` payload distinguishing expired from never-valid; `ValidateSignature::ignore` can whitelist
  extra query parameters but `expires` is always validated.
- Verification iterates `APP_PREVIOUS_KEYS` as well, so links survive key rotation; signing always uses the current
  key (`signed.rs:239-249`).

**Note for the magic-link token hash.** The façade does **not** re-export `crypt::hmac` — `laravel-rust-0.4.0/src/crypt/mod.rs:32-40`
exports `Cipher`/`Encrypter`/`encrypt*`/`decrypt*` and the encrypted-cast helpers only. The project must therefore
depend on `hmac = "0.13"` + `sha2 = "0.11"` directly for the DB token HMAC. That is a deliberate, small dependency
addition — not a workaround.

### 5.2 Host/proxy trust (the part that breaks naive implementations)

Signed URLs bind to the **request origin**, so origin trust is a security boundary, not cosmetics:

| Primitive | Verified location | Rule |
| --- | --- | --- |
| `Request::origin()` | `laravel-rust-http-0.4.0/src/http/request.rs:540`; free fn `origin(headers, uri)` at `:1107` | derived from scheme/host/port of the request |
| `TrustProxies` | `laravel-rust-http-0.4.0/src/http/middleware/proxies.rs:21-27` (`Unset` \| `All` \| `Networks`; default `Unset`) | list explicit proxy ranges; **never** `trust_proxies(["*"])` (which selects `All`) in production |
| `TrustHosts` | `laravel-rust-http-0.4.0/src/http/middleware/hosts.rs:29,52` | no-op in `local`/`testing`; **never** `TrustHosts::only(["*"])` |

With `["*"]` in either list, the caller controls the origin, and the signature binds to the attacker's origin — the
link then verifies for an attacker-chosen host.

### 5.3 Supporting primitives used by the flow

- `Auth::login` regenerates the session id and CSRF token (`laravel-rust-http-0.4.0/src/auth/guard.rs:578-594`).
- `Session::regenerate` / `invalidate` are available directly (`laravel-rust-http-0.4.0/src/session/mod.rs:300,314`).
- Session cookie defaults: `secure`, `http_only` and `same_site` live in
  `laravel-rust-core-0.4.0/src/config/session.rs:61-67` (`HttpOnly` on, `SameSite=Lax`, `Secure` derived from
  `APP_URL`).
- CSRF middleware `PreventRequestForgery` (`laravel-rust-http-0.4.0/src/session/forgery.rs:57,74`).
- Throttling: `Throttle` middleware (`laravel-rust-http-0.4.0/src/http/middleware/throttle.rs:43,59-107`) and the
  `laravel::rate_limit` re-exports (`laravel-rust-0.4.0/src/rate_limit.rs:33`).
- `laravel::str::random` → `getrandom::fill` (`laravel-rust-core-0.4.0/src/str/random.rs:33,42,150`).

### 5.4 Hardened schema (project-owned migration)

UUIDv7 `Account` ids, `jsonb`-free (no JSON columns needed), `timestamptz` semantics, and an HMAC index that is
unique per live token:

```sql
CREATE TABLE magic_link_tokens (
    id           uuid PRIMARY KEY,                      -- UUIDv7, assigned by the app
    account_id   uuid NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    email        text NOT NULL,                         -- normalized: trimmed + lowercased
    token_hash   bytea NOT NULL,                        -- HMAC-SHA256(app_key, random_32_bytes)
    expires_at   timestamptz NOT NULL,                  -- now() + 15 minutes
    used_at      timestamptz,
    requested_ip inet,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX magic_link_tokens_hash_idx      ON magic_link_tokens (token_hash);
CREATE INDEX        magic_link_tokens_account_idx   ON magic_link_tokens (account_id, created_at DESC);
CREATE INDEX        magic_link_tokens_expiry_idx    ON magic_link_tokens (expires_at) WHERE used_at IS NULL;
```

Design notes that matter and are not obvious:

- `token_hash` is HMAC with the app key, not a bare SHA-256, so a DB leak alone does not let an attacker precompute
  candidate tokens for a known 32-byte space (defence in depth on top of 256-bit randomness).
- The **email column is not part of the lookup key**; lookup is by `token_hash` only, so a timing probe cannot
  distinguish "wrong email" from "wrong token".
- The partial index on `expires_at` supports the cleanup job without scanning used rows.

### 5.5 Flow contract

1. **`POST /auth/magic-link`** — CSRF-protected form post.
   - Always returns the same generic response, whether or not the email exists.
   - Performs a **dummy HMAC computation** on the not-found path so the response time matches the found path; this
     closes the same timing gap the framework has in its password-reset send path, where an unknown email returns
     before any work is done (`laravel-rust-0.4.0/src/auth/passwords.rs:195-197`).
   - Invalidates prior unused tokens for the account (`UPDATE … SET used_at = now() WHERE account_id = $1 AND
     used_at IS NULL`) so only the newest link works.
   - Dual rate limit: per-IP and per-email, both via `laravel::rate_limit`.
   - Queues the mail (`PendingQueue`) instead of sending inline, so response time does not depend on the provider.
2. **`GET /auth/magic/{token}`** — renders a **confirmation page and performs zero DB writes.** This is the
   anti-prefetch measure: corporate mail scanners issue GETs against every link, and a GET-that-consumes design would
   burn the token before the human clicked.
3. **`POST /auth/magic/{token}`** — the actual login, requiring: CSRF token, a valid framework signature on the URL
   (`ValidateSignature`), and a single atomic consume:

   ```sql
   UPDATE magic_link_tokens
      SET used_at = now(), updated_at = now()
    WHERE token_hash = $1
      AND used_at IS NULL
      AND expires_at > now()
   RETURNING account_id, email;
   ```

   Zero rows → generic "link is invalid or expired" response. One row → `auth.login(&user)`, which regenerates the
   session and CSRF token.

**Clock-sync nuance.** `expires_at > now()` is evaluated by the **database** clock while URL signature expiry is
evaluated by the **application** clock and the token TTL is computed at issue time. Under skew these disagree; the
practical rule is to size the DB `expires_at` window to be the authoritative one and keep the signed URL's
`expires` at or *after* it (the signature acts as a cheap pre-filter, the DB is the enforcement point). Document the
assumption; alert on app↔DB clock drift.

### 5.6 Reference test suite

`prototypes/crates-audit/tests/magic_link.rs` — **5 passed; 0 failed; 0 ignored** (verified with `cargo test --locked --no-default-features --features pg --test magic_link --test mail_drivers` and across all 16 matrix cells):

1. `valid_signed_url_and_single_use_token_succeeds_once` — `GET` renders confirmation (200) with session CSRF; `POST` with cookies + `_token` redirects to `/dashboard` and consumes the token once.
2. `replay_after_consumption_is_rejected` — repeating the exact same signed `POST` after consumption returns `403`.
3. `tampered_url_or_signature_fails_verification` — mutating path token, `expires=`, `signature=`, or appending `&admin=1` each returns `403` on both `GET` and CSRF-authenticated `POST` without consuming the token.
4. `expired_signed_url_and_expired_token_fail_verification` — advancing clock `app.travel(11.minutes())` returns `403` with the custom `InvalidSignature::Expired` message; an unexpired signed URL whose store record is past `expires_at` also returns `403`.
5. `get_prefetch_does_not_consume_token_and_post_consumes_atomically` — repeated `GET` prefetches return `200` leaving the token live; missing CSRF, wrong `_token`, and `TestRequest::token()` all return `403` (`x-csrf-error: token-mismatch`) leaving the token live; first valid `POST` succeeds once and second returns `403`.

**Scope note.** The test harness matches §5.4 directly: token-only `HMAC-SHA256(APP_KEY, token)` lookup (no email PII in the GET URL or hash), HTML-escaped form attributes, and UUIDv7-formatted `account_id: String`. It backs the atomic consume step with an in-memory `Mutex<Vec<TokenRecord>>` mirroring `CONSUME_TOKEN_SQL` (`UPDATE magic_link_tokens SET used_at = now() WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() RETURNING account_id, email`) and stops at `Redirect::to("/dashboard")` without live Postgres or `Authenticatable` session login wiring.

**Test-authoring trap.** `TestRequest::token()` sets an `Authorization: Bearer` header, **not** a CSRF token
(`laravel-rust-0.4.0/src/testing/request.rs:224-226`). A test that "passes a token" this way will fail `403`
(`x-csrf-error: token-mismatch`) on `PreventRequestForgery` (proven in `prototypes/crates-audit/tests/magic_link.rs:414,424`).

---

## 6. Native Transactional Mail Drivers in `laravel-rust 0.4.0`

The `MailerConfig` enum enumerates every driver the framework can construct
(`laravel-rust-core-0.4.0/src/config/mail.rs:125-138`); `laravel-rust-notifications-0.4.0/src/mail/` contains
`resend.rs`, `ses.rs`, `fake.rs`, `drivers.rs`, `transport.rs`, `pending.rs`, `message.rs`, `email.rs`,
`attachment.rs`, `recipients.rs`, `text.rs`.

| Driver | Status in `0.4.0` | Configuration / behaviour |
| --- | --- | --- |
| `resend` | **present, default build** | HTTP API, `RESEND_API_KEY`, 10 s timeout, sends an `Idempotency-Key` |
| `ses` | **present, gated by feature `ses`** | raw MIME via `aws-sdk-sesv2`, rustls + aws-lc TLS; **no timeout field** and no idempotency key. With the feature off it returns `SesUnavailable` as a 500, so a `failover` chain advances to the next mailer |
| `log` | **present, default mailer** | writes the message to the application log (`transport.rs:144-173`) |
| `failover` | **present** | validates failover chains at startup — rejects cycles, empty lists, undefined mailers and unregistered drivers (`drivers.rs:116-120,134-167`) — and advances to the next mailer at send time on transport failure |
| `custom` | **present** | implement the `Transport` trait and call `Drivers::extend` (`transport.rs:39-46`, `drivers.rs:81-88`, `registrar.rs:343`) |
| `smtp` / STARTTLS | **ABSENT** | explicitly not bundled; add via a custom transport (`laravel-rust-0.4.0/docs/mail.md:34`) |
| `sendmail` | absent | — |
| `array` | absent as a driver | `mail::fake()` / `MailFake` is a test double (`fake.rs:43,53`), not a mailer you configure |
| `mailgun`, `postmark` | absent | use `custom` |
| `roundrobin` | absent | use `failover` for fallback, not for load spreading |
| `mailpit` / `mailhog` | absent | point the `log` mailer at them or write an SMTP transport |

**Queueing.** `PendingQueue` gives an encrypted job with 3 attempts at `+0s` / `+10s` / `+1min`
(`pending.rs:104-124,136,271-283`); the connection is selected by `MAIL_QUEUE_CONNECTION` / `MAIL_QUEUE`.

**Verified test coverage.** `prototypes/crates-audit/tests/mail_drivers.rs` — **5 passed; 0 failed; 0 ignored** (no network calls): `built_in_mailers_are_failover_log_resend_and_ses`, `resend_defaults_and_key_redaction`, `ses_config_builder_defaults`, `custom_transport_registers_lowercased`, and `mail_fake_is_available_for_tests`. The `baseline-pg-ses` cell (`--features pg,ses`) compiles and passes `12/0/0`, proving `laravel-rust/ses` compiles and links cleanly on `laravel-rust 0.4.0` with Postgres (no live AWS transport calls).

**Phase 1 recommendation.** Ship a thin project-owned `AuthMailer` trait over `laravel::mail` with two named
mailers: `auth` (`resend` in production, `ses` where AWS is already in use) and `auth-log` (`log` for local and
tests). Keep it strictly separate from user-preference notification channels — PRODUCT.md §3 makes transactional
auth mail a requirement while external notification channels are optional, and ARCHITECTURE.md §5 requires
transactional auth mail to stay behind a configurable driver abstraction. Add a custom SMTP `Transport`
(~200 LoC over `lettre` or equivalent) **only if** self-hosted SMTP is mandated by a deployment target; PRODUCT.md
does not require it.

---

## 7. Billing Architecture Decision: Stripe via `laravel-cashier 0.6.0` vs Direct Thin Adapter

PRODUCT.md §3 requires **independently selectable Stripe, Polar.sh, AbacatePay and Woovi** adapters that may
coexist, with provider-specific payer/tax metadata (CPF/CNPJ, phone) kept at the billing boundary and entitlements
decoupled from providers. ARCHITECTURE.md §5 requires signature-verified, deduplicated and order-tolerant incoming
webhooks.

| Dimension | `laravel-cashier 0.6.0` | Direct thin Stripe adapter (proposed) |
| --- | --- | --- |
| Multi-provider fit | **Stripe-shaped**: `customer_columns` on `users`, `subscriptions`, `subscription_items`, `stripe_id`, `pm_type`, `pm_last_four` — the internal model becomes Stripe's model, and Polar/AbacatePay/Woovi would need parallel tables or a translation layer | **Provider-neutral by construction**: an internal `billing_customers` / `billing_subscriptions` / `billing_events` schema plus a per-provider adapter that maps into it |
| UUIDv7 + unified `Account` | **Partial / BLOCKER** — billable FK side is generic (`ignore_migrations()` + custom UUID FK works, `billable.rs:280-286`), **but** `Subscription.id`, `SubscriptionItem.id`/`subscription_id`, `insert_get_id`, `CustomerModel.owner`, `owner_details(i64)`, `find_owner(i64)`, and `sync::*` remain hardcoded `i64` (`subscription.rs:53,288-292`, `subscription_item.rs:17,19`, `provider.rs:28,192`, `billable.rs:136`, `sync.rs:12,37`) | Trivially UUIDv7: the adapter never owns the PK type |
| Payer/tax metadata (CPF/CNPJ, phone) | Exposes overridable `Billable::stripe_phone()`, `stripe_address()`, `stripe_metadata()` (`src/billable.rs:300-319`, sent on customer create/sync `:395-413,506-519`) and a Stripe tax-ID API (`:650-690`), but persists none of it locally and models none of the provider-neutral CPF/CNPJ payer fields required by Polar.sh/AbacatePay/Woovi | First-class: `billing_customers.metadata` (jsonb) + typed struct per provider |
| Webhook integrity | **CRITICAL fail-open** when the secret is unset (`webhook.rs:145-154`, precondition: matching `stripe_id`), zero `evt_*` dedup (`:234-289`), blind out-of-order state mutation (`:301-489`) | Fail-closed by default (refuse to start without a secret), `billing_events(provider, event_id)` unique index → natural idempotency, reconciliation by `object.updated` timestamp / provider sequence |
| Entitlements decoupling | Implicit: entitlement code reads `subscriptions` (Stripe state *is* entitlement state) | Explicit: adapter writes verified billing state; a separate `entitlements` projection is the only thing product code reads (ARCHITECTURE.md §4 "distinct controls") |
| Dependency weight | `default = ["intl"]` pulls `icu_experimental 0.7` + `icu_locale_core 2` + `fixed_decimal 0.7`; optional `pdf` pulls `printpdf 0.13`; CDN payment page loads Tailwind v2 + EOL Vue 2.6.10 (`resources/views/payment.html:9,11-12`). Avoidable via `--no-default-features` + `ignore_routes()` (adopt cost, not wrap cost) | `laravel::http::client` + `serde`; no ICU, no PDF engine, no CDN assets |
| Reusable code worth keeping | Webhook HMAC verifier (raw bytes `:143,147,156`, constant-time `verify_slice` `:203-207`, multi-`v1=` rotation `:183,199-208`), form-pair flattening (`stripe.rs:281-314`), path-segment encoding (`:265-276`), ISO 4217 minor-unit table (`money.rs:108-115`), `STRIPE_VERSION` pinning (`lib.rs:107`) | Copy those five patterns **and fix** fail-open + duplicate `t=` (`:182`, `:215`) |
| Maintenance burden | Upstream is pre-1.0 and churning; every `laravel-rust` bump is gated by a crate that lags on UUIDv7 and crypto generations | ~300–500 LoC under project control; the pinned `STRIPE_VERSION` is the only upstream coupling |
| Postgres | compiles (check=0, test=0, 15/0/0), `.after()` is MySQL-only | plain SQL under project control |

### Verdict: **Build-in-House — direct thin typed Stripe adapter**

Implement `~300–500 LoC` over `laravel::http::client`, with these specific borrowings from `laravel-cashier 0.6.0`
and none of its architecture:

1. **Form-pair flattening** for `application/x-www-form-urlencoded` request bodies (`src/stripe.rs:281-314`).
2. **Path-segment percent-encoding** for ids interpolated into Stripe paths (`:265-276`).
3. **ISO 4217 minor-unit table** for amount conversion (`money.rs:108-115`) — integer minor units end to end, no
   `f64` anywhere in money paths (`line_item.rs:81-82,91-96` is the counter-example; `promotion.rs:116-119` is a display percentage).
4. **Pinned API version** `STRIPE_VERSION` (`lib.rs:107`), asserted against the account's configured version at
   startup.
5. **Multi-`v1=` HMAC verification** reimplemented as: raw body bytes → header parse that **rejects** duplicate `t=`
   values → timestamp tolerance (positive, bounded) → constant-time compare over every `v1=` candidate → **refuse
   to operate with an empty secret**.

Provider-agnostic obligations this adapter must satisfy from day one, because they are cheaper now than later:
`billing_events (provider, provider_event_id)` unique → idempotent replay; monotonic state reconciliation so a
stale `subscription.updated` after `.deleted` cannot revert `stripe_status` or clear `ends_at` (and a `.created`
arriving after an unmatched `.deleted` cannot resurrect an active row); entitlements derived from verified rows only;
payer/tax metadata stored as provider-scoped jsonb with typed accessors.

---

## 8. Final Adopt / Wrap / Build-in-House Decision Matrix

| Component | Verdict | License | Postgres | UUIDv7 `Account` | Key conditions / remediations | Target phase |
| --- | --- | --- | --- | --- | --- | --- |
| `laravel-fortify 0.7.0` | **Wrap** (conditional) | MIT | ✅ compiles + tests (15/0/0) | ✅ column-additive only | Disable `Feature::Passkeys`; configure **all** limiters incl. passkey routes; generic reset responses (no `INVALID_USER`); `secret_length >= 26`; per-user TOTP replay key; wrap recovery-code consumption in a transaction/row lock; `CACHE_STORE=database|redis`; **never** co-install with `laravel-rust-fortify`; note the native-auth alternative if overrides grow heavy | Phase 1 |
| `laravel-passkey 0.5.0` | **Build-in-House** | MIT | ✅ | ❌ `i64` hard blocker | Thin `~250–350 LoC` directly over `webauthn-rs-core 0.6.3`, reusing: static RP-ID/origin config, 32-byte single-use challenge, `lock_for_update` counter-regression check, resident/discoverable + UV `Required` | Phase 1 |
| `laravel-rust-fortify 0.4.0` | **Build-in-House (Do Not Adopt / Superseded)** | MIT | ⚠️ manifest-only gap (no `postgres` feature) | ⚠️ 2FA ok; passkeys unverified | `[lib] name = "laravel_fortify"` collision + duplicate migration filename with `laravel-fortify 0.7.0`; older crypto generation (only source of duplicate `hmac`/`sha*`/`qrcode`); `laravel-rust-passkeys 0.4.0` not unpacked locally. Reimplement any wanted behaviour on the framework `Auth` directly | — (rejected) |
| `spatie-laravel-permission 0.1.7` | **Wrap** | MIT | ✅ (compile-only upstream; no PG CI) | ✅ via custom `RoleModel`/`PermissionModel` | Custom UUIDv7 models + explicit PK assignment; **zero global roles** (`team_id IS NULL`); app-verified `Subject` membership; strict wildcard policy (`*` disabled or exact-match only); serialized permission sync (TOCTOU); add index on `role_has_permissions.role_id`; freeze `PERMISSION_TEAMS=true` before migrate; consider caching `can()` results (≈4 queries/call) | Phase 1 |
| `spatie-laravel-activitylog 0.2.6` | **Wrap** (conditional) | MIT | ⚠️ `json` not `jsonb`; nullable timestamps | ⚠️ morphs ok, PK not | `.without_migrations()` + project-owned migration (`jsonb`, `account_id`, `timestamps_tz()`); redact via `ActivityModel` attributes only — **never** `log_all()`; avoid `:subject.x` placeholders in `description`; buffer off; never rely on `before_logging` reaching provider observers; clamp `limit`/`offset`. **Escalate to Build-in-House in Phase 2** for UUIDv7 PK + tamper-evident audit + LGPD pseudonymisation | Phase 2 (admin) |
| `spatie-laravel-package-tools 0.1.10` | **Adopt** | MIT (Freek Van der Herten — attribute the individual) | n/a | n/a | Register `build.rs` `rerun-if-changed` for embedded migrations; one distinct `P` marker per package | Phase 1 |
| `spatie-laravel-query-builder 0.1.3` | **Wrap** | MIT | ✅ | n/a (no schema) | Clamp `IN` length, `sort`/`include`/`fields` cardinality, max `per_page`; redact `Error::NotAllowed`; ban request strings in `AllowedSort::field` | Phase 2 |
| `laravel-cashier 0.6.0` | **Build-in-House** | MIT | ✅ (compile) | ❌ `i64` blocker | Direct thin typed Stripe adapter (§7); reuse only the five verified patterns; fail-closed webhook verification, `evt_*` dedup, order-tolerant reconciliation | Phase 1 (pilot), Phase 2 (3 more providers) |
| `laravel-sanctum 0.4.1` | **Build-in-House** | MIT | ✅ | ❌ `i64` blocker (incl. digit-only bearer parser) | Bearer-only `api_tokens` `~200–350 LoC` reusing `random(40)` + SHA-256 at rest + `ct_eq` + fail-closed abilities; explicit scopes at creation (no `["*"]` default); no session-precedence widening; throttle + batch `last_used_at` writes | Phase 2 |
| `laravel-mcp 0.5.0` | **Wrap** (conditional, Phase 2) | MIT | n/a (no DB) | n/a (no schema) | Strict origin middleware (remove unconditional loopback allow), bearer auth + rate limits on every route, schema-argument validation before dispatch, per-tool policy checks, smaller body cap; recheck upstream `#1142` before committing | Phase 2 |
| **Magic Links** (on `laravel-rust 0.4.0`) | **Build-in-House** | — | ✅ | ✅ by design | §5 flow: `magic_link_tokens` + signed-URL pre-filter + single atomic `UPDATE … RETURNING`; GET confirmation page writes nothing; anti-enumeration + dummy HMAC; dual rate limit | Phase 1 |
| **Transactional Auth Mail** (on `laravel-rust 0.4.0`) | **Wrap** | — | n/a | n/a | `AuthMailer` trait over `laravel::mail`, named mailers `auth` (`resend`/`ses`) and `auth-log` (`log`); queued via `PendingQueue`; custom SMTP `Transport` only if self-hosting mandates SMTP; kept separate from optional notification channels | Phase 1 |

**Net effect on the dependency graph.** Adopting this matrix drops `laravel-cashier`, `laravel-sanctum` and
`laravel-rust-fortify` from the product graph. That removes the `icu_*`/`printpdf` subtree, the entire older
RustCrypto generation (`hmac 0.12`, `sha1 0.10`, `sha2 0.10`, `qrcode 0.14`, `digest 0.10`, `getrandom 0.3.4`), and
the only duplicate-migration and duplicate-lib-name hazards found in this audit. **`laravel-passkey 0.5.0` (along
with `webauthn-rs-core 0.6.3` and `base64 0.21.7`) remains an unconditional transitive dependency of
`laravel-fortify 0.7.0` (`laravel-fortify-0.7.0/Cargo.toml:64-65`)** as long as `laravel-fortify` is wrapped;
disabling `Feature::Passkeys` prevents its routes and migrations from registering at runtime, and removing it from
the Cargo graph altogether requires the native-auth option noted in the `laravel-fortify` row.

### Not Verified / Limitations

- **No upstream PostgreSQL CI** for any of the four Spatie ports; their dev/doc surface is SQLite-only. PG support
  here means "compiles and the matrix tests pass on PG feature flags", not "upstream tested on PG".
- **`laravel-rust-passkeys 0.4.0` was not unpacked locally.** Its UUID/ULID support is README-claimed and appears in
  this report only as unverified context for `laravel-rust-fortify 0.4.0`.
- **No online RustSec advisory check** was performed for the duplicated crypto generations. The duplication itself is
  verified from `Cargo.lock`; whether any specific advisory applies is not.
- **No database was executed.** No migration in this report was applied to a live PostgreSQL instance, and the
  `UPDATE … RETURNING` consume statement in §5 is designed, not run. The matrix proves compilation and package test
  suites, not schema behaviour.
- **OWASP ASVS 5.0.0 numeric clause IDs are omitted deliberately.** Chapters are named, individual control ids are
  not cited, because the standard could not be consulted offline; inventing them would be worse than naming the
  chapter.
- **Line numbers drift across patch releases.** Every citation was read against the exact pinned source in
  `~/.cargo/registry/src/index.crates.io-*/<crate>-<version>/`; a crate patch bump invalidates them and the audit
  must be re-run rather than assumed.
