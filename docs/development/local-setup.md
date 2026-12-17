# Local setup

## Prerequisites

| Tool | Version used | Notes |
|---|---|---|
| Rust | stable (1.94) | `rustup` installs rustfmt and clippy from `rust-toolchain.toml` |
| Node.js | 24 | |
| pnpm | 11 | `corepack enable` or a global install |
| Docker | Engine 24+ with Compose v2 | For PostgreSQL (and optional Redis) |
| sqlx-cli | optional | Not required; migrations run through the API binary |

## Quick start

```bash
./scripts/dev-setup.sh   # creates .env files, starts Postgres, migrates, installs JS deps
./scripts/dev.sh         # runs API (:4000), worker and web (:3000)
```

Or step by step:

```bash
cp .env.example .env
cp apps/web/.env.example apps/web/.env.local
docker compose up -d postgres            # Postgres on localhost:5433
cargo run -p kivanta-api -- migrate
cargo run -p kivanta-api                 # http://localhost:4000 (docs at /docs)
cargo run -p kivanta-worker              # health on :4001
pnpm install && pnpm dev                 # http://localhost:3000
```

**After pulling or changing Rust code, restart the API and worker:** `./scripts/dev-backend.sh` rebuilds both, restarts them in the background (logs in `var/log/`) and applies new migrations. An API process started before an endpoint existed answers every request to it with "route not found".

`docker compose up -d` also starts **Mailpit**, a local mail catcher. Every email the worker sends (email confirmation, password reset) lands in its inbox at http://localhost:8025; nothing is delivered to real addresses.

Ports avoid common local services: Postgres **5433**, Mailpit **1025** (SMTP) and **8025** (inbox), Redis **6380** (optional profile), API **4000**, worker health **4001**, web **3000**.

## Becoming a super admin locally

Register through the web app, then:

```bash
cargo run -p kivanta-api -- grant-platform-role you@example.com platform_super_admin
```

`/admin` is now available to that account.

## Full stack in containers

```bash
docker compose --profile app up --build
```

Builds release images for the API, worker and web. The Rust build is large (several GB of build cache); on machines with little disk space prefer running the apps on the host.

## Common tasks

| Task | Command |
|---|---|
| All checks (same as CI) | `./scripts/check.sh` |
| Rust tests (needs Postgres + `DATABASE_URL`) | `cargo test --workspace` |
| Regenerate OpenAPI spec + TS client | `pnpm openapi:generate` |
| Web tests / lint / types | `pnpm test`, `pnpm lint`, `pnpm typecheck` |
| End-to-end smoke test (services running) | `./scripts/smoke-test.sh` |
| Reset the local database | `docker compose down -v && docker compose up -d postgres` |
