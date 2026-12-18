-- Kivanta's own billing: a monthly plan per organisation, invoiced per
-- calendar month (Africa/Kampala) and paid with mobile money through the
-- payment engine. Only verified (live) organisations are invoiced.

ALTER TABLE payments DROP CONSTRAINT payments_source_check;
ALTER TABLE payments ADD CONSTRAINT payments_source_check
    CHECK (source IN ('api', 'dashboard', 'payment_link', 'bundle', 'billing'));

CREATE TABLE subscriptions (
    organization_id  uuid PRIMARY KEY REFERENCES organizations (id),
    plan_code        text NOT NULL,
    status           text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'cancelled')),
    started_at       timestamptz NOT NULL DEFAULT now(),
    cancelled_at     timestamptz,
    updated_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT subscriptions_cancel_consistent CHECK ((status = 'cancelled') = (cancelled_at IS NOT NULL))
);
CREATE TRIGGER subscriptions_set_updated_at BEFORE UPDATE ON subscriptions
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

CREATE SEQUENCE billing_invoice_number;

CREATE TABLE billing_invoices (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    number           bigint NOT NULL UNIQUE DEFAULT nextval('billing_invoice_number'),
    plan_code        text NOT NULL,
    plan_name        text NOT NULL,
    -- First and last day of the billed calendar month (or the part of it billed).
    period_start     date NOT NULL,
    period_end       date NOT NULL CHECK (period_end >= period_start),
    amount_minor     bigint NOT NULL CHECK (amount_minor > 0),
    currency         text NOT NULL DEFAULT 'UGX' CHECK (currency IN ('UGX')),
    due_date         date NOT NULL,
    status           text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'paid', 'void')),
    paid_payment_id  uuid REFERENCES payments (id),
    paid_at          timestamptz,
    voided_at        timestamptz,
    void_reason      text,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    -- One invoice per organisation and month, however often the job runs.
    UNIQUE (organization_id, period_start),
    CONSTRAINT billing_invoices_paid_consistent CHECK ((status = 'paid') = (paid_at IS NOT NULL AND paid_payment_id IS NOT NULL)),
    CONSTRAINT billing_invoices_void_consistent CHECK ((status = 'void') = (voided_at IS NOT NULL))
);
CREATE INDEX billing_invoices_organization_idx ON billing_invoices (organization_id, period_start DESC);
CREATE TRIGGER billing_invoices_set_updated_at BEFORE UPDATE ON billing_invoices
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

-- Which payment attempts were made for which invoice.
CREATE TABLE billing_invoice_payments (
    payment_id  uuid PRIMARY KEY REFERENCES payments (id),
    invoice_id  uuid NOT NULL REFERENCES billing_invoices (id)
);
CREATE INDEX billing_invoice_payments_invoice_idx ON billing_invoice_payments (invoice_id);
