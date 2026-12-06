#!/usr/bin/env bash
# Nightly backup of the countdown database. Runs on the Docker host from
# launchd (com.zachbanks.countdown-backup.plist).
#
# The copy is made inside the running app container with SQLite's online
# backup API (`countdown backup -`), because the live database is in WAL
# mode. Output: gzipped SQLite files in $COUNTDOWN_BACKUP_DIR; files older
# than $COUNTDOWN_BACKUP_KEEP days are removed.
#
# launchd opens $COUNTDOWN_BACKUP_DIR/backup.log before this script runs:
# create the directory before loading the job.
set -euo pipefail
export PATH="$PATH:/usr/local/bin:/opt/homebrew/bin"

STACK="${COUNTDOWN_STACK:-$HOME/docker/countdown}"
DEST="${COUNTDOWN_BACKUP_DIR:-$HOME/backups/countdown}"
KEEP="${COUNTDOWN_BACKUP_KEEP:-14}"

mkdir -p "$DEST"
stamp="$(date +%Y-%m-%d_%H%M%S)"
tmp="$DEST/.countdown-$stamp.db.partial"
out="$DEST/countdown-$stamp.db.gz"
gz_tmp="$DEST/.countdown-$stamp.db.gz.partial"
# The copy is in WAL mode, so reading it with sqlite3 creates -wal/-shm files.
trap 'rm -f "$tmp" "$tmp-wal" "$tmp-shm" "$gz_tmp"' EXIT

cd "$STACK"
docker compose exec -T app countdown backup - > "$tmp"

# Check the host copy too: this catches a truncated stream.
if [[ "$(sqlite3 "$tmp" 'PRAGMA integrity_check')" != "ok" ]]; then
  echo "$(date) backup failed integrity check" >&2
  exit 1
fi
entries="$(sqlite3 "$tmp" 'SELECT count(*) FROM entries')"

# Compress to a partial file and rename on success, so a failed gzip (full
# disk) never leaves a truncated .db.gz that looks like a good backup.
gzip -9 -c "$tmp" > "$gz_tmp"
mv "$gz_tmp" "$out"
find "$DEST" -name 'countdown-*.db.gz' -mtime "+$KEEP" -delete
echo "$(date) ok: $(basename "$out") ($entries entries)"
