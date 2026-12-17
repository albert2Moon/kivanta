# API conventions

- Base URL: `/v1`. Breaking changes require `/v2`; additive changes (new fields, endpoints) do not.
- JSON in and out, UTF-8. Unknown request fields are ignored.
- Success: `{ "data": <payload> }`. `204 No Content` has no body.
- Error:

```json
{
  "error": {
    "code": "validation_failed",
    "message": "validation failed",
    "details": [{ "field": "email", "message": "must be a valid email address" }]
  }
}
```

| Status | `code` | When |
|---|---|---|
| 401 | `unauthenticated` | Missing, invalid, expired or revoked credentials |
| 403 | `forbidden` | Authenticated member without the required permission |
| 404 | `not_found` | Missing resource, or one belonging to another tenant |
| 409 | `conflict` | Uniqueness conflict (e.g. email taken) |
| 409 | `precondition_failed` | State does not allow the action (e.g. live key for unverified org) |
| 422 | `validation_failed` | Input invalid; see `details` |
| 429 | `rate_limited` | See `Retry-After` |
| 501 | `not_implemented` | Capability not built yet |
| 500 | `internal_error` | Unexpected; quote `x-request-id` to support |

- Every response carries `x-request-id` (generated, or echoed from the request).
- Timestamps: RFC 3339 in UTC. IDs: UUID strings (v7).
- Money (future endpoints): `{ "amount_minor": 45000, "currency": "UGX" }`. Integers only; UGX has 0 decimals.
- Idempotency (future mutating payment endpoints): `Idempotency-Key` header, 1–255 visible ASCII characters, scoped per project.
- Pagination: admin listings use `limit` (1–200, default 50) and `offset`. Cursor pagination will be used for high-volume resources such as transactions.
- The OpenAPI 3.1 spec is served at `/v1/openapi.json`, with an interactive reference at `/docs`.

## Endpoints in this phase

| Method | Path | Auth |
|---|---|---|
| GET | `/health`, `/ready` | none |
| GET | `/v1/openapi.json` | none |
| POST | `/v1/auth/register`, `/v1/auth/login` | none (rate limited) |
| POST | `/v1/auth/logout` | session |
| POST | `/v1/auth/email-verification/request` | session (rate limited) |
| POST | `/v1/auth/email-verification/confirm` | none (token from email; rate limited) |
| POST | `/v1/auth/password-reset/request` | none (always 202; rate limited) |
| POST | `/v1/auth/password-reset/confirm` | none (token from email; rate limited) |
| GET | `/v1/me` | session |
| GET, PUT | `/v1/onboarding` | session |
| POST | `/v1/onboarding/complete` | session |
| GET | `/v1/organizations`, `/v1/organizations/{id}`, `/members`, `/audit-logs` | session + permission |
| PATCH | `/v1/organizations/{id}` | session + `organization.update` (name, registration type and country lock while verification is pending or verified: 409) |
| GET, POST | `/v1/organizations/{id}/branches` | session + `organization.read` / `organization.update` (business only) |
| PATCH | `/v1/organizations/{id}/branches/{branch_id}` | session + `organization.update` |
| POST | `/v1/organizations/{id}/branches/{branch_id}/status` | session + `organization.update` (archive or restore) |
| GET, POST | `/v1/organizations/{id}/invitations` | session + `members.read` / `members.manage` |
| POST | `/v1/organizations/{id}/invitations/{invitation_id}/resend` | session + `members.manage` |
| DELETE | `/v1/organizations/{id}/invitations/{invitation_id}` | session + `members.manage` |
| PATCH, DELETE | `/v1/organizations/{id}/members/{user_id}` | session + `members.manage` |
| POST | `/v1/invitations/preview` | none (token in body; rate limited) |
| POST | `/v1/invitations/accept` | session (email must match the invitation) |
| GET | `/v1/organizations/{id}/verification` | session + `organization.read` |
| POST | `/v1/organizations/{id}/verification/documents` | session + `verification.submit` (multipart, ≤ 10 MB) |
| DELETE | `/v1/organizations/{id}/verification/documents/{document_id}` | session + `verification.submit` |
| POST | `/v1/organizations/{id}/verification/submit` | session + `verification.submit` |
| GET | `/v1/admin/verifications`, `/v1/admin/verifications/{id}` | session + `platform.organizations.read` |
| GET | `/v1/admin/verifications/{id}/documents/{document_id}` | session + `platform.verification.review` (audited) |
| POST | `/v1/admin/verifications/{id}/decision` | session + `platform.verification.review` |
| GET | `/v1/admin/organizations/{id}` | session + `platform.organizations.read` |
| POST | `/v1/admin/organizations/{id}/suspension` | session + `platform.organizations.manage` |
| GET | `/v1/admin/users/{id}` | session + `platform.users.read` |
| POST | `/v1/admin/users/{id}/suspension`, `/v1/admin/users/{id}/sessions/revoke` | session + `platform.users.manage` |
| GET | `/v1/admin/projects` | session + `platform.organizations.read` |
| POST | `/v1/admin/projects/{id}/live-access` | session + `platform.organizations.manage` |
| GET | `/v1/admin/staff` | session + `platform.users.read` |
| POST, DELETE | `/v1/admin/staff`, `/v1/admin/staff/{user_id}/{role}` | session + `platform.system.manage` |
| GET | `/v1/admin/audit-logs` | session + `platform.audit.read` (filters: `action` prefix, `organization_id`, `actor_id`, `target_id`; paged with `before`) |
| GET | `/v1/admin/system/dead-events` | session + `platform.system.manage` |
| POST | `/v1/admin/system/dead-events/{id}/retry` | session + `platform.system.manage` |
| GET, POST | `/v1/projects` | session + permission |
| GET | `/v1/projects/{id}` | session + permission |
| PATCH | `/v1/projects/{id}` | session + `projects.manage` (name and description; the slug never changes) |
| POST | `/v1/projects/{id}/status` | session + `projects.manage` (archive or restore; keys of archived projects stop authenticating) |
| GET, POST | `/v1/projects/{id}/api-keys` | session + permission |
| DELETE | `/v1/projects/{id}/api-keys/{key_id}` | session + permission |
| POST | `/v1/payments` | API key; `Idempotency-Key` header required (replay returns 200, a different body 409) |
| GET | `/v1/payments`, `/v1/payments/{id}` | API key (same project and environment only) |
| GET, POST | `/v1/organizations/{id}/payments` | session + `transactions.read` / `payments.create` (business only; `Idempotency-Key` required) |
| GET | `/v1/organizations/{id}/payments/{payment_id}`, `/v1/organizations/{id}/payment-summary` | session + `transactions.read` |
| GET, POST | `/v1/organizations/{id}/payment-links` | session + `transactions.read` / `payments.create` |
| POST | `/v1/organizations/{id}/payment-links/{link_id}/status` | session + `payments.create` |
| POST | `/v1/organizations/{id}/branches/{branch_id}/qr-link` | session + `payments.create` (one per branch, created on first use) |
| GET, POST | `/v1/organizations/{id}/invoices` | session + `transactions.read` / `payments.create` (numbered per business) |
| GET | `/v1/organizations/{id}/invoices/{invoice_id}` | session + `transactions.read` |
| POST | `/v1/organizations/{id}/invoices/{invoice_id}/void` | session + `payments.create` (open invoices only) |
| GET | `/v1/organizations/{id}/reports/daily?from&to` | session + `transactions.read` (Kampala dates, at most 366 days) |
| GET | `/v1/organizations/{id}/reports/transactions.csv?from&to` | session + `transactions.read` (payers masked, formulas defused) |
| GET | `/v1/public/payment-links/{slug}` | none (active links of active businesses only) |
| POST | `/v1/public/payment-links/{slug}/payments` | none; rate-limited per IP; `idempotency_key` in the body |
| GET | `/v1/public/payment-links/{slug}/payments/{payment_id}` | none; only payments made through that link |
| POST | `/v1/provider-callbacks/{provider}` | none; never trusted, only triggers a status query; always 200 |
| GET | `/v1/projects/{id}/payments`, `/v1/projects/{id}/payments/{payment_id}` | session + `transactions.read` |
| GET, POST | `/v1/projects/{id}/webhook-endpoints` | session + `webhooks.read` / `webhooks.manage` (https only; secret shown once) |
| POST | `/v1/projects/{id}/webhook-endpoints/{endpoint_id}/status` | session + `webhooks.manage` |
| GET | `/v1/projects/{id}/webhook-endpoints/{endpoint_id}/deliveries` | session + `webhooks.read` |
| GET | `/v1/credentials/introspect` | API key |
| GET | `/v1/admin/organizations`, `/v1/admin/users`, `/v1/admin/system/outbox` | session + platform permission |

No payment endpoints exist yet; none return simulated results.
