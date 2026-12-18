-- Daily reconciliation: the ledger is checked against itself and against MTN.
-- A mismatch pauses that environment's payouts until staff resume them.

CREATE TABLE reconciliation_runs (
    id            uuid PRIMARY KEY,
    environment   text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    -- The East Africa Time day whose collections and payouts were checked.
    run_date      date NOT NULL,
    status        text NOT NULL CHECK (status IN ('matched', 'mismatch', 'incomplete')),
    -- [{key, label, outcome: passed|failed|not_checked|skipped, detail}]
    checks        jsonb NOT NULL,
    triggered_by  uuid REFERENCES users (id),
    started_at    timestamptz NOT NULL,
    finished_at   timestamptz NOT NULL DEFAULT now(),
    UNIQUE (environment, run_date)
);

-- All payouts in an environment stop while a row exists here.
CREATE TABLE payout_environment_pauses (
    environment            text PRIMARY KEY CHECK (environment IN ('sandbox', 'live')),
    reason                 text NOT NULL,
    reconciliation_run_id  uuid REFERENCES reconciliation_runs (id),
    paused_by              uuid REFERENCES users (id),
    paused_at              timestamptz NOT NULL DEFAULT now()
);
