-- Webhook signing secrets are stored encrypted (AES-256-GCM, key from
-- WEBHOOK_SECRETS_KEY, never in the database). Existing clear-text secrets are
-- encrypted by the API at startup and the clear column is then emptied; a later
-- migration drops it.
--
-- Rotation: the new secret signs every delivery at once; the previous one keeps
-- signing alongside it (a second v1 in Kivanta-Signature) until it expires, so
-- receivers can switch over without dropping events.

ALTER TABLE webhook_endpoints
    ALTER COLUMN secret DROP NOT NULL,
    ADD COLUMN secret_sealed              bytea,
    ADD COLUMN previous_secret_sealed     bytea,
    ADD COLUMN previous_secret_expires_at timestamptz,
    ADD COLUMN secret_rotated_at          timestamptz,
    ADD CONSTRAINT webhook_endpoints_has_secret
        CHECK (secret IS NOT NULL OR secret_sealed IS NOT NULL),
    ADD CONSTRAINT webhook_endpoints_previous_secret_pair
        CHECK ((previous_secret_sealed IS NULL) = (previous_secret_expires_at IS NULL));
