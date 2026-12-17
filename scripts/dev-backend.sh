#!/usr/bin/env bash
# (Re)starts the API and worker on the current code, for local development.
# The API applies pending migrations on startup (RUN_MIGRATIONS_ON_STARTUP=true).
# Run it after pulling or changing Rust code: an old API process answers
# "route not found" for every endpoint added since it started.
#
#   ./scripts/dev-backend.sh          # logs in var/log/api.log and var/log/worker.log
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -p kivanta-api -p kivanta-worker
pkill -f '^./target/debug/kivanta-(api|worker)' || true
pkill -f 'target/debug/kivanta-(api|worker)$' || true
sleep 1
mkdir -p var/log
nohup ./target/debug/kivanta-api >var/log/api.log 2>&1 &
nohup ./target/debug/kivanta-worker >var/log/worker.log 2>&1 &

for _ in $(seq 1 30); do
  if curl -fsS http://localhost:4000/ready >/dev/null 2>&1; then
    echo "API ready on http://localhost:4000; worker started. Logs: var/log/"
    exit 0
  fi
  sleep 1
done
echo "API did not become ready; see var/log/api.log" >&2
exit 1
