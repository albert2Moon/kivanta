-- Notifications and SMS / email credits.
--
-- Credits are Kivanta's own product: an organisation buys a fixed bundle with
-- mobile money and each message it sends uses credits. They are not customer
-- funds and cannot be withdrawn. Sandbox and live credits are kept apart: test
-- credits are bought with sandbox money and only send through the provider's
-- sandbox.

-- Bundle purchases are paid through the payment engine but are payments to
-- Kivanta, so they never appear in a business's own transactions or reports.
ALTER TABLE payments DROP CONSTRAINT payments_source_check;
ALTER TABLE payments ADD CONSTRAINT payments_source_check
    CHECK (source IN ('api', 'dashboard', 'payment_link', 'bundle'));

CREATE TABLE credit_accounts (
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    kind             text NOT NULL CHECK (kind IN ('sms', 'email')),
    balance          integer NOT NULL DEFAULT 0 CHECK (balance >= 0),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (organization_id, environment, kind)
);

CREATE TABLE credit_purchases (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    bundle_code      text NOT NULL,
    kind             text NOT NULL CHECK (kind IN ('sms', 'email')),
    credits          integer NOT NULL CHECK (credits > 0),
    amount_minor     bigint NOT NULL CHECK (amount_minor > 0),
    currency         text NOT NULL CHECK (currency IN ('UGX')),
    payment_id       uuid NOT NULL UNIQUE REFERENCES payments (id),
    status           text NOT NULL DEFAULT 'awaiting_payment'
                     CHECK (status IN ('awaiting_payment', 'credited')),
    credited_at      timestamptz,
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT credit_purchases_credited_consistent
        CHECK ((status = 'credited') = (credited_at IS NOT NULL))
);
CREATE INDEX credit_purchases_organization_idx ON credit_purchases (organization_id, created_at DESC);

CREATE TABLE messages (
    id                   uuid PRIMARY KEY,
    organization_id      uuid NOT NULL REFERENCES organizations (id),
    environment          text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    project_id           uuid REFERENCES projects (id),
    -- api: a developer's server; dashboard: a business user; receipt: sent
    -- automatically when a payment succeeds.
    source               text NOT NULL CHECK (source IN ('api', 'dashboard', 'receipt')),
    channel              text NOT NULL CHECK (channel IN ('sms', 'email')),
    recipient            text NOT NULL CHECK (char_length(recipient) BETWEEN 3 AND 254),
    subject              text CHECK (subject IS NULL OR char_length(subject) <= 150),
    body                 text NOT NULL CHECK (char_length(body) BETWEEN 1 AND 1600),
    credits              integer NOT NULL CHECK (credits > 0),
    payment_id           uuid REFERENCES payments (id),
    -- queued -> sent -> delivered | failed; queued -> failed (credits refunded).
    status               text NOT NULL DEFAULT 'queued'
                         CHECK (status IN ('queued', 'sent', 'delivered', 'failed')),
    provider             text,
    provider_message_id  text,
    failure_reason       text,
    attempts             integer NOT NULL DEFAULT 0,
    next_attempt_at      timestamptz NOT NULL DEFAULT now(),
    created_by           uuid REFERENCES users (id),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT messages_email_has_subject CHECK ((channel = 'email') = (subject IS NOT NULL))
);
CREATE INDEX messages_organization_idx ON messages (organization_id, created_at DESC);
CREATE INDEX messages_due_idx ON messages (next_attempt_at) WHERE status = 'queued';
CREATE UNIQUE INDEX messages_provider_id_idx ON messages (provider, provider_message_id)
    WHERE provider_message_id IS NOT NULL;
-- One receipt per payment, however often the success is observed.
CREATE UNIQUE INDEX messages_one_receipt_per_payment ON messages (payment_id) WHERE source = 'receipt';
CREATE TRIGGER messages_set_updated_at BEFORE UPDATE ON messages
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

CREATE TABLE message_events (
    id          uuid PRIMARY KEY,
    message_id  uuid NOT NULL REFERENCES messages (id),
    status      text NOT NULL CHECK (status IN ('queued', 'sent', 'delivered', 'failed')),
    detail      text,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX message_events_message_idx ON message_events (message_id, created_at);

-- Every change to a balance, with what caused it.
CREATE TABLE credit_transactions (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    environment      text NOT NULL CHECK (environment IN ('sandbox', 'live')),
    kind             text NOT NULL CHECK (kind IN ('sms', 'email')),
    delta            integer NOT NULL CHECK (delta <> 0),
    reason           text NOT NULL CHECK (reason IN ('purchase', 'message', 'refund')),
    purchase_id      uuid REFERENCES credit_purchases (id),
    message_id       uuid REFERENCES messages (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT credit_transactions_cause CHECK (
        (reason = 'purchase' AND purchase_id IS NOT NULL AND delta > 0)
        OR (reason = 'message' AND message_id IS NOT NULL AND delta < 0)
        OR (reason = 'refund' AND message_id IS NOT NULL AND delta > 0))
);
CREATE INDEX credit_transactions_organization_idx ON credit_transactions (organization_id, created_at DESC);
CREATE UNIQUE INDEX credit_transactions_one_refund ON credit_transactions (message_id) WHERE reason = 'refund';

CREATE TABLE notification_settings (
    organization_id  uuid PRIMARY KEY REFERENCES organizations (id),
    -- Send the payer an SMS receipt when a dashboard, link or QR payment succeeds.
    sms_receipts     boolean NOT NULL DEFAULT false,
    updated_at       timestamptz NOT NULL DEFAULT now()
);
