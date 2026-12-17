#!/usr/bin/env bash
# One-time local setup: checks tools, creates .env files, starts Postgres,
# applies migrations and installs JS dependencies.
set -euo pipefail
cd "$(dirname "$0")/.."

need() { command -v "$1" >/dev/null 2>&1 || { echo "missing required tool: $1" >&2; exit 1; }; }
need cargo; need node; need pnpm; need docker

[ -f .env ] || { cp .env.example .env; echo "created .env from .env.example"; }
[ -f apps/web/.env.local ] || { cp apps/web/.env.example apps/web/.env.local; echo "created apps/web/.env.local"; }

docker compose up -d postgres mailpit
echo -n "waiting for postgres"
until [ "$(docker inspect -f '{{.State.Health.Status}}' "$(docker compose ps -q postgres)")" = healthy ]; do echo -n .; sleep 1; done
echo " ready"

cargo run --quiet -p kivanta-api -- migrate
pnpm install
echo
echo "Setup complete. Start everything with: ./scripts/dev.sh"
