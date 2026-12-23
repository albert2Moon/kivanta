-- Changing the sign-in email (2026-12-23): the person asks from their
-- Account page (password required); both the current and the new address
-- must confirm within 24 hours. The current address can also cancel. Only
-- token hashes are stored; the worker creates the tokens right before sending.
CREATE TABLE email_changes (
    id                uuid PRIMARY KEY,
    user_id           uuid NOT NULL REFERENCES users (id),
    old_email         text NOT NULL,
    new_email         text NOT NULL CHECK (new_email = lower(btrim(new_email))
                                           AND char_length(new_email) BETWEEN 3 AND 254),
    old_token_hash    bytea,
    new_token_hash    bytea,
    old_confirmed_at  timestamptz,
    new_confirmed_at  timestamptz,
    status            text NOT NULL DEFAULT 'pending'
                      CHECK (status IN ('pending', 'completed', 'cancelled')),
    expires_at        timestamptz NOT NULL,
    finished_at       timestamptz,
    created_at        timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT email_changes_new_differs CHECK (new_email <> old_email)
);
CREATE UNIQUE INDEX email_changes_one_pending ON email_changes (user_id) WHERE status = 'pending';
CREATE UNIQUE INDEX email_changes_old_token ON email_changes (old_token_hash) WHERE old_token_hash IS NOT NULL;
CREATE UNIQUE INDEX email_changes_new_token ON email_changes (new_token_hash) WHERE new_token_hash IS NOT NULL;
