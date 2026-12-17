-- Organizations, memberships, roles and permissions.
--
-- Tenancy model: an organization is the tenant. Users join organizations through
-- organization_members with exactly one organization-scoped role. Platform staff
-- (super admins) receive platform-scoped roles through platform_role_assignments.
-- A role's scope is enforced by composite foreign keys, so an organization role can
-- never be granted platform-wide and vice versa.

CREATE TABLE permissions (
    key          text PRIMARY KEY,
    scope        text NOT NULL CHECK (scope IN ('organization', 'platform')),
    description  text NOT NULL,
    CONSTRAINT permissions_key_format CHECK (key ~ '^[a-z_]+(\.[a-z_]+)+$')
);

CREATE TABLE roles (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    key          text NOT NULL UNIQUE,
    scope        text NOT NULL CHECK (scope IN ('organization', 'platform')),
    name         text NOT NULL,
    description  text NOT NULL,
    is_system    boolean NOT NULL DEFAULT true,
    created_at   timestamptz NOT NULL DEFAULT now(),
    UNIQUE (id, scope)
);

CREATE TABLE role_permissions (
    role_id         uuid NOT NULL,
    role_scope      text NOT NULL,
    permission_key  text NOT NULL,
    permission_scope text NOT NULL,
    PRIMARY KEY (role_id, permission_key),
    FOREIGN KEY (role_id, role_scope) REFERENCES roles (id, scope) ON DELETE CASCADE,
    FOREIGN KEY (permission_key) REFERENCES permissions (key) ON DELETE CASCADE,
    -- A role may only hold permissions of its own scope.
    CONSTRAINT role_permissions_scope_match CHECK (role_scope = permission_scope)
);

CREATE TABLE organizations (
    id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name                 text NOT NULL,
    slug                 text NOT NULL,
    kind                 text NOT NULL CHECK (kind IN ('developer', 'business')),
    country_code         char(2) NOT NULL DEFAULT 'UG',
    status               text NOT NULL DEFAULT 'active'
                         CHECK (status IN ('active', 'suspended')),
    -- Never set to 'verified' automatically; only a platform reviewer may do so.
    verification_status  text NOT NULL DEFAULT 'unverified'
                         CHECK (verification_status IN ('unverified', 'pending', 'verified', 'rejected')),
    -- Non-sensitive public profile details (category, address, contact). No documents.
    profile              jsonb NOT NULL DEFAULT '{}'::jsonb,
    created_by           uuid NOT NULL REFERENCES users (id),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    -- Soft deletion is justified here: organizations will own financial and audit
    -- records that must outlive the organization's active life.
    deleted_at           timestamptz,
    CONSTRAINT organizations_name_length CHECK (char_length(name) BETWEEN 2 AND 160),
    CONSTRAINT organizations_slug_format CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    CONSTRAINT organizations_country_format CHECK (country_code ~ '^[A-Z]{2}$'),
    CONSTRAINT organizations_profile_is_object CHECK (jsonb_typeof(profile) = 'object')
);
CREATE UNIQUE INDEX organizations_slug_key ON organizations (slug);
CREATE INDEX organizations_created_by_idx ON organizations (created_by);
CREATE TRIGGER organizations_set_updated_at BEFORE UPDATE ON organizations
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

CREATE TABLE organization_members (
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    user_id          uuid NOT NULL REFERENCES users (id),
    role_id          uuid NOT NULL,
    role_scope       text NOT NULL DEFAULT 'organization' CHECK (role_scope = 'organization'),
    status           text NOT NULL DEFAULT 'active'
                     CHECK (status IN ('invited', 'active', 'removed')),
    invited_by       uuid REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (organization_id, user_id),
    FOREIGN KEY (role_id, role_scope) REFERENCES roles (id, scope)
);
CREATE INDEX organization_members_user_id_idx ON organization_members (user_id);
CREATE TRIGGER organization_members_set_updated_at BEFORE UPDATE ON organization_members
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

CREATE TABLE platform_role_assignments (
    user_id     uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role_id     uuid NOT NULL,
    role_scope  text NOT NULL DEFAULT 'platform' CHECK (role_scope = 'platform'),
    granted_by  uuid REFERENCES users (id),
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, role_id),
    FOREIGN KEY (role_id, role_scope) REFERENCES roles (id, scope)
);
