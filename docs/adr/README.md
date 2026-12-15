# Architekturális döntési rekordok (ADR)

Formátum: [MADR 3.0](https://adr.github.io/madr/) (egyszerűsítve). Minden
döntés külön fájlba kerül, sorszámozva. Elfogadott ADR-t nem írunk át: ha
változik a döntés, új ADR készül, a régi pedig `Superseded by ADR-XXXX`
állapotot kap.

Új ADR: másold a [template.md](template.md) fájlt, nyiss hozzá issue-t `adr`
címkével, és PR-ben vitassuk meg.

| # | Cím | Állapot |
| --- | --- | --- |
| [0001](0001-adr-hasznalata.md) | Az architekturális döntések rögzítése ADR-ekkel | Elfogadva |
| [0002](0002-modularis-monolit.md) | Moduláris monolit architektúra | Elfogadva |
| [0003](0003-postgresql-adatbazis.md) | PostgreSQL adatbázis (SQLite helyett) | Elfogadva |
| [0004](0004-rust-axum-sqlx.md) | Rust + Axum + sqlx a backendhez | Elfogadva |
| [0005](0005-ssr-htmx-svg.md) | Szerveroldali renderelés, HTMX és SVG-alaprajz | Elfogadva |
| [0006](0006-keycloak-identity-broker.md) | Keycloak identity broker (eduID SAML + Google OIDC) | Elfogadva |
| [0007](0007-profilkiegeszites.md) | Profilkiegészítés (adatbekérő) nem eduID-s belépésnél | Elfogadva |
| [0008](0008-email-outbox.md) | E-mail értesítések transactional outbox mintával | Elfogadva |
| [0009](0009-kontenerizacio.md) | Konténerizáció Dockerrel és docker compose-zal | Elfogadva |
| [0010](0010-ci-cd-github-actions.md) | CI/CD GitHub Actions-szel és GHCR-rel | Elfogadva |
| [0011](0011-biztonsagi-vizsgalatok.md) | Automatikus sérülékenységvizsgálat a CI-ban | Elfogadva |
| [0012](0012-automatikus-elesites.md) | Kézzel indított élesítés GitHub Actionsből, Ansible-lel | Elfogadva |
