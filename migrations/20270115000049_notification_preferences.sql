-- Per-person email preferences for routine (non-security) emails. No row
-- means the email is on; security and account emails are not listed here and
-- can't be turned off.
CREATE TABLE user_notification_preferences (
    user_id    uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    category   text NOT NULL CHECK (category IN ('payout_results', 'refund_approvals', 'work_assignments')),
    email      boolean NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, category)
);
