-- One-time tokens sent by email: email verification and password reset.
--
-- Only the SHA-256 hash is stored. The worker creates the token at the moment it
-- sends the email, so the plaintext never rests in the database or the outbox.
-- A token is single use (consumed_at) and short lived (expires_at); issuing a new
-- token for the same purpose removes the user's earlier unused ones.

CREATE TABLE user_tokens (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id      uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    purpose      text NOT NULL CHECK (purpose IN ('email_verification', 'password_reset')),
    token_hash   bytea NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL,
    consumed_at  timestamptz,
    CONSTRAINT user_tokens_hash_length CHECK (octet_length(token_hash) = 32),
    CONSTRAINT user_tokens_expiry_after_creation CHECK (expires_at > created_at)
);
CREATE UNIQUE INDEX user_tokens_token_hash_key ON user_tokens (token_hash);
CREATE INDEX user_tokens_user_purpose_idx ON user_tokens (user_id, purpose) WHERE consumed_at IS NULL;
CREATE INDEX user_tokens_expires_at_idx ON user_tokens (expires_at);
