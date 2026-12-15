#!/bin/sh
# Külön adatbázis és felhasználó a Keycloaknak (docs/02-architektura.md 2.2).
set -eu
psql -v ON_ERROR_STOP=1 -v password="$KEYCLOAK_DB_PASSWORD" -U "$POSTGRES_USER" <<'SQL'
CREATE ROLE keycloak LOGIN PASSWORD :'password';
CREATE DATABASE keycloak OWNER keycloak;
SQL
