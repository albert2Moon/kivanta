-- Business payments: requested from the dashboard or paid through a payment link
-- (including a branch's QR code). They belong to an organisation, not a project.

ALTER TABLE payments
    ALTER COLUMN project_id DROP NOT NULL,
    ALTER COLUMN credential_id DROP NOT NULL,
    ADD COLUMN source text NOT NULL DEFAULT 'api'
        CHECK (source IN ('api', 'dashboard', 'payment_link')),
    ADD COLUMN branch_id uuid REFERENCES branches (id),
    ADD COLUMN payment_link_id uuid,
    ADD COLUMN created_by uuid REFERENCES users (id),
    ADD CONSTRAINT payments_api_has_project
        CHECK ((source = 'api') = (project_id IS NOT NULL AND credential_id IS NOT NULL));
ALTER TABLE payments ALTER COLUMN source DROP DEFAULT;

-- Idempotency for payments without a project is per organisation.
CREATE UNIQUE INDEX payments_org_idempotency_key ON payments (organization_id, environment, idempotency_key)
    WHERE project_id IS NULL;
CREATE INDEX payments_organization_idx ON payments (organization_id, created_at DESC);

CREATE TABLE payment_links (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    branch_id        uuid REFERENCES branches (id),
    -- Public, unguessable path segment: /pay/<slug>.
    slug             text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9]{10,32}$'),
    purpose          text NOT NULL DEFAULT 'link' CHECK (purpose IN ('link', 'branch_qr')),
    title            text NOT NULL CHECK (char_length(title) BETWEEN 2 AND 80),
    description      text CHECK (char_length(description) <= 160),
    -- NULL lets the payer enter the amount (used by branch QR codes).
    amount_minor     bigint CHECK (amount_minor IS NULL OR amount_minor > 0),
    currency         text NOT NULL DEFAULT 'UGX' CHECK (currency IN ('UGX')),
    status           text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT payment_links_branch_qr_has_branch CHECK (purpose <> 'branch_qr' OR branch_id IS NOT NULL)
);
CREATE INDEX payment_links_organization_idx ON payment_links (organization_id, created_at DESC);
-- One QR code per branch.
CREATE UNIQUE INDEX payment_links_one_qr_per_branch ON payment_links (branch_id) WHERE purpose = 'branch_qr';
CREATE TRIGGER payment_links_set_updated_at BEFORE UPDATE ON payment_links
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

ALTER TABLE payments ADD CONSTRAINT payments_payment_link_fk
    FOREIGN KEY (payment_link_id) REFERENCES payment_links (id);
