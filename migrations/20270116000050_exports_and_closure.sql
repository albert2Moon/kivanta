-- Data exports (a ZIP built by the worker, downloadable for 7 days) and
-- account closure.
CREATE TABLE data_exports (
    id               uuid PRIMARY KEY,
    scope            text NOT NULL CHECK (scope IN ('personal', 'organization')),
    requested_by     uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    organization_id  uuid REFERENCES organizations (id) ON DELETE CASCADE,
    status           text NOT NULL DEFAULT 'pending'
                     CHECK (status IN ('pending', 'ready', 'failed', 'expired')),
    file             bytea,
    size_bytes       bigint,
    failure          text,
    created_at       timestamptz NOT NULL DEFAULT now(),
    ready_at         timestamptz,
    expires_at       timestamptz,
    CONSTRAINT data_exports_scope_org CHECK ((scope = 'organization') = (organization_id IS NOT NULL)),
    CONSTRAINT data_exports_file_ready CHECK ((file IS NOT NULL) = (status = 'ready'))
);
CREATE INDEX data_exports_requested_by ON data_exports (requested_by, created_at DESC);
CREATE INDEX data_exports_organization ON data_exports (organization_id, created_at DESC)
    WHERE organization_id IS NOT NULL;
-- At most one export being built per person and scope.
CREATE UNIQUE INDEX data_exports_one_pending ON data_exports
    (requested_by, scope, COALESCE(organization_id, '00000000-0000-0000-0000-000000000000'))
    WHERE status = 'pending';

-- A closed personal account is anonymised; closed_at records when.
ALTER TABLE users ADD COLUMN closed_at timestamptz;

-- A closed organisation is soft-deleted (deleted_at) and keeps its records;
-- these say who closed it.
ALTER TABLE organizations ADD COLUMN closed_by uuid REFERENCES users (id);
