-- When a day's reconciliation was first attempted, and when staff were alerted
-- that it still could not finish (a network unreachable for hours).
ALTER TABLE reconciliation_runs
    ADD COLUMN first_started_at timestamptz,
    ADD COLUMN incomplete_alerted_at timestamptz;
UPDATE reconciliation_runs SET first_started_at = started_at;
ALTER TABLE reconciliation_runs ALTER COLUMN first_started_at SET NOT NULL;
ALTER TABLE reconciliation_runs ALTER COLUMN first_started_at SET DEFAULT now();
