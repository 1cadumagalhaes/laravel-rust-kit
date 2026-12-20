# Phase 4 — Wave 4.1: `P4-Prod-Readiness` Production Readiness Scorecard

Status: completed (submitted for Captain / independent reviewer acceptance on `feat/p4-prod-readiness`) | Date: 2026-12-20 | Branch: `feat/p4-prod-readiness` | Base: `main` @ `8c2f1eb`

Olorin ledger: Task `task_01a293d3-c1cd-7262-a443-ad72a0b756e1` | Stage `stage_01a293d3-c1cd-7262-a443-ad748e9f9acb` (`P4-Prod-Readiness`) | Claim `claim_01a2940e-9e99-7555-a6ca-38639bdfd623` (generation `2`) | Attempt `att_01a2940e-9e99-7555-a6ca-3862cde1542d`

---

## 1. Executive Summary, Commit Log & Hygiene Compliance

Wave 4.1 `P4-Prod-Readiness` adds an adversarial real PostgreSQL 17 production-readiness test suite (`crates/kit-integration-tests/tests/phase4_security_audit_health.rs` and `crates/kit-integration-tests/tests/phase4_replay_storage.rs`), enables `#![forbid(unsafe_code)]` on `crates/kit-integration-tests`, completes a full supply-chain and unsafe-code audit across all 18 crates under `crates/`, passes both independent cross-family reviews (**`PASS`**, `0` Blockers / `0` Majors), and verifies the complete `kit-integration-tests` suite against ephemeral PostgreSQL 17 (**`14 passed; 0 failed; 0 ignored`**, `clippy -D warnings` exit `0`, `ZERO_FORBIDDEN_DEPS`).

Every out-of-scope production finding discovered during adversarial testing and static auditing (**P4-F1**, **P4-F2**, **P4-F3**) was preserved without silently editing forbidden crates and is documented with exact file/line citations and reproductions in Section 6 (and recorded in Olorin) for Captain's fix-slice decision.

### 1.1 Commit Log (`8c2f1eb..HEAD`)

| Commit | Workstream | Author Model | Summary |
|---|---|---|---|
| `2963e86` | Worker A (Security, RLS, Audit & Health) | `antigravity / gemini-helium` (`high`) | Add `#![forbid(unsafe_code)]` to `crates/kit-integration-tests/src/lib.rs` and add `tests/phase4_security_audit_health.rs` (3 PG 17 tests, +1,920 lines; cherry-picked from `e934024`) |
| `c461dc2` | Worker B2 (Webhooks, Storage & DSAR) | `antigravity / gemini-helium` (`high`) | Add `tests/phase4_replay_storage.rs` covering 4-provider webhook forgery/replay/retry/fail-closed, storage privacy/HMAC/traversal/MIME/size/deletion, and DSAR isolation (2 PG 17 tests, +2,243 lines; cherry-picked from `48e9d06`) |
| *(this commit)* | Scorecard Doc | Coordinator | Add `docs/phase-4/02-production-readiness.md` evidence-backed scorecard & escalated findings |

### 1.2 Strict Closed-Scope & Hygiene Compliance

- **Changed paths (`git diff --name-only 8c2f1eb..HEAD`):** ONLY `crates/kit-integration-tests/src/lib.rs`, `crates/kit-integration-tests/tests/phase4_security_audit_health.rs`, `crates/kit-integration-tests/tests/phase4_replay_storage.rs`, and `docs/phase-4/02-production-readiness.md`.
- **Forbidden paths untouched:** `Cargo.toml`, `Cargo.lock`, `crates/kit-integration-tests/Cargo.toml`, `tools/kit-cli/`, `templates/`, `ROADMAP.md`, `README.md`, `docs/guides/`, `docs/examples/`, and all other `crates/kit-*` crates have `0` modifications.
- **Tracked `.env*` files (`git ls-files '*.env*' '**/.env*'`):** `prototypes/skeleton/.env.example` and `templates/vue-shell/.env.example` only (zero secrets).
- **Docker cleanup:** `LEFTOVER_CONTAINERS=` (all ephemeral `postgres:17-alpine` containers removed).
- **Git push:** Zero `git push` commands executed.
- **Child threads:** All 7 delegated child threads settled via `t3_thread_organize(action: "settle")`.

---

## 2. Production Readiness Scorecard

| Domain | Requirement | Verification Test / Command | Result | Notes / Caveats |
|---|---|---|---|---|
| **Security & Isolation** | Bidirectional cross-tenant RLS across ALL 21 RLS tables under `app_user` | `phase4_security_audit_health::test_p4_sec_01_rls_all_21_tables_pool_interleaving_privileges_csrf_mcp_app_url` | **PASS** | All 21 `ENABLE + FORCE RLS` tables seeded for Tenant A & B; unscoped `0` rows; Tenant A/B bidirectional `0` leaks (incl. `role_has_permissions` via `roles` join); cross-tenant `INSERT` `42501`, `UPDATE`/`DELETE` `0` rows, nested cross-tenant `with_tenant_tx` refused. |
| **Security & Isolation** | Concurrent multi-task connection-pool tenant interleaving stress | `test_p4_sec_01_rls_all_21_tables_pool_interleaving_privileges_csrf_mcp_app_url` | **PASS** | `app_user` pool (`max_connections=4`), `32` concurrent Tokio tasks × `20` iterations (`640` interleaved txs with `yield_now()`), `0` GUC leaks across `projects`, `storage_objects`, `billing_customers`; post-join unscoped query returns `0` rows and `""` GUC. |
| **Security & Isolation** | `app_user` privilege audit & migrations ledger protection | `test_p4_sec_01_rls_all_21_tables_pool_interleaving_privileges_csrf_mcp_app_url` | **PASS** | `rolsuper=false`, `rolbypassrls=false`, `rolinherit=false`; owns `0` public tables; `0` non-DML grants; `SQLSTATE 42501` on `SELECT`/`INSERT`/`UPDATE`/`DELETE` against `public.migrations` (Laravel Rust names the ledger `public.migrations`, not `_migrations`). |
| **Security & Isolation** | CSRF rejection, security headers & `McpOriginMiddleware` outer `403` (zero quota spent) | `test_p4_sec_01_rls_all_21_tables_pool_interleaving_privileges_csrf_mcp_app_url` | **PASS** | Missing/invalid `X-XSRF-TOKEN` -> `403` on `/projects` & `/login`; `/mcp` outside CSRF (`401` missing bearer); baseline security headers present; `5×` disallowed `Origin: https://evil.example` -> `403` (`-32003`) with `0` rows in `api_key_rate_limits`; `2×` allowed -> `200`, `3rd` -> `429`. |
| **Security & Isolation** | Production `APP_URL` loopback rejection | `test_p4_sec_01_rls_all_21_tables_pool_interleaving_privileges_csrf_mcp_app_url` | **PASS** | `APP_ENV=production` rejects `http://localhost`, `https://localhost`, `http://127.0.0.1`, and `http://[::1]` at boot with non-zero exit (`non-localhost URL`). |
| **Webhook Replay & Retry** | Fail-closed rejection (tampered sig, expired ts, missing secret, env mismatch) with `0` DB mutation across ALL 4 providers | `phase4_replay_storage::test_p4_rep_01_webhook_forgery_replay_retry_and_fail_closed_all_4_providers` | **PASS** | Tampered sigs `401` (all 4), expired timestamps `401` (Stripe & Polar; AbacatePay v2 & Woovi have no signed delivery timestamp header), validly signed env mismatch `401` (all 4), missing webhook secrets `500` (all 4); `0` rows persisted. |
| **Webhook Replay & Retry** | Idempotent duplicate replay (`UNIQUE (provider, environment, dedup_key)`) across ALL 4 providers | `test_p4_rep_01_webhook_forgery_replay_retry_and_fail_closed_all_4_providers` | **PASS** | `3×` identical deliveries per provider -> 1st `duplicate=false`, 2nd/3rd `duplicate=true`; `1` row (`status='processed'`, `attempts=1`), `1` mock reconcile call, zero duplicate entitlements/payments. |
| **Webhook Replay & Retry** | Retry transition after simulated transient `503` failure (`failed` -> `processed`) across ALL 4 providers | `test_p4_rep_01_webhook_forgery_replay_retry_and_fail_closed_all_4_providers` | **PASS (with Finding P4-F1)** | Transient `503` -> HTTP `502`, DB `status='failed'`, `attempts=1`, `error IS NOT NULL`, `0` entitlements. Service retry `BillingService::reconcile_webhook_event(event_id)` under `app_user` transitions all 4 cleanly to `status='processed'`, `attempts=2`, `error IS NULL`, entitlements granted (`8` total). **Escalated Gap P4-F1:** HTTP-level provider retry on a `failed` row returns `200 duplicate=true` without re-reconciling (see §6.1). |
| **Storage Privacy & DSAR** | Cross-tenant read/list/signed-URL/delete denial under `app_user` | `phase4_replay_storage::test_p4_rep_02_storage_privacy_signed_urls_traversal_size_cap_and_dsar_isolation` | **PASS** | Tenant B sees `0` objects (`GET /storage/objects` & `?prefix=docs`), gets `404` on signed-download, delete-by-key, and delete-by-id; direct `app_user` `with_tenant_tx` returns `0` rows. |
| **Storage Privacy & DSAR** | Expired & tampered local HMAC signed URLs (`403`), path traversal (`400`), MIME/size caps & clean deletion | `test_p4_rep_02_storage_privacy_signed_urls_traversal_size_cap_and_dsar_isolation` | **PASS** | Valid anonymous `GET` returns `200` (`cache-control: private, no-store`, `x-content-type-options: nosniff`); tampered `sig`/`expires`/`key`, wrong HTTP method (`PUT`), and expired HMAC URL return `403`; `6` traversal keys + signed-URL traversal return `400`; `image/svg+xml` serves `content-disposition: attachment` + `nosniff`; `>4096 B` returns `413`; `DELETE` (`204`) removes both blob and DB row (subsequent signed fetch `404`). |
| **Storage Privacy & DSAR** | Cross-tenant DSAR/privacy isolation | `test_p4_rep_02_storage_privacy_signed_urls_traversal_size_cap_and_dsar_isolation` | **PASS** | Tenant B sees `0` rows across `privacy_consents`, `privacy_export_requests`, and `privacy_deletion_requests` under `app_user` and receives `404` attempting to download Tenant A's export. |
| **Audit Access & Tamper-Evidence** | Org `owner` with `*` wildcard & spoofed headers denied (`403`) vs `is_platform_admin` + `admin.*` allowed (`200`) | `phase4_security_audit_health::test_p4_sec_02_audit_access_wildcard_impersonation_append_only_and_scrubbing` | **PASS** | Org `owner` + spoofed `x-actor-id`/`x-platform-admin`/`x-actor-permissions` headers get `403` on `/admin/audit` + `6` admin mutation routes; explicit `*` wildcard `ActorContext` (`is_platform_admin=false`, `has_permission("admin.audit.read")==true`) refused (`AdminError::Forbidden`); promoted platform admin gets `200`; platform admin missing `admin.audit.read` refused. |
| **Audit Access & Tamper-Evidence** | Append-only `kit_audit_events` (`SQLSTATE 42501` on `UPDATE`/`DELETE`/`TRUNCATE`) & secret/token/PEM scrubbing | `test_p4_sec_02_audit_access_wildcard_impersonation_append_only_and_scrubbing` | **PASS** | Both `app_user` and `migrator_admin` receive `SQLSTATE 42501` on `UPDATE`, `DELETE`, and `TRUNCATE` (`6×42501`), row count unchanged (`7`). HTTP `POST /admin/billing/audit-note` scrubs `Bearer`, DB URI credentials, and RSA PEM block to `[redacted]`/`[redacted-pem]`; direct `PostgresAuditHook::record` scrubs all `8` secret-named JSON keys while preserving benign `"context"`. |
| **Deployment Health & Config** | `/up` liveness vs `/ready` DB probe (`200` vs `503`) | `phase4_security_audit_health::test_p4_sec_03_health_readiness_liveness_and_fail_closed_env_config` | **PASS** | Healthy DB: `/up` `200`, `/ready` `200` `{"status":"ready","database":"ok"}`. Unreachable DB (`127.0.0.1:1`) and unconfigured DB: `/up` `200`, `/ready` `503` `{"status":"degraded","database":"unavailable"}`. |
| **Deployment Health & Config** | Fail-closed env validation (`APP_KEY`, `SMTP_TLS`, `OAUTH_ENCRYPTION_KEY`, `BILLING_PII_KEY`, partial webhooks) | `test_p4_sec_03_health_readiness_liveness_and_fail_closed_env_config` | **PASS (with Note P4-F3)** | `SMTP_TLS` (`2/2`), `OAUTH_ENCRYPTION_KEY` (`2/2`), `BILLING_PII_KEY` partial/malformed (`3/3`), and partial billing provider webhooks (`4/4`) all exit non-zero at boot. Missing/malformed `APP_KEY` fails closed via `Application::encrypter().is_err()` and per-request `500` in `EncryptCookies` (`Set-Cookie: 0`) rather than startup abort (see §6.3). |
| **Supply-Chain & Quality** | Zero forbidden TLS/crypto deps, `#![forbid(unsafe_code)]`, clippy `-D warnings`, PG 17 full suite | `cargo tree`, `rg`, `cargo clippy`, `cargo test` | **PASS (with Finding P4-F2)** | `ZERO_FORBIDDEN_DEPS`; `0` real `unsafe` blocks repo-wide; `11/18` crates declare `#![forbid(unsafe_code)]` (`7` Phase 1 crates missing attribute -> Finding P4-F2); `clippy` exit `0`; PG 17 suite `14 passed; 0 failed; 0 ignored`. |

---

## 3. Verbatim Verification Gate Results (`c461dc2`)

### 3.1 Commands & Exit Codes

| Check | Command | Exit | Summary |
|---|---|---:|---|
| Clippy | `cargo clippy -p kit-integration-tests --all-targets -- -D warnings` | `0` | Clean (`0` warnings, `35.04s`) |
| Forbidden deps | `cargo tree --workspace --locked \| grep -E '(^\| )(native-tls\|openssl-sys\|ring\|openssl) v' \|\| echo ZERO_FORBIDDEN_DEPS` | `0` | `ZERO_FORBIDDEN_DEPS` (`1773` tree lines, pure-Rust `rustls v0.23.49` + `aws-lc-rs v1.20.0`) |
| Full PG 17 E2E | `KIT_PG_PORT=55482 cargo test -p kit-integration-tests --locked -- --nocapture --test-threads=1` | `0` | **`14 passed; 0 failed; 0 ignored`** (`4` `e2e_integration` + `5` `phase2_e2e` + `2` `phase4_replay_storage` + `3` `phase4_security_audit_health`; `3m44s`; `LEFTOVER_CONTAINERS=`) |

### 3.2 Verbatim `PROOF` Lines (`KIT_PG_PORT=55482`, `c461dc2`)

```text
PROOF unified_migrations_and_rls: pg_port=55482 migrations=12 fks=5 rls_tables=11 app_user_migrations_sqlstate=42501 unscoped_rows=0
PROOF lean_internal_tool_e2e: up=200 ready=200 account_mode=personal_only org_create=403 billing_get=404 stripe_webhook=404 billing_tables=0
PROOF full_saas_e2e: auth=ok magic_link_smtp=ok totp=ok passkey_es256=ok rbac_403=ok rls_tables=11 stripe_dedup=true abacate_new_id_dedup=true refund_revoke=ok portal=ok
PROOF customized_lean_add_billing_e2e: CUSTOM_FILES_BYTE_IDENTICAL=6 managed_clean=true check_warnings_denied=ok export_types=billing.ts
PROOF phase2_01_unified_migrations_and_rls_all_modules: pg_port=55482 migrations=26 fks_to_accounts=21 rls_tables=21 app_user_migrations_sqlstate=42501 unscoped_rows=0
PROOF phase2_02_four_provider_billing_and_polar_woovi_webhooks: providers=4 polar_status=processed woovi_event=PIX_AUTOMATIC_APPROVED woovi_status=processed woovi_subscription=active polar_subscription=active entitlements=4 bad_signature=401 duplicate_retries=idempotent
PROOF phase2_03_cross_tenant_rls_isolation_phase2_and_projects: projects_isolation=404 storage_isolation=404 signed_url_anonymous_bytes=match privacy_isolation=0 notifications_unread=a:1,b:0 channel_auth=a:200,b:403 oauth_isolation=404 api_key_isolation=404 flag_released=true experiment_variant=control
PROOF phase2_04_platform_admin_gates_and_append_only_audit: owner_permissions=56 non_admin_pages=403 admin_navigation=[] promoted_pages=200 admin_nav_items=7 audit_action=admin.billing.note_recorded audit_rows=1 app_user_update=42501 app_user_delete=42501 trigger=append_only
PROOF phase2_05_mcp_outside_csrf_origin_rate_limit_entitlements: no_bearer=401 challenge="Bearer realm=\"mcp\"" bad_origin=403(-32003) origin_quota_buckets_unchanged=0 valid_calls=2 third=429 retry_after=Some("44") pg_rate_limit_rows=2 entitlement_missing=403(-32003) entitlement_granted=200
PROOF phase4_rep_01_webhooks_4_providers: forgery_401=all4 expired_401=stripe+polar env_mismatch_401=all4 missing_secret_500=all4 replay_3x_single_reconcile=all4 transient_503_to_502_failed=all4 p4_f1_http_replay=duplicate_true_stays_failed service_retry_processed_attempts2=all4 entitlements=8
PROOF phase4_rep_02_storage_dsar_privacy: cross_tenant_storage=denied signed_url=private_nosniff_tamper_403_expired_403 traversal_400=6keys_plus_signed active_mime_svg=attachment_nosniff oversize_413=blocked delete_204_404=clean dsar_rls_bob_zero=consents+exports+deletions bob_export_download=404
PROOF phase4_sec_01_rls_pool_csrf_mcp_app_url: app_user_privs=ok migrations_42501=4/4 rls_tables=21 cross_tenant_writes=denied nested_tx=blocked pool_stress=640tx/4conn/0leaks csrf=403 sec_headers=ok mcp_evil_origin=5x403(-32003)/0rows mcp_allowed=2x200+429 prod_loopback_urls=4/4_rejected
PROOF phase4_sec_02_audit_access_append_only_scrub: spoofed_admin=7x403 wildcard_non_admin=Forbidden limited_admin=Forbidden promoted_bob=200 app_and_admin_udt=6x42501 rows_unchanged=7 http_scrub=redacted+pem direct_scrub=8keys_redacted_context_kept
PROOF phase4_sec_03_health_and_env: healthy=200/200 degraded=200/503 unconfigured_db=served(up=200,ready=503) app_key=served(P4-F3:login=500,set_cookie=0) smtp_tls=2/2_rejected oauth_key=2/2_rejected billing_pii=3/3_rejected partial_webhooks=4/4_rejected
```

---

## 4. Supply-Chain & Unsafe-Code Audit (All 18 Crates Under `crates/`)

### 4.1 Per-Crate `#![forbid(unsafe_code)]` & Real `unsafe` Constructs

Root `Cargo.toml:94-95` sets `[workspace.lints.rust] missing_debug_implementations = "warn"` only (no workspace-level `unsafe_code = "forbid"`). Regex audit `rg -c --glob '*.rs' '\bunsafe\s*(\{|fn |impl |trait |extern)' crates/ tools/ templates/ prototypes/` returned **`0` files matched** (**`0` real `unsafe` constructs workspace-wide**; all text matches are doc comments or error messages such as `AuthError::UnsafeSocialLink`).

| # | Crate | Phase | `#![forbid(unsafe_code)]` | Location | Real `unsafe` Blocks in `src/` |
|---:|---|---|---|---|---:|
| 1 | `kit-admin` | Phase 2 | Present | `crates/kit-admin/src/lib.rs:16` | 0 |
| 2 | `kit-api` | Phase 2 | Present | `crates/kit-api/src/lib.rs:13` | 0 |
| 3 | `kit-auth` | Phase 1 | **MISSING** (P4-F2) | — | 0 |
| 4 | `kit-billing` | Phase 1 | **MISSING** (P4-F2) | — | 0 |
| 5 | `kit-billing-abacatepay` | Phase 1 | **MISSING** (P4-F2) | — | 0 |
| 6 | `kit-billing-polar` | Phase 2 | Present | `crates/kit-billing-polar/src/lib.rs:18` | 0 |
| 7 | `kit-billing-stripe` | Phase 1 | **MISSING** (P4-F2) | — | 0 |
| 8 | `kit-billing-woovi` | Phase 2 | Present | `crates/kit-billing-woovi/src/lib.rs:16` | 0 |
| 9 | `kit-core` | Phase 1 | **MISSING** (P4-F2) | — | 0 |
| 10 | `kit-flags` | Phase 2 | Present | `crates/kit-flags/src/lib.rs:13` | 0 |
| 11 | `kit-integration-tests` | Phase 1 (added in `2963e86`) | Present | `crates/kit-integration-tests/src/lib.rs:8` (+ both Phase 4 test files) | 0 |
| 12 | `kit-mail-smtp` | Phase 1 | **MISSING** (P4-F2) | — | 0 |
| 13 | `kit-mcp` | Phase 2 | Present | `crates/kit-mcp/src/lib.rs:24` | 0 |
| 14 | `kit-notifications` | Phase 2 | Present | `crates/kit-notifications/src/lib.rs:8` | 0 |
| 15 | `kit-oauth` | Phase 2 | Present | `crates/kit-oauth/src/lib.rs:20` | 0 |
| 16 | `kit-privacy` | Phase 2 | Present | `crates/kit-privacy/src/lib.rs:16` | 0 |
| 17 | `kit-storage` | Phase 2 | Present | `crates/kit-storage/src/lib.rs:4` | 0 |
| 18 | `kit-tenancy` | Phase 1 | **MISSING** (P4-F2) | — | 0 |

**Totals:** **`11/18`** crates under `crates/` declare `#![forbid(unsafe_code)]`; **`7/18`** Phase 1 crates lack the attribute (out-of-scope Finding **P4-F2**); **`0`** real `unsafe` blocks exist in `crates/`, `tools/`, `templates/`, or `prototypes/`. Context note: workspace member #19 (`tools/kit-cli`) also has `0` `unsafe` blocks and no `#![forbid(unsafe_code)]` attribute.

### 4.2 TLS / Crypto Supply Chain

- `cargo tree --workspace --locked | grep -E '(^| )(native-tls|openssl-sys|ring|openssl) v'` -> exit `1` (empty -> **`ZERO_FORBIDDEN_DEPS`**).
- Verified pure-Rust crypto/TLS stack in `Cargo.lock`: `rustls v0.23.49`, `aws-lc-rs v1.20.0`, `aws-lc-sys v0.48.0`, `rustls-pki-types v1.16.0`, `webpki-roots v1.0.12`.
- Hygiene observation: repository root does not yet carry a `deny.toml` / `audit.toml` (`cargo-deny`) file; forbidden-dependency enforcement is currently shell-checked in CI/verification scripts.

---

## 5. Cross-Family Review Ledger

Both code commits (`2963e86` and `c461dc2`, authored by `antigravity / gemini-helium`) underwent independent cross-family static review by **`pi / cproxy/ocgo/deepseek-v4.1-flash` (`thinking: max`)**:

| Review | Reviewer Model | Scope | Verdict | Counts (B / M / m) | Notes |
|---|---|---|---|---|---|
| Review A | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | `2963e86` (`lib.rs`, `phase4_security_audit_health.rs`) | **`PASS`** | **`0 / 0 / 6`** | Zero Blockers/Majors; 6 non-blocking Minors logged below |
| Review B | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | `c461dc2` (`phase4_replay_storage.rs`) + full `8c2f1eb..HEAD` hygiene | **`PASS`** | **`0 / 0 / 5`** | Zero Blockers/Majors; 5 non-blocking Minors logged below |

### 5.1 Non-Blocking Review Minors (Logged for Optional Hardening)

- **Review A (6 Minors):**
  1. `phase4_security_audit_health.rs:1903-1912`: partial-webhook boot-failure assertions check non-zero exit without checking provider-specific stderr substring.
  2. `phase4_security_audit_health.rs:1110-1122`: security-header check asserts header presence rather than exact values (`nosniff`, CSP/frame directive).
  3. `phase4_security_audit_health.rs:1716-1755`: malformed `APP_KEY` (`base64:short`) is checked in-process via `Application::encrypter()` while the spawned binary probe runs only empty `APP_KEY=""`.
  4. `phase4_security_audit_health.rs:735-770`: `app_user` privilege audit checks `pg_roles` flags and table grants, not `pg_auth_members` role membership or non-table ACLs.
  5. `phase4_security_audit_health.rs:1295-1336`: spoofed admin mutation checks assert `403` without re-querying DB tables to prove zero side effects.
  6. `phase4_security_audit_health.rs:687-703`: RLS cross-tenant leak assertions check `account_id = <other_seeded_tenant>` instead of `account_id <> <active_tenant>` (which would also catch leaks from personal accounts created during signup).
- **Review B (5 Minors):**
  1. `phase4_replay_storage.rs:1695-1718`: second `reconcile_webhook_event` idempotency check verifies provider mock hits stayed unchanged without re-reading `attempts` (note: production `crates/kit-billing/src/service.rs:1809-1823` increments `attempts = attempts + 1` before checking `row.status == "processed" || row.status == "ignored"`, incrementing `2 -> 3` on a no-op call).
  2. `phase4_replay_storage.rs:2215-2238`: `privacy_deletion_requests` has no seeded Alice row before Bob's `count == 0` RLS check (and HTTP `GET /settings/privacy/deletions` for Bob is not called).
  3. `phase4_replay_storage.rs:1303-1307`: after missing-secret `500` checks, only `billing_webhook_events == 0` is rechecked rather than calling `assert_zero_billing_tables`.
  4. `phase4_replay_storage.rs:1696-1718, 1730-1737`: retry mock check verifies `hits_after == hits_before` rather than exact `hits_before == 2`, and `billing_payments` count filters `WHERE status = 'succeeded'`.
  5. `phase4_replay_storage.rs:2054-2090`: active-MIME `attachment` + `nosniff` assertion exercises `image/svg+xml` only (sharing `is_active_content_type` with `text/html`).

---

## 6. Out-of-Scope Production Findings Escalated to Captain

Per strict closed-scope rules, **none** of the files below were edited in this wave. Each finding is verified against live code/tests and recorded for Captain to decide whether to schedule a targeted fix slice prior to `P4-Release`.

### 6.1 Finding `P4-F1` (Major) — HTTP Provider Webhook Retries on `failed` Events Return `200 duplicate=true` Without Re-Reconciling

- **Locations:**
  - `crates/kit-billing/src/service.rs:1749-1800` (`BillingService::ingest_webhook`)
  - `crates/kit-billing/src/service.rs:1809-1875` (`BillingService::reconcile_webhook_event`)
  - `crates/kit-billing/src/service.rs:1882-1896` (`BillingService::ingest_and_reconcile_webhook`)
  - `crates/kit-billing/src/http.rs:339-367` (`handle_webhook`)
- **Reproduction (verified in `test_p4_rep_01_webhook_forgery_replay_retry_and_fail_closed_all_4_providers`):**
  1. Provider delivers a valid signed webhook (`POST /webhooks/billing/stripe`) while the upstream Stripe API transiently returns `503`.
  2. `ingest_and_reconcile_webhook` inserts the row into `billing_webhook_events`, runs `reconcile_webhook_event`, fails, sets `status = 'failed'`, `attempts = 1`, `error IS NOT NULL`, and responds HTTP `502 Bad Gateway`.
  3. Upstream Stripe recovers (`200 OK`) and retries the exact same webhook to `POST /webhooks/billing/stripe`.
  4. `ingest_webhook` executes `INSERT INTO billing_webhook_events (...) ON CONFLICT (provider, environment, dedup_key) DO NOTHING RETURNING id`, returning `IngestWebhookOutcome { duplicate: true, event_id: None, event }`.
  5. `ingest_and_reconcile_webhook` skips `reconcile_webhook_event` because `outcome.event_id` is `None`, responding **`200 OK {"ok": true, "duplicate": true, "eventId": null}`** while the row remains stuck at `status = 'failed'` with zero entitlements granted.
  6. No background retry worker/scheduled command in `crates/kit-billing/` or `templates/vue-shell/` polls `billing_webhook_events WHERE status IN ('pending', 'failed')`.
- **Related secondary detail (Review B Minor #1):** `reconcile_webhook_event` (`crates/kit-billing/src/service.rs:1810-1823`) increments `attempts = attempts + 1` unconditionally before short-circuiting on `status IN ('processed', 'ignored')`.
- **Recommended Fix Slice:** On conflict in `ingest_webhook` (or inside `ingest_and_reconcile_webhook`), claim existing `status = 'failed'` (and optionally stale `pending`) rows with `FOR UPDATE SKIP LOCKED` and re-invoke `reconcile_webhook_event(existing_id)` (or ship a dedicated retry worker/command), and skip incrementing `attempts` for already `processed`/`ignored` rows.

### 6.2 Finding `P4-F2` (Minor) — 7 Phase 1 Crates Lack `#![forbid(unsafe_code)]` (and No Workspace Lint)

- **Locations:**
  - `Cargo.toml:94-95` (`[workspace.lints.rust]` omits `unsafe_code = "forbid"`)
  - `crates/kit-auth/src/lib.rs`
  - `crates/kit-billing/src/lib.rs`
  - `crates/kit-billing-abacatepay/src/lib.rs`
  - `crates/kit-billing-stripe/src/lib.rs`
  - `crates/kit-core/src/lib.rs`
  - `crates/kit-mail-smtp/src/lib.rs`
  - `crates/kit-tenancy/src/lib.rs`
  - *(Outside the 18 library/test crates: `tools/kit-cli/src/{lib,main}.rs` also omits `#![forbid(unsafe_code)]`.)*
- **Impact:** Zero `unsafe` constructs exist anywhere today, but without `[workspace.lints.rust] unsafe_code = "forbid"` (or crate attributes on those 7 Phase 1 crates), future edits to those crates would not be rejected by `rustc`.
- **Recommended Fix Slice:** Add `unsafe_code = "forbid"` under `[workspace.lints.rust]` in root `Cargo.toml` (and optionally `#![forbid(unsafe_code)]` in the 7 Phase 1 `src/lib.rs` files + `tools/kit-cli`).

### 6.3 Finding `P4-F3` (Info / Documentation Caveat) — `APP_KEY` Validation Timing & `SMTP_TLS` Message Divergence

- **`APP_KEY` timing (`templates/vue-shell/src/app.rs:16` vs `laravel-rust 0.4.0`):**
  - `templates/vue-shell/src/app.rs:16` states *"a missing key fails at boot instead of shipping a zero-byte secret"*.
  - Verified in `laravel-rust-0.4.0/src/foundation/mod.rs:1239,1288` + `laravel-rust-http-0.4.0/src/cookie/mod.rs:34-35` and proven live in `test_p4_sec_03_health_readiness_liveness_and_fail_closed_env_config`: `serve` boots with empty `APP_KEY=""`, then fails closed per-request (`GET /login` -> `500`, `0` `Set-Cookie` headers), `Application::encrypter()` returns `Err(KeyError::Missing)`, `kit_auth::user::decode_app_key` returns `AuthError::InvalidConfig`, and `templates/vue-shell/compose.yaml` enforces `${APP_KEY:?APP_KEY must be set}` at Compose startup. Never falls back to a zero-byte key.
- **`SMTP_TLS` message divergence:** `crates/kit-auth/src/provider.rs:336` rejects invalid `SMTP_TLS` with `unsupported SMTP_TLS`, whereas `tools/kit-cli/src/ops.rs:1158` emits `invalid SMTP_TLS`. Both fail closed at boot with non-zero exit.

---

## 7. Explicitly Not Verified in This Wave

- Live external billing provider sandboxes (Stripe, AbacatePay, Polar.sh, Woovi APIs were emulated locally via `StatusMockApi` over HTTP while exercising real in-app webhook verifiers, signature checks, reconciliation persistence, and PostgreSQL 17 RLS).
- `git push` (prohibited by branch workflow; Captain integrates `feat/p4-prod-readiness` into `main`).
- Automated `cargo-deny` / `cargo-audit` advisory DB lookup (no `deny.toml` / `audit.toml` in repository; forbidden dependency scan verified directly via `cargo tree --workspace --locked`).
