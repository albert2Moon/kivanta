-- Requests made with API keys: metadata only (no headers or bodies, so no
-- secrets or personal data). Kept 30 days.
CREATE TABLE api_request_logs (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    project_id       uuid NOT NULL REFERENCES projects (id),
    credential_id    uuid NOT NULL,
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    method           text NOT NULL,
    -- The route template, e.g. /v1/payments/{payment_id}: ids are not stored.
    route            text NOT NULL,
    status           integer NOT NULL,
    duration_ms      integer NOT NULL,
    request_id       text,
    created_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX api_request_logs_project_idx ON api_request_logs (project_id, created_at DESC);
CREATE INDEX api_request_logs_org_idx ON api_request_logs (organization_id, created_at DESC);
CREATE INDEX api_request_logs_created_idx ON api_request_logs (created_at);
