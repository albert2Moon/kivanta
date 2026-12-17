-- Collections (request to pay) made through a project's API keys, their status
-- history, and outbound webhooks. Kivanta never holds funds: a payment row records
-- a request to a provider and the provider's verified outcome, nothing more.

CREATE TABLE payments (
    id                  uuid PRIMARY KEY,           -- also the provider reference (UUID)
    organization_id     uuid NOT NULL,
    project_id          uuid NOT NULL,
    environment         text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    credential_id       uuid NOT NULL REFERENCES api_credentials (id),
    idempotency_key     text NOT NULL,
    request_hash        bytea NOT NULL,             -- detects a reused key with a different body
    amount_minor        bigint NOT NULL CHECK (amount_minor > 0),
    currency            text NOT NULL CHECK (currency IN ('UGX')),
    payer_msisdn        text NOT NULL,
    description         text NOT NULL,
    provider            text NOT NULL CHECK (provider IN ('mtn_momo_ug', 'airtel_money_ug')),
    status              text NOT NULL DEFAULT 'created'
                        CHECK (status IN ('created', 'pending', 'succeeded', 'failed', 'cancelled', 'expired')),
    provider_reference  text,                       -- provider's transaction id once known
    failure_reason      text,
    dispatch_attempts   integer NOT NULL DEFAULT 0,
    next_check_at       timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz NOT NULL,
    completed_at        timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (project_id, organization_id) REFERENCES projects (id, organization_id),
    CONSTRAINT payments_description_length CHECK (char_length(description) BETWEEN 1 AND 160),
    CONSTRAINT payments_msisdn_format CHECK (payer_msisdn ~ '^2567[0-9]{8}$')
);
CREATE UNIQUE INDEX payments_idempotency_key ON payments (project_id, environment, idempotency_key);
CREATE INDEX payments_project_idx ON payments (project_id, environment, created_at DESC);
-- The worker's queue: payments still waiting for a provider outcome.
CREATE INDEX payments_due_idx ON payments (next_check_at) WHERE status IN ('created', 'pending', 'expired');
CREATE TRIGGER payments_set_updated_at BEFORE UPDATE ON payments
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

-- Append-only status history with the evidence for each change.
CREATE TABLE payment_events (
    id           uuid PRIMARY KEY,
    payment_id   uuid NOT NULL REFERENCES payments (id),
    from_status  text,
    to_status    text NOT NULL,
    evidence     text NOT NULL,     -- 'internal', 'provider_status_query', 'provider_rejected'
    detail       text,
    created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX payment_events_payment_idx ON payment_events (payment_id, created_at);

CREATE TABLE webhook_endpoints (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL,
    project_id       uuid NOT NULL,
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    url              text NOT NULL,
    -- Needed in clear to sign payloads (HMAC). Shown to the owner once at creation.
    secret           text NOT NULL,
    status           text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disabled')),
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (project_id, organization_id) REFERENCES projects (id, organization_id),
    CONSTRAINT webhook_endpoints_url_https CHECK (url ~ '^https://' AND char_length(url) <= 2000)
);
CREATE INDEX webhook_endpoints_project_idx ON webhook_endpoints (project_id, environment);
CREATE TRIGGER webhook_endpoints_set_updated_at BEFORE UPDATE ON webhook_endpoints
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

CREATE TABLE webhook_deliveries (
    id                uuid PRIMARY KEY,         -- also the event id receivers deduplicate on
    endpoint_id       uuid NOT NULL REFERENCES webhook_endpoints (id),
    organization_id   uuid NOT NULL,
    payment_id        uuid NOT NULL REFERENCES payments (id),
    event_type        text NOT NULL,
    payload           jsonb NOT NULL,
    status            text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'delivered', 'failed')),
    attempts          integer NOT NULL DEFAULT 0,
    next_attempt_at   timestamptz NOT NULL DEFAULT now(),
    locked_until      timestamptz,
    last_status_code  integer,
    last_error        text,
    delivered_at      timestamptz,
    created_at        timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX webhook_deliveries_due_idx ON webhook_deliveries (next_attempt_at) WHERE status = 'pending';
CREATE INDEX webhook_deliveries_endpoint_idx ON webhook_deliveries (endpoint_id, created_at DESC);
