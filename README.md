# Kivanta

**Payment and business communication infrastructure.** *Every connection. Every transaction.*

Kivanta (working name) is building a platform for Uganda first, then other African markets. It will connect developers and businesses to mobile money (MTN Mobile Money and Airtel Money Uganda first) and offer payment APIs, hosted checkout, payment links, QR payments, invoicing, and email/SMS notifications.

> **Status: infrastructure phase.** Accounts, email confirmation, password reset, organizations, team invitations and roles, verification review (KYC/KYB documents), the Control admin workspace (organisations, users, projects and live access, staff, audit log, failed jobs), business profile editing and branches, onboarding, projects (editing and archiving), API keys, an in-app API quick start, audit logging and background processing work end to end. No payment provider is integrated and no payment can be made; the UI labels every planned capability as such. See [docs/roadmap.md](docs/roadmap.md) for the current stage and what comes next.

Kivanta collects payments into its own MTN account, holds them for 24-48 hours and pays them out to each business's or developer project's MTN MoMo number, minus its fee. Every movement is recorded in a double-entry ledger. Going live with this needs a Bank of Uganda licence (see [docs/roadmap.md](docs/roadmap.md)).

## Technology

| Layer | Stack |
|---|---|
| Web | Next.js 16 (App Router), React 19, TypeScript (strict), Tailwind CSS v4, shadcn/ui on Base UI, TanStack Query and Table, React Hook Form, Zod, Recharts, Lucide |
| API | Rust, Axum 0.8, Tokio, SQLx (PostgreSQL), Serde, Tracing, Utoipa (OpenAPI 3.1), Argon2id |
| Worker | Rust: transactional outbox processor, scheduled jobs, notification senders |
| Data | PostgreSQL 17 (any managed Postgres, e.g. Supabase). Redis is optional and reserved for rate limiting |
| Tooling | Cargo and pnpm workspaces, Turborepo, Docker Compose, GitHub Actions |

## Repository structure

```text
apps/
  api/          Rust HTTP API (lib + binary; integration tests in tests/)
  worker/       Rust background worker (outbox, scheduler, health)
  web/          Next.js app: public site, auth, onboarding, dashboards, admin
crates/         Domain crates of the modular monolith
  core config database observability identity access organizations
  projects audit outbox payments providers webhooks notifications
packages/
  api-client/   OpenAPI spec + generated TypeScript client
migrations/     SQL migrations (embedded into the API binary)
infrastructure/ Dockerfiles (docker/), deployment and monitoring notes
docs/           Architecture, database, development, API and design docs
scripts/        dev-setup, dev, check, smoke-test, generate-api-client
```

## Prerequisites

Rust stable, Node.js 24, pnpm 11, Docker with Compose v2. See [local setup](docs/development/local-setup.md).

## Local setup

```bash
./scripts/dev-setup.sh   # .env files, Postgres (localhost:5433) + Mailpit (inbox at localhost:8025), migrations, pnpm install
./scripts/dev.sh         # API :4000, worker, web :3000
```

### Running pieces individually

```bash
docker compose up -d postgres            # database
cargo run -p kivanta-api                 # API: http://localhost:4000 (reference at /docs)
cargo run -p kivanta-worker              # worker (health on :4001 if WORKER_HEALTH_ADDR is set)
pnpm dev                                 # web: http://localhost:3000
```

### Database migrations

```bash
cargo run -p kivanta-api -- migrate
```

Migrations also run on API startup when `RUN_MIGRATIONS_ON_STARTUP=true` (the local default). See [migration guidelines](docs/database/migration-guidelines.md).

### Admin access

```bash
cargo run -p kivanta-api -- grant-platform-role you@example.com platform_super_admin
```

## Testing

```bash
./scripts/check.sh          # everything CI runs (needs Postgres for integration tests)
cargo test --workspace      # Rust unit + database integration tests
pnpm test                   # Vitest component and route tests
./scripts/smoke-test.sh     # end-to-end against running services
pnpm --filter @kivanta/web e2e   # browser workflow tests (Playwright)
```

The Playwright workflow tests (`apps/web/e2e/`) drive the real stack in Chrome:
sign-up and onboarding, sign-in and security alerts, team invitations, email
preferences, data export, and closing an organisation and an account. They read
emails from Mailpit. Start everything first (`docker compose up -d`,
`./scripts/dev-backend.sh`, `pnpm dev`). Each test signs up its own users with
unique emails, so they can run against your local database. Set `E2E_BASE_URL`,
`E2E_API_URL` and `E2E_MAILPIT_URL` to point elsewhere, and `E2E_BROWSER=chromium`
to use Playwright's own browser (`npx playwright install chromium`) instead of an
installed Chrome. They are not part of `./scripts/check.sh` because they need the
services running.

## Deployment architecture

| Unit | Target |
|---|---|
| `apps/web` | Vercel (set `KIVANTA_API_URL`). `output: "standalone"` also supports the Docker image |
| `apps/api` | Long-running container (`infrastructure/docker/rust.Dockerfile`, `BIN=kivanta-api`). Run `kivanta-api migrate` as a release step |
| `apps/worker` | Separate long-running container (`BIN=kivanta-worker`). Scale horizontally; event claiming is lock-safe |
| PostgreSQL | Managed Postgres (e.g. Supabase). Business logic stays in Rust |
| Redis | Optional; add when the API runs more than one replica (distributed rate limiting) |

Payment execution is never designed around Vercel serverless functions or open browser requests. See [deployment notes](infrastructure/deployment/README.md).

## Documentation

- Roadmap and current stage: [roadmap](docs/roadmap.md)
- Architecture: [system overview](docs/architecture/system-overview.md), [backend](docs/architecture/backend-architecture.md), [frontend](docs/architecture/frontend-architecture.md), [multi-tenancy](docs/architecture/multi-tenancy.md), [security model](docs/architecture/security-model.md)
- Database: [schema overview](docs/database/schema-overview.md), [migration guidelines](docs/database/migration-guidelines.md)
- Development: [local setup](docs/development/local-setup.md), [environment variables](docs/development/environment-variables.md), [contribution guide](docs/development/contribution-guide.md)
- API: [conventions](docs/api/api-conventions.md), [authentication](docs/api/authentication.md)
- Design: [design system](docs/design/kivanta-design-system.md)
