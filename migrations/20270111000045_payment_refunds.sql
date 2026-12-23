-- Refunds for any successful payment (decided with the owner on 2026-12-23):
-- full or partial, more than once up to the payment's amount; from the
-- dashboard (owners and admins) or the API (secret key). Refunds above
-- `refund_approval_threshold_minor` (config/settlement.json) wait for a
-- second owner or admin. Late invoice refunds keep working as before.

-- Owners and admins refund payments and approve refunds.
INSERT INTO permissions (key, scope, description) VALUES
    ('refunds.manage', 'organization', 'Refund payments and approve refunds');
INSERT INTO role_permissions (role_id, role_scope, permission_key, permission_scope)
SELECT r.id, r.scope, p.key, p.scope FROM roles r JOIN permissions p ON p.scope = r.scope
 WHERE p.key = 'refunds.manage' AND r.key IN ('org_owner', 'org_admin');

ALTER TABLE refunds ALTER COLUMN invoice_id DROP NOT NULL;
ALTER TABLE refunds ALTER COLUMN requested_by DROP NOT NULL;
ALTER TABLE refunds
    ADD COLUMN requested_by_credential uuid REFERENCES api_credentials (id),
    ADD COLUMN reason text CHECK (reason IS NULL OR char_length(reason) BETWEEN 1 AND 200),
    ADD COLUMN idempotency_key text,
    ADD COLUMN decided_by uuid REFERENCES users (id),
    ADD COLUMN decided_at timestamptz,
    ADD CONSTRAINT refunds_requester CHECK ((requested_by IS NULL) <> (requested_by_credential IS NULL));

ALTER TABLE refunds DROP CONSTRAINT refunds_status_check;
ALTER TABLE refunds ADD CONSTRAINT refunds_status_check CHECK (status IN
    ('awaiting_approval', 'queued', 'submitted', 'succeeded', 'failed', 'review', 'rejected'));

-- A late invoice payment still has at most one refund at a time; other
-- payments can have several, and the code keeps their total within the payment.
DROP INDEX refunds_one_per_payment;
CREATE UNIQUE INDEX refunds_one_per_late_invoice ON refunds (payment_id)
    WHERE invoice_id IS NOT NULL AND status IN ('queued', 'submitted', 'review', 'succeeded');
CREATE UNIQUE INDEX refunds_idempotency_key ON refunds (payment_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
CREATE INDEX refunds_payment_idx ON refunds (payment_id);
CREATE INDEX refunds_awaiting_idx ON refunds (organization_id) WHERE status = 'awaiting_approval';

-- The business's share already taken back out of a payment still in its
-- holding period; only the rest is released.
ALTER TABLE settlement_items
    ADD COLUMN refunded_minor bigint NOT NULL DEFAULT 0,
    ADD CONSTRAINT settlement_items_refunded CHECK (refunded_minor BETWEEN 0 AND net_minor);

-- refund.succeeded / refund.failed webhooks.
ALTER TABLE webhook_deliveries ADD COLUMN refund_id uuid REFERENCES refunds (id);
