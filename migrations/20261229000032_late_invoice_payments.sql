-- A customer can pay an invoice at the moment it is voided (the payment was
-- already on its way). The money is collected like any payment; the invoice
-- records it and an owner decides (decided with the owner on 2026-12-18):
-- keep it as a normal payment, or refund the payer in full through MTN
-- Disbursement. A refund takes the business's share from its held or available
-- money, returns Kivanta's fee, and takes MTN's transfer fee from the
-- business's available money.
ALTER TABLE invoices
    ADD COLUMN late_payment_id uuid REFERENCES payments (id),
    -- awaiting: no decision yet; kept; refunding; refunded; refund_failed
    -- (money back with the business, the owner can decide again).
    ADD COLUMN late_payment_state text CHECK (late_payment_state IN
        ('awaiting', 'kept', 'refunding', 'refunded', 'refund_failed')),
    ADD CONSTRAINT invoices_late_payment CHECK (
        (late_payment_id IS NULL) = (late_payment_state IS NULL)
        AND (late_payment_id IS NULL OR status = 'void'));

CREATE TABLE refunds (
    id                 uuid PRIMARY KEY,           -- also MTN's X-Reference-Id
    organization_id    uuid NOT NULL REFERENCES organizations (id),
    environment        text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    invoice_id         uuid NOT NULL REFERENCES invoices (id),
    payment_id         uuid NOT NULL REFERENCES payments (id),
    msisdn             text NOT NULL CHECK (msisdn ~ '^256[0-9]{9}$'),
    -- Sent to the payer: the whole payment.
    amount_minor       bigint NOT NULL CHECK (amount_minor > 0),
    -- Where the money came from.
    business_minor     bigint NOT NULL CHECK (business_minor >= 0),
    from_held          boolean NOT NULL,
    kivanta_fee_minor  bigint NOT NULL CHECK (kivanta_fee_minor >= 0),
    mtn_fee_minor      bigint NOT NULL CHECK (mtn_fee_minor >= 0),
    requested_by       uuid NOT NULL REFERENCES users (id),
    status             text NOT NULL DEFAULT 'queued'
                       CHECK (status IN ('queued', 'submitted', 'succeeded', 'failed', 'review')),
    attempts           integer NOT NULL DEFAULT 0,
    next_attempt_at    timestamptz NOT NULL DEFAULT now(),
    provider_reference text,
    failure_reason     text,
    submitted_at       timestamptz,
    completed_at       timestamptz,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT refunds_amounts CHECK (amount_minor = business_minor + kivanta_fee_minor)
);
-- One refund in progress or done per payment.
CREATE UNIQUE INDEX refunds_one_per_payment ON refunds (payment_id)
    WHERE status IN ('queued', 'submitted', 'review', 'succeeded');
CREATE INDEX refunds_work_idx ON refunds (next_attempt_at) WHERE status IN ('queued', 'submitted');
CREATE TRIGGER refunds_set_updated_at BEFORE UPDATE ON refunds
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

-- refunds_in_progress: on its way back to the payer; refunded: sent back.
ALTER TABLE ledger_entries DROP CONSTRAINT ledger_entries_account_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_account_check CHECK (account IN (
    'payee_pending', 'payee_available', 'payee_in_payout', 'payee_paid_out',
    'kivanta_fees', 'mtn_collection', 'refunds_in_progress', 'refunded'));
ALTER TABLE ledger_entries DROP CONSTRAINT ledger_entries_kind_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_kind_check CHECK (kind IN (
    'collection', 'release', 'payout_reserved', 'payout_paid', 'payout_returned',
    'refund_reserved', 'refund_paid', 'refund_returned'));
ALTER TABLE ledger_entries ADD COLUMN refund_id uuid REFERENCES refunds (id);
