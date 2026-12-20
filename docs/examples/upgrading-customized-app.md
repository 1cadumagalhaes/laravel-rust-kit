# Example: Upgrading a Customized App

A runnable walkthrough of the normal customization and upgrade path: scaffold a
minimal app, customize source-owned files safely, add modules incrementally, hit
and recover from a managed-file conflict, and verify everything after an
upgrade preview.

Related: [README.md](../../README.md) · [Customization and upgrades guide](../guides/customization-and-upgrades.md) · [Lean internal tool example](./lean-internal-tool.md) · [Full SaaS example](./full-saas-multi-billing.md) · [Phase 2 integration report](../phase-2/06-integration.md)

## Prerequisites

Rust 1.99+, Node.js 24, and Docker with Compose v2 (optional for this
walkthrough; the compile/type checks below don't require a running database).
Build `kit-cli` and put it on `PATH`:

```bash
export KIT_ROOT=/absolute/path/to/laravel-rust-kit
(cd "$KIT_ROOT" && cargo build -p kit-cli --locked)
export PATH="$KIT_ROOT/target/debug:$PATH"
```

## Step 1 — Scaffold a minimal app

```bash
kit-cli new my-app \
  --account-mode both \
  --modules auth \
  --mail-driver log \
  --frontend vue \
  --kit-path "$KIT_ROOT"

kit-cli status --app ./my-app --json
```

Expected status: `installedModules: ["auth"]`, `frontend: "vue"`,
`accountMode: "both"`, `mailDriver: "log"`, and `managedFilesClean: true`. The
kit-managed files are `src/modules/registered.rs`, `src/policies/registered.rs`,
and every generated `resources/js/types/generated/*.ts` DTO; `--frontend` can be
`react` or `svelte` with the same workflow (only the page extensions and
typecheck tool change).

## Step 2 — Customize source-owned files

`kit-cli` only rewrites kit-managed files (the two registration files plus the
generated TypeScript DTOs) and its own additive bookkeeping. All product edits
belong in source-owned files:

1. **UI page / theme token.** Edit a heading or class in
   `resources/js/pages/Projects/Index.vue` (or `Index.tsx` / `Index.svelte`),
   or adjust a CSS variable such as `--primary` in `resources/css/app.css`.
2. **Register a custom provider** in `src/modules/product.rs` instead of
   editing `src/modules/registered.rs`:

```rust
//! Product-specific providers.

use kit_core::KitCoreServiceProvider;
use laravel::container::Registrar;
use laravel::foundation::{Providers, ServiceProvider};

/// Product-owned defaults resolved from the container.
#[derive(Debug, Clone, Copy)]
pub struct ProductDefaults {
    pub default_project_limit: usize,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ProductDefaultsProvider;

impl ServiceProvider for ProductDefaultsProvider {
    fn register(&self, app: &mut Registrar) {
        app.instance(ProductDefaults {
            default_project_limit: 25,
        });
    }
}

/// The application's own providers.
#[derive(Debug, Default, Clone, Copy)]
pub struct AppProductServiceProvider;

impl ServiceProvider for AppProductServiceProvider {
    fn providers(&self, providers: &mut Providers) {
        providers.add(KitCoreServiceProvider);
        providers.add(crate::modules::projects::ProjectsServiceProvider);
        providers.add(ProductDefaultsProvider);
    }
}
```

3. **Add a custom permission-based policy** in `src/policies/mod.rs` (the
   source-owned policy module, not the generated `src/policies/registered.rs`).
   Append to the existing `Policy` / `Decision` definitions:

```rust
/// Product rule: only a member holding `account.update` may archive a client
/// or project they own. `owner_id` is the resource owner's user id, if any.
pub struct ArchiveProjectPolicy;

impl Policy for ArchiveProjectPolicy {
    const ACTION: &'static str = "projects.archive";

    fn decide(actor: &ActorContext, owner_id: Option<&str>) -> Decision {
        if !actor.has_permission("account.update") {
            return Decision::Deny;
        }
        match owner_id {
            Some(owner) if actor.user_id.is_none_or(|id| id.to_string() != owner) => {
                Decision::Deny
            }
            _ => Decision::Allow,
        }
    }
}
```

Call it from your source-owned route (for example a handler returning
`laravel::Result<Response>`) with
`crate::policies::enforce(ArchiveProjectPolicy::decide(&actor, owner.as_deref()))?;`,
or convert the returned error with `.into_response()` when the handler returns
`Response` directly.
Keep `src/modules/registered.rs` and `src/policies/registered.rs` untouched;
`kit-cli status --app ./my-app --json` should still report
`managedFilesClean: true`.

## Step 3 — Add modules incrementally

Preview adding `tenancy` without writing anything:

```bash
kit-cli add tenancy --app ./my-app --dry-run --json
```

The plan sets `ok: true`, `dryRun: true`, `applied: false`,
`module: "tenancy"`, `installedModules: ["auth", "tenancy"]`,
`dependenciesSatisfied: ["auth"]`, the `cargoDependency` (`crateName:
"kit-tenancy"` plus its path or version), and the files to create/update (the
updates are `.kit/manifest.json`, `Cargo.toml`, and the managed files — both
registration files plus the generated `resources/js/types/generated/*.ts`
DTOs re-emitted for the new module).
Apply it and add billing with its provider crates:

```bash
kit-cli add tenancy --app ./my-app
kit-cli add billing --app ./my-app --billing-providers stripe,woovi
```

Now try `admin` before its dependency `flags` is installed:

```bash
kit-cli add admin --app ./my-app --json
```

This exits `1`, writes nothing, and returns the fail-closed dependency error:

```json
{
  "ok": false,
  "error": {
    "code": "MissingDependencies",
    "message": "module `admin` requires missing dependencies: flags",
    "module": "admin",
    "missing": [
      "flags"
    ]
  }
}
```

Add the missing dependency first, then retry:

```bash
kit-cli add flags --app ./my-app
kit-cli add admin --app ./my-app
```

Confirm the result and that your custom files are still byte-for-byte intact
(you can hash them before and after any `add`):

```bash
sha256sum my-app/src/modules/product.rs my-app/src/policies/mod.rs \
  my-app/resources/js/pages/Projects/Index.vue

kit-cli status --app ./my-app --json
```

Expected: `billingProviders: ["stripe", "woovi"]`, `installedModules` equals
`["admin", "auth", "billing", "flags", "tenancy"]`, `managedFilesClean: true`,
and every `managedFiles` entry reports `clean: true`. `kit-cli add` is atomic: it
validates dependencies, Cargo dependencies, existing scaffold paths
(`FileConflict`), and every managed-file digest before writing anything.

## Step 4 — Hit and recover from a managed-file conflict

Suppose someone accidentally adds a provider line to the generated
`src/modules/registered.rs` instead of `src/modules/product.rs`. Status now
reports the modification (the command still exits `0`; inspect the JSON field
or human status):

```bash
kit-cli status --app ./my-app
```

```text
app: my-app (my-app), kitVersion: 0.1.0, frontend: vue, accountMode: both, mailDriver: log
billing providers: stripe, woovi
installed modules: admin, auth, billing, flags, tenancy
managed files clean: false
  MODIFIED src/modules/registered.rs
  ok src/policies/registered.rs
```

*(Abridged; generated DTO entries under `resources/js/types/generated/*.ts` follow.)*

The next module install refuses atomically before writing anything:

```bash
kit-cli add storage --app ./my-app --json
```

It exits `1` with `CustomizedManagedFile`:

```json
{
  "ok": false,
  "error": {
    "code": "CustomizedManagedFile",
    "message": "managed file `src/modules/registered.rs` was modified: expected sha256 <expected>, actual <actual>. Reconcile manually: move custom providers to `src/modules/mod.rs` (or custom policies to `src/policies/mod.rs`) and restore the generated `src/modules/registered.rs`, then retry.",
    "path": "src/modules/registered.rs",
    "expected": "<sha256 recorded in .kit/manifest.json>",
    "actual": "<sha256 of the current file>"
  }
}
```

(The real `message`, `expected`, and `actual` contain the two 64-character
SHA-256 hex digests.)

Recover without losing the customization:

1. Move the custom provider code to `src/modules/product.rs` (or
   `src/modules/mod.rs`) and custom policies to `src/policies/mod.rs`.
2. Restore the generated managed file to its recorded bytes. If the app is a
   Git repository with a clean baseline, run
   `git checkout -- src/modules/registered.rs`; otherwise undo the manual edit
   until its SHA-256 matches `expected` in `.kit/manifest.json`.
3. Check status and retry the install:

```bash
kit-cli status --app ./my-app
kit-cli add storage --app ./my-app
```

Status must again show `managed files clean: true` with `ok` for every managed
file; `add storage` then succeeds and writes its new module files.

## Step 5 — Preview upgrades and health checks

`kit-cli upgrade` re-renders the kit-managed files for this app (the two
registration files and every generated DTO) and touches nothing you own.
Preview it first — a dry run creates no `.kit/.lock` and writes nothing:

```bash
# Plan the upgrade and print it as JSON. Exit 0; no writes, no lock.
kit-cli upgrade --app ./my-app --dry-run --json

# Apply it: exits 0 when applied, or when there is nothing to do
# (`applied: false, upToDate: true`).
kit-cli upgrade --app ./my-app

# Managed-file drift is a hard refusal, not a silent overwrite: exit 1 with
# code UpgradeConflict and zero writes. --overwrite-conflicts first copies the
# on-disk bytes to .kit/backups/<timestamp>-v<version>/<path>, then overwrites.
kit-cli upgrade --app ./my-app --overwrite-conflicts

# Read-only health report (six checks, no lock, no writes).
kit-cli doctor --app ./my-app --json
kit-cli doctor --app ./my-app
```

Two properties are worth internalizing:

- `--overwrite-conflicts` does **not** mean "force". It backs up files it
  overwrites, refuses extra `manifest.managedFiles` entries that are drifted or
  missing (`InvalidManifest`), and never touches user-owned paths. If your
  custom code lives where the guide says it should (Step 2), an upgrade is
  either a no-op or a pure kit-file refresh.
- `kit-cli doctor` exits `0` only when `errorCount == 0`; the human output
  prints `[ok]`, `[warn]`, `[error]` or `[skipped]` per check, and the `--json`
  form carries the same `checks[]`. It re-exports the expected DTOs into a temp
  directory to compare bytes, so a "types out of sync" verdict is real drift,
  not a timestamp artifact.

Full reference — flags, exit codes, backup layout and the `UpgradePlan`,
`UpgradeConflict` and `DoctorReport` schemas: [docs/guides/customization-and-upgrades.md §3](../guides/customization-and-upgrades.md).
The same checks without `upgrade`/`doctor`: `kit-cli status --app ./my-app --json`,
`cargo check --all-targets`, `npm run check`, and
`cargo run --bin export_types` for a drift-free type sync.

## Step 6 — Re-sync types and verify

After the module additions, regenerate the TypeScript contracts, re-run the
frontend checks, and re-check the Rust targets:

```bash
cd my-app
cargo run --bin export_types
npm ci --no-audit --no-fund
npm run check
cargo check --all-targets
cd ..

kit-cli status --app ./my-app --json
kit-cli doctor --app ./my-app --json
```

Expected: `cargo run --bin export_types` writes the updated generated types
into `resources/js/types/generated/`; `npm run check` runs the frontend
typecheck and Vite build; `cargo check --all-targets` succeeds; status reports
`managedFilesClean: true`; and `doctor` reports `"healthy": true` with
`errorCount: 0`. Your custom provider, policy, page, and CSS edits remain
untouched in their source-owned files.
