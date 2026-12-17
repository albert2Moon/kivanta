#!/usr/bin/env bash
# Regenerates the OpenAPI spec from the Rust API and the TypeScript client types.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo run --quiet -p kivanta-api -- openapi > packages/api-client/openapi.json
pnpm --filter @kivanta/api-client generate
echo "API client regenerated."
