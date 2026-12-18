# Security model

## Secrets and credentials

| Item | Storage | Exposure |
|---|---|---|
| Passwords | Argon2id (PHC string) | Never logged or returned |
| Session tokens `kvs_…` | SHA-256 hash | Returned once to the BFF; HttpOnly cookie |
| API keys `kv_test_…`/`kv_live_…` | SHA-256 hash + 16-char display prefix | Shown once at creation |
| Verification documents | Object storage (local disk in development) under app-generated keys; type checked by content; SHA-256 recorded | Only to platform reviewers with `platform.verification.review`; every view is audited; served `private, no-store` |
| Invitation links | SHA-256 hash on the invitation, replaced on resend, 7 days | Only inside the email; sent in request bodies, never URLs, to the API |
| Email link tokens | SHA-256 hash, single use, 24 h (confirm) / 1 h (reset) | Only inside the email |
| Webhook secrets `whsec_…` | (planned) encrypted at rest | Shown on creation/rotation |
| Provider credentials | Not present in this phase | Will live in a secret manager, never in the repo |
| Config secrets | `Secret<T>` wrapper (redacted `Debug`) | `.env` is git-ignored |

Tokens are 256-bit random values from the OS CSPRNG, so a fast hash is sufficient (no offline guessing possible).

## Authentication controls

- Login responses do not reveal whether an email exists; unknown emails still run a password verification to equalise timing.
- Failed logins for existing accounts are audited (`user.login_failed`).
- Rate limits on register/login per IP and per email (`AUTH_RATE_LIMIT_PER_MINUTE`).
- Password policy: 12–128 characters (length over composition rules).
- Sessions are revocable (`/v1/auth/logout`) and expire (`SESSION_TTL_HOURS`); the worker purges old sessions.

## Authorization

See [multi-tenancy.md](multi-tenancy.md). The frontend never decides access; the API authorizes each request. Admin endpoints return 404 to non-staff.

## Web

- BFF pattern: no tokens in browser JS, no cross-site cookies.
- Cookies: `HttpOnly`, `SameSite=Lax`, `Secure` in production.
- CSRF: Origin header must match the host for any mutating BFF request.
- Security headers: `X-Frame-Options: DENY`, `nosniff`, `Referrer-Policy`, `Permissions-Policy`.
- Open-redirect protection on `?next=` (relative paths only).

## API

- Explicit CORS origins; `*` rejected at startup; `https` required in production.
- 1 MiB body limit, request timeout, `cache-control: no-store`.
- `Authorization`/`Cookie` headers are marked sensitive and never traced.
- Internal error details are logged with the request id and never returned.
- `X-Forwarded-For` is only trusted when `API_TRUST_PROXY_HEADERS=true` (behind the BFF / load balancer).

## Logging rules

Never log passwords, tokens, API secrets, provider credentials or full payment details. Use `mask_email` / `mask_phone`; `Msisdn`'s `Debug` output is masked.

## Audit

`audit_logs` is append-only (a trigger rejects UPDATE/DELETE). Entries are written in the same transaction as the change. Current actions: `user.registered`, `user.logged_in`, `user.login_failed`, `user.logged_out`, `user.email_verified`, `user.password_reset_requested`, `user.password_reset`, `member.invited`, `member.invitation_resent`, `member.invitation_revoked`, `member.joined`, `member.role_changed`, `member.removed`, `verification.document_uploaded`, `verification.document_removed`, `verification.document_viewed`, `verification.submitted`, `verification.approved`, `verification.rejected`, `organization.created`, `project.created`, `api_key.created`, `api_key.revoked`, `onboarding.completed`, `platform.role_granted`.

## Payments (rules for upcoming work)

- Success only with verified provider evidence (encoded in `payments::check_transition`).
- Idempotency keys on every collection request.
- Settlement (decided 2026-12-21): Kivanta collects into its own MTN account, holds each payment 24-48 hours and pays it out to the payee's verified MTN MoMo number. Every movement is in the append-only, double-entry `ledger_entries` table; the database refuses edits and unbalanced transfers. Holding customer funds needs a Bank of Uganda payment service provider licence and a trust account before going live.
- Provider API access does not by itself authorise multi-merchant aggregation; regulatory and commercial approval is a go-live prerequisite.

## Known gaps (tracked)

- SMS one-time codes are not implemented (the page says so).
- Email confirmation is not yet required before using the dashboard; it will gate live access.
- No MFA yet.
- Rate limiter is per-instance (needs Redis for multiple replicas).
- No secret encryption-at-rest scheme yet (needed before webhook secrets/provider credentials).
- Verification documents are stored unencrypted on local disk in development. Production needs encrypted object storage (an `ObjectStore` implementation) and a retention policy.
