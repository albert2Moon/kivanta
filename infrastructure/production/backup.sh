#!/bin/sh
# Runs inside the `backup` container: a backup at start-up, then daily at about 02:00 UTC.
set -eu

# Every step is checked explicitly: `set -e` is ignored inside `backup || ...`.
backup() {
  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  tmp="/backups/.kivanta-$stamp.dump"
  if ! pg_dump --format=custom --no-owner --file="$tmp"; then
    rm -f "$tmp"
    return 1
  fi
  mv "$tmp" "/backups/kivanta-$stamp.dump" || return 1
  tar -czf "/backups/storage-$stamp.tar.gz" -C /storage . || return 1
  find /backups -maxdepth 1 -name 'kivanta-*.dump' -mtime +"$BACKUP_RETENTION_DAYS" -delete
  find /backups -maxdepth 1 -name 'storage-*.tar.gz' -mtime +"$BACKUP_RETENTION_DAYS" -delete
  echo "backup ok $stamp"
}

backup || echo "backup FAILED" >&2
while true; do
  now=$(date -u +%s)
  next=$(date -u -d "@$(( (now / 86400 + 1) * 86400 + 7200 ))" +%s 2>/dev/null || echo $((now + 86400)))
  sleep $((next - now))
  backup || echo "backup FAILED" >&2
done
