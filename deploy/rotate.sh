#!/usr/bin/env bash
# A belső jelszavak cseréje a futó rendszeren; a Deploy workflow indítja a szerveren.
# Hiba esetén visszaállítja a régieket.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
names=(POSTGRES_PASSWORD KEYCLOAK_DB_PASSWORD KEYCLOAK_ADMIN_PASSWORD OIDC_CLIENT_SECRET)

compose() {
  docker compose --env-file .env.prod -f docker-compose.yml -f docker-compose.prod.yml "$@"
}

# apply <mappa>: a benne lévő jelszavak érvényesítése. A titkok a szabványos
# bemeneten mennek át, így a folyamatlistában nem látszanak.
apply() {
  {
    printf 'PASSWORDS=(%q %q)\n' "$(cat secrets/KEYCLOAK_ADMIN_PASSWORD)" "$(cat secrets.new/KEYCLOAK_ADMIN_PASSWORD)"
    printf 'ADMIN=%q\nCLIENT=%q\n' "$(cat "$1/KEYCLOAK_ADMIN_PASSWORD")" "$(cat "$1/OIDC_CLIENT_SECRET")"
    cat deploy/keycloak/set-passwords.sh
  } | compose exec -T keycloak bash -s
  compose exec -T db psql -q -v ON_ERROR_STOP=1 -U studyroom << SQL
ALTER ROLE studyroom PASSWORD '$(cat "$1/POSTGRES_PASSWORD")';
ALTER ROLE keycloak PASSWORD '$(cat "$1/KEYCLOAK_DB_PASSWORD")';
SQL
  for name in "${names[@]}"; do
    sed -i "s/^$name=.*/$name='$(cat "$1/$name")'/" .env.prod
  done
  compose up -d --wait --wait-timeout 300
}

revert() {
  echo "A jelszócsere nem sikerült, a régiek visszaállítása…" >&2
  apply secrets
  rm -rf secrets.new
}

compose up -d --wait --wait-timeout 300
rm -rf secrets.new
mkdir secrets.new
for name in "${names[@]}"; do
  openssl rand -hex 24 > "secrets.new/$name"
done
trap revert ERR
set -E
apply secrets.new
trap - ERR
rm -rf secrets.old
mv secrets secrets.old
mv secrets.new secrets
rm -rf secrets.old
