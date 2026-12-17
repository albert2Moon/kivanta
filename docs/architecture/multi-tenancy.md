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

## Invitations and member management

- People with `members.manage` invite by email with a role: Admin, Developer, Finance or Viewer. The owner role can't be granted by invitation; a database trigger enforces this too.
- The worker emails a single-use link valid for 7 days. It stores only the token hash, and resending replaces the link.
- One pending invitation per address per organisation. Expired invitations can be re-sent or replaced.
- Accepting requires a session whose email matches the invitation. It creates (or reactivates) the membership and marks the email as confirmed, since the link proves control of the inbox.
- Members with `members.manage` can change roles or remove members, except the owner's membership and their own. Removal takes effect immediately, because every permission check requires an active membership.
- Every step is audited: `member.invited`, `member.invitation_resent`, `member.invitation_revoked`, `member.joined`, `member.role_changed` and `member.removed`.

## Control (platform staff)

| Role | Can do |
|---|---|
| `platform_support` | Read everything in Control: organisations, users, projects, staff, verification queue, audit log |
| `platform_super_admin` | Additionally: open verification documents and decide, suspend and restore organisations and users, sign users out everywhere, approve or revoke live access, grant and remove staff roles, retry failed jobs |

- **Suspending an organisation** (reason required) blocks its members and API keys immediately, because every check requires an active organisation. Reactivating restores both.
- **Suspending a user** (reason required) ends all their sessions and blocks sign-in. You can't suspend yourself.
- **Live access** for a project can only be approved for a verified organisation. Revoking it stops that project's live keys immediately; test keys are unaffected.
- **Staff roles** are granted to existing accounts by email. Nobody can remove their own role, and the last super admin can't be removed.
- Every action is audited (`organization.suspended`/`reactivated`, `user.suspended`/`restored`/`sessions_revoked`, `project.live_enabled`/`live_disabled`, `platform.role_granted`/`revoked`, `system.event_retried`).

## Verification review

- Organisations (owner/admin, `verification.submit`) upload documents while the verification is not started or was rejected, then submit. Documents are locked while under review or approved.
- Platform reviewers with `platform.verification.review` open documents (audited) and approve or reject. A rejection needs a reason, which the organisation sees and is emailed. Support staff (`platform.organizations.read`) can see the queue but not open documents or decide.
- Reviewers can't decide on an organisation they belong to.
- Approval sets the organisation to `verified`. Live access for developer projects is a separate step, still to be built.

Permissions are seeded in migration `20261217000007` and mirrored by Rust enums in `crates/access`; a test fails if they drift.

## Business profile and branches

- `PATCH /v1/organizations/{id}` changes only the fields sent. Contact details can change at any time; the legal details Kivanta verifies (name, registration type, country) are refused with 409 while verification is pending or after it is approved, so a verified record can't drift from the documents reviewed. Each change is audited as `organization.updated` with the changed field names (not values).
- Branches belong to one business organisation. Every query filters by the organisation in the URL *and* the caller's membership, so a branch ID from another organisation returns 404. Branches are archived rather than deleted, because payments and QR codes will reference them.

## Why not Postgres row-level security (yet)?

All access goes through the Rust API with a single database role, so RLS would duplicate the service-layer checks. If direct database access is ever granted to other services or to Supabase client libraries, add RLS policies keyed on organization id as defence in depth.
