#!/usr/bin/env bash
# Runs API, worker and web locally (Postgres must be running: docker compose up -d).
set -euo pipefail
cd "$(dirname "$0")/.."
trap 'kill 0' EXIT INT TERM
cargo run -p kivanta-api &
cargo run -p kivanta-worker &
pnpm dev &
wait
