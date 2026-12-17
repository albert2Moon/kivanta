#!/bin/sh
# Server-side health check for the production stack. Exits non-zero and prints
# the problems when anything is wrong, so cron (with MAILTO set) or any
# monitoring agent can alert on it. Pair it with an external uptime monitor
# on https://$API_DOMAIN/ready, which also catches the whole server being down.
#
#   */5 * * * * /opt/kivanta/infrastructure/production/health-check.sh
set -u
ENV_FILE=${ENV_FILE:-/etc/kivanta/kivanta.env}
# shellcheck disable=SC1090
. "$ENV_FILE"
BACKUP_DIR=${BACKUP_DIR:-/var/backups/kivanta}
problems=""

for svc in postgres api worker; do
  id=$(docker compose -p kivanta-prod ps -q "$svc" 2>/dev/null)
  state=$( [ -n "$id" ] && docker inspect -f '{{.State.Health.Status}}' "$id" 2>/dev/null || echo missing)
  [ "$state" = "healthy" ] || problems="$problems\n$svc is $state"
done
for svc in caddy web backup; do
  id=$(docker compose -p kivanta-prod ps -q "$svc" 2>/dev/null)
  state=$( [ -n "$id" ] && docker inspect -f '{{.State.Status}}' "$id" 2>/dev/null || echo missing)
  [ "$state" = "running" ] || problems="$problems\n$svc is $state"
done

curl -fsS -o /dev/null --max-time 10 "https://$API_DOMAIN/ready" || problems="$problems\nhttps://$API_DOMAIN/ready failed"
curl -fsS -o /dev/null --max-time 10 "https://$WEB_DOMAIN/" || problems="$problems\nhttps://$WEB_DOMAIN/ failed"

latest=$(find "$BACKUP_DIR" -maxdepth 1 -name 'kivanta-*.dump' -mmin -1560 | head -n 1)
[ -n "$latest" ] || problems="$problems\nno database backup in the last 26 hours"

used=$(df -P / | awk 'NR==2 { gsub("%", "", $5); print $5 }')
[ "$used" -lt 85 ] || problems="$problems\ndisk ${used}% full"

if [ -n "$problems" ]; then
  printf "Kivanta health check failed on %s:%b\n" "$(hostname)" "$problems"
  exit 1
fi
