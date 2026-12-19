-- Phase 0 P0-D Slice 1A: unified Account schema with UUIDv7 primary keys and
-- fail-closed PostgreSQL 17 row level security.
--
-- Each statement is separated by `-- @statement` so the Rust migration runner
-- can execute one statement at a time through laravel::db without parsing
-- dollar-quoted function bodies. Run as `migrator_admin` (table owner with
-- BYPASSRLS); runtime traffic connects as `app_user` (NOSUPERUSER NOBYPASSRLS).

-- @statement
CREATE TABLE users (
    id UUID PRIMARY KEY,
    email TEXT UNIQUE NOT NULL,
    name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- @statement
CREATE TABLE accounts (
    id UUID PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('personal', 'organization')),
    name TEXT NOT NULL,
    slug TEXT UNIQUE NOT NULL,
    owner_user_id UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- @statement
CREATE UNIQUE INDEX uq_accounts_one_personal_per_user
    ON accounts (owner_user_id)
    WHERE kind = 'personal';

-- @statement
CREATE TABLE account_memberships (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (account_id, user_id)
);

-- @statement
CREATE TABLE account_invitations (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    email TEXT NOT NULL,
    role TEXT NOT NULL,
    token_hash TEXT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    accepted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (account_id, token_hash)
);

-- @statement
CREATE TABLE projects (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Narrow membership lookup used before tenant GUC is set. SECURITY DEFINER is
-- owned by migrator_admin (BYPASSRLS), returns only the role for the exact
-- (user_id, account_id) pair, and pins search_path to prevent hijacking.
-- @statement
CREATE FUNCTION app_account_role(p_user_id uuid, p_account_id uuid)
RETURNS text
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog, public
AS $$
    SELECT role
    FROM public.account_memberships
    WHERE user_id = p_user_id
      AND account_id = p_account_id
    LIMIT 1
$$;

-- @statement
REVOKE ALL ON FUNCTION app_account_role(uuid, uuid) FROM PUBLIC;

-- @statement
GRANT EXECUTE ON FUNCTION app_account_role(uuid, uuid) TO app_user;

-- @statement
REVOKE ALL ON SCHEMA public FROM PUBLIC;

-- @statement
GRANT USAGE ON SCHEMA public TO app_user;

-- @statement
GRANT USAGE, CREATE ON SCHEMA public TO migrator_admin;

-- @statement
REVOKE ALL ON ALL TABLES IN SCHEMA public FROM PUBLIC;

-- @statement
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO app_user;

-- @statement
ALTER TABLE projects ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE projects FORCE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE account_invitations ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE account_invitations FORCE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE account_memberships ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE account_memberships FORCE ROW LEVEL SECURITY;

-- @statement
CREATE POLICY tenant_isolation ON projects
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);

-- @statement
CREATE POLICY tenant_isolation ON account_invitations
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);

-- @statement
CREATE POLICY tenant_isolation ON account_memberships
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);
