-- Owners can require two-factor sign-in for everyone in their organisation
-- (2026-12-23). While it is on, members without two-factor can't use the
-- organisation's dashboard or its API routes until they set it up; API keys
-- are not affected. Members can't turn two-factor off while it is required.
ALTER TABLE organizations
    ADD COLUMN mfa_required_at timestamptz,
    ADD COLUMN mfa_required_by uuid REFERENCES users (id),
    ADD CONSTRAINT organizations_mfa_required CHECK ((mfa_required_at IS NULL) = (mfa_required_by IS NULL));
