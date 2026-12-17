-- System permissions and roles. These keys are mirrored by the Rust enums in
-- crates/access; an integration test asserts that both sides stay in sync.
-- Adding a permission requires a new migration, never an edit to this one.

INSERT INTO permissions (key, scope, description) VALUES
    ('organization.read',        'organization', 'View organization profile and settings'),
    ('organization.update',      'organization', 'Update organization profile and settings'),
    ('members.read',             'organization', 'View organization members'),
    ('members.manage',           'organization', 'Invite, remove and change roles of members'),
    ('projects.read',            'organization', 'View projects'),
    ('projects.manage',          'organization', 'Create, update and archive projects'),
    ('api_keys.read',            'organization', 'View API key metadata (never secrets)'),
    ('api_keys.manage',          'organization', 'Create and revoke API keys'),
    ('webhooks.read',            'organization', 'View webhook endpoints and deliveries'),
    ('webhooks.manage',          'organization', 'Create, update and delete webhook endpoints'),
    ('transactions.read',        'organization', 'View payment transactions'),
    ('payments.create',          'organization', 'Initiate payments, payment links and invoices'),
    ('notifications.read',       'organization', 'View notification history and settings'),
    ('notifications.manage',     'organization', 'Send notifications and manage templates'),
    ('credits.read',             'organization', 'View email/SMS credit balances and usage'),
    ('credits.manage',           'organization', 'Purchase and allocate email/SMS credits'),
    ('billing.read',             'organization', 'View subscription and invoices from Kivanta'),
    ('billing.manage',           'organization', 'Change subscription and payment method'),
    ('verification.submit',      'organization', 'Submit verification (KYC/KYB) information'),
    ('audit.read',               'organization', 'View the organization audit log'),
    ('platform.users.read',          'platform', 'View all platform users'),
    ('platform.users.manage',        'platform', 'Suspend, restore and manage platform users'),
    ('platform.organizations.read',  'platform', 'View all organizations and projects'),
    ('platform.organizations.manage','platform', 'Suspend and manage organizations'),
    ('platform.verification.review', 'platform', 'Review and decide verification submissions'),
    ('platform.providers.manage',    'platform', 'Configure payment and notification providers'),
    ('platform.transactions.read',   'platform', 'View all transactions and payment attempts'),
    ('platform.pricing.manage',      'platform', 'Manage pricing, fees, plans and credit packages'),
    ('platform.audit.read',          'platform', 'View the platform-wide audit log'),
    ('platform.system.manage',       'platform', 'Manage system configuration and operations');

INSERT INTO roles (key, scope, name, description) VALUES
    ('org_owner',      'organization', 'Owner',        'Full control of the organization'),
    ('org_admin',      'organization', 'Administrator','Manages the organization except ownership and billing changes'),
    ('org_developer',  'organization', 'Developer',    'Builds integrations: projects, API keys, webhooks'),
    ('org_finance',    'organization', 'Finance',      'Views transactions, manages billing and credits'),
    ('org_viewer',     'organization', 'Viewer',       'Read-only access'),
    ('platform_super_admin', 'platform', 'Super admin', 'Full platform administration'),
    ('platform_support',     'platform', 'Support',     'Read-only platform access for support staff');

-- Helper: grant a set of permissions to a role.
INSERT INTO role_permissions (role_id, role_scope, permission_key, permission_scope)
SELECT r.id, r.scope, p.key, p.scope
FROM roles r
JOIN permissions p ON p.scope = r.scope
WHERE
    (r.key = 'org_owner')
 OR (r.key = 'org_admin' AND p.key <> 'billing.manage')
 OR (r.key = 'org_developer' AND p.key IN (
        'organization.read', 'members.read', 'projects.read', 'projects.manage',
        'api_keys.read', 'api_keys.manage', 'webhooks.read', 'webhooks.manage',
        'transactions.read', 'payments.create', 'notifications.read', 'notifications.manage',
        'credits.read'))
 OR (r.key = 'org_finance' AND p.key IN (
        'organization.read', 'members.read', 'projects.read', 'transactions.read',
        'credits.read', 'credits.manage', 'billing.read', 'billing.manage', 'audit.read'))
 OR (r.key = 'org_viewer' AND p.key LIKE '%.read')
 OR (r.key = 'platform_super_admin')
 OR (r.key = 'platform_support' AND p.key LIKE '%.read');
