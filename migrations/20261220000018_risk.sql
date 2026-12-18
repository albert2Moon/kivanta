-- Risk flags: signals found by the worker for staff to review. They never
-- block or change a payment.
CREATE TABLE risk_flags (
    id               uuid PRIMARY KEY,
    rule             text NOT NULL CHECK (rule IN ('repeated_failures', 'prompt_flooding', 'large_payment', 'volume_spike')),
    -- Stops the same signal being raised twice, e.g. rule + payer + hour.
    dedupe_key       text NOT NULL UNIQUE,
    organization_id  uuid REFERENCES organizations (id),
    payment_id       uuid REFERENCES payments (id),
    -- Masked payer number when the signal is about a payer.
    payer            text,
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    summary          text NOT NULL,
    details          jsonb NOT NULL DEFAULT '{}',
    status           text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'dismissed', 'confirmed')),
    reviewed_by      uuid REFERENCES users (id),
    reviewed_at      timestamptz,
    review_note      text,
    created_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT risk_flags_review_consistent CHECK ((status = 'open') = (reviewed_at IS NULL))
);
CREATE INDEX risk_flags_status_idx ON risk_flags (status, created_at DESC);
