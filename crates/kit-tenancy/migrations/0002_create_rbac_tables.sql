-- Phase 1 P1-Tenancy Slice 1: team-scoped RBAC tables for the
-- `spatie-laravel-permission 0.1.7` wrapper with UUIDv7 keys.
--
-- `permissions` is the global catalog; every role is owned by an account
-- (`account_id NOT NULL` forbids global roles at the schema level). Run as
-- `migrator_admin`; runtime traffic connects as `app_user`.

-- @statement
CREATE TABLE permissions (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    guard_name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (name, guard_name)
);

-- @statement
CREATE TABLE roles (
    id UUID PRIMARY KEY,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (name ~ '^[a-z][a-z0-9_-]{0,63}$'),
    guard_name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (account_id, name, guard_name),
    UNIQUE (id, account_id)
);

-- @statement
CREATE INDEX idx_roles_account_id ON roles (account_id);

-- @statement
CREATE TABLE role_has_permissions (
    permission_id UUID NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    role_id UUID NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    PRIMARY KEY (permission_id, role_id)
);

-- @statement
CREATE INDEX idx_role_has_permissions_role_id ON role_has_permissions (role_id);

-- @statement
CREATE TABLE model_has_roles (
    role_id UUID NOT NULL,
    model_type TEXT NOT NULL,
    model_id UUID NOT NULL,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    PRIMARY KEY (account_id, role_id, model_id, model_type),
    FOREIGN KEY (role_id, account_id) REFERENCES roles(id, account_id) ON DELETE CASCADE
);

-- @statement
CREATE INDEX idx_model_has_roles_model ON model_has_roles (model_id, model_type);

-- @statement
CREATE INDEX idx_model_has_roles_account_id ON model_has_roles (account_id);

-- @statement
CREATE TABLE model_has_permissions (
    permission_id UUID NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    model_type TEXT NOT NULL,
    model_id UUID NOT NULL,
    account_id UUID NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    PRIMARY KEY (account_id, permission_id, model_id, model_type)
);

-- @statement
CREATE INDEX idx_model_has_permissions_model
    ON model_has_permissions (model_id, model_type);

-- @statement
CREATE INDEX idx_model_has_permissions_account_id
    ON model_has_permissions (account_id);

-- Explicit table-list grants keep the migration ledger inaccessible to
-- `app_user`.
-- @statement
REVOKE ALL ON permissions, roles, role_has_permissions, model_has_roles,
    model_has_permissions FROM PUBLIC;

-- @statement
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON permissions, roles, role_has_permissions, model_has_roles, model_has_permissions TO app_user;
    END IF;
END $$;

-- @statement
ALTER TABLE roles ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE role_has_permissions ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE role_has_permissions FORCE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE roles FORCE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE model_has_roles ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE model_has_roles FORCE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE model_has_permissions ENABLE ROW LEVEL SECURITY;

-- @statement
ALTER TABLE model_has_permissions FORCE ROW LEVEL SECURITY;

-- @statement
CREATE POLICY tenant_isolation ON roles
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);

-- @statement
CREATE POLICY tenant_isolation ON model_has_roles
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);

-- @statement
CREATE POLICY tenant_isolation ON model_has_permissions
    USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
    WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid);

-- @statement
CREATE POLICY tenant_isolation ON role_has_permissions
    USING (
        EXISTS (
            SELECT 1
            FROM public.roles AS r
            WHERE r.id = role_has_permissions.role_id
              AND r.account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid
        )
    )
    WITH CHECK (
        EXISTS (
            SELECT 1
            FROM public.roles AS r
            WHERE r.id = role_has_permissions.role_id
              AND r.account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid
        )
    );
