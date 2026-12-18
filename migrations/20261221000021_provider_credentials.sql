-- Provider credentials entered by super admins in Control, one set per provider
-- and environment. Non-secret settings are stored as JSON; keys and passwords
-- only encrypted (AES-256-GCM, key from SECRETS_ENCRYPTION_KEY, never stored in
-- the database). A row here takes precedence over the same provider's variables
-- in the environment file. API hosts are fixed per environment, never entered.

CREATE TABLE provider_credentials (
    provider        text NOT NULL CHECK (provider IN ('mtn_momo_ug', 'africastalking')),
    environment     text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    settings        jsonb NOT NULL,
    secrets_sealed  bytea NOT NULL,
    version         integer NOT NULL DEFAULT 1,
    updated_by      uuid NOT NULL REFERENCES users (id),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, environment)
);
CREATE TRIGGER provider_credentials_set_updated_at BEFORE UPDATE ON provider_credentials
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();
