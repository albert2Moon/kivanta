-- Invoices: an itemised bill with its own payment link. The invoice is marked
-- paid, and its link disabled, in the same transaction in which a payment made
-- through that link is confirmed by the provider.

ALTER TABLE payment_links DROP CONSTRAINT payment_links_purpose_check;
ALTER TABLE payment_links ADD CONSTRAINT payment_links_purpose_check
    CHECK (purpose IN ('link', 'branch_qr', 'invoice'));

CREATE TABLE invoices (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    branch_id        uuid REFERENCES branches (id),
    number           integer NOT NULL CHECK (number > 0),
    customer_name    text NOT NULL CHECK (char_length(customer_name) BETWEEN 2 AND 120),
    customer_phone   text CHECK (customer_phone IS NULL OR customer_phone ~ '^2567[0-9]{8}$'),
    customer_email   text CHECK (customer_email IS NULL OR char_length(customer_email) <= 254),
    items            jsonb NOT NULL CHECK (jsonb_typeof(items) = 'array' AND jsonb_array_length(items) BETWEEN 1 AND 50),
    total_minor      bigint NOT NULL CHECK (total_minor > 0),
    currency         text NOT NULL DEFAULT 'UGX' CHECK (currency IN ('UGX')),
    due_date         date,
    note             text CHECK (note IS NULL OR char_length(note) <= 500),
    status           text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'paid', 'void')),
    payment_link_id  uuid NOT NULL UNIQUE REFERENCES payment_links (id),
    paid_payment_id  uuid REFERENCES payments (id),
    paid_at          timestamptz,
    voided_at        timestamptz,
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    UNIQUE (organization_id, number),
    CONSTRAINT invoices_paid_consistent CHECK ((status = 'paid') = (paid_at IS NOT NULL AND paid_payment_id IS NOT NULL)),
    CONSTRAINT invoices_void_consistent CHECK ((status = 'void') = (voided_at IS NOT NULL))
);
CREATE INDEX invoices_organization_idx ON invoices (organization_id, created_at DESC);
CREATE TRIGGER invoices_set_updated_at BEFORE UPDATE ON invoices
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();
