-- Saved message templates. A body (and email subject) may contain
-- placeholders like {{customer_name}}, filled in when the message is sent.
CREATE TABLE message_templates (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    name             text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    channel          text NOT NULL CHECK (channel IN ('sms', 'email')),
    subject          text CHECK (subject IS NULL OR char_length(subject) BETWEEN 1 AND 150),
    body             text NOT NULL CHECK (char_length(body) BETWEEN 1 AND 1600),
    created_by       uuid NOT NULL REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    deleted_at       timestamptz,
    CONSTRAINT message_templates_email_has_subject CHECK ((channel = 'email') = (subject IS NOT NULL))
);
CREATE UNIQUE INDEX message_templates_name ON message_templates (organization_id, lower(name))
    WHERE deleted_at IS NULL;
CREATE TRIGGER message_templates_set_updated_at BEFORE UPDATE ON message_templates
    FOR EACH ROW EXECUTE FUNCTION kv_set_updated_at();

ALTER TABLE messages ADD COLUMN template_id uuid REFERENCES message_templates (id);
