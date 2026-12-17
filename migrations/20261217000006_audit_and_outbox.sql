-- Append-only audit log and the transactional outbox.

CREATE TABLE audit_logs (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    occurred_at      timestamptz NOT NULL DEFAULT now(),
    actor_type       text NOT NULL CHECK (actor_type IN ('user', 'api_credential', 'system')),
    actor_id         uuid,
    -- Deliberately not a foreign key: audit history must survive any data lifecycle.
    organization_id  uuid,
    action           text NOT NULL,
    target_type      text,
    target_id        uuid,
    request_id       text,
    ip_address       inet,
    user_agent       text,
    metadata         jsonb NOT NULL DEFAULT '{}'::jsonb,
    CONSTRAINT audit_logs_action_format CHECK (action ~ '^[a-z_]+(\.[a-z_]+)+$'),
    CONSTRAINT audit_logs_metadata_is_object CHECK (jsonb_typeof(metadata) = 'object')
);
CREATE INDEX audit_logs_organization_idx ON audit_logs (organization_id, occurred_at DESC);
CREATE INDEX audit_logs_actor_idx ON audit_logs (actor_type, actor_id, occurred_at DESC);
CREATE INDEX audit_logs_occurred_at_idx ON audit_logs (occurred_at DESC);
CREATE TRIGGER audit_logs_append_only BEFORE UPDATE OR DELETE ON audit_logs
    FOR EACH ROW EXECUTE FUNCTION kv_prevent_mutation();

-- Transactional outbox. Events are written in the same database transaction as the
-- state change that produced them and are delivered by the worker at least once.
CREATE TABLE outbox_events (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    topic            text NOT NULL,
    aggregate_type   text NOT NULL,
    aggregate_id     uuid NOT NULL,
    organization_id  uuid,
    payload          jsonb NOT NULL DEFAULT '{}'::jsonb,
    status           text NOT NULL DEFAULT 'pending'
                     CHECK (status IN ('pending', 'processing', 'completed', 'dead')),
    attempts         integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    max_attempts     integer NOT NULL DEFAULT 10 CHECK (max_attempts > 0),
    available_at     timestamptz NOT NULL DEFAULT now(),
    locked_at        timestamptz,
    locked_by        text,
    last_error       text,
    created_at       timestamptz NOT NULL DEFAULT now(),
    processed_at     timestamptz,
    CONSTRAINT outbox_topic_format CHECK (topic ~ '^[a-z_]+(\.[a-z_]+)+$')
);
CREATE INDEX outbox_events_ready_idx ON outbox_events (available_at)
    WHERE status = 'pending';
CREATE INDEX outbox_events_processing_idx ON outbox_events (locked_at)
    WHERE status = 'processing';
CREATE INDEX outbox_events_aggregate_idx ON outbox_events (aggregate_type, aggregate_id);
