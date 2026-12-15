# ADR-0009: Konténerizáció Dockerrel és docker compose-zal

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A rendszer követelménye, hogy konténerizáltan fusson. Több komponens van
(app, PostgreSQL, Keycloak, fejlesztéskor Mailpit, élesben reverse proxy).

## Megfontolt lehetőségek

1. **Docker + docker compose** (dev és egyszerű éles telepítés)
2. Kubernetes (Helm chart)
3. Podman + systemd

## Döntés

**Docker + docker compose**, profilokkal:

- `docker-compose.yml` – app, db, keycloak
- `docker-compose.override.yml` (dev) – mailpit, mock SAML IdP, nyitott portok
- `docker-compose.prod.yml` – caddy, image a GHCR-ből, kötelező titkok, Keycloak saját adatbázissal a `/kc` útvonalon ([telepítési útmutató](../04-telepites.md))

**Dockerfile** – többlépcsős build:

1. `rust:1-alpine` (musl, statikus bináris) + `cargo-chef` → függőségek cache-elése
2. `cargo build --release` (`SQLX_OFFLINE=true`)
3. Futtatás: `gcr.io/distroless/static-debian12:nonroot`; nincs benne glibc és OpenSSL (a TLS-t a `rustls` adja), csak a bináris és a `static/` másolódik át (a sablonok és a migrációk fordításkor a binárisba kerülnek)

Healthcheck: `/healthz`, a distroless image-ben shell és curl nélkül a `studyroom healthcheck` alparanccsal; a `depends_on` feltétele `service_healthy` (a db és a keycloak felé).

## Következmények

- ✅ Egy paranccsal indul (NFR-5); fejlesztésben és élesben ugyanaz az image.
- ✅ Kis és biztonságos futtatási image (nincs shell, nem root felhasználó).
- ⚠️ Nincs automatikus skálázás és öngyógyítás (ez Kubernetesnél lenne) – a projekt méretéhez ez nem szükséges.
