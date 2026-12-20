-- Upgrade invoices get their own reminders: one before the upgrade lapses and
-- one when it has lapsed unpaid.
ALTER TABLE billing_reminders DROP CONSTRAINT billing_reminders_kind_check;
ALTER TABLE billing_reminders ADD CONSTRAINT billing_reminders_kind_check
    CHECK (kind IN ('issued', 'due_soon', 'overdue', 'final_notice', 'hold',
                    'upgrade_reminder', 'upgrade_lapsed'));
