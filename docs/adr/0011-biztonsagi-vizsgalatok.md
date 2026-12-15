# ADR-0011: Automatikus sérülékenységvizsgálat a CI-ban

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A rendszer személyes adatokat (név, e-mail, Neptun-kód) kezel, és
nyilvános interneten fut. A Rust-ökoszisztéma sok külső crate-re épül, a
futtatási image és a Keycloak is hordozhat ismert sérülékenységet. A
függőségekben megjelenő új CVE-ket akkor is észre kell venni, ha a kód nem
változik.

## Döntési szempontok

- Ingyenes legyen publikus repóhoz, és illeszkedjen a GitHubhoz (Security fül)
- Lefedje a függőségeket, a konténerimage-et, a titkokat, az IaC-t és a saját kódot
- Blokkolja a súlyos, javítható hibát tartalmazó PR-t
- Kevés téves riasztás

## Megfontolt lehetőségek

1. Csak `cargo audit`
2. Snyk / SonarCloud (külső SaaS, regisztrációval)
3. **Trivy + cargo-deny + CodeQL + Dependabot** (a GitHub-natív SARIF-feltöltéssel)

## Döntés

**3. lehetőség**, rétegenként:

| Réteg | Eszköz | Kapu |
| --- | --- | --- |
| Rust-függőségek | cargo-deny (RustSec advisories, bans, sources) | hiba esetén piros |
| Függőségek, titkok, IaC | Trivy `fs` (vuln, secret, misconfig) | HIGH/CRITICAL esetén piros |
| Konténerimage | Trivy `image` a GHCR-be pusholt image-re | HIGH/CRITICAL esetén piros |
| Saját kód (SAST) | CodeQL `security-extended` (Rust, Actions) | riasztás a Security fülön |
| Frissítések | Dependabot (cargo, actions, docker, compose) | PR |
| Titkok | GitHub secret scanning + push protection | push elutasítása |

- A vizsgálatok push és PR esetén, valamint **hetente ütemezve** is lefutnak.
- A Trivy action **commit SHA-ra rögzített** (supply-chain védelem); a Dependabot frissíti.
- Elfogadott kockázat esetén kivétel: `.trivyignore`, illetve `deny.toml` `[advisories.ignore]`, mindig indoklással és issue-hivatkozással.

## Következmények

- ✅ Minden találat egy helyen jelenik meg (Security → Code scanning, Dependabot).
- ✅ Új CVE esetén is van jelzés a heti futás miatt.
- ⚠️ Több CI-perc; a CodeQL Rust-elemzés lassabb, ezért PR-en és `main`-en csak a Rust-kód, az SQL vagy a függőségek változásakor fut, hetente viszont mindig.
- ⚠️ Javítás nélküli CVE-k (`ignore-unfixed`) csak riasztásként jelennek meg, nem blokkolnak.
