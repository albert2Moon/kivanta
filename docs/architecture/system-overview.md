# System overview

Kivanta is payment and business communication infrastructure: mobile money collections (MTN MoMo and Airtel Money Uganda first), hosted payment tools, and email/SMS notifications for developers and businesses.

This document describes the system **as built in the infrastructure phase** and marks what is planned.

## Deployment units

```text
                    ┌──────────────────────────┐
 Browser ──HTTPS──▶ │ Next.js web (Vercel)     │  public site, auth, onboarding, dashboards
                    │  - Server Components     │
                    │  - BFF: /api/auth/*,     │  holds the session cookie (HttpOnly)
                    │         /api/proxy/v1/*  │  no business logic
                    └────────────┬─────────────┘
                                 │ Bearer session token (server-side only)
 Integrators ──HTTPS (API key)──▶│
                    ┌────────────▼─────────────┐
                    │ kivanta-api (Rust/Axum)  │  all business rules and authorization
                    └────────────┬─────────────┘
                                 │ SQL (transactions)          ┌─────────────────────┐
                    ┌────────────▼─────────────┐   outbox      │ kivanta-worker      │
                    │ PostgreSQL (source of    │◀──────────────│ (Rust)              │
                    │ truth)                   │  claim/ack    │ outbox, scheduler,  │
                    └──────────────────────────┘               │ notifications       │
                                                               └─────────────────────┘
                     Redis: optional, reserved for rate limiting/caching (not used yet)
```

| Unit | Runtime | Responsibility |
|---|---|---|
| `apps/web` | Next.js 16 on Vercel (or the Docker image) | UI, session cookie, same-origin proxy |
| `apps/api` | Long-running Rust service | HTTP API, validation, authorization, writes |
| `apps/worker` | Long-running Rust service | Outbox delivery, notifications, scheduled jobs |
| PostgreSQL | Managed (e.g. Supabase) or Docker | Single source of truth |

Payment execution will never depend on a browser request staying open: the API records intent, the worker and provider callbacks drive state forward.

## Modular monolith

The backend is one Cargo workspace with crates per domain. Apps compose crates; crates never depend on apps. There are no microservices.

| Crate | Status | Responsibility |
|---|---|---|
| `core` | built | Errors, validation, integer money, `Secret<T>`, `text_enum!` |
| `config` | built | Typed environment configuration |
| `database` | built | Pool, embedded migrations, readiness |
| `observability` | built | Tracing setup, PII masking helpers |
| `identity` | built | Users, Argon2id passwords, session tokens |
| `access` | built | Roles, permissions, tenant authorization |
| `organizations` | built | Organizations, members, onboarding, verification records |
| `projects` | built | Projects, environments, API credentials |
| `audit` | built | Append-only audit log |
| `outbox` | built | Transactional outbox (claim, retry, dead-letter) |
| `payments` | domain rules only | Status state machine, idempotency keys — no execution yet |
| `providers` | interface only | Adapter trait, MSISDN parsing, router; MTN/Airtel adapters are stubs |
| `webhooks` | signing only | HMAC-SHA256 signature scheme; delivery planned |
| `notifications` | interface only | Sender traits, dev log sender, credit kinds |
| `credits`, `billing`, `merchant_tools` | planned | Not created yet — see "Planned boundaries" |

The suggested `apps/scheduler` was folded into the worker: scheduled jobs are small and idempotent, and a third deployment unit added cost without benefit. It can be split out later without code changes to the jobs.

## Planned boundaries

- **credits**: organization-owned email/SMS balances in integer units; `credit_accounts`, `credit_transactions` (append-only ledger), `credit_allocations` per project. Consumption is recorded by the worker on delivery.
- **billing**: Kivanta's own subscriptions and pricing rules.
- **merchant_tools**: payment links, QR codes, invoices, hosted checkout — all built on the payments engine, never with their own payment logic.
- **payments engine**: `payment_transactions`, `payment_attempts`, idempotency records, reconciliation jobs.

## Key decisions

| Decision | Choice | Why |
|---|---|---|
| Browser ↔ API | BFF proxy in Next.js | Session token stays in an HttpOnly cookie; no cross-site cookies; no CORS for the dashboard |
| Sessions | Opaque random tokens, SHA-256 hashed in DB | Revocable instantly; DB leak doesn't leak tokens |
| SQL | SQLx runtime-checked queries | Builds need no database or offline cache; integration tests cover queries |
| Events | PostgreSQL outbox | Atomic with business writes; no extra infrastructure |
| IDs | UUIDv7 generated in Rust | Time-ordered, index-friendly, non-enumerable |
| Money | `i64` minor units + ISO currency | No floating point |
