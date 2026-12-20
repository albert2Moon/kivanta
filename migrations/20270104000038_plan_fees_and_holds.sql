-- Kivanta's collection fee is decided when a payment is created (from the
-- organisation's plan) and copied to its settlement item. Older payments have
-- none and settle at config/settlement.json's fee_basis_points.
ALTER TABLE payments ADD COLUMN fee_basis_points integer
    CHECK (fee_basis_points BETWEEN 0 AND 10000);

-- Kivanta's own payout fee (by amount band, free on some plans), separate from
-- the network's fee.
ALTER TABLE payouts ADD COLUMN kivanta_fee_minor bigint NOT NULL DEFAULT 0
    CHECK (kivanta_fee_minor >= 0);
ALTER TABLE payouts DROP CONSTRAINT payouts_amounts;
ALTER TABLE payouts ADD CONSTRAINT payouts_amounts
    CHECK (amount_minor = mtn_fee_minor + kivanta_fee_minor + sent_minor);

ALTER TABLE ledger_entries DROP CONSTRAINT ledger_entries_kind_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_kind_check CHECK (kind IN (
    'collection', 'release', 'payout_reserved', 'payout_paid', 'payout_returned',
    'payout_fee', 'refund_reserved', 'refund_paid', 'refund_returned'));

-- Staff fix an organisation's holding period (24 or 48 hours); without a row
-- it is earned automatically (see settlement.rs).
CREATE TABLE organization_hold_settings (
    organization_id  uuid PRIMARY KEY REFERENCES organizations (id),
    hold_hours       integer NOT NULL CHECK (hold_hours > 0),
    note             text NOT NULL,
    updated_by       uuid NOT NULL REFERENCES users (id),
    updated_at       timestamptz NOT NULL DEFAULT now()
);
