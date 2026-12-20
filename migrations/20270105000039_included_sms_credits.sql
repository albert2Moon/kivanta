-- Included SMS credits that come with a paid plan.
--
-- `included` is the part of an organisation's balance that was granted with
-- its plan for `included_period` (the first day of a Kampala month). Messages
-- use it before purchased credits; whatever is left is removed when the next
-- period's credits are granted, so it never rolls over. It can't be moved to a
-- project's own pool.
ALTER TABLE credit_accounts
    ADD COLUMN included integer NOT NULL DEFAULT 0,
    ADD COLUMN included_period date,
    ADD CONSTRAINT credit_accounts_included CHECK (included >= 0 AND included <= balance);

-- How much of each change came from (or went back to) the included credits,
-- so a refund returns credits to the pool they came from.
ALTER TABLE credit_transactions
    ADD COLUMN included_delta integer NOT NULL DEFAULT 0;

ALTER TABLE credit_transactions DROP CONSTRAINT credit_transactions_reason_check;
ALTER TABLE credit_transactions DROP CONSTRAINT credit_transactions_cause;
ALTER TABLE credit_transactions ADD CONSTRAINT credit_transactions_reason_check
    CHECK (reason IN ('purchase', 'message', 'refund', 'allocate', 'return',
                      'included_grant', 'included_expiry'));
ALTER TABLE credit_transactions ADD CONSTRAINT credit_transactions_cause CHECK (
    (reason = 'purchase' AND purchase_id IS NOT NULL AND delta > 0 AND project_id IS NULL)
    OR (reason = 'message' AND message_id IS NOT NULL AND delta < 0)
    OR (reason = 'refund' AND message_id IS NOT NULL AND delta > 0)
    OR (reason IN ('allocate', 'return') AND purchase_id IS NULL AND message_id IS NULL
        AND (project_id IS NULL) <> (related_project_id IS NULL))
    OR (reason = 'included_grant' AND delta > 0 AND included_delta = delta
        AND purchase_id IS NULL AND message_id IS NULL AND project_id IS NULL)
    OR (reason = 'included_expiry' AND delta < 0 AND included_delta = delta
        AND purchase_id IS NULL AND message_id IS NULL AND project_id IS NULL));
