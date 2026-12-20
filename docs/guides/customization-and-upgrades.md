# Customization and upgrades

How to extend a generated `laravel-rust-kit` application without fighting the generator, and how to
move a generated application forward across `kit-*` and `laravel-rust` releases.

Everything below is verified against the integrated `v1.0` tree (`main` with all Phase 4 workstreams
integrated): `kit-cli` version `0.1.0` (`tools/kit-cli/Cargo.toml`, `version.workspace = true`),
`laravel-rust = "=0.4.0"` (`Cargo.toml`, `templates/vue-shell/Cargo.toml.tmpl`), and PostgreSQL 17.

Related: [self-hosting and deployment](./self-hosting-and-deployment.md),
[supported vs deferred capabilities](./supported-vs-deferred.md), [PRODUCT.md](../../PRODUCT.md),
[ARCHITECTURE.md](../../ARCHITECTURE.md), [ROADMAP.md](../../ROADMAP.md).

---

## 1. Ownership boundaries

A generated application contains three kinds of files. Only the first kind is a hard boundary; the
other two are conventions the tooling relies on.

### 1.1 Kit-managed — hash-protected, do not edit

| File | Why it is protected |
|---|---|
| `src/modules/registered.rs` | The generated module list: `configure_app`, `configure_auth`, `register_web_routes`, `register_public_routes`, `export_module_types`, navigation and permission wiring for exactly the installed modules. |
| `src/policies/registered.rs` | The generated policy list, declared as `pub mod registered;` next to your own policy modules. |
| `resources/js/types/generated/*.ts` | The generated Rust → TypeScript DTOs: `index.ts` plus one file per DTO emitted for `installedModules`, tracked in `manifest.managedFiles` by `new`, `add` and `upgrade` (standalone `export-types` exports all modules without updating any manifest). |

Every path above is recorded in `.kit/manifest.json` under `managedFiles` as `path → sha256 hex`.
`manifest.rs` models that map as `BTreeMap<String, String>`, so the file order is deterministic in
every diff.

Any `kit-cli add` and any `kit-cli upgrade` recomputes the SHA-256 of each managed
file **before** touching the app. `add` stops at the first mismatch with
`KitError::CustomizedManagedFile`; `upgrade` reports the same drift as an `UpgradeConflict` (exit
`1`, zero writes — see §3.2):

```text
managed file `src/modules/registered.rs` was modified: expected sha256 <expected>, actual <actual>.
Reconcile manually: move custom providers to `src/modules/mod.rs` (or custom policies to
`src/policies/mod.rs`) and restore the generated `src/modules/registered.rs`, then retry.
```

A managed file that is **missing** raises the same error with `actual: "missing"`.

**The correct place for your code:**

- custom service providers → `src/modules/mod.rs` (`AppModulesServiceProvider`) or
  `src/modules/product.rs` (`AppProductServiceProvider`);
- custom policies → `src/policies/mod.rs` (trait `Policy`, `Decision`, `enforce`) and your own
  `src/policies/<module>.rs`;
- custom routes → `src/routes/web.rs`, `src/routes/api.rs`.

`src/modules/mod.rs` boots `registered::RegisteredModulesProvider` first and then your
`product::AppProductServiceProvider`, so hand-written providers never need to know which kit modules
are installed.

### 1.2 Kit-generated / synchronized

| Path | Owner | How it is kept correct |
|---|---|---|
| `.kit/manifest.json` | `kit-cli` | `schemaVersion: 1`, camelCase keys (`kitVersion`, `appSlug`, `frontend`, `accountMode`, `mailDriver`, `billingProviders`, `installedModules`, `managedFiles`, `scaffoldFiles`). Serialized with `BTreeMap` so it is byte-stable, and written under the exclusive `.kit/.lock` (a second concurrent `kit-cli` fails with `LockContended` instead of interleaving writes). |
| `resources/js/types/generated/*.ts` | `ts-rs 12.0.1` | Deterministic Rust → TypeScript contract export. Regenerate with `cargo run --bin export_types` (writes `resources/js/types/generated/`) or `kit-cli export-types --out <dir>`. Commit the result: CI runs `cargo run --locked --bin export_types` then `git diff --exit-code resources/js/types/generated`. |
| `src/config/kit.rs` | `kit-cli new` | Compile-time product metadata: `APP_NAME`, `ACCOUNT_MODE`, `MAIL_DRIVER`, `BILLING_PROVIDERS`, `DEFAULT_LOCALE` (`"en"`), `DEFAULT_TIMEZONE` (`"UTC"`). These are deliberately **not** runtime env vars, so a deployment cannot silently disagree with the compiled account mode or provider list. One exception: `APP_NAME` is also readable from the environment — `src/app.rs` only falls back to `kit::APP_NAME` when `APP_NAME` is unset. |

`resources/js/types/generated/*.ts` **are** tracked in `manifest.managedFiles`: `index.ts` plus one
file per DTO emitted for `installedModules`, written and tracked by `kit-cli new`, `kit-cli add` and
`kit-cli upgrade` (while `kit-cli export-types --out <dir>` writes the all-module DTO set without
updating any manifest). A hand edit is therefore visible drift —
`kit-cli doctor` fails `generated_types_sync` and `kit-cli upgrade` reports the file as a `modified`
conflict (resolved only by restoring the bytes or by `--overwrite-conflicts`). The CI
`git diff --exit-code` step stays the authoritative check, so treat that directory as read-only in
practice.

### 1.3 User-owned — never overwritten by `kit-cli`

`kit-cli` writes only paths that do not exist (a plan is refused with `FileConflict` listing every
existing target). Everything here belongs to you:

- `src/modules/mod.rs`, `src/modules/product.rs`, `src/modules/projects.rs` (a **replaceable sample
  domain**: delete the module, its migration and its page and nothing in `kit-core` or the `kit-*`
  crates breaks);
- `src/policies/mod.rs` and your `src/policies/<module>.rs`. Decide with
  `actor.has_permission("...")`, never by comparing role labels: kit modules ship coarse
  permissions (`notes.view`, `billing.manage`, `storage.write`, …) and a product narrows them here,
  after the route has matched;
- `src/routes/web.rs`, `src/routes/api.rs`;
- `resources/js/{pages,components,layouts,lib,composables,hooks}/**`, `resources/css/app.css`;
- `database/migrations/**` (your own files, plus the sample `projects` migration if you keep it);
- `src/http/**`, `src/config/*.rs` other than `kit.rs`, `public/**`, `compose.yaml` overrides,
  `.env`.

---

## 2. Exact CLI workflows

`kit-cli` exposes six subcommands: `new`, `add`, `status`, `upgrade`, `doctor` and `export-types`.
Every command that reads a generated application takes `--app <dir>`; `new` takes the target
directory positionally and `export-types` takes `--out <dir>`.

### 2.1 `kit-cli new <dir>`

| Flag | Default | Meaning |
|---|---|---|
| `<dir>` (positional) | required | Target directory. Must be empty or absent (`TargetNotEmpty` otherwise). |
| `--name <NAME>` | directory basename | Display name; `appSlug` is derived and validated (lowercase ASCII, starts with `a-z`, `-`/`_` allowed). |
| `--account-mode <MODE>` | `both` | `personal`/`personal_only`, `organizations`/`organizations_only`, `both`. |
| `--modules <A,B>` | none | Comma-separated ids: `admin`, `api`, `auth`, `billing`, `flags`, `mcp`, `notifications`, `oauth`, `privacy`, `storage`, `tenancy`. |
| `--billing-providers <A,B>` | none | `stripe`, `abacate_pay`, `polar`, `woovi`. |
| `--mail-driver <DRIVER>` | `log` | `log`, `smtp`, `resend`, `ses`. |
| `--frontend <FRONTEND>` | `vue` | `vue`, `react`, `svelte`. |
| `--kit-path <PATH>` | none | Local `laravel-rust-kit` checkout; kit dependencies become `{ path = "<PATH>/crates/kit-*" }` instead of `{ version = "0.1.0" }`. |
| `--dry-run` | off | Print the plan, write nothing. |
| `--json` | off | Machine-readable plan (`ok`, `dryRun`, `applied`, `targetDir`, `appName`, `appSlug`, `frontend`, `accountMode`, `mailDriver`, `billingProviders`, `installedModules`, `filesToCreate`). |

```shell
cargo run -p kit-cli -- new ./acme \
  --name "Acme" \
  --frontend svelte \
  --account-mode organizations \
  --modules auth,tenancy,billing,storage,privacy,notifications,admin,api,mcp \
  --billing-providers stripe,woovi \
  --mail-driver smtp \
  --kit-path /srv/laravel-rust-kit
```

`new` rewrites every `kit-app` token in the template `Dockerfile` (binary name, `COPY`, `strip` and
`ENTRYPOINT`/`CMD`) to your `appSlug`, and for `--frontend svelte` patches the frontend stage to
`COPY tsconfig.json vite.config.ts components.json svelte.config.js ./`. `compose.yaml` is copied
verbatim: it keeps the `image: kit-app:local` tag and the `kit-app-postgres-data` volume name, so
rename those two by hand if you want them to carry the app slug.

Without `--kit-path` the generated `Cargo.toml` pins `kit-core` and every added module as
`version = "0.1.0"`. Those crates are `publish = false` in this repository, so today that resolves
only after you publish them yourself — see
[§3 of the self-hosting guide](./self-hosting-and-deployment.md#3-vendoring-kit-crates-for---kit-path-apps).

### 2.2 `kit-cli add <module> --app <dir>`

| Flag | Default | Meaning |
|---|---|---|
| `<module>` (positional) | required | Module id to install. |
| `--app <DIR>` | required | Generated application directory (must contain `.kit/manifest.json`). |
| `--billing-providers <A,B>` | `stripe,abacate_pay` | Only valid when adding `billing`; replaces the manifest's provider list. Passing it for any other module is `InvalidOption`. |
| `--dry-run` | off | Print the plan, write nothing. |
| `--json` | off | Machine-readable plan. |

`prepare_add` validates everything in this order and writes nothing until the whole plan is in memory:

1. manifest exists, parses, has `schemaVersion == 1`, and every recorded path is a safe relative
   path (`ManifestNotFound`, `InvalidManifest`, `UnsupportedSchemaVersion`);
2. module id is known (`UnknownModule`, listing the available ids);
3. billing provider selection — only for `billing`, defaulting to `stripe,abacate_pay`
   (`UnknownModule`, `InvalidOption`);
4. module not already installed (`AlreadyInstalled`);
5. `depends_on` satisfied (`MissingDependencies`). Current graph: `auth` → none; `tenancy` →
   `auth`; `flags` → `auth`; `storage` → `auth`; `admin` → `auth, flags`; `api` → `tenancy`;
   `mcp` → `api`; `billing`/`oauth`/`notifications` → `tenancy`; `privacy` → `storage`;
6. every `managedFiles` entry matches its recorded SHA-256 — both registration files and each
   generated DTO (`CustomizedManagedFile`);
7. no scaffold target already exists (`FileConflict`, listing every clashing path);
8. `Cargo.toml` parses and does not already declare the crate or its provider crates
   (`CargoToml`, `CargoDependencyConflict`).

Then it rewrites the managed files, appends the manifest entry, adds the dependency line and
creates the module's scaffold files under the `.kit/.lock` guard.

```shell
cargo run -p kit-cli -- add billing --app ./acme --billing-providers polar,woovi --dry-run --json
cargo run -p kit-cli -- add billing --app ./acme --billing-providers polar,woovi
```

### 2.3 `kit-cli status --app <dir>`

Human output reports `app`, `kitVersion`, `frontend`, `accountMode`, `mailDriver`, billing
providers, installed modules, `managed files clean: <bool>` and one `ok`/`MODIFIED` line per managed
file. `--json` emits the same fields. This is the fastest way to find out why an `add` was refused.

### 2.4 `kit-cli export-types --out <dir>`

Writes the `.ts` files plus `index.ts` for `kit-core` **and all eleven modules** (sorted, deduped),
independent of what the app installed. `--json` returns `{ ok, outDir, files }`.

Inside a generated application, prefer the local bin, which exports only the modules actually
installed:

```shell
cargo run --bin export_types     # writes resources/js/types/generated/
```

### 2.5 Error codes

Every failure maps to a stable `code` in `--json` mode (see `KitError::to_json`), so scripts can
branch without parsing prose.

| Code | Meaning | Fix |
|---|---|---|
| `CustomizedManagedFile` | Any `manifest.managedFiles` entry (`src/modules/registered.rs`, `src/policies/registered.rs`, or `resources/js/types/generated/*.ts`) no longer matches its recorded SHA-256 (or is missing). | Move your code out of the managed file, `git checkout` it, retry. |
| `UpgradeConflict` | `kit-cli upgrade` found managed files whose on-disk bytes differ from the rendered output (`conflicts[]` with `reason: modified \| missing \| untracked`). Nothing was written. | Re-run with `--overwrite-conflicts` to back the files up under `.kit/backups/` and overwrite them, or reconcile them by hand (§3.2). |
| `MissingDependencies` | `missing[]` lists the ids that are not installed yet. | `kit-cli add` the dependencies first, in dependency order. |
| `AlreadyInstalled` | The module id is already in `installedModules`. | Nothing to do; inspect `status`. |
| `FileConflict` | `paths[]` lists scaffold targets that already exist. | Delete or move your version of those files, retry. |
| `CargoDependencyConflict` | `Cargo.toml` already declares the crate (or a provider crate). | Remove the hand-added dependency line; `kit-cli` owns it. |
| `UnsupportedSchemaVersion` | `schemaVersion != 1`. | Generate the app with a `kit-cli` that matches the manifest. |
| `LockContended` | Another `kit-cli` holds `.kit/.lock`. | Wait for it to finish; the lock is a non-blocking `try_lock`. |
| `ManifestNotFound` / `InvalidManifest` | Not a generated app, or the manifest was edited by hand. | Restore `.kit/manifest.json` from version control. |
| `UnknownModule` | `available[]` lists the valid ids. | Pick one from that list. |
| `MissingManagedFile` | `managedFiles` in the manifest lacks one of the two registration files. | Restore the manifest entry; it is part of the generated state. |
| `MissingTemplate` | The embedded template slice for that module/scaffold is absent. | Rebuild `kit-cli` from a complete checkout (`build.rs` embeds `templates/*`). |
| `TargetNotEmpty` | `kit-cli new` target directory already has content. | Point at an empty path. |
| `InvalidOption` | Bad `--account-mode`, `--frontend`, `--mail-driver`, billing provider, or app slug. | See §2.1. |
| `CargoToml` / `Io` / `ExportError` | Parse, filesystem or `ts-rs` failure. | Fix the reported path/permission. |

---

## 3. `kit-cli upgrade` and `kit-cli doctor`

`upgrade` re-renders everything the kit owns — the two registration files and every generated
TypeScript DTO — for the modules the application already installed. `doctor` is the independent,
strictly read-only second opinion that answers "is this generated app still self-consistent?".

### 3.1 `kit-cli upgrade --app <dir> [--dry-run] [--json] [--overwrite-conflicts]`

| Flag | Default | Meaning |
|---|---|---|
| `--app <DIR>` | required | Generated application directory containing `.kit/manifest.json`. |
| `--dry-run` | off | Compute and print the plan. Creates no `.kit/`, no `.kit/.lock` and no backups, and modifies no file. |
| `--json` | off | Pretty-printed JSON on stdout on success, on stderr on failure. |
| `--overwrite-conflicts` | off | Back up conflicting managed files whose on-disk bytes differ from the rendered output, then overwrite them. |

Exit codes: `0` when the upgrade was applied, when the app is already current (`upToDate: true`), or
when `--dry-run` produced a plan; `1` on any validation, conflict, missing-registration, lock,
export, or I/O error.

Locking: a non-dry-run `upgrade` acquires `.kit/.lock` — creating that file when `.kit/` already
exists — before reading `.kit/manifest.json`, so two concurrent upgrades cannot interleave; the second
fails with `LockContended`. `--dry-run` and `doctor` never create `.kit/` or `.kit/.lock`.

The desired kit-managed set written to `manifest.managedFiles` is:

- `src/modules/registered.rs`
- `src/policies/registered.rs`
- `resources/js/types/generated/*.ts` — `index.ts` included, plus the module barrels emitted for
  `installedModules`

Everything else is user-owned and never created, edited, overwritten or hash-checked by `upgrade`:
`src/modules/{mod,product,projects}.rs`, custom modules, `src/policies/{mod,<module>}.rs`,
`resources/js/pages/**`, `resources/js/types/<module>.ts`, `resources/css/app.css`. A missing upstream
scaffold is reported as an advisory `scaffoldNotices` entry, never recreated.

### 3.2 Conflicts, backups and atomicity

- A tracked file whose on-disk SHA-256 differs from the manifest is a `modified` conflict. Without
  `--overwrite-conflicts` the upgrade **fails atomically with `UpgradeConflict` and writes nothing**
  (exit `1`).
- With `--overwrite-conflicts` the on-disk bytes are first copied to
  `.kit/backups/<YYYYMMDDTHHMMSSZ>-v<sanitized-prev-version>[-N]/<relative path>` and then
  overwritten. The version segment keeps ASCII `A-Za-z0-9._-` (everything else becomes `-`), trims
  leading `.`/`-`/`_` (falling back to `"unknown"` if empty), and appends `-1`, `-2`, … when the
  directory already exists. A conflicting file that already equals
  the rendered bytes only gets its `.kit/manifest.json` hash re-stamped; no redundant backup is made.
- A tracked managed file that is **missing** on disk is a `missing` conflict and is recreated without
  a backup.
- A generated DTO present on disk but absent from a legacy manifest is `untracked`: adopted when its
  bytes match the rendered output, otherwise a conflict resolved by `--overwrite-conflicts`.
- Extra `manifest.managedFiles` entries with no rendered counterpart are left untouched while they are
  clean, and **fail closed with `InvalidManifest`** when drifted or missing. `--overwrite-conflicts`
  does not override that: `upgrade` never reports `ok: true` next to an unresolvable conflict.
- Writes happen in order — creates, then updates, then `.kit/manifest.json` last — and a failure rolls
  the updates back in reverse order. If a rollback restore itself fails, created files and backups are
  deliberately kept on disk so recovery data is never destroyed.

Re-running `upgrade` on a clean, current app performs zero writes and reports
`applied: false, upToDate: true`.

### 3.3 `--json` success envelope (`UpgradePlan`)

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

- `filesToCreate` lists only managed application files; `.kit/backups/...` paths never appear there.
- `backups[]` entries are `{ "original", "backup", "sha256" }`.
- `scaffoldNotices[]` entries are `{ "module", "path", "status": "missing", "message" }`.
- `conflicts[]` entries are `{ "path", "expected", "actual", "reason" }`, where `expected` is a
  SHA-256 or `"untracked"`, `actual` is a SHA-256 or `"missing"`, and `reason` is
  `modified` / `missing` / `untracked`.

### 3.4 `--json` conflict envelope (`UpgradeConflict`)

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

Other codes `upgrade` can emit: `ManifestNotFound`, `InvalidManifest`, `UnsupportedSchemaVersion`,
`UnknownModule`, `MissingDependencies`, `MissingManagedFile`, `LockContended`, `ExportError`, `Io`.

```shell
kit-cli upgrade --app ./acme --dry-run --json
kit-cli upgrade --app ./acme                       # apply
kit-cli upgrade --app ./acme --overwrite-conflicts # back up, then overwrite
```

### 3.5 `kit-cli doctor --app <dir> [--json]`

Strictly read-only: it never locks, never creates `.kit/` or `.kit/.lock`, and never writes a file. It
prints pretty JSON (`--json`, a `DoctorReport`) or a human checklist to **stdout** whether the app is
healthy or not, and exits `0` when `healthy == true` (`errorCount == 0`) or `1` when `errorCount > 0`.

The six checks always run in this order:

| # | Check id | Statuses | Validates |
|---|---|---|---|
| 1 | `manifest_valid` | `ok` \| `error` | `.kit/manifest.json` parses, has a supported schema version, safe relative paths, a valid `frontend`/`accountMode`/`mailDriver`, known `installedModules`, and canonical unique `billingProviders` |
| 2 | `module_dependencies` | `ok` \| `error` \| `skipped` | Every installed module's `depends_on` closure |
| 3 | `managed_files_integrity` | `ok` \| `error` \| `skipped` | Both registration files are listed and every `managedFiles` entry is unmodified (`modified`/`missing`/`ioError`/`notListed`), unlisted missing `registered.rs` files are flagged (`missing`), and the live rendered `registered.rs` matches what is on disk (`outdated`/`renderError`) |
| 4 | `scaffolds_present` | `ok` \| `error` \| `skipped` | Every expected user-owned module scaffold exists; user edits never fail this check |
| 5 | `generated_types_sync` | `ok` \| `error` \| `skipped` | Every expected DTO exists on disk and matches its rendered bytes (`missing`/`drifted`/`ioError`) and its `manifest.managedFiles` hash (`untracked`/`manifestDrifted`) |
| 6 | `env_example_present` | `ok` \| `error` | `.env.example` exists — always runs, even when the manifest is missing or invalid |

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
    { "id": "manifest_valid", "status": "ok", "message": "manifest is valid" },
    { "id": "module_dependencies", "status": "ok", "message": "module dependencies are satisfied" },
    { "id": "managed_files_integrity", "status": "ok", "message": "managed files are intact" },
    { "id": "scaffolds_present", "status": "ok", "message": "user-owned scaffolds are present" },
    { "id": "generated_types_sync", "status": "ok", "message": "generated TypeScript types are in sync" },
    { "id": "env_example_present", "status": "ok", "message": ".env.example is present" }
  ]
}
```

`status` serializes lowercase (`ok`, `warn`, `error`, `skipped`) and the human checklist prints
`[ok]`, `[warn]`, `[error]`, `[skipped]`. A check's `details` key is omitted when there is nothing to
add; on failure it carries the offending module/`path`/`reason`. A report is still emitted — and
the command still prints to stdout — when the app is unhealthy; the only difference is the exit code.

```shell
kit-cli doctor --app ./acme --json
kit-cli doctor --app ./acme
```

`doctor` is the safe default for CI and for bug reports: it cannot change the app, so running it on a
customer checkout costs nothing.

---

## 4. Upgrading dependencies

### 4.1 Pinning strategy

- `laravel-rust` is pinned exactly, never with a caret: `laravel-rust = "=0.4.0"`. An exact pin is
  what makes a rebuild reproducible when upstream publishes a patch that changes a contract.
- `kit-*` crates are `version = "0.1.0"` from this workspace (`publish = false`) or path
  dependencies when generated with `--kit-path`. Path dependencies intentionally float: they track
  the checkout you point at.
- `Cargo.lock` and `package-lock.json` are **committed** in generated applications (they are part of
  the embedded template) and in this repository. `cargo build --release --locked` and
  `npm ci` in the `Dockerfile` both fail rather than silently re-resolve.
- Transitive TLS/crypto crates must stay pure Rust: `rustls` + `aws-lc-rs`, no `native-tls`, no
  `openssl-sys`.

### 4.2 Procedure

1. **Read upstream first.** `laravel/rust-framework` `CHANGELOG.md` and `docs/upgrade.md` for the
   target version, plus recheck the open proposals that affect this kit: `#1267` (API
   resource/OpenAPI), `#1142` (MCP), `#631` (Wayfinder), `#309` (JSON translation). Treat open
   proposals as unshipped.
2. **Bump in one place.** In a generated app the single `Cargo.toml` holds the `laravel-rust` pin; in
   this repository it is `[workspace.dependencies]` in the root `Cargo.toml`.
3. **Regenerate the contracts.**
   ```shell
   cargo run --bin export_types        # or: cargo run -p kit-cli -- export-types --out resources/js/types/generated
   git diff --stat resources/js/types/generated
   ```
   Review the DTO diff before committing it; a renamed field is a frontend break.
4. **Move the pin, then re-resolve.** With an exact pin you cannot bump in the lockfile alone: edit
   `laravel-rust = "=0.4.0"` to the new `=0.4.x` first, then
   ```shell
   cargo update -p laravel-rust
   npm install        # only when package.json changed; otherwise keep package-lock.json untouched
   ```
   and commit the resulting `Cargo.lock`. Never hand-edit `Cargo.lock`.
5. **Run the verification bar.** All five must pass, with `--locked` so nothing re-resolves:
   ```shell
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test --locked
   npm run check                                          # typecheck + production build
   cargo tree --locked | grep -E '(native-tls|openssl-sys|ring|openssl) v'
   ```
   The last command must print **nothing**. In this repository the same gate adds `--workspace`
   (`cargo tree --workspace --locked | grep -E '(^| )(native-tls|openssl-sys|ring|openssl) v'`) and
   is reported as `ZERO_FORBIDDEN_DEPS` in
   [`docs/phase-3/03-matrix-integration.md`](../phase-3/03-matrix-integration.md).
6. **Commit** `Cargo.toml`, `Cargo.lock`, the regenerated DTOs and the lockfile changes in one
   commit, so a bisect never sees a half-upgraded tree.

### 4.3 Frontend typecheck scripts

`npm run check` is `npm run typecheck && npm run build` in every template; `typecheck` differs per
frontend:

| Frontend | `npm run typecheck` |
|---|---|
| Vue (`--frontend vue`) | `vue-tsc --noEmit` |
| React (`--frontend react`) | `tsc --noEmit` |
| Svelte (`--frontend svelte`) | `svelte-check --tsconfig ./tsconfig.json` |

After a DTO change also run the Inertia page smoke for the frontend you ship: `GET /` must return
`data-page="app"` and a Vite manifest with no missing-entry error.

---

## 5. Breaking-change playbook

When upstream removes or renames something the kit wraps:

1. **Classify the change** against the four boundaries from §1: managed file rendering, template
   source, crate API, or upstream framework API. Only the last two need code changes in this
   repository.
2. **Re-snapshot the generated state.** `kit-cli status --app <dir>` must report
   `managed files clean: true` before you attempt anything. If it does not, reconcile §1.1 first:
   an upgrade on top of a customized managed file has no defined merge.
3. **Diff the plan, not the tree.** Run `kit-cli upgrade --app ./my-app --dry-run --json` and
   `kit-cli doctor --app ./my-app --json` (§3) before touching anything, then diff the generated app
   against a fresh `kit-cli new` of the same configuration and read `Cargo.lock` plus the DTO diff.
4. **Stage the database first.** On a staging clone of production:
   ```shell
   DATABASE_ADMIN_URL=postgres://migrator_admin:...@staging:5432/app \
     cargo run -- migrate:status --database admin
   DATABASE_ADMIN_URL=... cargo run -- migrate --database admin --force
   ```
   Record the applied count and compare with the production baseline (Phase 3 smoke: `26`
   migrations, `46` public tables, `21` with RLS).
5. **Expand → migrate → contract.** Within one release: add nullable columns/tables and backfill;
   switch reads and writes; only drop or narrow in a *later* release, after the previous version can
   no longer be scheduled.
6. **Roll back by artifact, not by downgrade.** Keep the previous image tag **and** the
   pre-migration database snapshot; rolling back means redeploying the old image against a database
   restored to that snapshot. Downgrading `laravel-rust` in place is a forward upgrade in disguise:
   run steps 1–5 for the lower version and treat any schema change as a new migration.
7. **Watch the webhook queues** for the first hours after the deploy —
   `billing_webhook_events` rows stuck in a pending state are the earliest signal that a provider
   contract moved.

---

## 6. PostgreSQL 17 dual-role migration procedure

### 6.1 Two roles, two URLs

| Role | Attributes | Used by | DSN |
|---|---|---|---|
| `migrator_admin` | `LOGIN NOSUPERUSER BYPASSRLS`, owns the schema and every table | migrations, audited platform-admin reads | `DATABASE_ADMIN_URL` |
| `app_user` | `LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT`, DML only, no membership in `migrator_admin` | every request, worker and scheduler | `DATABASE_URL` |

`DATABASE_URL` is the default connection with **no local-socket fallback**: `compose.yaml` enforces
`${DATABASE_URL:?DATABASE_URL must be set}` at container boot, while the bare binary serves `/up`
(`200`) and fails closed on `/ready` (`503 {"status":"degraded","database":"unavailable"}`).
`DATABASE_ADMIN_URL` is optional and, when set, is
registered as the named `admin` connection (`templates/vue-shell/src/config/database.rs`).

```shell
cargo run -- migrate --database admin --force     # DDL as migrator_admin
DATABASE_URL=postgres://app_user:...@host:5432/app cargo run -- serve --host 0.0.0.0 --port 8000
```

`migrate`, `migrate:fresh`, `migrate:status` and `db:seed` all accept `--database <CONNECTION>`;
`--force` is what skips the production confirmation prompt. `migrate --seed` / `--seeder <NAME>`
and `db:seed [NAME]` only work after you add a `#[seeder]`-annotated function — the generated
template ships no seeder, so a fresh app has nothing to run.

Least privilege is verifiable, not aspirational. As `app_user`:

- `SELECT`/`INSERT`/`UPDATE`/`DELETE` on `public.migrations` (the framework ledger, named
  `migrations`, not `_migrations`) → `SQLSTATE 42501`;
- `UPDATE`/`DELETE` on `kit_audit_events` → `SQLSTATE 42501` (the table is append-only via trigger);
- `SET ROLE migrator_admin` → `SQLSTATE 42501`;
- `CREATE TABLE` → `SQLSTATE 42501`.

The exact role/grant SQL is in
[self-hosting §4](./self-hosting-and-deployment.md#4-postgresql-17-dual-role-setup).

### 6.2 Expand/contract during a rolling deploy

Never drop or rename a column in the release that stops reading it.

1. **Expand** — additive DDL only (`ADD COLUMN ... NULL`, new tables, new indexes). Old and new
   containers both work.
2. **Dual-write** — the new release writes both the old and the new shape; backfill in batches
   (`UPDATE ... WHERE new_col IS NULL LIMIT n`) or from the application.
3. **Switch reads** to the new shape; keep the old shape written.
4. **Contract** in a *later* release: drop the old column/table, add `NOT NULL`, add the unique
   index — after no running container can reference it.

The `migrations` ledger (`public.migrations`; `laravel-rust 0.4.0` does not name it `_migrations`) makes
each file run exactly once per database, so a migration body need
**not** be re-runnable. Keep the guards conditional only where the DDL touches shared state — role
existence (`pg_roles`) and constraint existence (`pg_constraint`) — as the sample `projects`
migration does, because those statements also run against databases where the tenancy tables or the
`app_user` role do not exist.

### 6.3 Migration timestamp prefixes

`laravel-rust-database 0.4.0` sorts migrations by **full migration name** through a `BTreeMap`
(`MigrationsInternals::by_name`), not by a parsed integer prefix. Migrations from different crates
therefore coexist as long as the full names differ:

```text
2026_12_19_000000_create_framework_tables          (framework)
2026_12_20_000030_create_storage_objects           (kit-storage)
2026_12_20_000080_create_projects_table            (sample domain, user-owned)
```

Use a distinct `YYYY_MM_DD_NNNNNN_` prefix per crate and leave room between numbers; the only hard
failure is registering the same name twice
(`migrations are registered more than once: <names>`).

### 6.4 RLS template for a new tenant-owned table

Copy this for every table that carries `account_id`. It matches `projects` and the Phase 2 modules:
`ENABLE` + `FORCE ROW LEVEL SECURITY`, fail-closed policy, `PUBLIC` revoked, `app_user` grants only
when the role exists.

```rust
tx.query(
    "CREATE TABLE notes (
        id UUID PRIMARY KEY,
        account_id UUID NOT NULL,
        body TEXT NOT NULL,
        created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
    )",
)
.statement()
.await?;

tx.query("ALTER TABLE notes ENABLE ROW LEVEL SECURITY;").statement().await?;
tx.query("ALTER TABLE notes FORCE ROW LEVEL SECURITY;").statement().await?;

// NULLIF(..., '') makes both "never set" and "reset to empty" evaluate to NULL,
// so the comparison fails closed instead of matching any row.
tx.query(
    "CREATE POLICY tenant_isolation ON notes
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);",
)
.statement()
.await?;

tx.query("REVOKE ALL ON notes FROM PUBLIC;").statement().await?;

tx.query(
    "DO $$
    BEGIN
        IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
            GRANT SELECT, INSERT, UPDATE, DELETE ON notes TO app_user;
        END IF;
    END
    $$;",
)
.statement()
.await?;
```

Rules that come with it:

- `FORCE ROW LEVEL SECURITY` matters because `migrator_admin` owns the tables: without `FORCE`, the
  owner bypasses its own policies.
- The tenant GUC is set by `kit_core::tenancy::with_tenant_tx`; do not read
  `app.current_account_id` from anywhere else, and never `SET` it outside a transaction (a
  non-transactional `SET` leaves it empty, which the policy treats as "no rows").
- Grant DML only. `TRUNCATE`, `TRIGGER` and `REFERENCES` stay denied for `app_user`.
- Platform-admin bypass lives on the `admin` connection and never in the request path.
- Add the unique index a lookup needs *before* the FK, and let `migrate --database admin --force`
  own the ordering.
