-- Plans with limits (config/billing-plans.json). Every organisation has one
-- plan: starter (free) unless it chose or was given another.

ALTER TABLE subscriptions ALTER COLUMN updated_by DROP NOT NULL;
-- A downgrade waits for the next billing period (the 1st of next month).
ALTER TABLE subscriptions
    ADD COLUMN pending_plan_code text,
    ADD COLUMN pending_from date,
    ADD CONSTRAINT subscriptions_pending_consistent
        CHECK ((pending_plan_code IS NULL) = (pending_from IS NULL));

-- Cancelled plans become the free plan; organisations without one get it.
UPDATE subscriptions SET plan_code = 'starter', status = 'active', cancelled_at = NULL
 WHERE status = 'cancelled';
INSERT INTO subscriptions (organization_id, plan_code)
SELECT o.id, 'starter' FROM organizations o
 WHERE NOT EXISTS (SELECT 1 FROM subscriptions s WHERE s.organization_id = o.id);

-- Every plan change, for history windows after a downgrade (30 days' grace).
CREATE TABLE plan_changes (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    from_plan        text NOT NULL,
    to_plan          text NOT NULL,
    changed_by       uuid REFERENCES users (id),
    changed_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX plan_changes_org_idx ON plan_changes (organization_id, changed_at DESC);

-- Staff's per-organisation changes (Enterprise, or a one-off).
CREATE TABLE organization_plan_overrides (
    organization_id       uuid PRIMARY KEY REFERENCES organizations (id),
    monthly_amount_minor  bigint CHECK (monthly_amount_minor >= 0),
    annual_amount_minor   bigint CHECK (annual_amount_minor >= 0),
    collection_fee_bps    integer CHECK (collection_fee_bps BETWEEN 0 AND 10000),
    -- {"branches": 50, "webhook_endpoints": null}: null is unlimited.
    limits                jsonb NOT NULL DEFAULT '{}',
    -- {"payout_on_request": true}
    features              jsonb NOT NULL DEFAULT '{}',
    updated_by            uuid NOT NULL REFERENCES users (id),
    updated_at            timestamptz NOT NULL DEFAULT now()
);

-- Paid add-ons that raise a limit (growth only, set by staff).
CREATE TABLE organization_addons (
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    addon_code       text NOT NULL,
    quantity         integer NOT NULL CHECK (quantity > 0),
    updated_by       uuid NOT NULL REFERENCES users (id),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (organization_id, addon_code)
);

-- What an invoice is made of: the plan, add-ons, upgrade differences.
CREATE TABLE billing_invoice_lines (
    id            uuid PRIMARY KEY,
    invoice_id    uuid NOT NULL REFERENCES billing_invoices (id),
    kind          text NOT NULL CHECK (kind IN ('plan', 'addon', 'adjustment')),
    description   text NOT NULL,
    amount_minor  bigint NOT NULL CHECK (amount_minor > 0),
    position      integer NOT NULL
);
CREATE INDEX billing_invoice_lines_invoice_idx ON billing_invoice_lines (invoice_id, position);

-- Charges waiting for the next invoice (an upgrade's difference for the rest
-- of a month already invoiced).
CREATE TABLE billing_adjustments (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    description      text NOT NULL,
    amount_minor     bigint NOT NULL CHECK (amount_minor > 0),
    invoice_id       uuid REFERENCES billing_invoices (id),
    created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX billing_adjustments_open_idx ON billing_adjustments (organization_id) WHERE invoice_id IS NULL;
