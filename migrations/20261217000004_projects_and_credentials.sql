-- Projects and API credentials.
--
-- Every project belongs to exactly one organization. API credentials carry the
-- organization id as well, and a composite foreign key guarantees that it matches
-- the project's organization — tenant ownership is enforced by the database, not
-- only by application code.

CREATE TABLE projects (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    name             text NOT NULL,
    slug             text NOT NULL,
    description      text,
    status           text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    -- Set only after the owning organization is verified and live access approved.
    live_enabled_at  timestamptz,
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    UNIQUE (organization_id, slug),
    UNIQUE (id, organization_id),
    CONSTRAINT projects_name_length CHECK (char_length(name) BETWEEN 2 AND 120),
    CONSTRAINT projects_slug_format CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$')
);
CREATE INDEX projects_organization_id_idx ON projects (organization_id);
CREATE TRIGGER projects_set_updated_at BEFORE UPDATE ON projects
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

-- Secret keys are shown once at creation. Only a SHA-256 hash is stored; the
-- non-secret prefix is kept for display and support.
CREATE TABLE api_credentials (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id       uuid NOT NULL,
    organization_id  uuid NOT NULL,
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    name             text NOT NULL,
    key_prefix       text NOT NULL,
    secret_hash      bytea NOT NULL,
    scopes           text[] NOT NULL DEFAULT '{}',
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    last_used_at     timestamptz,
    expires_at       timestamptz,
    revoked_at       timestamptz,
    revoked_by       uuid REFERENCES users (id),
    FOREIGN KEY (project_id, organization_id) REFERENCES projects (id, organization_id),
    CONSTRAINT api_credentials_secret_hash_length CHECK (octet_length(secret_hash) = 32),
    CONSTRAINT api_credentials_name_length CHECK (char_length(name) BETWEEN 1 AND 80),
    CONSTRAINT api_credentials_revocation_consistent
        CHECK ((revoked_at IS NULL) = (revoked_by IS NULL))
);
CREATE UNIQUE INDEX api_credentials_secret_hash_key ON api_credentials (secret_hash);
CREATE INDEX api_credentials_project_id_idx ON api_credentials (project_id);
CREATE INDEX api_credentials_organization_id_idx ON api_credentials (organization_id);
