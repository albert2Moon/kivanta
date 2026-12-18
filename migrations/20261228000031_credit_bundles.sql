-- Credit bundles on sale, edited by staff in Control (they used to be compiled
-- from config/credit-bundles.json). A purchase keeps its own credits and
-- amount, so changing a bundle never changes past purchases. Bundles are
-- turned off rather than deleted. Starting values are the old placeholders.
CREATE TABLE credit_bundles (
    code          text PRIMARY KEY CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    kind          text NOT NULL CHECK (kind IN ('sms', 'email')),
    credits       integer NOT NULL CHECK (credits BETWEEN 1 AND 1000000),
    amount_minor  bigint NOT NULL CHECK (amount_minor BETWEEN 500 AND 10000000),
    currency      text NOT NULL DEFAULT 'UGX' CHECK (currency IN ('UGX')),
    active        boolean NOT NULL DEFAULT true,
    updated_by    uuid REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE TRIGGER credit_bundles_set_updated_at BEFORE UPDATE ON credit_bundles
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

INSERT INTO credit_bundles (code, kind, credits, amount_minor) VALUES
    ('sms_100', 'sms', 100, 5000),
    ('sms_500', 'sms', 500, 22500),
    ('sms_2000', 'sms', 2000, 80000),
    ('email_1000', 'email', 1000, 5000),
    ('email_10000', 'email', 10000, 40000);
