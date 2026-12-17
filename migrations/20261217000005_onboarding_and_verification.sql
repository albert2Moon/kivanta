-- Onboarding progress and verification (KYC/KYB) records.

CREATE TABLE onboarding_records (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id          uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    account_type     text NOT NULL CHECK (account_type IN ('developer', 'business')),
    current_step     text NOT NULL,
    status           text NOT NULL DEFAULT 'in_progress'
                     CHECK (status IN ('in_progress', 'completed', 'abandoned')),
    -- Draft form values. Must never contain documents, passwords or secrets.
    data             jsonb NOT NULL DEFAULT '{}'::jsonb,
    organization_id  uuid REFERENCES organizations (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    completed_at     timestamptz,
    CONSTRAINT onboarding_data_is_object CHECK (jsonb_typeof(data) = 'object'),
    CONSTRAINT onboarding_completion_consistent
        CHECK ((status = 'completed') = (completed_at IS NOT NULL AND organization_id IS NOT NULL))
);
-- At most one active onboarding flow per user.
CREATE UNIQUE INDEX onboarding_records_one_active_per_user
    ON onboarding_records (user_id) WHERE status = 'in_progress';
CREATE TRIGGER onboarding_records_set_updated_at BEFORE UPDATE ON onboarding_records
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

CREATE TABLE verification_records (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    kind             text NOT NULL CHECK (kind IN ('business_kyb', 'individual_kyc')),
    status           text NOT NULL DEFAULT 'not_started'
                     CHECK (status IN ('not_started', 'submitted', 'in_review', 'approved', 'rejected', 'expired')),
    submitted_by     uuid REFERENCES users (id),
    submitted_at     timestamptz,
    reviewed_by      uuid REFERENCES users (id),
    reviewed_at      timestamptz,
    reviewer_notes   text,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    -- Approval or rejection always requires a recorded human reviewer.
    CONSTRAINT verification_decision_has_reviewer
        CHECK (status NOT IN ('approved', 'rejected') OR (reviewed_by IS NOT NULL AND reviewed_at IS NOT NULL))
);
CREATE INDEX verification_records_organization_id_idx ON verification_records (organization_id);
CREATE INDEX verification_records_status_idx ON verification_records (status)
    WHERE status IN ('submitted', 'in_review');
CREATE TRIGGER verification_records_set_updated_at BEFORE UPDATE ON verification_records
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();
