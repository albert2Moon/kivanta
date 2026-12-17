# Backend architecture

## Layers

```text
apps/api/src/routes/*      HTTP: extract, call a service, wrap in { data }
        │
crates/<domain>            Services: validate, authorize via MembershipAccess, SQL in transactions
        │
crates/core, database      Errors, validation, pool, migrations
```

Handlers stay thin. A typical handler:

```rust
let access = kivanta_access::require_org_permission(&db, user.id, org_id, Permission::ProjectsRead).await?;
Ok(Data::new(kivanta_projects::list(&db, &access).await?))
```

Service functions take a `MembershipAccess` — obtainable only from `access::load_membership`/`require_org_permission` — and use `access.organization_id` for every query. They never accept a client-supplied organization id, which makes cross-tenant access hard to write by accident.

## Errors

Services return `kivanta_core::Error`. The API maps variants to HTTP:

| Variant | Status | `code` |
|---|---|---|
| `Unauthenticated` | 401 | `unauthenticated` |
| `Forbidden` | 403 | `forbidden` |
| `NotFound` | 404 | `not_found` |
| `Conflict` | 409 | `conflict` |
| `PreconditionFailed` | 409 | `precondition_failed` |
| `Validation` | 422 | `validation_failed` (+ `details[]`) |
| `RateLimited` | 429 | `rate_limited` (+ `Retry-After`) |
| `NotImplemented` | 501 | `not_implemented` |
| `Database`, `Internal` | 500 | `internal_error` (details logged, never returned) |

## Request pipeline (outer → inner)

1. Sensitive header marking (`Authorization`, `Cookie`) — never logged
2. Request id (`x-request-id`, generated if absent) → tracing span → echoed on the response
3. CORS (explicit origin list; wildcards rejected at startup)
4. Timeout (408 after `API_REQUEST_TIMEOUT_SECS`)
5. Security headers (`nosniff`, `no-referrer`, `cache-control: no-store`)
6. Body limit (1 MiB) at extraction

## Authentication

- **Sessions** (`kvs_…`): dashboard users. `POST /v1/auth/login|register` returns the token once; the web BFF stores it in an HttpOnly cookie.
- **API keys** (`kv_test_…`, `kv_live_…`): server-to-server. Resolved by hash; revoked/expired keys and keys of suspended organizations are rejected.

The two token types are not interchangeable (tested).

## Rate limiting

`RateLimiter` trait with an in-process fixed-window implementation applied to auth endpoints (per IP and per email). With multiple API replicas, add a Redis implementation of the same trait.

## Transactions and the outbox

Any change that must be atomic runs in one SQL transaction, including its audit entry and outbox event. Example — completing onboarding creates the organization, owner membership, first project, verification record, audit entries and outbox event in one transaction.

The worker (`apps/worker`) claims due events with `FOR UPDATE SKIP LOCKED`, runs the topic handler, then completes it or schedules a retry (5s × 2ⁿ, capped at 1h). After `max_attempts` (10) the event is `dead`. Delivery is at-least-once: handlers must be idempotent. Events whose lease expires (crashed worker) are reclaimed.

## Payments (prepared, not executed)

`crates/payments::check_transition` is the single gate for status changes. `succeeded` requires `Evidence::ProviderVerified` (verified callback or status query); terminal states are final except `expired → succeeded` for late confirmation found by reconciliation. Provider adapters implement `MobileMoneyProvider` and are selected by `ProviderRouter`; no adapter moves money yet, and no payment endpoint exists.

## Graceful shutdown

Both binaries handle SIGTERM/Ctrl-C: the API stops accepting connections and drains in-flight requests; the worker finishes the current batch, then closes the pool.

## CLI

```
kivanta-api serve                               # default
kivanta-api migrate                             # apply migrations and exit
kivanta-api openapi                             # print the OpenAPI spec (no DB needed)
kivanta-api grant-platform-role <email> <role>  # bootstrap a super admin
```
