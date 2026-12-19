-- A super admin's phone for SMS alerts about live money (reconciliation
-- mismatches, payouts and refunds under review). Optional; separate from the
-- account's own phone.
ALTER TABLE users ADD COLUMN alert_phone text
    CHECK (alert_phone ~ '^256[0-9]{9}$');
