-- Branches of a business (shops, counters, offices). Payments, QR codes and staff
-- will be attributed to branches later. Archived branches are kept for history.

CREATE TABLE branches (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    name             text NOT NULL,
    location         text NOT NULL,
    phone            text,
    status           text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'archived')),
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    archived_at      timestamptz,
    CONSTRAINT branches_name_length CHECK (char_length(name) BETWEEN 2 AND 80),
    CONSTRAINT branches_location_length CHECK (char_length(location) BETWEEN 2 AND 200),
    CONSTRAINT branches_archive_consistent CHECK ((status = 'archived') = (archived_at IS NOT NULL))
);
-- Active branch names are unique within a business (case-insensitive).
CREATE UNIQUE INDEX branches_unique_active_name ON branches (organization_id, lower(name)) WHERE status = 'active';
CREATE INDEX branches_organization_idx ON branches (organization_id, created_at);
CREATE TRIGGER branches_set_updated_at BEFORE UPDATE ON branches
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();
