-- Payouts: available money sent from Kivanta's MTN Disbursement account to a
-- payee's payout number, on a daily schedule or on request. MTN's transfer fee
-- is taken from the payout. While MTN is processing it the money sits in
-- `payee_in_payout`; it moves to `payee_paid_out` once MTN confirms, or back to
-- `payee_available` if MTN refuses.

CREATE TABLE payouts (
    id                 uuid PRIMARY KEY,           -- also MTN's X-Reference-Id
    organization_id    uuid NOT NULL REFERENCES organizations (id),
    project_id         uuid REFERENCES projects (id),
    environment        text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    payout_account_id  uuid NOT NULL REFERENCES payout_accounts (id),
    msisdn             text NOT NULL CHECK (msisdn ~ '^256[0-9]{9}$'),
    account_name       text NOT NULL,
    -- Taken from the payee's balance; MTN's fee comes out of it.
    amount_minor       bigint NOT NULL CHECK (amount_minor > 0),
    mtn_fee_minor      bigint NOT NULL CHECK (mtn_fee_minor >= 0),
    sent_minor         bigint NOT NULL CHECK (sent_minor > 0),
    trigger            text NOT NULL CHECK (trigger IN ('scheduled', 'requested')),
    requested_by       uuid REFERENCES users (id),
    -- queued: not sent yet; submitted: sent, waiting for MTN's final status;
    -- review: MTN has no record after several tries, staff must decide.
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
    CONSTRAINT payouts_amounts CHECK (amount_minor = mtn_fee_minor + sent_minor),
    CONSTRAINT payouts_requested_by CHECK ((trigger = 'requested') = (requested_by IS NOT NULL))
);
-- At most one unfinished payout per payee and environment.
CREATE UNIQUE INDEX payouts_one_open ON payouts
    (organization_id, COALESCE(project_id, '00000000-0000-0000-0000-000000000000'::uuid), environment)
    WHERE status IN ('queued', 'submitted', 'review');
CREATE INDEX payouts_work_idx ON payouts (next_attempt_at) WHERE status IN ('queued', 'submitted');
CREATE INDEX payouts_payee_idx ON payouts (organization_id, project_id, created_at DESC);
CREATE TRIGGER payouts_set_updated_at BEFORE UPDATE ON payouts
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

ALTER TABLE ledger_entries DROP CONSTRAINT ledger_entries_account_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_account_check CHECK (account IN (
    'payee_pending', 'payee_available', 'payee_in_payout', 'payee_paid_out',
    'kivanta_fees', 'mtn_collection'));
ALTER TABLE ledger_entries DROP CONSTRAINT ledger_entries_kind_check;
ALTER TABLE ledger_entries ADD CONSTRAINT ledger_entries_kind_check CHECK (kind IN (
    'collection', 'release', 'payout_reserved', 'payout_paid', 'payout_returned'));
ALTER TABLE ledger_entries ADD COLUMN payout_id uuid REFERENCES payouts (id);

-- Staff can pause an organisation's payouts (Control).
ALTER TABLE organizations
    ADD COLUMN payouts_paused_at     timestamptz,
    ADD COLUMN payouts_paused_reason text,
    ADD COLUMN payouts_paused_by     uuid REFERENCES users (id),
    ADD CONSTRAINT organizations_payouts_pause CHECK (
        (payouts_paused_at IS NULL) = (payouts_paused_reason IS NULL));
