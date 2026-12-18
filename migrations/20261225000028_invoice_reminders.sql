-- Reminders to a business's customers about open invoices: automatic ones
-- 3 days before the due date, on it and 3 days after (when turned on), and
-- ones a team member sends from the invoice.
ALTER TABLE notification_settings
    ADD COLUMN invoice_reminders boolean NOT NULL DEFAULT false,
    ADD COLUMN invoice_reminder_template_id uuid REFERENCES message_templates (id);

ALTER TABLE messages DROP CONSTRAINT messages_source_check;
ALTER TABLE messages ADD CONSTRAINT messages_source_check
    CHECK (source IN ('api', 'dashboard', 'receipt', 'reminder'));

CREATE TABLE invoice_reminders (
    id               uuid PRIMARY KEY,
    organization_id  uuid NOT NULL REFERENCES organizations (id),
    invoice_id       uuid NOT NULL REFERENCES invoices (id),
    kind             text NOT NULL CHECK (kind IN ('before_due', 'due_today', 'overdue', 'manual')),
    -- The message sent, or why none was (no credits, no contact, ...).
    message_id       uuid REFERENCES messages (id),
    skipped_reason   text,
    created_by       uuid REFERENCES users (id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT invoice_reminders_outcome CHECK ((message_id IS NULL) <> (skipped_reason IS NULL))
);
-- Each automatic reminder at most once per invoice.
CREATE UNIQUE INDEX invoice_reminders_once ON invoice_reminders (invoice_id, kind) WHERE kind <> 'manual';
CREATE INDEX invoice_reminders_invoice_idx ON invoice_reminders (invoice_id, created_at DESC);
