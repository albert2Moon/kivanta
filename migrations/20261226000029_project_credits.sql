-- Credits set aside for one developer project. A project with a pool for a
-- kind sends API messages from that pool only (never from the organisation's
-- shared credits), so one integration can't use up everyone's credits.
-- Projects without a pool keep using the organisation's credits.
CREATE TABLE project_credit_accounts (
    project_id       uuid NOT NULL,
    organization_id  uuid NOT NULL,
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    kind             text NOT NULL CHECK (kind IN ('sms', 'email')),
    balance          integer NOT NULL DEFAULT 0 CHECK (balance >= 0),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (project_id, environment, kind),
    FOREIGN KEY (project_id, organization_id) REFERENCES projects (id, organization_id)
);

-- project_id: the project pool that changed (NULL: the organisation's credits).
-- For allocate / return rows on the organisation's side, related_project_id
-- names the project the credits moved to or came back from.
ALTER TABLE credit_transactions
    ADD COLUMN project_id uuid REFERENCES projects (id),
    ADD COLUMN related_project_id uuid REFERENCES projects (id);
ALTER TABLE credit_transactions DROP CONSTRAINT credit_transactions_reason_check;
ALTER TABLE credit_transactions DROP CONSTRAINT credit_transactions_cause;
ALTER TABLE credit_transactions ADD CONSTRAINT credit_transactions_reason_check
    CHECK (reason IN ('purchase', 'message', 'refund', 'allocate', 'return'));
ALTER TABLE credit_transactions ADD CONSTRAINT credit_transactions_cause CHECK (
    (reason = 'purchase' AND purchase_id IS NOT NULL AND delta > 0 AND project_id IS NULL)
    OR (reason = 'message' AND message_id IS NOT NULL AND delta < 0)
    OR (reason = 'refund' AND message_id IS NOT NULL AND delta > 0)
    OR (reason IN ('allocate', 'return') AND purchase_id IS NULL AND message_id IS NULL
        AND (project_id IS NULL) <> (related_project_id IS NULL)));
CREATE INDEX credit_transactions_project_idx ON credit_transactions (project_id, created_at DESC)
    WHERE project_id IS NOT NULL;
