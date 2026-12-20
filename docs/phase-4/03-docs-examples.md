# Phase 4 — Wave 4.1: `P4-Docs-Examples` Verification & Handoff Report

Status: completed (submitted for independent reviewer / Captain acceptance on `feat/p4-docs-examples`) | Date: `2026-12-20` | Branch: `feat/p4-docs-examples` | Base: `main` @ `8c2f1eb`

Olorin execution ledger:
- Work item: `work_01a293d3-c1b7-77d3-906c-754680f2bd4b`
- Task: `task_01a293d3-c1cd-7262-a443-ad72a0b756e1`
- Stage: `stage_01a293d3-c1cd-7262-a443-ad75673cead7` (`P4-Docs-Examples`)
- Claim: `claim_01a293d8-29f9-7456-8fb4-e3e4756ad2fe` (generation `1`)
- Attempt: `att_01a293d8-29f9-7456-8fb4-e3e373fa6d43`
- Actor: `p4-docs-examples` (`--harness antigravity --session p4-docs-examples`)

---

## 1. Executive Summary & Commit Log

Wave 4.1 `P4-Docs-Examples` delivers the developer-first root `README.md`, three operational guides (`customization-and-upgrades`, `self-hosting-and-deployment`, `supported-vs-deferred`), and three end-to-end runnable usage examples (`lean-internal-tool`, `full-saas-multi-billing`, `upgrading-customized-app`), strictly scoped to documentation with zero edits to code, templates, lockfiles, `ROADMAP.md`, or prior phase reports.

All facts, CLI flags, `KitError` codes, module IDs, dependency edges, billing capability fields, Polar.sh Brazil payout caveat, frontend version ranges, Docker sizes, key-rotation procedures, and environment variables were cross-checked directly against repository sources, verified programmatically via Python parity checks, and approved by independent cross-family review (`antigravity / gemini-helium`, `xhigh`, Round 2 **`PASS`** `0 / 0 / 1 / 0`, with the single residual Minor checklist line also fixed in `7ce8a6b`).

### 1.1 Commit Log (`8c2f1eb..HEAD`)

| Commit | Workstream | Author / Reviewer Model | Summary |
|---|---|---|---|
| `6a3174a` | Worker A (cherry-pick of `97ed88b`) | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Add `README.md` and `docs/guides/supported-vs-deferred.md` |
| `813ff5f` | Worker B (cherry-pick of `e54fd9e`) | `pi / cproxy/ollama/deepseek-v4.1-flash` (`high`) | Add `docs/guides/customization-and-upgrades.md` and `docs/guides/self-hosting-and-deployment.md` |
| `75ddfae` | Worker C (cherry-pick of `bded399`) | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Add `docs/examples/{lean-internal-tool,full-saas-multi-billing,upgrading-customized-app}.md` |
| `aff48c4` | Remediation R1 | Coordinator | Fix all 10 Round 1 cross-family review findings (`3` Majors, `5` Minors, `2` Nits) |
| `7ce8a6b` | Checklist polish | Coordinator | Align §12 launch checklist line in `self-hosting-and-deployment.md:653` with `BillingService` PII binding caveat (Round 2 residual Minor) |
| *(this commit)* | Report | Coordinator | Add `docs/phase-4/03-docs-examples.md` |

All 5 delegated T3 child threads (3 authoring workers + 2 review rounds) were settled via `t3_thread_organize(action: "settle")`.

---

## 2. Delivered File Inventory

| File | Lines | Bytes | SHA-256 |
|---|---:|---:|---|
| [README.md](../../README.md) | 191 | 13,296 | `ebe0a2060dd3d906e72a5384a1fdc7e93f14dcdab3fe54406888a0570781575f` |
| [docs/guides/customization-and-upgrades.md](../guides/customization-and-upgrades.md) | 453 | 25,352 | `90e8e642be15405485384c25f2c75c37fa819c149a5afee3d25acc86c34d0ac2` |
| [docs/guides/self-hosting-and-deployment.md](../guides/self-hosting-and-deployment.md) | 700 | 37,073 | `90855e8c05b21cf2ad4e72862c7a6ff701d512e83c13fef99dbbb5bff534c7b0` |
| [docs/guides/supported-vs-deferred.md](../guides/supported-vs-deferred.md) | 141 | 14,127 | `2d0e6155131f84c366b231afa357e1e7ce8610b3633620f891e35f71ae5d42ff` |
| [docs/examples/lean-internal-tool.md](../examples/lean-internal-tool.md) | 233 | 9,167 | `f4f893a3f232d6f06fd32ce088dff974322edd21176aa4d3d1f40945c6661954` |
| [docs/examples/full-saas-multi-billing.md](../examples/full-saas-multi-billing.md) | 750 | 29,936 | `d55ae23607b3d0737a0f33459559ff419aa6f056fded673fcc86f90998f93949` |
| [docs/examples/upgrading-customized-app.md](../examples/upgrading-customized-app.md) | 299 | 10,210 | `e73487d4bba52ca01e352479ba0a4c108a9a0dd98af098a623339af98e5b3bfd` |
| **Total (7 docs)** | **2,767** | **139,161** | — |

The SHA-256 digest of this report (`docs/phase-4/03-docs-examples.md`) is recorded directly in the Olorin `artifact` evidence entry for attempt `att_01a293d8-29f9-7456-8fb4-e3e373fa6d43`.

---

## 3. Programmatic Verification (Links, Modules, CLI Flags & Env Vars)

Executed inline via `uv run python - <<'PY'` (no scratch script committed) against all 8 delivered Markdown files (`README.md`, `docs/guides/*.md`, `docs/examples/*.md`, and `docs/phase-4/03-docs-examples.md`):

- **Relative markdown links & GitHub heading anchors:** `93/93` valid, `broken=0`, `pending=0` (exit `0`).
- **Module parity ([tools/kit-cli/src/registry.rs](../../tools/kit-cli/src/registry.rs)):** `11/11` exact module IDs (`admin`, `api`, `auth`, `billing`, `flags`, `mcp`, `notifications`, `oauth`, `privacy`, `storage`, `tenancy`), `module_errors=0`.
- **CLI flag parity ([tools/kit-cli/src/main.rs](../../tools/kit-cli/src/main.rs)):** verified every `kit-cli new`, `add`, `status`, and `export-types` invocation in fenced blocks, `flag_errors=0`. Provisional `kit-cli upgrade` and `kit-cli doctor` commands are framed explicitly as Wave 4.1 sibling deliverables (`P4-Upgrade-CLI`) reconciled in Wave 4.2 (`P4-Integrate`).
- **Environment variable parity:** `97` documented runtime env vars total, **`0` unknown/invented**:
  - **`77` in [templates/vue-shell/.env.example](../../templates/vue-shell/.env.example):**
    `ABACATEPAY_API_KEY`, `ABACATEPAY_WEBHOOK_PUBLIC_KEY`, `ABACATEPAY_WEBHOOK_SECRET`, `APP_DEBUG`, `APP_ENV`, `APP_KEY`, `APP_NAME`, `APP_URL`, `BILLING_ENVIRONMENT`, `BILLING_MERCHANT_COUNTRY`, `BILLING_PII_HASH_KEY`, `BILLING_PII_KEY`, `BROADCAST_CONNECTION`, `CACHE_STORE`, `DATABASE_ADMIN_URL`, `DATABASE_URL`, `INERTIA_SSR`, `LOG_CHANNEL`, `MAIL_FROM_ADDRESS`, `MAIL_FROM_NAME`, `MAIL_MAILER`, `MCP_ALLOWED_ORIGINS`, `MCP_MAX_BODY_BYTES`, `OAUTH_ALLOWED_REDIRECT_ORIGINS`, `OAUTH_ENCRYPTION_KEY`, `OAUTH_ENCRYPTION_KEY_ID`, `OAUTH_ENCRYPTION_PREVIOUS_KEYS`, `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT`, `OTEL_EXPORTER_OTLP_TRACES_HEADERS`, `OTEL_SERVICE_NAME`, `POLAR_ACCESS_TOKEN`, `POLAR_ALLOW_LEGACY_UTF8_WEBHOOK_SECRET`, `POLAR_API_BASE_URL`, `POLAR_WEBHOOK_SECRET`, `POLAR_WEBHOOK_TOLERANCE_SECS`, `PRIVACY_ALLOW_SELF_DELETION`, `PRIVACY_EXPORT_RETENTION_SECS`, `PRIVACY_EXPORT_URL_TTL_SECS`, `QUEUE_CONNECTION`, `SESSION_DRIVER`, `SMTP_EHLO_NAME`, `SMTP_HOST`, `SMTP_PASSWORD`, `SMTP_PORT`, `SMTP_TLS`, `SMTP_USERNAME`, `STORAGE_DRIVER`, `STORAGE_GCS_ACCESS_TOKEN`, `STORAGE_GCS_BEARER_TOKEN`, `STORAGE_GCS_BUCKET`, `STORAGE_GCS_CLIENT_EMAIL`, `STORAGE_GCS_ENDPOINT`, `STORAGE_GCS_PRIVATE_KEY`, `STORAGE_GCS_PRIVATE_KEY_PEM`, `STORAGE_GCS_SERVICE_ACCOUNT_JSON`, `STORAGE_GCS_URL_STYLE`, `STORAGE_LOCAL_BASE_URL`, `STORAGE_LOCAL_ROOT`, `STORAGE_LOCAL_SIGNING_SECRET`, `STORAGE_MAX_UPLOAD_BYTES`, `STORAGE_S3_ACCESS_KEY_ID`, `STORAGE_S3_BUCKET`, `STORAGE_S3_ENDPOINT`, `STORAGE_S3_PATH_STYLE`, `STORAGE_S3_REGION`, `STORAGE_S3_SECRET_ACCESS_KEY`, `STORAGE_S3_SESSION_TOKEN`, `STORAGE_SIGNED_URL_TTL_SECS`, `STRIPE_API_KEY`, `STRIPE_WEBHOOK_SECRET`, `WOOVI_API_BASE_URL`, `WOOVI_APP_ID`, `WOOVI_ENSURE_SAME_TAX_ID`, `WOOVI_PUBLIC_KEY_REFRESH_COOLDOWN_SECS`, `WOOVI_WEBHOOK_AUTH_HEADER`, `WOOVI_WEBHOOK_HMAC_SECRET`, `WOOVI_WEBHOOK_PUBLIC_KEYS_PEM`.
  - **`17` in workspace crates / `templates/vue-shell/compose.yaml` only (explicitly labeled):**
    - `ABACATEPAY_API_BASE_URL` — `tools/kit-cli/src/ops.rs`, `crates/kit-integration-tests/tests/{e2e_integration,phase2_e2e}.rs`
    - `APP_BASE_PATH` — `templates/vue-shell/src/app.rs`, `crates/kit-integration-tests/`
    - `APP_PORT` — `templates/vue-shell/compose.yaml`
    - `AWS_REGION` — `crates/kit-auth/src/provider.rs`
    - `BILLING_PII_KEY_ID` — `crates/kit-billing/src/http.rs`
    - `BILLING_PII_PREVIOUS_KEYS` — `crates/kit-billing/src/http.rs`
    - `MAILPIT_SMTP_PORT` — `templates/vue-shell/compose.yaml`
    - `MAILPIT_UI_PORT` — `templates/vue-shell/compose.yaml`
    - `OTEL_SDK_DISABLED` — `templates/vue-shell/src/testing.rs`
    - `POSTGRES_PASSWORD` — `templates/vue-shell/compose.yaml`
    - `POSTGRES_PORT` — `templates/vue-shell/compose.yaml`
    - `RESEND_API_KEY` — `crates/kit-auth/src/provider.rs`
    - `REVERB_APP_ID` — `templates/vue-shell/compose.yaml`, `crates/kit-integration-tests/tests/phase2_e2e.rs`
    - `REVERB_APP_KEY` — `templates/vue-shell/compose.yaml`, `crates/kit-integration-tests/tests/phase2_e2e.rs`
    - `REVERB_APP_SECRET` — `templates/vue-shell/compose.yaml`, `crates/kit-integration-tests/tests/phase2_e2e.rs`
    - `STORAGE_ROUTE_PREFIX` — `crates/kit-storage/src/config.rs`
    - `STRIPE_API_BASE_URL` — `tools/kit-cli/src/ops.rs`, `crates/kit-integration-tests/tests/{e2e_integration,phase2_e2e}.rs`
  - **`3` upstream `laravel-rust = "=0.4.0"` framework env vars (documented in [docs/phase-0/01-skeleton-docker.md](../phase-0/01-skeleton-docker.md)):**
    - `OTEL_EXPORTER_OTLP_ENDPOINT`
    - `OTEL_EXPORTER_OTLP_HEADERS`
    - `OTEL_TRACES_EXPORTER`

---

## 4. Cross-Family Review Ledger

All docs were authored by DeepSeek Flash (`pi / cproxy/ocgo/deepseek-v4.1-flash` and `pi / cproxy/ollama/deepseek-v4.1-flash`) and reviewed independently read-only by **`antigravity / gemini-helium` (`thought_level: xhigh`)**:

| Round | Reviewer | Range | Verdict | Counts (B / M / m / N) | Resolution |
|---|---|---|---|---|---|
| Round 1 | `antigravity / gemini-helium` (`xhigh`) | `8c2f1eb..75ddfae` | `CHANGES_REQUIRED` | `0 / 3 / 5 / 2` | All 10 findings fixed in `aff48c4` |
| Round 2 (Re-Check) | `antigravity / gemini-helium` (`xhigh`) | `75ddfae..aff48c4` | **`PASS`** | **`0 / 0 / 1 / 0`** | All 10 Round 1 items `RESOLVED`; residual Minor (`self-hosting-and-deployment.md:653` launch checklist `BILLING_PII_*` caveat) fixed in `7ce8a6b` |

Summary of key Round 1 fixes verified in Round 2:
- **Majors:** (1) `BILLING_PII_KEY` + `BILLING_PII_HASH_KEY` empty omits `BillingService` binding (not "encryption off") + `503` webhook qualification; (2) `kit-cli upgrade --overwrite-conflicts` never bypasses manual reconciliation of SHA-256-protected `managedFiles`; (3) `OAuthConnectionService` is registered by generated `AppOAuthProvider` in `src/modules/registered.rs`, not `OAuthServiceProvider`.
- **Minors & Nits:** `STORAGE_ROUTE_PREFIX` vs uncommented `STORAGE_SIGNED_URL_TTL_SECS`/`STORAGE_MAX_UPLOAD_BYTES` in `.env.example`; BR payout warning narrowed to `Polar-only` (Stripe settles BR in BRL); `prepare_add` replacing `safe_add`; unescaped pipe in `grep -E '(^| )(native-tls|openssl-sys|ring|openssl) v'`; `laravel-mcp 0.5.0` rejection citation linked to [docs/phase-2/05-api-mcp.md](../phase-2/05-api-mcp.md); renumbered `prepare_add` steps `1..8`; added `applied`, `targetDir`, and `appName` to `NewPlan` JSON key list.

---

## 5. Wave 4.2 (`P4-Integrate`) Reconciliation Checklist

- [ ] Re-verify exact `kit-cli upgrade` flags (`--app`, `--dry-run`, `--json`, `--overwrite-conflicts`, and any flags added by `P4-Upgrade-CLI`) and JSON payload fields against the merged binary.
- [ ] Re-verify exact `kit-cli doctor` flags (`--app`, `--json`, exit codes, diagnostic checks) against the merged binary.
- [ ] Remove provisional "Wave 4.1 sibling deliverable" callouts in `README.md`, `docs/guides/customization-and-upgrades.md`, `docs/guides/supported-vs-deferred.md`, and `docs/examples/upgrading-customized-app.md` once `P4-Upgrade-CLI` lands on `main`.
- [ ] Reconcile any new environment variables, scripts, security checks, or production launch checklist items introduced by `P4-Prod-Readiness` into `docs/guides/self-hosting-and-deployment.md` and `docs/guides/supported-vs-deferred.md`.
- [ ] Re-run the link, anchor, module ID, CLI flag, and environment variable parity check across `README.md` and `docs/{guides,examples,phase-4}/` after merging all Wave 4.1 branches.

---

## 6. Hygiene, Closed-Scope & Explicitly Not Verified

- **Closed scope:** `git diff --name-only 8c2f1eb..HEAD` contains exclusively the 8 allowed files (`README.md`, `docs/guides/*`, `docs/examples/*`, `docs/phase-4/03-docs-examples.md`). Zero edits to `tools/kit-cli/`, `crates/`, `templates/`, `Cargo.toml`, `Cargo.lock`, `ROADMAP.md`, or `docs/phase-{0,1,2,3}/`.
- **Secrets & push:** Zero `.env*` files created or modified; zero `git push` executed.
- **Explicitly not re-run in this docs-only wave:** Cargo workspace tests (`815/815` PG 17 baseline cited from [docs/phase-3/03-matrix-integration.md](../phase-3/03-matrix-integration.md)), Docker builds (`209.78` / `209.82` / `209.89` MiB cited from [docs/phase-2/06-integration.md](../phase-2/06-integration.md) and [docs/phase-3/03-matrix-integration.md](../phase-3/03-matrix-integration.md)), and live execution of the three example guides against real cloud providers or `upgrade`/`doctor` binaries.
