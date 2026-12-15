# 3. GitHub-munkafolyamat

## 3.1 Issue-k

Minden munka issue-ból indul. Típusok (sablonok: `.github/ISSUE_TEMPLATE/`):

| Sablon | Címke | Mire |
| --- | --- | --- |
| User story | `story` | Funkcionális követelmény (US-xx), elfogadási feltételekkel |
| Feladat | `task` | Technikai feladat (pl. CI, Dockerfile) |
| Hiba | `bug` | Hibajegy, reprodukálási lépésekkel |
| ADR | `adr` | Architekturális döntés megvitatása |

**További címkék:** `area:auth`, `area:booking`, `area:notify`, `area:admin`,
`area:infra`, `area:docs`, `prio:must`, `prio:should`, `prio:could`.

## 3.2 Mérföldkövek

| Mérföldkő | Tartalom | Kimenet |
| --- | --- | --- |
| **M0 – Tervezés** | Követelmények, architektúra, ADR-ek, prototípus, repo/CI beállítása | `docs/` – ez a beadandó tervezési része |
| **M1 – Váz** | Cargo-projekt, Axum váz, docker compose, migrációk, CI zöld | `/healthz` fut konténerben |
| **M2 – Belépés** | Keycloak realm, OIDC login, mock eduID, Google, adatbekérő | US-01..04 |
| **M3 – Foglalás** | Termek/helyek, elérhetőség, grafikus és automatikus foglalás, lemondás | US-10..16 |
| **M4 – Értesítés** | Outbox, Mailpit, visszaigazolás, emlékeztető, `.ics` | US-17, US-20..22 |
| **M5 – Admin és befejezés** | Admin felület, statisztika, E2E teszt, éles compose, dokumentáció véglegesítése | US-30..34 |

A backlog (címkék, mérföldkövek, issue-k) a `scripts/bootstrap-github.sh`
szkripttel hozható létre (`gh` CLI szükséges, `gh auth login` után).

Egy **GitHub Project** (Board nézet: *Todo → In progress → Review → Done*)
köti össze az issue-kat és a PR-eket.

## 3.3 Branch-stratégia és PR-ek

- GitHub Flow: rövid életű ágak a `main` ágból: `feat/12-seat-map`, `fix/31-timezone`, `docs/adr-0011`
- Commit-üzenetek: [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:`, `ci:`, `refactor:`, `test:`)
- PR-sablon: mit, miért, hogyan teszteltük, `Closes #N`
- Branch protection a `main` ágon (ruleset: *main védelme*):
  - közvetlen push helyett PR kötelező, csak squash merge engedélyezett
  - a `CI / check`, a `CI / test` és a `Security / Trivy (repo)` legyen zöld
  - a megnyitott review-szálakat le kell zárni
  - force push és az ág törlése tiltott
  - admin csak PR-en keresztül kerülheti meg a szabályokat (vészhelyzetben)

## 3.4 GitHub Actions

| Fájl | Mit csinál | Mikor |
| --- | --- | --- |
| `.github/workflows/ci.yml` | fmt, clippy, teszt Postgres service containerrel, sqlx offline ellenőrzés | push / PR (csak ha van `Cargo.toml`) |
| `.github/workflows/docker.yml` | Image build, próbaindítás, Trivy image scan; push a GHCR-be (PR-en nem) | push a `main` ágra, `v*` tag, az image-et érintő PR |
| `.github/workflows/security.yml` | Trivy (függőségek, titkok, IaC), cargo-deny (RustSec), CodeQL | push / PR / hetente |
| `.github/workflows/pages.yml` | A prototípus közzététele a GitHub Pages-en | `docs/prototype/**` változásakor |
| `.github/dependabot.yml` | Függőségfrissítő PR-ek (cargo, actions, docker) | hetente |
| `.github/workflows/docs.yml` | Markdown-lint, hivatkozásellenőrzés a `docs/` mappában | `**.md` változásakor |

A Rust-workflow-k `hashFiles('Cargo.toml') != ''` feltétellel futnak, így
az M0 fázisban (csak dokumentáció) sem lesznek pirosak.

A biztonsági vizsgálatok részletei: [ADR-0011](adr/0011-biztonsagi-vizsgalatok.md), [SECURITY.md](../SECURITY.md).
