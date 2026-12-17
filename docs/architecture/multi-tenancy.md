# Multi-tenancy

## Model

```text
users ──< organization_members >── organizations ──< projects ──< api_credentials
             (role_id)              kind: developer | business
users ──< platform_role_assignments (platform staff only)
```

- The **organization** is the tenant. A user can belong to many organizations, with one role in each.
- **Projects** belong to exactly one organization; credentials, (future) webhooks, transactions and usage belong to a project.
- Platform staff roles are separate and never imply organization membership.

## Enforcement layers

1. **Service API shape.** Domain functions take `MembershipAccess`, created only after verifying an *active* membership of an *active, non-deleted* organization. Queries filter by `access.organization_id`.
2. **Resource → tenant resolution.** For `/v1/projects/{id}`, the API first finds the owning organization, then authorizes the caller in it. Non-members get **404**, so other tenants' resource ids cannot be probed.
3. **Database constraints.** `api_credentials (project_id, organization_id)` references `projects (id, organization_id)`, so a credential can never be attached to another tenant's project. Role scope (organization vs platform) is enforced by composite foreign keys.
4. **Tests.** `organizations_are_isolated` exercises every tenant-scoped endpoint across two organizations.

## Roles

| Role | Scope | Summary |
|---|---|---|
| `org_owner` | organization | Every organization permission |
| `org_admin` | organization | All except `billing.manage` |
| `org_developer` | organization | Projects, API keys, webhooks, transactions, notifications |
| `org_finance` | organization | Transactions, credits, billing, audit |
| `org_viewer` | organization | Read-only |
| `platform_super_admin` | platform | Every platform permission |
| `platform_support` | platform | Platform read-only |

Permissions are seeded in migration `20261217000007` and mirrored by Rust enums in `crates/access`; a test fails if they drift.

## Why not Postgres row-level security (yet)?

All access goes through the Rust API with a single database role, so RLS would duplicate the service-layer checks. If direct database access is ever granted to other services or to Supabase client libraries, add RLS policies keyed on organization id as defence in depth.
