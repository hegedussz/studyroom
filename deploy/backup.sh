#!/bin/sh
# Mentés a backups/ mappába: mindkét adatbázis és a jelszavak. 14 nap után törlődik.
set -eu
umask 077
cd "$(dirname "$0")/.."
compose() {
  docker compose --env-file .env.prod -f docker-compose.yml -f docker-compose.prod.yml "$@"
}
compose up -d --wait db
dir=backups/$(date +%Y%m%d-%H%M%S)
mkdir -p "$dir.part"
for database in studyroom keycloak; do
  compose exec -T db pg_dump -U studyroom -Fc "$database" > "$dir.part/$database.dump"
done
[ ! -d secrets ] || cp -a secrets "$dir.part/"
mv "$dir.part" "$dir"
find backups -mindepth 1 -maxdepth 1 -type d -mtime +14 -exec rm -rf {} +
