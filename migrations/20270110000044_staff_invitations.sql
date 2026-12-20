-- Invitations to join Kivanta staff (Control). The invitee sets their own
-- name and password from the emailed link, then turns on two-factor sign-in.
CREATE TABLE staff_invitations (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email        text NOT NULL,
    role_key     text NOT NULL CHECK (role_key IN ('platform_super_admin', 'platform_support')),
    invited_by   uuid NOT NULL REFERENCES users (id),
    token_hash   bytea,
    status       text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'accepted', 'revoked')),
    created_at   timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL,
    sent_at      timestamptz,
    accepted_at  timestamptz,
    accepted_by  uuid REFERENCES users (id),
    revoked_at   timestamptz,
    revoked_by   uuid REFERENCES users (id)
);
CREATE UNIQUE INDEX staff_invitations_one_pending ON staff_invitations (email) WHERE status = 'pending';
CREATE UNIQUE INDEX staff_invitations_token ON staff_invitations (token_hash) WHERE token_hash IS NOT NULL;
