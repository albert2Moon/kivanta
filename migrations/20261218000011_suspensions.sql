-- Suspension details for organizations and users (set and cleared by platform
-- staff in Control; every change is also audited).

ALTER TABLE organizations
    ADD COLUMN suspended_at timestamptz,
    ADD COLUMN suspension_reason text,
    ADD CONSTRAINT organizations_suspension_consistent
        CHECK ((status = 'suspended') = (suspended_at IS NOT NULL)),
    ADD CONSTRAINT organizations_suspension_reason_length
        CHECK (suspension_reason IS NULL OR char_length(suspension_reason) BETWEEN 1 AND 1000);

ALTER TABLE users
    ADD COLUMN suspended_at timestamptz,
    ADD COLUMN suspension_reason text,
    ADD CONSTRAINT users_suspension_consistent
        CHECK ((status = 'suspended') = (suspended_at IS NOT NULL)),
    ADD CONSTRAINT users_suspension_reason_length
        CHECK (suspension_reason IS NULL OR char_length(suspension_reason) BETWEEN 1 AND 1000);

CREATE INDEX audit_logs_action_idx ON audit_logs (action, occurred_at DESC);
CREATE INDEX outbox_events_dead_idx ON outbox_events (created_at DESC) WHERE status = 'dead';
