# Example: Lean Internal Tool (Organizations, No Billing)

A runnable end-to-end setup for a lean internal tool built with
`laravel-rust-kit`: email/password auth, organizations and roles, and the
replaceable sample `Projects` domain — with **no billing, storage, privacy,
notifications, OAuth, API, MCP, flags, or admin modules**. Vue is the default
frontend; the same backend, commands, and probes apply to the React and Svelte
frontends.

Related: [README.md](../../README.md) · [Phase 2 integration report](../phase-2/06-integration.md) · [Phase 3 matrix report](../phase-3/03-matrix-integration.md) · [Full SaaS example](./full-saas-multi-billing.md) · [Upgrading a customized app](./upgrading-customized-app.md)

## 1. Prerequisites and CLI build

- Rust 1.99+ (the generated app pins `rust-version = "1.99"` and `laravel-rust = "=0.4.0"`).
- Node.js 24 (matching the generated CI workflow) and npm.
- Docker Engine with Compose v2 for the local PostgreSQL 17 container.
- `curl` for the HTTP probes.

Build `kit-cli` from a checkout of this repository and put it on `PATH`:

```bash
export KIT_ROOT=/absolute/path/to/laravel-rust-kit
(cd "$KIT_ROOT" && cargo build -p kit-cli --locked)
export PATH="$KIT_ROOT/target/debug:$PATH"
```

`--kit-path "$KIT_ROOT"` writes local path dependencies for the selected kit
crates under `crates/*` into the generated `Cargo.toml`. Omit it only when the
`0.1.0` crates are available from a registry you control.

## 2. Generate the application

Preview the plan without writing anything:

```bash
kit-cli new internal-ops \
  --account-mode organizations \
  --modules auth,tenancy \
  --mail-driver log \
  --frontend vue \
  --kit-path "$KIT_ROOT" \
  --dry-run
```

Remove `--dry-run` to scaffold the app (add `--json` for the machine-readable
plan). The target directory must not already contain files (`TargetNotEmpty`).

- **Account mode:** `--account-mode organizations` is accepted by the CLI and
  normalized to `organizations_only` in `.kit/manifest.json` and
  `src/config/kit.rs`. `personal` and `both` are the other accepted values.
- **Modules:** `--modules auth,tenancy` installs auth plus organizations.
  `tenancy` depends on `auth`, so both are present; the CLI would refuse a
  missing dependency with `MissingDependencies`.
- **Mail:** `--mail-driver log` logs auth mail instead of sending it, so no
  SMTP crate or credentials are needed. Other accepted values are `smtp`,
  `resend`, and `ses`.
- **Frontend variants:** keep the same backend and change only the frontend
  flag. The page file extensions and the `npm run typecheck` tool differ:

  | Flag | Pages | `npm run typecheck` runs | `npm run check` runs |
  |---|---|---|---|
  | `--frontend vue` (default) | `resources/js/pages/Projects/Index.vue` | `vue-tsc --noEmit` | `npm run typecheck && npm run build` |
  | `--frontend react` | `resources/js/pages/Projects/Index.tsx` | `tsc --noEmit` | `npm run typecheck && npm run build` |
  | `--frontend svelte` | `resources/js/pages/Projects/Index.svelte` | `svelte-check --tsconfig ./tsconfig.json` | `npm run typecheck && npm run build` |

  All three frontends are embedded and tested in the Phase 3 matrix; see
  [docs/phase-3/03-matrix-integration.md](../phase-3/03-matrix-integration.md).

## 3. What is installed and what is omitted

**Installed**

- `auth` (`kit-auth`): sign-in, registration, password reset, and the
  env-gated passkey/social features.
- `tenancy` (`kit-tenancy`): organization accounts, memberships, invitations,
  RBAC roles (`owner`, `admin`, `member`), and `/organizations/*` /
  `/settings/*` routes such as `/organizations/members`.
- The replaceable sample product domain `Projects`: `src/modules/projects.rs`,
  `database/migrations/2026_12_20_000080_create_projects_table.rs`, a
  `Projects/Index.{vue,tsx,svelte}` page, and `resources/js/types/projects.ts`.

**Omitted**

- No `billing`, so there are no `/billing*` routes and no billing provider
  crates (`kit-billing-stripe`, `kit-billing-abacatepay`,
  `kit-billing-polar`, `kit-billing-woovi`) in `Cargo.toml`.
- No `storage`, `privacy`, `notifications`, `oauth`, `api`, `mcp`, `flags`, or
  `admin` modules, and therefore no API keys, `/mcp`, `/api/openapi.json`,
  platform-admin pages, or webhook routes.
- No `smtp` mail crate because mail uses the `log` driver.

The generated `.kit/manifest.json` records the options and the kit-managed files
(`src/modules/registered.rs`, `src/policies/registered.rs`, and every generated
`resources/js/types/generated/*.ts` DTO) with their SHA-256 digests. Abridged for this exact
command (the real `managedFiles` map also has one entry per generated DTO file, `index.ts`
included):

```json
{
  "schemaVersion": 1,
  "kitVersion": "0.1.0",
  "appName": "internal-ops",
  "appSlug": "internal-ops",
  "frontend": "vue",
  "accountMode": "organizations_only",
  "mailDriver": "log",
  "billingProviders": [],
  "installedModules": [
    "auth",
    "tenancy"
  ],
  "managedFiles": {
    "src/modules/registered.rs": "fc4d95981b4f9e2dbf196968d99b56905ce543c48b40e1044c0793db0b79f58d",
    "src/policies/registered.rs": "5202d3feb536999b128506764df11633f236b2aa58a2aefa03b053271651fd2d"
  },
  "scaffoldFiles": {
    "auth": [
      "src/policies/auth.rs"
    ],
    "tenancy": [
      "src/policies/tenancy.rs"
    ]
  }
}
```

Do not edit the kit-managed files manually; put product providers in
`src/modules/product.rs` (or `src/modules/mod.rs`) and product policies in
`src/policies/mod.rs`. If you change `--frontend`, only `frontend` and the
frontend-specific page extensions change.

## 4. Configure, migrate, and verify locally

The generated `compose.yaml` requires `APP_KEY`, `DATABASE_URL`, and
`POSTGRES_PASSWORD` to be set (it fails closed otherwise), so fill them before
starting the database container. The defaults below target the local stack:
PostgreSQL 17 on `127.0.0.1:55444`, app on `127.0.0.1:18014`.

```bash
cd internal-ops
cp .env.example .env

# Print a fresh key and put the returned `base64:...` value into APP_KEY in .env.
cargo run -- key:generate --show

# In .env, set:
#   DATABASE_URL=postgres://postgres:local-dev-only@127.0.0.1:55444/kit_app
# and append the password used by compose.yaml:
#   POSTGRES_PASSWORD=local-dev-only
```

Then start PostgreSQL, apply the framework + installed-module + sample-domain
migrations, and run the frontend and Rust checks:

```bash
docker compose up -d postgres
cargo run -- migrate --force

npm ci --no-audit --no-fund
npm run check
cargo check --all-targets

kit-cli status --app . --json
```

`npm run check` runs the frontend typecheck shown in the table above and then
the Vite production build. `kit-cli status --json` should report (abridged;
the real `managedFiles` entries also contain `expected` and `actual` SHA-256
values, and every generated `resources/js/types/generated/*.ts` file is tracked
too):

```json
{
  "schemaVersion": 1,
  "kitVersion": "0.1.0",
  "appName": "internal-ops",
  "appSlug": "internal-ops",
  "frontend": "vue",
  "accountMode": "organizations_only",
  "mailDriver": "log",
  "billingProviders": [],
  "installedModules": ["auth", "tenancy"],
  "managedFilesClean": true,
  "managedFiles": {
    "src/modules/registered.rs": { "clean": true },
    "src/policies/registered.rs": { "clean": true }
  },
  "availableModules": [
    "admin", "api", "auth", "billing", "flags", "mcp",
    "notifications", "oauth", "privacy", "storage", "tenancy"
  ]
}
```

## 5. Boot and probe the running app

Start the server on the default local port:

```bash
cargo run -- serve --host 127.0.0.1 --port 18014
```

In a second shell, run the smoke probes:

```bash
curl -i http://127.0.0.1:18014/up
curl -i http://127.0.0.1:18014/ready
curl -i http://127.0.0.1:18014/login
curl -i http://127.0.0.1:18014/organizations/members
curl -i http://127.0.0.1:18014/billing
```

Expected results:

| Request | Expected |
|---|---|
| `GET /up` | `200 OK` — liveness, answered before routing and without touching the database |
| `GET /ready` | `200 OK` with JSON `{"status":"ready","database":"ok"}` when PostgreSQL answers; `503` with `{"status":"degraded","database":"unavailable"}` otherwise |
| `GET /login` | `200 OK` HTML login page (`Auth/Login` Inertia component) |
| `GET /organizations/members` | `401` JSON `{"error":"authentication required"}` without a session; `200 OK` rendering `Organizations/Members` after signing in with an active organization account whose role grants `members.read` (owners and admins have it) |
| `GET /billing` | `404 Not Found` — the billing module was not installed, so the web route fallback answers |

Register at `/register` (or sign in at `/login`) to get a session, then revisit
`/organizations/members` in the browser. The sample `/projects` screen is
available to signed-in members of the active account.

## 6. Next steps

- Replace the sample `Projects` domain or add features: see
  [the full SaaS example](./full-saas-multi-billing.md) and
  [the upgrade walkthrough](./upgrading-customized-app.md).
- Read the module references in
  [docs/phase-2/06-integration.md](../phase-2/06-integration.md).
- For production containers, vendoring, and secret rotation, see
  [docs/guides/self-hosting-and-deployment.md](../guides/self-hosting-and-deployment.md)
  and [docs/guides/customization-and-upgrades.md](../guides/customization-and-upgrades.md).
