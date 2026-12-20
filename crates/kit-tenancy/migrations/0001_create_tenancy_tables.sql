-- Phase 1 P1-Tenancy Slice 1: unified accounts, memberships, and invitations
-- with UUIDv7 primary keys and fail-closed PostgreSQL 17 row level security.
--
-- Each statement is separated by `-- @statement` so the Rust migration runner
-- can execute one statement at a time through laravel::db without parsing
-- dollar-quoted function bodies. Run as `migrator_admin` (table owner with
-- BYPASSRLS); runtime traffic connects as `app_user` (NOSUPERUSER NOBYPASSRLS).
-- The migration DDL grants target the canonical roles `migrator_admin` and
-- `app_user` and the canonical schema `public`.

-- @statement
CREATE TABLE IF NOT EXISTS users (
    id UUID PRIMARY KEY,
    email TEXT UNIQUE NOT NULL,
    name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- @statement
ALTER TABLE users ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT now();

-- @statement
CREATE TABLE accounts (
    id UUID PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('personal', 'organization')),
    name TEXT NOT NULL,
    slug TEXT UNIQUE NOT NULL,
    owner_user_id UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- @statement
CREATE UNIQUE INDEX uq_accounts_one_personal_per_user
    ON accounts (owner_user_id)
    WHERE kind = 'personal';

-- @statement
CREATE INDEX idx_accounts_owner_user_id ON accounts (owner_user_id);

-- @statement
CREATE TABLE account_memberships (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role ~ '^[a-z][a-z0-9_-]{0,63}$'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (account_id, user_id)
);

-- @statement
CREATE INDEX idx_account_memberships_user_id ON account_memberships (user_id);

-- @statement
CREATE TABLE account_invitations (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    email TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role ~ '^[a-z][a-z0-9_-]{0,63}$'),
    invited_by_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    token_hash TEXT NOT NULL CHECK (token_hash ~ '^[0-9a-f]{64}$'),
    expires_at TIMESTAMPTZ NOT NULL,
    accepted_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (account_id, token_hash),
    CHECK (NOT (accepted_at IS NOT NULL AND revoked_at IS NOT NULL))
);

-- @statement
CREATE INDEX idx_account_invitations_account_email
    ON account_invitations (account_id, lower(email));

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
    SELECT m.role
    FROM public.account_memberships AS m
    WHERE m.user_id = p_user_id
      AND m.account_id = p_account_id
    LIMIT 1
$$;

-- @statement
CREATE FUNCTION app_user_memberships(p_user_id uuid)
RETURNS TABLE (account_id uuid, role text)
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog, public
AS $$
    SELECT m.account_id, m.role
    FROM public.account_memberships AS m
    WHERE m.user_id = p_user_id
    ORDER BY m.account_id
$$;

-- @statement
REVOKE ALL ON FUNCTION app_account_role(uuid, uuid) FROM PUBLIC;

-- @statement
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
        GRANT EXECUTE ON FUNCTION app_account_role(uuid, uuid) TO app_user;
    END IF;
END $$;

-- @statement
REVOKE ALL ON FUNCTION app_user_memberships(uuid) FROM PUBLIC;

-- @statement
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
        GRANT EXECUTE ON FUNCTION app_user_memberships(uuid) TO app_user;
    END IF;
END $$;

-- @statement
REVOKE ALL ON SCHEMA public FROM PUBLIC;

-- @statement
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
        GRANT USAGE ON SCHEMA public TO app_user;
    END IF;
END $$;

-- @statement
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'migrator_admin') THEN
        GRANT USAGE, CREATE ON SCHEMA public TO migrator_admin;
    END IF;
END $$;

-- Explicit table-list grants keep the migration ledger inaccessible to
-- `app_user`.
-- @statement
REVOKE ALL ON users, accounts, account_memberships, account_invitations FROM PUBLIC;

-- @statement
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON users, accounts, account_memberships, account_invitations TO app_user;
    END IF;
END $$;

-- @statement
ALTER TABLE account_memberships ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE account_memberships FORCE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE account_invitations ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE account_invitations FORCE ROW LEVEL SECURITY;

-- @statement
CREATE POLICY tenant_isolation ON account_memberships
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);

-- @statement
CREATE POLICY tenant_isolation ON account_invitations
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);
