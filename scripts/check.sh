#!/usr/bin/env bash
# Runs the same quality gates as CI. Requires Postgres (docker compose up -d) and
# DATABASE_URL (from .env) for the integration tests.
set -euo pipefail
cd "$(dirname "$0")/.."
set -a; [ -f .env ] && . ./.env; set +a

# One command per line: `set -e` does not stop on a failure inside an `&&` chain.
echo "== Rust"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

echo "== OpenAPI drift"
if ! cargo run --quiet -p kivanta-api -- openapi | diff -q packages/api-client/openapi.json - >/dev/null; then
  echo "openapi.json is stale: run pnpm openapi:generate"
  exit 1
fi

echo "== Web"
pnpm format:check
pnpm lint
pnpm typecheck
pnpm test
pnpm build

echo "All checks passed."
