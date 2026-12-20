# Phase 1 — P1-Tenancy: Accounts, Invitations & UUIDv7 RBAC (Slice 3 + Cross-Family Review Remediation)

Status: Phase 1 Wave 1.2 implementation + independent Gemini Helium review remediation + real PostgreSQL 17 verification | Verification date: `2026-12-19`
Workspace branch: `phase1/tenancy` (base `c55c321`)
Related: [01-core-contracts.md](01-core-contracts.md) · [Phase 0 tenancy/RLS research](../phase-0/04-tenancy-gcs.md) · [PRODUCT.md](../../PRODUCT.md) · [ARCHITECTURE.md](../../ARCHITECTURE.md) · [ROADMAP.md](../../ROADMAP.md)
Source of truth: `crates/kit-tenancy/**`, `crates/kit-tenancy/tests/postgres_integration.rs`, workspace `Cargo.toml` / `Cargo.lock`.

> **Accuracy note.** Every behavioural claim below is backed by the crate source or by verbatim
> `PROOF ...` output from the live PostgreSQL 17 run in §9 (`postgres:17-alpine` on
> `127.0.0.1:55441`, command exit `0`, 41 unit + 10 integration tests passed). All 9 findings
> (3 High, 3 Medium, 3 Low) from the independent Gemini Helium cross-family review were remediated
> inside `crates/kit-tenancy/src/**` and `crates/kit-tenancy/migrations/**` and regression-tested in
> `test_10_review_regressions` (see §9 notes).

---

## 1. Crate Overview, Workspace Integration & Module Layout

`kit-tenancy` is a workspace member (`crates/kit-tenancy`, `Cargo.toml` workspace `members` includes
`kit-core`, `kit-mail-smtp`, `kit-tenancy`). It depends on:

- `kit-core` (workspace path) for tenancy IDs/modes, `with_tenant_tx`, mail `AuthMailer`, auth
  controls, registries, `PrivacyHook`/`AuditHook`, and `kit_core::export`.
- `laravel-rust = "=0.4.0"` (workspace pinned) with default feature `postgres` enabling
  `kit-core/postgres` + `laravel-rust/database-postgres`.
- `spatie-laravel-permission = "=0.1.7"` (exact pin), `uuid` v7, `ts-rs`, `jiff`, `serde`,
  `serde_json`, `thiserror`, `async-trait`, `tracing`, `http`, `sha2`, `hex`, `getrandom`.

Public modules (all re-exported from the crate root in `src/lib.rs`):

| Module | Responsibility |
|---|---|
| `config` | Module id `tenancy`, the 8 permission keys (`TENANCY_PERMISSIONS`), 8 audit action constants (`TENANCY_AUDIT_EVENTS`), slug validators, `RoleCatalog` (default `owner`/`admin`/`member` + custom roles), `TenancyConfig` (`account_mode`, `invitation_ttl` default 7 days = `604_800s`, `permission_guard` default `web`, `accept_invitation_base_url` default `http://localhost`, `role_catalog`). |
| `error` | `TenancyServiceError` domain enum with `From<laravel::Error>` round-trip preservation for transaction abort/rollback variants. |
| `migrations` | `TENANCY_MIGRATIONS` (embedded SQL via `include_str!`, split on `-- @statement`), `PostgresRoleConfig` (redacted `Debug`), `bootstrap_postgres_roles`, `run_migrations`, `kit_tenancy_migrations` ledger. |
| `db` | `with_tenant_tx` re-export, `membership_role` (`app_account_role`), `user_memberships` (`app_user_memberships`), `generate_invitation_token` (32 CSPRNG bytes → 64 lowercase hex), `hash_invitation_token` (SHA-256 lowercase hex), `SecretInvitationToken` (redacted `Debug`). |
| `dto` | `MembershipId` / `InvitationId` UUIDv7 newtypes with hand-written `ts_rs::TS` (`"string"`, zero parse warnings), `AccountSummaryDto`, `MemberDto`, `InvitationDto` (no `token_hash` field), `AccountSettingsPageProps` (`Tenancy/AccountSettings`), `MembersPageProps` (`Tenancy/Members`), `TENANCY_TYPE_FILES`, `export_tenancy_types`. |
| `rbac` | `KitPermission` / `KitRole` UUIDv7 `spatie-laravel-permission` models, `VerifiedSubject`, `RbacService` (verification, seeding, role sync, permission checks, effective permissions, role permissions), `KitRbacAuthorizer` (`kit_core::controls::Authorizer`). |
| `hooks` | `TenancyAuditHook` (structured `tracing` fields, never logs metadata/PII/tokens) and `TenancyPrivacyHook` (`PrivacyHook` export/delete/anonymize). |
| `service` | `TenancyService` (`signup`, `create_organization`, `get_account_summary`, `list_user_accounts`, `update_account`, `delete_account`, `create_invitation`, `accept_invitation`, `revoke_invitation`, `list_members`, `list_invitations`, `update_member_role`, `remove_member`, `account_settings_page_props`, `members_page_props`), `SignupOutcome`, `CreatedInvitation` (redacted `Debug`). |
| `middleware` | `AuthenticatedUser`, `RequireTenant` (default `x-account-id` header), `authorize_account_channel` (Reverb callback), `DEFAULT_ACCOUNT_HEADER`. |
| `provider` | `TenancyServiceProvider` (`new(config)`, `with_mode(mode)`, `default()`), navigation ids `tenancy.account-settings` / `tenancy.members`. |

---

## 2. `TenancyServiceProvider` Wiring & Contracts

`provider.rs` implements `laravel::foundation::ServiceProvider`:

- `providers()` adds `KitCoreServiceProvider`; nested-provider dedup is proven
  (`KitCoreBootState::count() == 1` alongside a second provider that also adds it).
- `register()` binds `TenancyConfig`, `RbacService` (guard from config; empty/whitespace guard fails
  application boot), and `TenancyService` (optionally wrapped `with_audit_registry` when an
  `AuditRegistry` resolves). It registers:
  - `ModuleDescriptor` id `"tenancy"`, version `env!("CARGO_PKG_VERSION")`, `depends_on = []`.
  - All 8 exact permissions: `account.read`, `account.update`, `account.delete`, `members.read`,
    `members.invite`, `members.update_role`, `members.remove`, `invitations.revoke`.
  - Navigation: `tenancy.account-settings` (`/settings/account`, requires `account.read`) always;
    `tenancy.members` (`/settings/members`, requires `members.read`) only when
    `account_mode.allows_organizations()`.
  - Page contracts: `Tenancy/AccountSettings` (`AccountSettingsPageProps`) always;
    `Tenancy/Members` (`MembersPageProps`) only when `account_mode.allows_organizations()`.
  - `TenancyPrivacyHook` into the privacy registry and `TenancyAuditHook` into the audit registry.
- `boot()` resolves `TenancyConfig`, `RbacService`, and `TenancyService` so missing bindings or an
  unusable config fail at boot.
- Mode-aware contract matrix (proved in test 01):

| `AccountMode` | Nav/pages | Signup personal account | Organizations | Invitations |
|---|---|---|---|---|
| `PersonalOnly` | Account settings only (no members nav/page) | Yes | `OrganizationsNotAllowed` | `InvitationsNotAllowed` (and personal orgs would also yield `InvitationsRequireOrganization`) |
| `OrganizationsOnly` | Settings + Members | No (`personal_account_id = None`) | Yes | Yes |
| `Both` | Settings + Members | Yes | Yes | Yes |

---

## 3. Embedded Migrations, Ledger & PostgreSQL Roles

`migrations.rs` embeds two migrations applied in order:

1. `0001_create_tenancy_tables.sql` — `users`, `accounts`, `account_memberships`,
   `account_invitations`; `uq_accounts_one_personal_per_user` partial unique index; role/token CHECK
   constraints; indexes; `app_account_role` and `app_user_memberships`; schema/function/table grants;
   RLS policies for `account_memberships` and `account_invitations`.
2. `0002_create_rbac_tables.sql` — `permissions`, `roles` (`account_id UUID NOT NULL REFERENCES
   accounts(id) ON DELETE CASCADE`, `UNIQUE (id, account_id)`), `role_has_permissions`,
   `model_has_roles` (composite `FOREIGN KEY (role_id, account_id) REFERENCES roles(id,
   account_id) ON DELETE CASCADE`), `model_has_permissions`; `idx_role_has_permissions_role_id`;
   table grants; RLS policies for `roles`, `role_has_permissions`, `model_has_roles`,
   `model_has_permissions`. The composite FK rejects cross-tenant role assignment even for a table
   owner with `BYPASSRLS` (`23503` / `model_has_roles_role_id_account_id_fkey`).

Runner & ledger:

- Each migration body is split on `\n-- @statement\n`, comment lines stripped, executed one
  statement at a time so dollar-quoted function bodies need no SQL parser.
- `run_migrations(admin_connection)` connects as `migrator_admin`, creates
  `kit_tenancy_migrations (name TEXT PRIMARY KEY, applied_at TIMESTAMPTZ DEFAULT now())`, revokes
  all privileges from `PUBLIC`, then applies each unapplied migration + ledger insert in one
  transaction. A second call returns an empty `Vec` (`migrations_rerun=0`).
- `bootstrap_postgres_roles(superuser_connection, &PostgresRoleConfig, reset_schema)` validates
  identifier/password/canonical-name rules, creates/updates:
  - `migrator_admin`: `LOGIN NOSUPERUSER BYPASSRLS` (table owner, migrations, `SECURITY DEFINER`
    functions).
  - `app_user`: `LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT` (least-privilege runtime role), with
    `REVOKE migrator_admin FROM app_user`.
  - Recreates/creates schema `public` owned by `migrator_admin`.
- `validate_password` rejects control characters, single quotes, and backslashes (defense in depth
  for password literals, covered by `role_config_rejects_backslash_in_password`).
  `PostgresRoleConfig::default()` hardcodes dev/test credentials; its doc comment states they are
  for local development and tests only and production callers must pass explicit secrets.

Global non-RLS tables (intentional, documented in Phase 0 §2.1): `users`, `accounts`, `permissions`.
Access to these is controlled by the application/authz layer; `users`/`accounts` hold identity and
account ownership, and `permissions` is the global catalog. All six tenant tables
(`account_memberships`, `account_invitations`, `roles`, `role_has_permissions`, `model_has_roles`,
`model_has_permissions`) have both `ENABLE` and `FORCE ROW LEVEL SECURITY`; `role_has_permissions`
is isolated through an `EXISTS` policy against `roles.account_id`.

Key schema constraints proven by tests 02/04:

- `uq_accounts_one_personal_per_user` rejects a second personal account (`23505`).
- CHECK constraints return `23514`: invalid `accounts.kind`, invalid `account_memberships.role`,
  invalid `account_invitations.token_hash` (must match `^[0-9a-f]{64}$`).
- All table/ledger ownership is `migrator_admin` (10/10 tables), and all UUID primary keys are
  UUIDv7 (`version() == 7`) with Rust and PostgreSQL `ORDER BY id` agreeing across `users`,
  `accounts`, `account_memberships`, `account_invitations`, `roles`, `permissions`.
- Composite FK `model_has_roles (role_id, account_id) -> roles (id, account_id)` rejects a
  cross-tenant role reference with SQLSTATE `23503` (`test_10_review_regressions`).

---

## 4. PostgreSQL 17 RLS Invariants & `SECURITY DEFINER` Helpers

The four mandatory Phase 0 §4.9 invariants are implemented and regression-tested:

1. **Role separation.** `app_user` is `LOGIN NOSUPERUSER NOBYPASSRLS NOINHERIT`; `migrator_admin`
   is `LOGIN NOSUPERUSER BYPASSRLS`. `SET ROLE migrator_admin` as `app_user` fails `42501`; DDL
   (`CREATE TABLE`) fails `42501`; `app_user` has `SELECT/INSERT/UPDATE/DELETE` only on all 9 data
   tables (`TRUNCATE/TRIGGER/REFERENCES` false) and zero privileges on `kit_tenancy_migrations`
   (SELECT/INSERT/UPDATE/DELETE all fail `42501`).
2. **Transaction-local tenant scope.** All tenant reads/writes run inside `with_tenant_tx` which
   binds `app.current_account_id` with `set_config(..., true)` and verifies PostgreSQL echoed the
   exact tenant string. Non-transactional `set_config(..., true)` fails closed (setting disappears
   after the implicit transaction; unscoped count is 0). Empty GUC and `RESET` also return 0 rows.
   Nested cross-tenant calls abort `500 cross-tenant nested transaction is forbidden` before writing
   the GUC, and the savepoint rollback preserves the outer Tenant A rows/GUC; same-tenant nesting
   succeeds idempotently.
3. **Membership verification before trust.** `RequireTenant` and `authorize_account_channel` never
   trust the account UUID/header alone; membership is looked up via `app_account_role` before tenant
   context is attached.
4. **Fail-closed FORCE RLS policies.** Every tenant table has `ENABLE` + `FORCE ROW LEVEL SECURITY`
   and policies using `NULLIF(current_setting('app.current_account_id', true), '')::uuid` (or the
   `EXISTS roles` variant). Unscoped `app_user` sees 0 rows on all 6 tenant tables; cross-tenant
   INSERTs under Tenant A targeting Tenant B fail `42501` on all 6 tables; cross-tenant
   UPDATE/DELETE affect 0 rows.

`SECURITY DEFINER` helpers in `0001_create_tenancy_tables.sql` (owned by `migrator_admin`, `REVOKE
ALL FROM PUBLIC`, `GRANT EXECUTE TO app_user`, `SET search_path = pg_catalog, public` verified via
`pg_proc.proconfig`):

- `app_account_role(p_user_id uuid, p_account_id uuid) RETURNS text STABLE` — exact pair lookup.
- `app_user_memberships(p_user_id uuid) RETURNS TABLE(account_id uuid, role text) STABLE` — all
  memberships for a user, ordered.

Both work before any tenant GUC is set (`membership_role`, `user_memberships`), which is what makes
login/account switching, middleware verification, and privacy scoping possible without opening the
RLS tables.

Empirical pooling/cleanup guarantees (tests 08/09): with `max_connections = 1`, all 7 steps
(`tenant_A`, `tenant_B`, `unscoped_1`, rolled-back `tenant_A`, `unscoped_2`, `tenant_B_2`,
`tenant_A_2`) reuse one `pg_backend_pid` and return `[1, 1, 0, 0, 0, 1, 1]` rows with zero state
leak. With `max_connections = 2`, 48 interleaved tasks (24 Tenant A / 24 Tenant B) show at most 2
`pg_backend_pid`s, 0 cross-tenant leaks, exact per-tenant rows (`invitations=24`, `roles=27`,
`role_has_permissions=41`, `memberships=1`), matching `migrator_admin` totals (`48/54/82`), and
32/32 unscoped reads after stress return 0 rows. `delete_account` cascade and privacy deletion also
work under `app_user` with forced RLS (PostgreSQL FK cascades run as table owner).

---

## 5. Account Modes, Invitation Lifecycle & Permission-Only Authorization

### Account modes

- `PersonalOnly`: `signup` creates a personal account + owner membership + seeded roles; organization
  creation returns `OrganizationsNotAllowed` before SQL; invitations return
  `InvitationsNotAllowed` (and personal accounts cannot receive invitations —
  `InvitationsRequireOrganization`).
- `OrganizationsOnly`: `signup` inserts only the user row (`personal_account_id = None`); organization
  creation and invitations are allowed.
- `Both`: `signup` creates the personal account and organizations/invitations are also allowed.
- Personal accounts cannot be deleted (`CannotDeletePersonalAccount`).

### Invitation lifecycle

- `create_invitation` requires `members.invite`, validates invitation mode, rejects personal
  accounts (`InvitationsRequireOrganization`), rejects unknown/malformed roles, rejects already-member
  emails (`AlreadyMember`), and enforces privilege subset rules (`PrivilegeEscalation`). It also
  validates `config.accept_invitation_base_url` (non-empty, starts with `/`, `http://`, or
  `https://`, no whitespace, control characters, `?`, or `#`; invalid values return
  `InvalidInput` before any DB write or mail is sent).
- Token: 32 CSPRNG bytes (`getrandom::fill`) → 64 lowercase hex raw token wrapped in
  `SecretInvitationToken` (`Debug` prints `"[redacted]"`); storage persists only
  `SHA-256(raw_token)` lowercase hex in `token_hash` (`UNIQUE (account_id, token_hash)`). The raw
  token is placed in the mail URL `{accept_invitation_base_url}/invitations/accept?account_id={account_id}&token={raw}` and returned once inside `CreatedInvitation`.
- Mail is sent through `AuthMailer::send_org_invitation(&OrgInvitationMail)` with
  `organization_name`, `inviter_name`, `role`, `accept_url`, and `expires_at`
  (`OrgInvitationMail` `Debug` redacts `accept_url`). If delivery fails, a compensating tenant
  transaction sets `revoked_at = now()` and the call returns `TenancyServiceError::Mail`; when the
  compensating revoke also fails, the error includes both the mail error and the revoke error plus
  an explicit warning that the invitation may still be active (unit test
  `invitation_mail_failure_includes_compensating_revoke_failure`). The failed token then fails
  acceptance with `InvitationInvalid`.
- `accept_invitation` runs inside `with_tenant_tx`: it first share-locks the account row
  (`SELECT ... FROM accounts WHERE id = {account_uuid} FOR SHARE`) so concurrent `delete_account`
  and membership mutations serialize with invitation acceptance, then selects the invitation with
  `accepted_at IS NULL`, `revoked_at IS NULL`, `expires_at > now()`, `token_hash = sha256(token)`
  using `FOR UPDATE`. It checks the user's email matches using Unicode lowercase comparison
  (`trim().to_lowercase()`; mismatch → `InvitationEmailMismatch`), rejects existing members
  (`AlreadyMember`), marks `accepted_at` once (single-use; replay → `InvitationInvalid`), inserts
  the membership, and syncs the RBAC role. Expired or revoked invitations return
  `InvitationInvalid`.
- `revoke_invitation` requires `invitations.revoke` and revokes only pending, unaccepted,
  unrevoked invitations.

### Permission-only authorization & anti-escalation

Every service decision checks permissions via `RbacService` (never role-label comparisons): standard
operations call `require_permission(account_id, actor, permission)` → `verified_subject` + `can`,
while `update_member_role`, `remove_member`, and `delete_account` call `verified_subject` +
`can_in_tx` inside their single `with_tenant_tx`:

- Custom roles (e.g. `recruiter` with `account.read`, `members.read`, `members.invite`) can perform
  exactly the operations their permissions grant (`create_invitation` works; `update_account` and
  `revoke_invitation` return `PermissionDenied`).
- `update_member_role` and `remove_member` each run atomically inside ONE `with_tenant_tx` that
  first locks the account row (`SELECT owner_user_id FROM accounts WHERE id = {account_uuid}
  FOR UPDATE`; missing → `AccountNotFound`). Inside the same transaction they re-check the actor's
  membership and permission, load the target's membership, validate the new role and its
  permissions, compute effective permissions (role permissions UNION direct
  `model_has_permissions` grants), enforce anti-escalation, enforce last-owner protection, mutate
  the membership, sync RBAC, and synchronize `accounts.owner_user_id`. `delete_account` also locks
  the account row `FOR UPDATE` and `accept_invitation` share-locks it `FOR SHARE`, so concurrent
  owner demotions/removals serialize: in a `tokio::join!` race of two owners removing each other,
  exactly one succeeds and the other returns `LastOwnerProtected`.
- Privilege escalation is blocked on invitations and member updates/removal: the actor's effective
  permissions must be a superset of the role being assigned, and of the target member's effective
  permissions (including direct `model_has_permissions` grants) when modifying/removing. Admin
  (7 perms, no `account.delete`) cannot invite/assign `owner`, cannot demote/remove `owner` or a
  `member` holding a direct `account.delete` grant; a custom role with only `members.invite`
  cannot invite `admin`.
- Last-owner protection is based on `PERM_ACCOUNT_DELETE` via role OR direct grant, not the
  `owner` label: `count_delete_capable_members` counts distinct memberships with `account.delete`
  through `model_has_roles -> roles -> role_has_permissions` OR directly through
  `model_has_permissions`. Removing/demoting when the target holds delete capability and would
  lose it with count <= 1 returns `LastOwnerProtected` (a direct grant survives a role change);
  promoting a second member to `owner` or granting a second member direct `account.delete` allows
  demoting the original owner.
- `accounts.owner_user_id` synchronization: whenever the mutation removes the member referenced by
  `accounts.owner_user_id` or leaves them without delete capability (role OR direct), the same
  transaction transfers ownership to the earliest remaining delete-capable member (`ORDER BY
  m.created_at, m.id LIMIT 1`, falling back to the earliest remaining member if none is
  delete-capable).

---

## 6. `spatie-laravel-permission 0.1.7` UUIDv7 Wrapper & P0-B §4.4 Mitigations

`rbac.rs` wraps the pinned crate with all Phase 0 §4.4 mitigations:

- **UUIDv7 models & team scoping.** `KitPermission` and `KitRole` assign `Uuid::now_v7()` explicitly
  in `create_permission` / `create_role`; `KitRole` uses `TEAM = Some("account_id")`,
  `MODEL_ROLES = "model_has_roles"`, `ROLE_PERMISSIONS = "role_has_permissions"`. `PermissionConfig`
  sets `teams: true`, `enable_wildcard_permission: false`.
- **Global roles forbidden.** `KitRole::create_role(..., None)` returns an error mentioning
  `account_id`; the schema enforces `roles.account_id NOT NULL` + FK (RLS also blocks an unscoped
  NULL insert as `app_user` with `42501`; bypassing RLS as `migrator_admin` yields `23502`). The
  wrapper also rejects `None` before SQL.
- **Membership gate cannot be forged.** `VerifiedSubject` has private fields and is only built by
  `RbacService::verified_subject(user_id, account_id)`, which calls `membership_role` once and
  returns `NotAMember` otherwise; it stores the resolved `role: AccountRole` exposed via
  `VerifiedSubject::role()`. It constructs `Subject::new(USER_MODEL_TYPE, user_uuid, guard)
  .for_team(account_uuid)`. A rogue `model_has_roles` row inserted for a non-member is still denied
  by `verified_subject`, `KitRbacAuthorizer`, and `RequireTenant` (403).
- **Single membership lookup in middleware.** `RequireTenant::handle` calls
  `verified_subject(user.user_id, account_id)` once, maps `NotAMember` to `403 Forbidden`, and
  reuses `subject.role().clone()` for both `TenantContext` and `ActorContext` (the separate
  `membership_role` lookup was removed).
- **Wildcards disabled.** Storing a `*` permission and assigning it directly via
  `model_has_permissions` does not grant arbitrary abilities: `can(account.delete)` returns `false`,
  `authorize` returns `PermissionDenied`, and `update_account` is denied; `effective_permissions`
  returns only the exact granted names sorted.
- **Advisory-locked idempotent seeding.** `seed_account_roles_in_tx` takes
  `pg_advisory_xact_lock(hashtextextended('tenancy:rbac:{account_id}', 0))`, upserts permissions via
  `ON CONFLICT (name, guard_name) DO NOTHING`, inserts roles via
  `ON CONFLICT (account_id, name, guard_name) DO NOTHING`, reloads each role, and syncs its
  permissions to match the catalog. It must run inside `with_tenant_tx` (RLS on `roles` /
  `role_has_permissions`); `seed_account_roles` wraps it in a tenant transaction and
  `seed_permissions` seeds the global catalog.
- **Role sync/clear inside caller transaction.** `sync_user_role_in_tx` checks the membership row is
  visible in the active tenant transaction before `sync_roles`; `clear_user_assignments_in_tx`
  deletes `model_has_roles` and `model_has_permissions` filtered by `account_id`.
- **Index support.** `idx_role_has_permissions_role_id` backs the `role_has_permissions` RLS
  `EXISTS` policy and permission lookups.
- **Authorizer.** `KitRbacAuthorizer::new(rbac)` implements `Authorizer::can`: anonymous actors,
  actors without an active account, and non-members return `false`; verified subjects are checked
  with `RbacService::can`, so unauthorized permissions return `false` and database/RBAC errors
  propagate as `ControlError`.
- Default role matrix: `owner` 8 permissions; `admin` 7 (all except `account.delete`); `member`
  `account.read` + `members.read`; custom roles are supported via `RoleCatalog::with_role`.

---

## 7. Inertia DTOs & TypeScript Export

- `dto.rs` exposes serde `camelCase` DTOs (`AccountSummaryDto`, `MemberDto`, `InvitationDto`,
  `AccountSettingsPageProps`, `MembersPageProps`) and derives `TS` with `#[ts(export_to = "...")]`.
- `MembershipId` / `InvitationId` hand-write `ts_rs::TS` returning `"string"` (no `#[ts(type =
  "string")]` parse warning). `UserId`/`AccountId`/`IsoDateTime` come from `kit-core` with the same
  hand-written string contract, so downstream DTOs need no `#[ts(inline)]`.
- `InvitationDto` deliberately has no `token_hash` field; page props serialize no tokens or hashes.
- `export_tenancy_types(out_dir)` writes the five tenancy files in `TENANCY_TYPE_FILES`
  (`AccountSettingsPageProps.ts`, `AccountSummaryDto.ts`, `InvitationDto.ts`, `MemberDto.ts`,
  `MembersPageProps.ts`), re-exports the shared `kit-core` enum files (`AccountKind.ts`,
  `AccountMode.ts`, `AccountRole.ts`) with identical bytes, and writes a `tenancy.ts` barrel using
  extensionless single-quoted `export type { Name } from './Name';` lines. It returns the sorted
  written filenames (including `tenancy.ts`) and does not touch `kit-core`'s `index.ts`, so both
  barrels coexist in one generated directory.

---

## 8. Wave 1.2 / P1-Integrate Integration Notes

- **Configuration.** Set `TenancyConfig::with_accept_invitation_base_url(public_app_url)` (trailing
  slash trimmed), `with_account_mode(...)`, optional `with_invitation_ttl(...)`,
  `with_permission_guard(...)`, and `with_role_catalog(...)`; register
  `TenancyServiceProvider::new(config)` (or `with_mode`).
- **Database connections.** Point the runtime `app` connection at `app_user`
  (`NOBYPASSRLS`), use a separate `admin`/migrator connection as `migrator_admin` for
  `run_migrations` and operational scripts, and a superuser connection only for
  `bootstrap_postgres_roles`. Never use the superuser connection for runtime traffic.
- **Auth-to-tenancy handoff.** The authentication layer must insert
  `AuthenticatedUser { user_id, name, email, email_verified_at, locale, is_platform_admin }` into
  request extensions. `RequireTenant::new(rbac)` (optionally `.with_header_name(...)`) reads the
  default `x-account-id` header, verifies membership via `app_account_role`, loads the account kind,
  computes effective permissions, and attaches `TenantContext` + `ActorContext` to request
  extensions plus `laravel::context` keys `TENANT_CONTEXT_KEY` / `ACCOUNT_ID_CONTEXT_KEY`.
- **Reverb channels.** Register the private channel pattern with
  `authorize_account_channel` (e.g. `account.{account_id}.notifications`); clients subscribe to the
  wire name `private-account.{account_id}.notifications`. The callback returns `true` only for an
  authenticated `AuthenticatedUser` with a real membership row (unauthenticated/non-member → 403).
- **Hooks.** The provider registers `TenancyPrivacyHook` and `TenancyAuditHook`; the privacy hook
  exports/deletes/anonymizes tenancy-owned data using `rbac::USER_MODEL_TYPE` (no hardcoded
  `'user'` strings) and never includes `token_hash` in exports.
  - **Account-scoped (`account_id: Some(scoped_id)`).** `export` filters `owned_accounts` to
    `owner_user_id = user AND id = scoped_id`, so other tenants' account IDs, names, slugs, and
    invitations never leak. `anonymize` never mutates the global `users` row in an account-scoped
    request: it only revokes pending invitations addressed to the user's current email inside
    `with_tenant_tx(scoped_id)` and returns `retained_reason: Some("... account_id: None ...")`.
    `delete` runs in one `with_tenant_tx(scoped_id)` that locks the account row `FOR UPDATE`:
    non-member/non-owner returns `records_affected: 0, retained_reason: None`; a multi-member
    organization would lose its last delete-capable member (role OR direct `account.delete`) →
    returns `records_affected: 0` and the sole-owner retained reason with zero mutations; a
    personal account or solo organization (`other_members == 0`) is deleted atomically (no orphaned
    zero-member organization remains, all children cascade); otherwise ownership transfers to the
    earliest remaining delete-capable member when the departing user is `owner_user_id`, and the
    user's membership plus `USER_MODEL_TYPE` role/permission assignments are deleted.
  - **Global (`account_id: None`).** Candidate accounts (`user_memberships` UNION
    `accounts.owner_user_id = user`) are deduplicated and sorted deterministically by `AccountId`
    via `BTreeSet<AccountId>` (each `with_tenant_tx` holds one account lock at a time, giving a
    deterministic per-account order). Every candidate is pre-checked for last-delete-capable-member
    retention before any row is mutated; if retained, the call returns `records_affected: 0`
    immediately. Each account is then cleaned inside its own `with_tenant_tx(account_id)` (locking
    `accounts FOR UPDATE` and re-checking invariants). Because `with_tenant_tx` forbids cross-tenant
    nesting, this multi-account cleanup is not one single transaction across accounts: if a retained
    outcome occurs mid-loop after earlier accounts were cleaned, cleanup stops with the partial
    count and a retained reason; before deleting `users`, the hook verifies both that no
    `accounts.owner_user_id` still references the user and that `user_memberships(user_id)` is
    empty (otherwise it retains the user row with a reason). `TenancyServiceProvider` wires
    `TenancyPrivacyHook::with_guard(self.config.permission_guard.clone())` so sole-owner checks
    match non-default RBAC guards. `anonymize` (global) scrubs `users.name`/`users.email` and
    revokes pending invitations in the user's accounts.
  - **Unjoined-invitation RLS tradeoff.** Because `account_invitations` is RLS-scoped to accounts
    the user is a member of or owns, `export`/`anonymize` only see and revoke invitations in those
    accounts; an invitation to an email address the user does not belong to any account for is not
    discoverable by this hook.
  - `TenancyService` automatically dispatches the 8 `tenancy.*` audit actions when an
    `AuditRegistry` is bound; metadata contains only identifiers (zero token/hash/PII leaks
    proven).
- **Page props authorization.** `account_settings_page_props` / `members_page_props` compute
  `can_update`, `can_delete`, `can_invite`, `can_update_role`, `can_remove_member`,
  `can_revoke_invitation` strictly from effective permissions and omit `token_hash` from all
  payloads.

---

## 9. Verification Evidence (Live PostgreSQL 17, Port `55441`)

Container lifecycle used:

```bash
docker run -d --rm --name p1-tenancy-pg-55441 \
  -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=kit_tenancy_test \
  -p 127.0.0.1:55441:5432 postgres:17-alpine
docker exec p1-tenancy-pg-55441 pg_isready -U postgres -d kit_tenancy_test
```

Final commands and exit codes:

| Command | Exit | Result |
|---|---|---|
| `cargo test -p kit-tenancy -- --nocapture --test-threads=1` | `0` | `41 unit passed; 0 failed; 0 ignored` + `10 integration passed; 0 failed; 0 ignored` (51 total), zero `ts-rs` warnings |
| `cargo clippy --workspace --all-targets -- -D warnings` | `0` | No clippy/rustc errors; only pre-existing manifest note `unused workspace dependency kit-mail-smtp` |
| `docker rm -f p1-tenancy-pg-55441` then `docker ps -a --filter name=p1-tenancy-pg-55441` | `0` | Container removed; filter output empty (`LEFTOVER=` empty) |

Test execution totals from the verbatim run:

```text
Running unittests src/lib.rs
running 41 tests
test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

Running tests/postgres_integration.rs
running 10 tests
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.23s

Doc-tests kit_tenancy
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Verbatim `PROOF` lines emitted by the 10 integration tests:

```text
PROOF provider_registration: kit_core_boots=1 module=tenancy permissions=8 mode_nav=personal_omits_members+org_modes_include_members privacy_hook=registered audit_hook=registered migrations_first=2 migrations_rerun=0
PROOF schema_uuidv7: personal_only=ok organizations_only=ok both=ok; one_personal_per_user=23505/uq_accounts_one_personal_per_user; check_kind=23514 check_role=23514 check_token_hash=23514; uuid_version=7 rust_pg_order_agreement=6/6 tables; both_personal=01a290f2-c4ca-70e6-81cb-7021c9108bb0 both_org=01a290f2-c4df-7497-ba7e-f74e889d37f7
PROOF invitation_lifecycle: mailer_captured=6 url_debug_redacted=true token_hash_persisted=sha256 mismatch=InvitationEmailMismatch expired=InvitationInvalid revoked=InvitationInvalid replay=InvitationInvalid already_member_create=AlreadyMember already_member_accept=AlreadyMember mail_failure=Mail+revoked=true failed_accept=InvitationInvalid audit_events=17 actions=account.created:8 account.updated:1 invitation.created:5 invitation.accepted:2 invitation.revoked:1 metadata_leaks=0
PROOF rbac_spatie: owner_perms=8 admin_perms=7 member_perms=2 recruiter_perms=3 role_label_not_checked=true global_role_rust=rejected global_role_db=23502 wildcard_disabled=true rogue_model_has_roles=inserted+denied verified_subject=NotAMember authorizer_rogue=false require_tenant_rogue=403 escalation_blocked=4/4 last_owner=LastOwnerProtected second_owner_promote=ok original_owner_demote=ok authorizer_anonymous=false authorizer_no_account=false authorizer_owner_delete=true authorizer_recruiter_invite=true authorizer_recruiter_delete=false audit_member_role_updated=2 audit_member_removed=1
PROOF http_middleware: unauth=401 missing_header=400 invalid_uuid=400 spoof_cross_tenant=403 unknown_account=403 nonmember=403 authorized=200 permissions=8 active_tenant_switch=200 context_match=true; PROOF reverb_channel: member=200 nonmember=403 unauth=403 auth_signature=true; PROOF privacy_hook: export_user=true owned_accounts=2 memberships=3 invitations=2 token_hash_absent=true delete_sole_owner_retained=true records_affected=0 anonymize_scrubbed=true anonymize_revoked=1 anonymize_affected=2 delete_member_affected=26 delete_solo_org_affected=48 cascade_children_zero=true; PROOF page_props: owner=update+delete admin=update_only member=none token_hash_absent=true
PROOF rls_role_separation: app_user=LOGIN,NOSUPERUSER,NOBYPASSRLS,NOINHERIT migrator_admin=LOGIN,NOSUPERUSER,BYPASSRLS; tables_owned_by_migrator=10/10; force_rls_tables=6/6; global_non_rls=users,accounts,permissions; set_role=42501 create_table=42501; dml_grants=9/9_tables_select_insert_update_delete_only; ledger_privileges=denied select+insert+update+delete=42501; unscoped_app_rows=0/6_tables; admin_sees_tenants=2/2 memberships=2 invitations=2 roles=6 role_has_permissions=34 model_has_roles=2 model_has_permissions=1; delete_account_cascade=ok children_remaining=0 other_tenants_untouched=true
PROOF rls_fail_closed: cross_tenant_inserts=6/6_42501 cross_tenant_update_delete=12/12_zero_rows tenant_b_intact=true; nested_cross_tenant=status_500 message_matches=true outer_a_rows_before=1 after=1 outer_guc_preserved=true b_visible_in_outer=0; same_tenant_nesting=1/1; nontransactional_set_config=true_setting_empty=true unscoped_rows=0; empty_guc_rows=0 reset_rows=0; app_account_role_pre_guc=owner app_user_memberships_pre_guc=1 search_path_pinned=2/2
PROOF pooled_reuse_max1: max_connections=1 steps=7 pg_backend_pid=231 distinct_backend_pids=1 identical_across_steps=true step_pids=[231, 231, 231, 231, 231, 231, 231] step_rows=[1, 1, 0, 0, 0, 1, 1] unscoped_1_rows=0 unscoped_2_rows=0 rollback_rows=0 rollback_probe_remaining=0 setting_after_rollback=empty zero_state_leak=true
PROOF pool_stress: max_connections=2 tasks=48 tenant_a_tasks=24 tenant_b_tasks=24 distinct_backend_pids=2 pids={235, 237} cross_tenant_leaks=0 tenant_counts=[invitations=24,roles=27,role_has_permissions=41,memberships=1] per_tenant admin_totals=[invitations=48,roles=54,role_has_permissions=82] admin_row_match=true unscoped_reads_after_stress=32/32_zero_rows
PROOF review_regressions: cross_fk_sqlstate=23503 cross_fk_constraint=model_has_roles_role_id_account_id_fkey cross_fk_rows_after=1 race_successes=1 race_remaining_members=1 race_survivor_delete_capable=true race_owner_synced=true direct_remove_escalation=true direct_demote_escalation=true direct_org_members=3 sole_owner_synced=true carol_sole_remove_protected=true owner_after_transfer=true dave_retained_affected=0 dave_retained_reason_sole=true dave_zero_mutations=true alice_delete_affected=26 alice_delete_clean=true transfer_intact=true scoped_export_owned_accounts=1 scoped_export_other_leaks=0 scoped_anonymize_affected=1 scoped_anonymize_retained=true scoped_anonymize_global_user_preserved=true scoped_solo_delete_affected=24 scoped_solo_rows_left=0 middleware_tenant_role=member middleware_actor_role=member middleware_member_perms=2 middleware_owner_perms=8 middleware_nonmember=403 middleware_revoked=403 invalid_base_urls_rejected=7 path_base_url_valid=true
```

Test map (`crates/kit-tenancy/tests/postgres_integration.rs`):

| Test | Focus |
|---|---|
| `test_01_provider_registration_and_mode_aware_navigation` | Provider dedup, module/permissions, mode-aware nav + page contracts, hooks, idempotent migrations |
| `test_02_unified_schema_uuidv7_and_three_account_modes` | Three account modes, one-personal unique index, CHECKs (`23514`), UUIDv7 ordering across 6 tables |
| `test_03_invitation_lifecycle_auth_mailer_and_audit` | Mailer capture/redaction, SHA-256 hash persistence, mismatch/expired/revoked/replay/already-member, mail-failure compensating revoke, audit metadata leak check |
| `test_04_rbac_spatie_uuidv7_custom_roles_permissions_and_membership_gate` | Role perms, custom role permission-only check, global role rejection (Rust + DB), wildcard disabled, rogue `model_has_roles` denied, escalation blocked, last-owner protection + second-owner promotion, authorizer matrix |
| `test_05_http_middleware_reverb_channel_and_privacy_hook` | `RequireTenant` 401/400/403/200 + context match + active tenant switch, Reverb auth 200/403, privacy export/delete refusal/delete cascade/anonymize, page props `can_*` + no token leaks |
| `test_06_rls_invariant_role_separation_and_force_rls` | `pg_roles`, ownership, FORCE RLS flags, SET ROLE/DDL `42501`, DML-only grants, ledger denied, unscoped 0 rows, admin two-tenant counts, `delete_account` cascade |
| `test_07_rls_invariant_fail_closed_and_nested_cross_tenant_rejection` | Cross-tenant INSERT `42501` on 6 tables, UPDATE/DELETE 0 rows, nested cross-tenant 500 + outer preservation, same-tenant nesting, non-transactional/empty/RESET GUC fail-closed, `SECURITY DEFINER` helpers + `search_path` |
| `test_08_rls_invariant_pooled_reuse_max1_zero_leak` | 7-step pooled reuse, identical `pg_backend_pid`, rollback zero leak, unscoped zero rows |
| `test_09_rls_invariant_concurrent_48_task_stress_max2_zero_leak` | 48 concurrent tasks / 2 connections, exact per-tenant & admin counts, zero cross-tenant leaks, 32/32 unscoped zero reads |
| `test_10_review_regressions` | Composite FK cross-tenant `model_has_roles` `23503`, concurrent last-owner race (`tokio::join!`), direct `model_has_permissions` `account.delete` escalation + last-owner counting + owner sync, ownership transfer + privacy delete retain/clean semantics, account-scoped privacy export/anonymize/solo delete, single-lookup `RequireTenant` role/permissions/403, `accept_invitation_base_url` validation |

### Slice 3 cross-family review remediation notes

An independent Gemini Helium cross-family review of `P1-Tenancy` raised 9 findings (3 High, 3 Medium,
3 Low); all 9 were remediated:

- **High 1 + High 2 — `TenancyPrivacyHook` (`src/hooks.rs`).** Account-scoped export
  filters owned accounts to the scoped account; account-scoped anonymize no longer mutates the
  global `users` row and only revokes pending invitations in the scoped account with a retained
  reason; delete bases sole-owner protection on RBAC delete-capable membership (role OR direct
  `model_has_permissions`) instead of stale `accounts.owner_user_id`; account-scoped delete locks
  the account row `FOR UPDATE`, deletes solo/personal accounts atomically, and transfers
  `owner_user_id`; global delete pre-checks all candidates sorted by `AccountId`, cleans each in
  its own tenant tx (multi-account atomicity limitation documented because `with_tenant_tx` forbids
  cross-tenant nesting), and refuses to delete `users` while any `accounts.owner_user_id` or
  `user_memberships` entry still references it; hardcoded `'user'` strings replaced with
  `rbac::USER_MODEL_TYPE`.
- **High 3 + Medium 2 — atomic single-tx membership mutations & direct grants (`src/service.rs`).**
  `update_member_role` and `remove_member` run in one `with_tenant_tx` with `accounts FOR UPDATE`,
  in-tx permission and effective-permission checks (role UNION direct grants), permission-based
  anti-escalation against both the target's effective permissions and the new role, direct-grant-aware
  delete-capable counting, and `accounts.owner_user_id` synchronization to the earliest
  delete-capable member. `delete_account` locks `accounts FOR UPDATE`; `accept_invitation` locks it
  `FOR SHARE`.
- **Medium 1 — composite FK (`migrations/0002_create_rbac_tables.sql`).** `roles UNIQUE (id,
  account_id)` + `model_has_roles FOREIGN KEY (role_id, account_id) REFERENCES roles(id,
  account_id) ON DELETE CASCADE` removes the standalone `role_id REFERENCES roles(id)` FK and
  blocks cross-tenant role assignment by a table owner (proven `23503`).
- **Medium 3 — documentation updates (`docs/phase-1/02-tenancy.md`).** Documents the unjoined-invitation
  RLS tradeoff, global multi-tx privacy delete limitation, ownership synchronization, direct grants,
  and accurate test/review traceability.
- **Low 1 — single membership lookup (`src/rbac.rs`, `src/middleware.rs`).** `VerifiedSubject` now
  carries `role: AccountRole` via `role()` populated by the single `membership_role` call inside
  `verified_subject`; `RequireTenant` calls `verified_subject` once, maps `NotAMember` to `403`, and
  reuses `subject.role()` for both contexts.
- **Low 2 — password validator & default docs (`src/migrations.rs`).** `validate_password` rejects
  `'\\'` (unit-test covered); `PostgresRoleConfig::default()` docs state hardcoded credentials are
  for local development/tests only and production callers must pass explicit secrets.
- **Low 3 — invitation hardening (`src/service.rs`).** `accept_invitation_base_url` validated
  (non-empty, non-protocol-relative `/` or `http(s)://`, no whitespace/control/`?`/`#`);
  compensating-revoke failure after mail failure is included in `TenancyServiceError::Mail` with an
  explicit "invitation may still be active" warning (unit-test covered); `accept_invitation` compares
  emails via Unicode `trim().to_lowercase()`.
- **Re-review follow-up fixes.** `TenancyPrivacyHook::with_guard` propagates the configured
  `permission_guard` from `TenancyServiceProvider` (avoiding hardcoded `"web"` in custom-guard apps);
  `count_delete_capable_members`, `member_is_delete_capable`, and `earliest_delete_capable_member`
  join `model_has_roles` instead of `r.name = m.role`; `validate_accept_invitation_base_url` rejects
  protocol-relative `//` URLs; global `TenancyPrivacyHook::delete` re-checks `user_memberships`
  before `DELETE FROM users`; `TenancyPrivacyHook::user_row` attributes errors to its caller's
  operation (`"export"` / `"anonymize"`).
- **Regression evidence.** `test_10_review_regressions` passes against live PostgreSQL 17; see the
  `PROOF review_regressions` line above and the refreshed `test_05` cascade counts
  (`delete_member_affected=26`, `delete_solo_org_affected=48`, `cascade_children_zero=true`).
  `cargo clippy --workspace --all-targets -- -D warnings` exits `0` (only the pre-existing manifest
  note `unused workspace dependency kit-mail-smtp` remains, in out-of-scope `Cargo.toml`).
  `docker ps -a --filter name=p1-tenancy-pg-55441` is empty after the run; no temporary container
  was left behind.
