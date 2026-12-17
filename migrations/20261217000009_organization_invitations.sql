-- Invitations to join an organization.
--
-- The worker sets token_hash when it sends (or resends) the invitation email, so
-- the plaintext token exists only in that email. An invitation is bound to an
-- email address; accepting requires a session for that address. The owner role
-- cannot be granted by invitation.

CREATE TABLE organization_invitations (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    email            text NOT NULL,
    role_id          uuid NOT NULL,
    role_scope       text NOT NULL DEFAULT 'organization' CHECK (role_scope = 'organization'),
    invited_by       uuid NOT NULL REFERENCES users (id),
    token_hash       bytea,
    status           text NOT NULL DEFAULT 'pending'
                     CHECK (status IN ('pending', 'accepted', 'revoked')),
    created_at       timestamptz NOT NULL DEFAULT now(),
    expires_at       timestamptz NOT NULL,
    sent_at          timestamptz,
    accepted_at      timestamptz,
    accepted_by      uuid REFERENCES users (id),
    revoked_at       timestamptz,
    revoked_by       uuid REFERENCES users (id),
    FOREIGN KEY (role_id, role_scope) REFERENCES roles (id, scope),
    CONSTRAINT invitations_email_normalised CHECK (email = lower(btrim(email))),
    CONSTRAINT invitations_token_hash_length CHECK (token_hash IS NULL OR octet_length(token_hash) = 32),
    CONSTRAINT invitations_accept_consistent
        CHECK ((status = 'accepted') = (accepted_at IS NOT NULL AND accepted_by IS NOT NULL)),
    CONSTRAINT invitations_revoke_consistent
        CHECK ((status = 'revoked') = (revoked_at IS NOT NULL AND revoked_by IS NOT NULL))
);
CREATE UNIQUE INDEX organization_invitations_token_hash_key
    ON organization_invitations (token_hash) WHERE token_hash IS NOT NULL;
-- One open invitation per address per organization.
CREATE UNIQUE INDEX organization_invitations_one_pending
    ON organization_invitations (organization_id, email) WHERE status = 'pending';
CREATE INDEX organization_invitations_org_idx ON organization_invitations (organization_id, created_at DESC);

-- The owner role is never granted by invitation.
CREATE FUNCTION kv_invitation_role_not_owner() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF (SELECT key FROM roles WHERE id = NEW.role_id) = 'org_owner' THEN
        RAISE EXCEPTION 'the owner role cannot be granted by invitation' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER organization_invitations_role_not_owner BEFORE INSERT OR UPDATE OF role_id ON organization_invitations
    FOR EACH ROW EXECUTE FUNCTION kv_invitation_role_not_owner();
