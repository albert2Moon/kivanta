-- Settlement (decided 2026-12-21): Kivanta collects into its own MTN account,
-- holds each payment for 24-48 hours, then pays it out to the payee's MoMo
-- number minus Kivanta's fee. A payee is a business organisation or a
-- developer project. Money is tracked in an append-only, double-entry ledger.

-- Payouts permissions: owners manage the payout number; others may view.
INSERT INTO permissions (key, scope, description) VALUES
    ('payouts.read',   'organization', 'View balances, settlements and payouts'),
    ('payouts.manage', 'organization', 'Set the payout number and request payouts');
INSERT INTO role_permissions (role_id, role_scope, permission_key, permission_scope)
SELECT r.id, r.scope, p.key, p.scope FROM roles r JOIN permissions p ON p.scope = r.scope
 WHERE (p.key = 'payouts.manage' AND r.key = 'org_owner')
    OR (p.key = 'payouts.read' AND r.key IN ('org_owner', 'org_admin', 'org_finance', 'org_viewer'));

-- One row per collected payment: what it earned the payee and when it becomes available.
CREATE TABLE settlement_items (
    payment_id        uuid PRIMARY KEY REFERENCES payments (id),
    organization_id   uuid NOT NULL REFERENCES organizations (id),
    -- Set for developer projects (API payments); NULL for a business.
    project_id        uuid REFERENCES projects (id),
    environment       text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    gross_minor       bigint NOT NULL CHECK (gross_minor > 0),
    fee_minor         bigint NOT NULL CHECK (fee_minor >= 0),
    net_minor         bigint NOT NULL CHECK (net_minor >= 0),
    fee_basis_points  integer NOT NULL CHECK (fee_basis_points BETWEEN 0 AND 10000),
    hold_hours        integer NOT NULL CHECK (hold_hours > 0),
    available_at      timestamptz NOT NULL,
    released_at       timestamptz,
    created_at        timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT settlement_items_amounts CHECK (gross_minor = fee_minor + net_minor)
);
CREATE INDEX settlement_items_due_idx ON settlement_items (available_at) WHERE released_at IS NULL;
CREATE INDEX settlement_items_payee_idx ON settlement_items (organization_id, project_id, environment, created_at DESC);

CREATE TABLE ledger_entries (
    id               uuid PRIMARY KEY,
    -- The legs of one movement share a transfer id and sum to zero.
    transfer_id      uuid NOT NULL,
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    account          text NOT NULL CHECK (account IN (
                         'payee_pending', 'payee_available', 'payee_paid_out',
                         'kivanta_fees', 'mtn_collection')),
    organization_id  uuid REFERENCES organizations (id),
    project_id       uuid REFERENCES projects (id),
    amount_minor     bigint NOT NULL CHECK (amount_minor <> 0),
    kind             text NOT NULL CHECK (kind IN ('collection', 'release')),
    payment_id       uuid REFERENCES payments (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT ledger_entries_payee_owner CHECK (
        (account LIKE 'payee_%') = (organization_id IS NOT NULL))
);
CREATE INDEX ledger_entries_payee_idx ON ledger_entries (organization_id, project_id, environment, account);
CREATE INDEX ledger_entries_transfer_idx ON ledger_entries (transfer_id);

-- Append only: corrections are new entries, never edits.
CREATE FUNCTION kv_ledger_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'ledger entries cannot be changed or deleted';
END $$;
CREATE TRIGGER ledger_entries_append_only BEFORE UPDATE OR DELETE ON ledger_entries
    FOR EACH ROW EXECUTE FUNCTION kv_ledger_append_only();

-- Every transfer balances, checked when the transaction commits.
CREATE FUNCTION kv_ledger_transfer_balances() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF (SELECT COALESCE(SUM(amount_minor), 0) FROM ledger_entries
         WHERE transfer_id = NEW.transfer_id) <> 0 THEN
        RAISE EXCEPTION 'ledger transfer % does not balance', NEW.transfer_id;
    END IF;
    RETURN NULL;
END $$;
CREATE CONSTRAINT TRIGGER ledger_entries_balanced AFTER INSERT ON ledger_entries
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION kv_ledger_transfer_balances();

-- Where a payee's money is paid out: one active MTN MoMo number per business or
-- developer project. A change waits 48 hours (owners are emailed) before use.
CREATE TABLE payout_accounts (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    project_id       uuid REFERENCES projects (id),
    msisdn           text NOT NULL CHECK (msisdn ~ '^256[0-9]{9}$'),
    -- Name MTN has registered for the number, shown to confirm it is the right one.
    account_name     text NOT NULL,
    status           text NOT NULL CHECK (status IN ('pending', 'active', 'replaced', 'cancelled')),
    activates_at     timestamptz NOT NULL,
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX payout_accounts_one_active ON payout_accounts
    (organization_id, COALESCE(project_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE status = 'active';
CREATE UNIQUE INDEX payout_accounts_one_pending ON payout_accounts
    (organization_id, COALESCE(project_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE status = 'pending';
CREATE TRIGGER payout_accounts_set_updated_at BEFORE UPDATE ON payout_accounts
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();
