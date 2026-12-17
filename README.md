<picture>
  <source media="(prefers-color-scheme: dark)" srcset="static/img/logo-dark.svg">
  <img src="static/img/logo.svg" alt="StudyRoom" width="320">
</picture>

# StudyRoom – tanulószoba- és helyfoglaló rendszer

> Rendszerfejlesztés technológiája – féléves beadandó
>
> **Kattintható prototípus:** <https://hegedussz.github.io/studyroom/>

Hallgatóknak szánt webes alkalmazás, amellyel tanulószobákban egy-egy helyet
(asztalt / széket) lehet lefoglalni – akár egy alaprajzon kattintva, akár
automatikusan, a megadott igények alapján.

## Fő funkciók

| # | Funkció | Rövid leírás |
| --- | --- | --- |
| F1 | Grafikus helyfoglalás | A terem SVG-alaprajzán kattintással lehet helyet választani |
| F2 | Automatikus helyfoglalás | Időpont és igények (csendes zóna, konnektor, ablak) alapján a rendszer választ helyet |
| F3 | E-mail értesítés | Visszaigazolás foglaláskor és lemondáskor, emlékeztető a kezdés előtt |
| F4 | Belépés | eduID (intézményi, SAML) vagy Google-fiók |
| F5 | Adatbekérő | Ha nem eduID-val lép be valaki, a hiányzó adatokat (név, Neptun-kód, kar) első belépéskor bekérjük |
| F6 | Adminisztráció | Termek, helyek, nyitvatartás és szabályok kezelése |

## Technológia (röviden)

- **Backend:** Rust, [Axum](https://github.com/tokio-rs/axum), `sqlx`, `tokio`
- **Frontend:** szerveroldali renderelés (Askama) + HTMX, SVG-alaprajz
- **Adatbázis:** PostgreSQL 16
- **Azonosítás:** Keycloak mint identity broker (eduID SAML + Google OIDC → OIDC)
- **E-mail:** `lettre` (SMTP); fejlesztéskor Mailpit
- **Futtatás:** Docker, docker compose
- **CI/CD:** GitHub Actions → GitHub Container Registry

A döntések indoklása az [ADR-ekben](docs/adr/README.md) található.

## Dokumentáció

| Dokumentum | Tartalom |
| --- | --- |
| [docs/01-kovetelmenyek.md](docs/01-kovetelmenyek.md) | Szereplők, felhasználói történetek, nem-funkcionális követelmények |
| [docs/architecture/](docs/architecture/README.md) | Architektúra és modellek (Use Case, C4, domainmodell, adatmodell, szekvencia-, állapot- és telepítési diagram) |
| [docs/adr/](docs/adr/README.md) | Architekturális döntési rekordok (ADR) |
| [docs/prototype/index.html](docs/prototype/index.html) | Kattintható prototípus – **élőben: <https://hegedussz.github.io/studyroom/>** |
| [docs/04-telepites.md](docs/04-telepites.md) | Éles telepítés, frissítés, mentés |
| [docs/03-github-munkafolyamat.md](docs/03-github-munkafolyamat.md) | Issue-k, címkék, mérföldkövek, branch-stratégia, GitHub Actions |

## Projektstruktúra (tervezett)

```text
studyroom/
├── src/                  # Rust alkalmazás (moduláris monolit)
│   ├── main.rs
│   ├── auth/             # OIDC kliens, session, profilkiegészítés
│   ├── booking/          # foglalási logika, automatikus helyválasztás
│   ├── rooms/            # termek, helyek, alaprajz
│   ├── notify/           # e-mail outbox + háttérfolyamat
│   ├── admin/
│   └── web/              # route-ok, sablonok, hibakezelés
├── templates/            # Askama HTML sablonok
├── static/               # CSS, htmx.min.js
├── migrations/           # sqlx migrációk
├── deploy/keycloak/      # realm export (eduID + Google IdP)
├── Dockerfile
├── docker-compose.yml
├── docs/
└── .github/
```

## Fejlesztés helyben

Rust (stable) és egy PostgreSQL 16 kell hozzá:

```bash
docker run -d --name studyroom-db -p 5432:5432 \
  -e POSTGRES_USER=studyroom -e POSTGRES_PASSWORD=studyroom -e POSTGRES_DB=studyroom \
  postgres:16-alpine
cp .env.example .env
set -a; . ./.env; set +a
cargo run            # http://localhost:8080, állapot: /healthz, /readyz
cargo test           # a #[sqlx::test] tesztek a DATABASE_URL-t használják
```

A böngészős tesztekhez (alaprajz-szerkesztő, megjelenés) Node és Chrome is kell (más helyen
lévő böngésző: `CHROME=/útvonal`):

```bash
npm ci --prefix tests/browser
cargo test --test browser -- --ignored
```

A `DEMO_DATA=true` üres adatbázisba betölti a prototípus három termét.

Új vagy módosított `sqlx::query!` után a `.sqlx/` mappát is frissíteni kell:
`cargo sqlx prepare -- --all-targets`.

A migrációk (`migrations/*.sql`) induláskor automatikusan lefutnak. Új modul
route-jai a modul saját `routes()` függvényével kerülnek be a `web::app`
routerbe.

## Gyors indítás konténerben

```bash
docker compose up --build
# Alkalmazás:  http://localhost:8080  (állapot: /healthz, /readyz)
# Mailpit:     http://localhost:8025
# Keycloak:    http://localhost:8081  (admin / admin)
```

Az eduID-t fejlesztéskor egy mock realm helyettesíti. Tesztfelhasználók:
`anna` / `anna` (hallgató, Neptun-kóddal) és `bela` / `bela` (Neptun-kód nélkül).
A realm csak az első induláskor importálódik; a `deploy/keycloak/` módosítása után
`docker compose rm -sf keycloak && docker volume rm studyroom_keycloakdata` kell.

Csak a háttérszolgáltatások a helyi `cargo run`-hoz: `docker compose up -d db keycloak`.
