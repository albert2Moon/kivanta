# Authentication

## Dashboard sessions

1. `POST /v1/auth/register` or `POST /v1/auth/login` returns `{ token, expires_at, user }`.
2. The token (`kvs_` + 43 characters) is sent as `Authorization: Bearer <token>`.
3. `POST /v1/auth/logout` revokes it immediately.

The web app never exposes this token to browser JavaScript. Its route handlers `/api/auth/login|register` call the API server-side and store the token in an HttpOnly, SameSite=Lax (Secure in production) cookie; `/api/auth/logout` revokes and clears it. Browser data requests go through the same-origin proxy `/api/proxy/v1/*`.

Only the SHA-256 hash of the token is stored. Sessions expire after `SESSION_TTL_HOURS`.

## API keys (server-to-server)

- Created per project and environment from the dashboard: `kv_test_…` (sandbox) or `kv_live_…` (live).
- The full secret is shown once. Kivanta stores a SHA-256 hash and a 16-character display prefix.
- Send as `Authorization: Bearer kv_test_…`. Check a key with `GET /v1/credentials/introspect`.
- Live keys require a verified organization and a project with live access enabled; the API returns `409 precondition_failed` otherwise.
- Revoked keys fail with `401` immediately.
- Never embed secret keys in web or mobile apps.

Session tokens and API keys are not interchangeable.

## Authorization

Authentication establishes *who*; each endpoint then checks *what*:

- Organization endpoints require an active membership plus a permission (e.g. `projects.manage`). Non-members receive 404.
- Admin endpoints require a platform role permission. Non-staff receive 404.

See [multi-tenancy](../architecture/multi-tenancy.md) for roles and permissions.

## Not yet available

Email verification, password reset and SMS OTP require email/SMS delivery, which is not integrated. The corresponding pages explain this instead of pretending to work.
