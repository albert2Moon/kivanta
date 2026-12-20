-- Paid upgrades wait for payment: a verified organisation choosing a dearer
-- plan gets an `upgrade` invoice for the rest of the month, and the plan
-- changes only when that invoice is paid. Monthly invoices are unchanged.
ALTER TABLE billing_invoices
    ADD COLUMN kind text NOT NULL DEFAULT 'monthly' CHECK (kind IN ('monthly', 'upgrade')),
    ADD COLUMN upgrade_to text,
    ADD CONSTRAINT billing_invoices_upgrade_consistent CHECK ((kind = 'upgrade') = (upgrade_to IS NOT NULL));

-- Still one monthly invoice per organisation and month.
ALTER TABLE billing_invoices DROP CONSTRAINT billing_invoices_organization_id_period_start_key;
CREATE UNIQUE INDEX billing_invoices_one_monthly
    ON billing_invoices (organization_id, period_start) WHERE kind = 'monthly';

-- At most one upgrade waiting for payment per organisation.
CREATE UNIQUE INDEX billing_invoices_one_open_upgrade
    ON billing_invoices (organization_id) WHERE kind = 'upgrade' AND status = 'open';
