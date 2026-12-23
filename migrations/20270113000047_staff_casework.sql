-- Control casework (2026-12-23): a case log for customer complaints and
-- disputes, and one shared way to assign queue items to a staff member and keep
-- internal notes on them (cases, verification reviews, risk flags, payouts and
-- refunds under review). Nothing here moves money or decides a review: those
-- stay with the existing actions, which keep their own audit entries.

-- Support staff log and work cases; super admins have every platform permission.
INSERT INTO permissions (key, scope, description) VALUES
    ('platform.cases.manage', 'platform', 'Log and work customer cases, assign work and add staff notes');
INSERT INTO role_permissions (role_id, role_scope, permission_key, permission_scope)
SELECT r.id, r.scope, p.key, p.scope FROM roles r JOIN permissions p ON p.scope = r.scope
 WHERE p.key = 'platform.cases.manage' AND r.key IN ('platform_super_admin', 'platform_support');

CREATE SEQUENCE support_case_numbers;

CREATE TABLE support_cases (
    id               uuid PRIMARY KEY,
    -- Shown as CASE-000123; quoted to the customer on the phone.
    number           bigint NOT NULL UNIQUE DEFAULT nextval('support_case_numbers'),
    category         text NOT NULL CHECK (category IN
        ('payment_not_received', 'wrong_amount', 'refund_request', 'fraud_report',
         'payout_problem', 'account_access', 'other')),
    channel          text NOT NULL CHECK (channel IN ('phone', 'email', 'sms', 'whatsapp', 'in_person', 'other')),
    priority         text NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high', 'urgent')),
    status           text NOT NULL DEFAULT 'open' CHECK (status IN
        ('open', 'waiting_on_business', 'waiting_on_customer', 'resolved')),
    subject          text NOT NULL CHECK (char_length(subject) BETWEEN 3 AND 120),
    description      text NOT NULL CHECK (char_length(description) BETWEEN 3 AND 4000),
    -- Who complained: a payer, a business, anyone. At least a name.
    contact_name     text NOT NULL CHECK (char_length(contact_name) BETWEEN 1 AND 120),
    contact_phone    text,
    contact_email    text,
    organization_id  uuid REFERENCES organizations (id),
    payment_id       uuid REFERENCES payments (id),
    resolution       text CHECK (resolution IS NULL OR char_length(resolution) BETWEEN 3 AND 2000),
    resolved_by      uuid REFERENCES users (id),
    resolved_at      timestamptz,
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT support_cases_resolved CHECK (
        (status = 'resolved') = (resolution IS NOT NULL AND resolved_at IS NOT NULL AND resolved_by IS NOT NULL))
);
CREATE INDEX support_cases_status ON support_cases (status, created_at DESC);
CREATE INDEX support_cases_organization ON support_cases (organization_id, created_at DESC);
CREATE INDEX support_cases_payment ON support_cases (payment_id) WHERE payment_id IS NOT NULL;

-- Who is working an item. One row per item; no row means unassigned.
CREATE TABLE staff_assignments (
    target_type  text NOT NULL CHECK (target_type IN ('case', 'verification', 'risk_flag', 'payout', 'refund')),
    target_id    uuid NOT NULL,
    assigned_to  uuid NOT NULL REFERENCES users (id),
    assigned_by  uuid NOT NULL REFERENCES users (id),
    assigned_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (target_type, target_id)
);
CREATE INDEX staff_assignments_assignee ON staff_assignments (assigned_to);

-- Internal notes, visible only to staff. Never edited or deleted.
CREATE TABLE staff_notes (
    id           uuid PRIMARY KEY,
    target_type  text NOT NULL CHECK (target_type IN ('case', 'verification', 'risk_flag', 'payout', 'refund')),
    target_id    uuid NOT NULL,
    author_id    uuid NOT NULL REFERENCES users (id),
    body         text NOT NULL CHECK (char_length(body) BETWEEN 1 AND 2000),
    created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX staff_notes_target ON staff_notes (target_type, target_id, created_at);

CREATE FUNCTION staff_notes_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'staff notes are append-only';
END $$;
CREATE TRIGGER staff_notes_append_only BEFORE UPDATE OR DELETE ON staff_notes
    FOR EACH ROW EXECUTE FUNCTION staff_notes_append_only();
