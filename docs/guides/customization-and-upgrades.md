# Customization and upgrades

How to extend a generated `laravel-rust-kit` application without fighting the generator, and how to
move a generated application forward across `kit-*` and `laravel-rust` releases.

Everything below is verified against `main@8c2f1eb`: `kit-cli` version `0.1.0`
(`tools/kit-cli/Cargo.toml`, `version.workspace = true`), `laravel-rust = "=0.4.0"`
(`Cargo.toml`, `templates/vue-shell/Cargo.toml.tmpl`), and PostgreSQL 17.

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

Both paths are recorded in `.kit/manifest.json` under `managedFiles` as `path → sha256 hex`.
`manifest.rs` models that map as `BTreeMap<String, String>`, so the file order is deterministic in
every diff.

Any `kit-cli add` (and, once it exists, `kit-cli upgrade`) recomputes the SHA-256 of each managed
file **before** touching the app and stops at the first mismatch with
`KitError::CustomizedManagedFile`:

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

`resources/js/types/generated/*.ts` are **not** listed in `manifest.managedFiles` today. Editing them
by hand therefore does not trip `CustomizedManagedFile`; the CI `git diff --exit-code` step is the
only guard, and the next export overwrites your edit. Treat that directory as read-only in practice.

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

`kit-cli` exposes four subcommands on `main@8c2f1eb`. There is no `upgrade` and no `doctor` yet —
see §3.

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
6. both managed files match their recorded SHA-256 (`CustomizedManagedFile`);
7. no scaffold target already exists (`FileConflict`, listing every clashing path);
8. `Cargo.toml` parses and does not already declare the crate or its provider crates
   (`CargoToml`, `CargoDependencyConflict`).

Then it rewrites the two managed files, appends the manifest entry, adds the dependency line and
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
| `CustomizedManagedFile` | `src/modules/registered.rs` or `src/policies/registered.rs` no longer matches its recorded SHA-256 (or is missing). | Move your code out of the managed file, `git checkout` it, retry. |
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

## 3. `kit-cli upgrade` and `kit-cli doctor` — provisional

> [!NOTE]
> `kit-cli upgrade` and `kit-cli doctor` do **not** exist on `main@8c2f1eb`. They are Wave 4.1 sibling
> deliverables of this guide, implemented in `P4-Upgrade-CLI` and reconciled with this document in
> Wave 4.2 (`P4-Integrate`). Everything in this section is the **planned** behaviour, written down
> now so operators can script against the intended contract; treat the exact flags, output shape and
> exit codes as provisional until Wave 4.2 reconciliation lands.

Planned invocation patterns:

| Command | Intended behaviour |
|---|---|
| `kit-cli upgrade --dry-run` | Compare `.kit/manifest.json` against the installed `kit-cli` version and the current kit templates, then print the file-level diff (added / updated / conflicting) without writing. |
| `kit-cli upgrade --json` | Same plan as machine-readable JSON, sharing the `--json` envelope conventions of `new`/`add` (`{ ok, ... }` on success, `{ ok: false, error: { code, message, ... } }` on failure). |
| `kit-cli upgrade --overwrite-conflicts` | Apply the plan and overwrite files that would otherwise be reported as conflicts. Never applied to `managedFiles` whose SHA-256 no longer matches — that still requires the manual reconciliation described in §1.1. |
| `kit-cli doctor --json` | Environment and integrity diagnostics: manifest schema, managed-file hashes, `Cargo.toml` pins, committed lockfiles, generated DTOs in sync, database reachability/roles. |

Until then, the equivalent manual workflow is §4 (§2.3 for integrity, §2.4 for DTOs).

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
3. **Diff the plan, not the tree.** Run `kit-cli upgrade --dry-run --json` and
   `kit-cli doctor --json` (§3) once Wave 4.2 lands; today, diff the generated app against a fresh
   `kit-cli new` of the same configuration and read `Cargo.lock` plus the DTO diff.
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

`DATABASE_URL` is the default connection and has **no fallback**: a missing value fails at boot
instead of pointing at a local database. `DATABASE_ADMIN_URL` is optional and, when set, is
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

- `SELECT`/`INSERT` on `_migrations` → `SQLSTATE 42501`;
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

The `_migrations` ledger makes each file run exactly once per database, so a migration body need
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
