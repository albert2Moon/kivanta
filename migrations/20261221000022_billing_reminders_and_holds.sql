-- Overdue Kivanta invoices: reminder emails (each sent once per invoice) and a
-- billing hold that pauses live payments while an invoice is long overdue.
-- Test mode and paying Kivanta itself are never paused. The hold lifts as soon
-- as no invoice is that overdue any more (paid or voided).

CREATE TABLE billing_reminders (
    invoice_id  uuid NOT NULL REFERENCES billing_invoices (id),
    kind        text NOT NULL CHECK (kind IN ('issued', 'due_soon', 'overdue', 'final_notice', 'hold')),
    sent_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (invoice_id, kind)
);

ALTER TABLE organizations
    ADD COLUMN billing_hold_since      timestamptz,
    ADD COLUMN billing_hold_invoice_id uuid REFERENCES billing_invoices (id),
    ADD CONSTRAINT organizations_billing_hold_pair
        CHECK ((billing_hold_since IS NULL) = (billing_hold_invoice_id IS NULL));
