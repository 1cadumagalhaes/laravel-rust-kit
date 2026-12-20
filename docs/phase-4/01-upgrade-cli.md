# Phase 4 — Wave 4.1: `P4-Upgrade-CLI` (`kit-cli upgrade` & `kit-cli doctor`)

Status: completed (submitted for independent reviewer / Captain acceptance on `feat/p4-upgrade-cli`) | Date: 2026-12-20 | Branch: `feat/p4-upgrade-cli` | Base: `main` @ `8c2f1eb`

Olorin stage: `stage_01a293d3-c1cd-7262-a443-ad732a221667` (`P4-Upgrade-CLI`, task `task_01a293d3-c1cd-7262-a443-ad72a0b756e1`, attempt `att_01a293ea-7dae-70dc-93f1-01b06948cc8a`, claim `claim_01a293ea-7dae-70dc-93f1-01b171c40ca9`, generation `2`)

---

## 1. Executive Summary, Commit Log & Hygiene Compliance

Wave 4.1 `P4-Upgrade-CLI` ships conflict-detecting, non-destructive `kit-cli upgrade` and read-only `kit-cli doctor` commands across all three supported frontends (**`vue`**, **`react`**, **`svelte`**), tracks all generated TypeScript DTOs (`resources/js/types/generated/*.ts`, including `index.ts`) inside `.kit/manifest.json` `managedFiles` during `new`, `add`, and `upgrade`, resolves all 3 Wave 3.2 non-blocking `kit-cli` follow-ups from `docs/phase-3/03-matrix-integration.md` §6.1, and proves non-destructive upgrades and conflict recovery via `tools/kit-cli/tests/upgrade_flow.rs` (`11` tests, including customized Vue/React/Svelte E2E builds).

Cross-family review (`antigravity / gemini-helium`, `xhigh`) moved from `CHANGES_REQUIRED` (`0 / 1 / 5`) at `d526edb` to **`PASS` (`0 / 0 / 2`)** at `7f0fa23` after Remediation R1 resolved all 6 findings. At `7f0fa23`, `cargo clippy -p kit-cli --all-targets -- -D warnings` exits `0` (`0 warnings`) and `KIT_CLI_RUN_NPM=1 cargo test -p kit-cli --locked` exits `0` (**`60 passed; 0 failed; 0 ignored`**).

### 1.1 Commit Log (`8c2f1eb..HEAD`)

| Commit | Workstream | Author Model | Summary |
|---|---|---|---|
| `5955a26` | Wave 3.2 follow-ups (#2 & #3) | `pi / cproxy/ollama/deepseek-v4.1-flash` (`high`) | Recursive `overrides` walk (skipping `"."`, stripping `@version`, preserving scope `@`) + unit test; structural `security_headers.rs` CSP nonce placement assertions in `generate_and_smoke.rs` |
| `ee2ada2` | Core `upgrade` & `doctor` | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Add `ManagedFileConflict` & `KitError::UpgradeConflict`, `ops::upgrade`, read-only `ops::doctor`, `TempExportDir` + `render_generated_types`, TS DTO tracking in `new`/`add`, transactional `creates`-first ordering, `main.rs` subcommands, `ops.rs` doc fix, `add_flow.rs` manifest update |
| `65478d3` | Coordinator polish | Orchestrator | Add `DoctorStatus::Skipped` (`"skipped"` / `[skipped]`); explicit `backup_creates`-before-`managed_creates` ordering; guard `choose_backup_root` on `!conflict_backups.is_empty()`; skip redundant `FileUpdate` when modified conflict already equals desired bytes; report unlisted missing registered file in `doctor` |
| `d526edb` | Upgrade/doctor E2E tests | `pi / cproxy/ollama/deepseek-v4.1-flash` (`high`) | Create `tools/kit-cli/tests/upgrade_flow.rs` covering Vue/React/Svelte customized upgrades, conflict refusal, `--overwrite-conflicts` backups, idempotency, post-upgrade `kit-cli add`, legacy adoption, invalid/contended-lock refusal, and read-only `doctor` |
| `7f0fa23` | Remediation R1 | `pi / cproxy/ocgo/deepseek-v4.1-flash` (`max`) | Resolve all 6 Review #1 findings: fail closed on drifted/missing extra `manifest.managedFiles` entries, symlink-safe `choose_backup_root_in`/`ensure_parent_dirs`/`reject_symlink_path`, preserve backups when rollback restore fails, skip redundant backup on unchanged restamp, document `.kit/.lock` creation on non-dry-run `upgrade`, expand `ops.rs`/`generate_and_smoke.rs`/`upgrade_flow.rs` tests |
| *(this commit)* | Docs | Orchestrator | Add `docs/phase-4/01-upgrade-cli.md` |

Code diffstat (`8c2f1eb..7f0fa23`): **6 files changed, 3,125 insertions(+), 36 deletions(-)**.

### 1.2 Hygiene & Scope Compliance

- **Closed scope (`git diff --name-only 8c2f1eb..HEAD`):** strictly `tools/kit-cli/src/{errors,main,ops}.rs`, `tools/kit-cli/tests/{add_flow,generate_and_smoke,upgrade_flow}.rs`, and `docs/phase-4/01-upgrade-cli.md`.
- **Zero forbidden edits:** zero changes to `crates/`, `templates/`, root `Cargo.toml`, `Cargo.lock`, `tools/kit-cli/Cargo.toml`, `ROADMAP.md`, `README.md`, `docs/guides/`, or `docs/examples/`.
- **Zero new dependencies:** UTC compact timestamping uses Howard Hinnant's civil-from-days algorithm over `std::time::{SystemTime, UNIX_EPOCH}`, and temporary DTO export uses a private RAII `TempExportDir` under `std::env::temp_dir()`.
- **No pushes / secrets / leftovers:** zero `git push` executed; zero `.env*` files tracked; zero temp directories or containers left behind; all 6 delegated child threads settled (`t3_thread_organize(action: "settle")`).

> **Note on `main`:** During execution, `main` advanced past `8c2f1eb` with unrelated Phase 4 docs commits (`docs/phase-4/03-docs-examples.md`). Merge-base between `main` and `feat/p4-upgrade-cli` remains `8c2f1eb`.

---

## 2. `kit-cli upgrade` Reference (for Wave 4.2 Doc Reconciliation)

### 2.1 Syntax, Flags & Exit Codes

```bash
kit-cli upgrade --app <DIR> [--dry-run] [--json] [--overwrite-conflicts]
```

| Flag | Required | Default | Behavior |
|---|---|---|---|
| `--app <DIR>` | yes | — | Path to a generated application containing `.kit/manifest.json` |
| `--dry-run` | no | `false` | Computes and prints the upgrade plan without creating `.kit/.lock`, backups, or modifying any file |
| `--json` | no | `false` | Emits pretty-printed JSON on stdout (success) or stderr (failure) |
| `--overwrite-conflicts` | no | `false` | Backs up conflicting managed files whose on-disk bytes differ from desired output under `.kit/backups/<timestamp>-v<version>[-N]/...` and overwrites them |

| Exit Code | Meaning |
|---|---|
| `0` | Upgrade applied, already up to date (`upToDate: true`), or `--dry-run` plan computed |
| `1` | Validation, conflict (`UpgradeConflict`), missing tracked registration entry (`MissingManagedFile`), lock contention (`LockContended`), export, or I/O error |

**Locking semantics:** Non-dry-run `upgrade` acquires `.kit/.lock` (creating `.kit/.lock` if absent) whenever `.kit/` already exists, before reading `.kit/manifest.json`, to avoid TOCTOU races. `--dry-run` and `doctor` never create `.kit/` or `.kit/.lock`.

### 2.2 Managed vs User-Owned File Boundary

| Category | Paths | `upgrade` Behavior |
|---|---|---|
| **Kit-managed** | `src/modules/registered.rs`, `src/policies/registered.rs`, `resources/js/types/generated/*.ts` (including `index.ts` and module barrels emitted for `installedModules`) | Regenerated deterministically and tracked by SHA-256 in `.kit/manifest.json` `managedFiles` |
| **User-owned / scaffolded** | `src/modules/mod.rs`, `src/modules/product.rs`, `src/modules/projects.rs`, custom user modules (e.g. `src/modules/custom_crm.rs`), `src/policies/mod.rs`, `src/policies/<mod>.rs`, `resources/js/pages/**`, `resources/js/types/<mod>.ts`, `resources/css/app.css` | **Never created, edited, overwritten, or hash-checked.** Missing upstream module scaffolds emit advisory `scaffoldNotices` entries only |

### 2.3 Validation, Conflict Handling, Backup Layout & Atomicity

1. **Pre-flight validation:**
   - Parses `.kit/manifest.json` (`schemaVersion == 1`, `appSlug`, `frontend` in `vue|react|svelte`, `accountMode`, `mailDriver`, strictly relative forward-slash paths without `.`/`..`/prefixes/backslashes).
   - Validates every `installedModules` entry exists in the registry and satisfies full dependency closure (`UnknownModule` / `MissingDependencies`).
   - Validates `billingProviders` entries are canonical (`stripe`, `abacate_pay`, `polar`, `woovi`), unique, and empty when `billing` is not installed (`InvalidManifest`).
   - Requires `src/modules/registered.rs` and `src/policies/registered.rs` to appear in `manifest.managedFiles` (`MissingManagedFile`).
2. **Desired managed comparison:**
   - Tracked file matching manifest hash: `filesUnchanged` if bytes equal desired output, otherwise queued for update.
   - Tracked file whose on-disk SHA-256 differs from manifest: conflict with `reason: "modified"`. Without `--overwrite-conflicts`, fails atomically with `UpgradeConflict` (zero writes). With `--overwrite-conflicts`: if bytes differ from desired output, backs up on-disk bytes and overwrites; if bytes already equal desired output, re-stamps `.kit/manifest.json` without creating a redundant backup and lists the path in `filesUnchanged`.
   - Tracked file missing on disk: conflict with `reason: "missing"`. With `--overwrite-conflicts`, recreates it with no backup entry.
   - Untracked generated TS DTO (legacy manifest): if bytes equal desired output, cleanly adopts into `managedFiles` (`filesUnchanged`); if bytes differ, conflict with `reason: "untracked"` (`expected: "untracked"`), backed up and overwritten only with `--overwrite-conflicts`.
   - Extra `manifest.managedFiles` entries outside `desired_managed`: preserved untouched if clean on disk; **fail closed with `InvalidManifest`** (even under `--overwrite-conflicts`) if drifted or missing, so `upgrade` never returns `ok: true` with an unresolvable conflict or `applied: false && upToDate: false`.
3. **Backup layout & safety:**
   - Created only when `overwrite_conflicts == true` and at least one conflicting file requires overwriting (`conflict_backups` non-empty).
   - Root path: `.kit/backups/<YYYYMMDDTHHMMSSZ>-v<sanitized_prev_version>` (ASCII alnum/`.`/`-`/`_` retained, others replaced with `-`, leading `.`/`-`/`_` stripped, `"unknown"` if empty).
   - Uses `fs::symlink_metadata` for collision detection (including dangling symlinks) and appends `-1`, `-2`, ... on collision.
   - Every backup path is validated via `validate_relative_path`.
4. **Transactional write order & symlink safety:**
   - `apply_changes` verifies no symlink traversal via `reject_symlink_path` before every create and update, and `ensure_parent_dirs` checks each intermediate component via `fs::symlink_metadata`.
   - Writes occur in strict order: (1) `backup_creates` sorted, then `managed_creates` sorted (`create_new_atomic`), (2) non-manifest `updates` (`write_atomic`), (3) `.kit/manifest.json` last (`write_atomic`).
   - On failure, updates roll back in reverse order. If restoring any original fails (`restore_failed = true`), newly created files (including backup copies) and directories are intentionally **preserved** on disk so recovery data is never deleted.
5. **Determinism & idempotency:**
   - Updates `.kit/manifest.json` `kitVersion` to `KIT_VERSION`, keeps `installedModules`, `billingProviders`, and `scaffoldFiles` arrays sorted, and stores `managedFiles` in a `BTreeMap`.
   - Manifest is skipped when rendered bytes match disk; re-running `upgrade` on a clean current app performs zero file writes and reports `applied: false, upToDate: true`.

### 2.4 Success JSON Schema (`UpgradePlan`)

```json
{
  "ok": true,
  "dryRun": false,
  "applied": true,
  "upToDate": false,
  "overwriteConflicts": false,
  "previousKitVersion": "0.1.0",
  "targetKitVersion": "0.1.0",
  "frontend": "vue",
  "installedModules": ["auth", "billing", "tenancy"],
  "filesToCreate": [],
  "filesToUpdate": [
    ".kit/manifest.json",
    "resources/js/types/generated/Money.ts",
    "src/modules/registered.rs",
    "src/policies/registered.rs"
  ],
  "filesUnchanged": ["resources/js/types/generated/AccountKind.ts"],
  "conflicts": [],
  "backups": [],
  "scaffoldNotices": []
}
```

Field notes:
- `filesToCreate` lists only managed application files to create (never `.kit/backups/...` paths).
- `backups` items have shape `{ "original": "<rel>", "backup": ".kit/backups/<ts>-v<ver>/<rel>", "sha256": "<hex>" }`.
- `scaffoldNotices` items have shape `{ "module": "<id>", "path": "<rel>", "status": "missing", "message": "<text>" }`.
- `conflicts` items have shape `{ "path": "<rel>", "expected": "<sha256|untracked>", "actual": "<sha256|missing>", "reason": "modified|missing|untracked" }`.

### 2.5 Conflict Error JSON Schema (`UpgradeConflict`)

```json
{
  "ok": false,
  "error": {
    "code": "UpgradeConflict",
    "message": "upgrade blocked by 2 conflicting managed file(s): resources/js/types/generated/Money.ts, src/modules/registered.rs. Re-run with `--overwrite-conflicts` to back up and overwrite them, or reconcile manually.",
    "conflicts": [
      {
        "path": "resources/js/types/generated/Money.ts",
        "expected": "<expected-sha256>",
        "actual": "<actual-sha256>",
        "reason": "modified"
      },
      {
        "path": "src/modules/registered.rs",
        "expected": "<expected-sha256>",
        "actual": "<actual-sha256>",
        "reason": "modified"
      }
    ]
  }
}
```

Other error codes emitted by `upgrade`: `ManifestNotFound`, `InvalidManifest`, `UnsupportedSchemaVersion`, `UnknownModule`, `MissingDependencies`, `MissingManagedFile`, `LockContended`, `ExportError`, `Io`.

---

## 3. `kit-cli doctor` Reference (for Wave 4.2 Doc Reconciliation)

### 3.1 Syntax, Flags & Exit Codes

```bash
kit-cli doctor --app <DIR> [--json]
```

- **Strictly read-only:** never acquires a lock, never creates `.kit/` or `.kit/.lock`, and never modifies any file.
- **Output:** prints pretty JSON (`--json`) or human checklist to **stdout** in both healthy and unhealthy cases.
- **Exit codes:** `0` when `healthy == true` (`errorCount == 0`); `1` when `healthy == false` (`errorCount > 0`).

### 3.2 Deterministic 6-Check Order

| # | Check ID | Status Values | What It Validates |
|---|---|---|---|
| 1 | `manifest_valid` | `ok` \| `error` | Parses `.kit/manifest.json`, validates schema/paths/frontend/accountMode/mailDriver, unknown `installedModules`, and canonical unique `billingProviders` (dependency closure is deferred to check #2) |
| 2 | `module_dependencies` | `ok` \| `error` \| `skipped` | Verifies every installed module's `depends_on` closure; emits `details: { "module", "missing": [...] }` on failure |
| 3 | `managed_files_integrity` | `ok` \| `error` \| `skipped` | Checks `src/modules/registered.rs` and `src/policies/registered.rs` are listed (`notListed`), verifies every `managedFiles` entry (`modified`, `missing`, `ioError`), checks live rendered `registered.rs` output (`outdated`, `renderError`), and flags unlisted missing `registered.rs` files (`missing`) |
| 4 | `scaffolds_present` | `ok` \| `error` \| `skipped` | Checks every expected user-owned module scaffold exists on disk via `is_file()` (`details: [{ "module", "path" }]`); never fails on user edits |
| 5 | `generated_types_sync` | `ok` \| `error` \| `skipped` | Re-exports expected DTOs into a temp dir and checks every file against disk (`missing`, `drifted`, `ioError`) and `manifest.managedFiles` (`untracked`, `manifestDrifted`) |
| 6 | `env_example_present` | `ok` \| `error` | Always runs (even if manifest is missing/invalid); checks `.env.example` exists via `is_file()` |

### 3.3 JSON Schema (`DoctorReport`)

```json
{
  "ok": true,
  "healthy": true,
  "appDir": "/path/to/app",
  "kitVersion": "0.1.0",
  "cliKitVersion": "0.1.0",
  "frontend": "vue",
  "installedModules": ["auth", "billing", "tenancy"],
  "errorCount": 0,
  "warningCount": 0,
  "checks": [
    {
      "id": "manifest_valid",
      "status": "ok",
      "message": "manifest is valid"
    },
    {
      "id": "module_dependencies",
      "status": "ok",
      "message": "module dependencies are satisfied"
    },
    {
      "id": "managed_files_integrity",
      "status": "ok",
      "message": "managed files are intact"
    },
    {
      "id": "scaffolds_present",
      "status": "ok",
      "message": "user-owned scaffolds are present"
    },
    {
      "id": "generated_types_sync",
      "status": "ok",
      "message": "generated TypeScript types are in sync"
    },
    {
      "id": "env_example_present",
      "status": "ok",
      "message": ".env.example is present"
    }
  ]
}
```

When `details` is `None`, the key is omitted (`skip_serializing_if = "Option::is_none"`). `DoctorStatus` serializes in lowercase: `"ok" | "warn" | "error" | "skipped"` (human output renders `[ok]`, `[warn]`, `[error]`, `[skipped]`).

---

## 4. Wave 3.2 Follow-Ups Resolved (`docs/phase-3/03-matrix-integration.md` §6.1)

1. **`tools/kit-cli/src/ops.rs:1945-1951`:** Tightened `new_with_templates` doc comment to note that `embedded_templates_for_frontend` performs base/overlay merging, `opts.frontend` inside `new_with_templates` controls module-page extension filtering, `Dockerfile`/`package*.json` patching, and manifest stamping, while generated TS DTO filtering depends on `installed_modules`.
2. **`tools/kit-cli/tests/generate_and_smoke.rs:738-893`:** Added `strip_override_version_suffix` and recursive `collect_override_dependency_names` (skipping `"."` keys while descending into `"."` object values, preserving leading scope `@`, stripping `@range` suffixes) plus unit test `package_json_dependency_names_walks_nested_overrides`.
3. **`tools/kit-cli/tests/generate_and_smoke.rs:1022-1102`:** Replaced weak substring checks on `security_headers.rs` with structural placement assertions verifying `script_src` splits once on `} else {`, debug runs `laravel::str::random(32)` -> `laravel::view::use_csp_nonce(&nonce)` -> `'nonce-{nonce}'` in order, production allows `'self'` and rejects `use_csp_nonce`/`'nonce-`/`'unsafe-inline'`/`'unsafe-eval'`/`127.0.0.1:5174`, and `laravel::view::use_csp_nonce(` occurs exactly once before `next.run(request)`.

---

## 5. Verification Matrix (`7f0fa23`)

| Command | Exit | Result | Timing |
|---|---:|---|---:|
| `cargo clippy -p kit-cli --all-targets -- -D warnings` | `0` | `0` warnings | `1.26s` |
| `KIT_CLI_RUN_NPM=1 cargo test -p kit-cli --locked` | `0` | **`60 passed; 0 failed; 0 ignored`** | `~2m 09s` (incl. compile) |

### 5.1 Per-Binary Test Breakdown (`7f0fa23`)

| Target | Passed | Failed | Ignored | Duration |
|---|---:|---:|---:|---:|
| `src/lib.rs` (`registry` 4 + `ops` 5) | 9 | 0 | 0 | `0.00s` |
| `src/main.rs` | 0 | 0 | 0 | `0.00s` |
| `tests/add_flow.rs` | 31 | 0 | 0 | `0.23s` |
| `tests/generate_and_smoke.rs` (incl. 12-cell 3-frontend matrix + nested `overrides` test) | 9 | 0 | 0 | `68.70s` |
| `tests/upgrade_flow.rs` | 11 | 0 | 0 | `52.98s` |
| Doc-tests (`kit_cli`) | 0 | 0 | 0 | `0.00s` |
| **Total** | **60** | **0** | **0** | — |

### 5.2 `tests/upgrade_flow.rs` Coverage Summary (11/11 PASS)

- `upgrade_preserves_customizations_across_all_three_frontends`: full E2E across **`vue`**, **`react`**, and **`svelte`** with 9 customized user files (`Dashboard.<ext>`, `Auth/Login.<ext>`, `resources/css/app.css`, `src/modules/custom_crm.rs`, `src/modules/mod.rs`, `src/modules/projects.rs`, `src/modules/product.rs`, `src/policies/mod.rs`, `src/policies/auth.rs`): simulated `kitVersion: "0.1.0"` drift -> `doctor` exit `1` -> `--dry-run` zero writes -> `upgrade` preserves all 9 files byte-for-byte -> `doctor` exit `0` -> `cargo check --all-targets` (`RUSTFLAGS="-D warnings"`) + `npm ci --no-audit --no-fund && npm run check` -> idempotent re-run (`upToDate: true`, tree & `(mtime, ino)` unchanged) -> hand-edited managed-file conflict atomic refusal -> `--dry-run --overwrite-conflicts` zero writes -> `--overwrite-conflicts` with exact byte/SHA-256 backups under `.kit/backups/` -> post-upgrade `kit-cli add storage/flags/admin` preserving all 9 files, passing `doctor`, `upToDate: true`, `cargo check --all-targets`, and `npm run check`.
- `upgrade_updates_prior_kit_version_and_surfaces_scaffold_notices` (`kitVersion: "0.0.9"` -> `KIT_VERSION` verified in manifest, missing policy/page emit `scaffoldNotices` without recreating, `doctor` flags `scaffolds_present`).
- `upgrade_legacy_manifest_adopts_clean_ts_and_flags_drifted_untracked_ts`.
- `upgrade_rejects_invalid_manifest_missing_deps_and_contended_lock`.
- `doctor_is_read_only_and_detects_all_failure_classes` (empty dir with no `.kit` created, human `[skipped]` output, corrupt manifest, dependency closure, missing scaffolds, modified `registered.rs`, drifted `Money.ts`, missing `.env.example`, unlisted missing `registered.rs`).
- `upgrade_backs_up_and_restores_modified_generated_index_types`.
- `upgrade_missing_registered_file_is_conflict_and_recreated_without_backup`.
- `upgrade_rejects_unresolvable_extra_manifest_entries_and_preserves_clean_extra`.
- `upgrade_sanitizes_manifest_version_in_backup_paths`.
- `doctor_detects_invalid_billing_unknown_modules_and_outdated_registered_files`.
- `upgrade_restamps_hash_mismatch_without_backup_when_disk_matches_desired`.

Unit tests in `tools/kit-cli/src/ops.rs` additionally verify `sanitize_version_for_backup_strips_path_traversal`, `choose_backup_root_in_suffixes_existing_directory`, `choose_backup_root_in_suffixes_dangling_symlink`, `reject_symlink_path_accepts_regular_and_missing_paths`, and `reject_symlink_path_rejects_intermediate_and_final_symlinks`.

---

## 6. Cross-Family Review Ledger & Non-Blocking Follow-Ups

All code changes (`5955a26`, `ee2ada2`, `d526edb`, `7f0fa23`) were authored by DeepSeek Flash workers (`pi / cproxy/ocgo/deepseek-v4.1-flash` and `pi / cproxy/ollama/deepseek-v4.1-flash`) with small coordinator polish (`65478d3`), and independently reviewed by **`antigravity / gemini-helium` (`thought_level: xhigh`)**:

| Review | Reviewer | Range | Verdict | Counts (B / M / m) | Resolution |
|---|---|---|---|---|---|
| Review #1 | `antigravity / gemini-helium` (`xhigh`) | `8c2f1eb..d526edb` | `CHANGES_REQUIRED` | `0 / 1 / 5` | Major #1 (extra `managedFiles` entries / `index.ts`) + Minors #2–#6 all fixed in R1 (`7f0fa23`) |
| Re-Check #1 | `antigravity / gemini-helium` (`xhigh`) | `d526edb..7f0fa23` | **`PASS`** | **`0 / 0 / 2`** | All 6 Review #1 findings verified `RESOLVED`; 2 non-blocking Minors logged below |

### 6.1 Non-Blocking Follow-Ups

1. **Re-Check #1 Minor #1 (`tools/kit-cli/src/ops.rs:3022-3049`):** `reject_symlink_path` checks `target.strip_prefix(app_dir)` without explicitly rejecting non-`Component::Normal` components (unreachable today because manifest keys and backup paths pass `validate_relative_path` and exported DTO names are single `.ts` filenames).
2. **Re-Check #1 Minor #2 (`tools/kit-cli/src/ops.rs:2903-2919`):** When `restore_failed` is `true`, `apply_changes` correctly keeps backup files and created dirs on disk, but returns only the original `err` without appending the failed restore error(s).

---

## 7. Explicitly Not Verified / Notes

- Full 19-crate workspace PG 17 test suite was not re-run in this wave because zero files under `crates/` or `templates/` were modified (all changes are strictly under `tools/kit-cli/**` and `docs/phase-4/01-upgrade-cli.md`).
- No `git push` executed; `feat/p4-upgrade-cli` stays local for Captain integration into `main`.
