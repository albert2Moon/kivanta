#!/usr/bin/env bash
# Runs the same quality gates as CI. Requires Postgres (docker compose up -d) and
# DATABASE_URL (from .env) for the integration tests.
set -euo pipefail
cd "$(dirname "$0")/.."
set -a; [ -f .env ] && . ./.env; set +a

echo "== Rust" && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
echo "== OpenAPI drift" && cargo run --quiet -p kivanta-api -- openapi | diff -q packages/api-client/openapi.json - >/dev/null || { echo "openapi.json is stale: run pnpm openapi:generate"; exit 1; }
echo "== Web" && pnpm format:check && pnpm lint && pnpm typecheck && pnpm test && pnpm build
echo "All checks passed."
