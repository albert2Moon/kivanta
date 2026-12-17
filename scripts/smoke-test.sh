#!/usr/bin/env bash
# End-to-end smoke test against running services (API on :4000, web on :3000).
set -euo pipefail
API=${API_URL:-http://localhost:4000}
WEB=${WEB_URL:-http://localhost:3000}
EMAIL="smoke-$(date +%s)@example.com"

curl -fsS "$API/health" >/dev/null && echo "api /health ok"
curl -fsS "$API/ready" >/dev/null && echo "api /ready ok"
curl -fsS "$API/v1/openapi.json" >/dev/null && echo "api openapi ok"
curl -fsS "$WEB/" >/dev/null && echo "web / ok"

JAR=$(mktemp)
curl -fsS -c "$JAR" -H "origin: $WEB" -H 'content-type: application/json' \
  -d "{\"email\":\"$EMAIL\",\"full_name\":\"Smoke Test\",\"password\":\"correct horse battery staple\"}" \
  "$WEB/api/auth/register" >/dev/null && echo "web -> api register ok (session cookie set)"
curl -fsS -b "$JAR" "$WEB/api/proxy/v1/me" | grep -q "$EMAIL" && echo "web -> api /v1/me via BFF proxy ok"
rm -f "$JAR"
