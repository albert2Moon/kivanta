-- Default templates made by Kivanta staff (organization_id NULL): every
-- organisation can use them. Organisations write their own only on a plan
-- with custom templates (checked by the API).
ALTER TABLE message_templates ALTER COLUMN organization_id DROP NOT NULL;
CREATE UNIQUE INDEX message_templates_platform_name ON message_templates (lower(name))
    WHERE organization_id IS NULL AND deleted_at IS NULL;
