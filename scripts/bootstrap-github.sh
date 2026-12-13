#!/usr/bin/env bash
# Létrehozza a GitHub címkéket, mérföldköveket és a backlog issue-kat.
# Használat:  gh auth login && ./scripts/bootstrap-github.sh
# Többször is futtatható: a meglévő címkéket/mérföldköveket átugorja
# (az issue-kat viszont újra létrehozná – csak egyszer futtasd!).
set -euo pipefail

REPO="${REPO:-$(gh repo view --json nameWithOwner -q .nameWithOwner)}"
echo "Repo: $REPO"

label() { gh label create "$1" --color "$2" --description "$3" -R "$REPO" 2>/dev/null || true; }
label story        1d76db "Felhasználói történet"
label task         c5def5 "Technikai feladat"
label bug          d73a4a "Hiba"
label adr          5319e7 "Architekturális döntés"
label area:auth    fbca04 "Belépés, profil"
label area:booking 0e8a16 "Foglalás"
label area:notify  f9d0c4 "E-mail értesítés"
label area:admin   bfd4f2 "Admin felület"
label area:infra   000000 "Docker, CI, üzemeltetés"
label area:docs    0075ca "Dokumentáció"
label prio:must    b60205 "MoSCoW: Must"
label prio:should  d93f0b "MoSCoW: Should"
label prio:could   fef2c0 "MoSCoW: Could"

milestone() {
  gh api "repos/$REPO/milestones" -f title="$1" -f description="$2" >/dev/null 2>&1 || true
}
milestone "M0 – Tervezés"        "Követelmények, architektúra, ADR, prototípus"
milestone "M1 – Váz"             "Cargo projekt, Axum, docker compose, migrációk, CI"
milestone "M2 – Belépés"         "Keycloak, OIDC, eduID mock, Google, adatbekérő"
milestone "M3 – Foglalás"        "Grafikus és automatikus foglalás, lemondás"
milestone "M4 – Értesítés"       "Outbox, e-mailek, emlékeztető"
milestone "M5 – Admin, befejezés" "Admin, statisztika, E2E, éles telepítés"

issue() { # cím, címkék, mérföldkő, leírás
  gh issue create -R "$REPO" --title "$1" --label "$2" --milestone "$3" --body "$4" >/dev/null
  echo "  + $1"
}

echo "Issue-k létrehozása..."
issue "Követelmények dokumentálása"            "task,area:docs,prio:must"    "M0 – Tervezés" "docs/01-kovetelmenyek.md"
issue "Architektúra és modellek (C4, ER, szekvencia)" "task,area:docs,prio:must" "M0 – Tervezés" "docs/02-architektura.md"
issue "ADR-ek 0001–0010"                        "adr,area:docs,prio:must"     "M0 – Tervezés" "docs/adr/"
issue "Kattintható prototípus"                  "task,area:docs,prio:must"    "M0 – Tervezés" "docs/prototype/index.html"

issue "Cargo projekt + Axum váz + /healthz"      "task,area:infra,prio:must"   "M1 – Váz" "Moduláris struktúra az ADR-0002 szerint."
issue "Dockerfile (cargo-chef, distroless) + docker compose" "task,area:infra,prio:must" "M1 – Váz" "ADR-0009"
issue "Adatbázis-migrációk (EXCLUDE constraint-ek)" "task,area:booking,prio:must" "M1 – Váz" "docs/02-architektura.md 2.5"
issue "CI zöldre állítása (fmt, clippy, test)"    "task,area:infra,prio:must"   "M1 – Váz" "ADR-0010"

issue "[US-01] Belépés eduID-val"               "story,area:auth,prio:must"   "M2 – Belépés" "Keycloak SAML IdP + mock IdP fejlesztéshez (ADR-0006)."
issue "[US-02] Belépés Google-fiókkal"          "story,area:auth,prio:must"   "M2 – Belépés" "Keycloak Google IdP, kc_idp_hint."
issue "[US-03] Adatbekérő nem eduID-s belépésnél" "story,area:auth,prio:must" "M2 – Belépés" "ADR-0007, RequireCompleteProfile middleware."
issue "[US-04] Kijelentkezés"                   "story,area:auth,prio:must"   "M2 – Belépés" "RP-initiated logout."

issue "[US-10] Szabad helyek termenként"        "story,area:booking,prio:must"   "M3 – Foglalás" ""
issue "[US-11] Grafikus helyválasztás SVG-alaprajzon" "story,area:booking,prio:must" "M3 – Foglalás" "ADR-0005"
issue "[US-12] Automatikus helyválasztás igények alapján" "story,area:booking,prio:should" "M3 – Foglalás" "SeatAllocator, docs/02-architektura.md 2.3"
issue "[US-13] Foglalás lemondása"              "story,area:booking,prio:must"   "M3 – Foglalás" ""
issue "[US-14] Saját foglalások listája"        "story,area:booking,prio:must"   "M3 – Foglalás" ""
issue "[US-15/16] Ütközésmentes foglalás versenyhelyzetben" "story,area:booking,prio:must" "M3 – Foglalás" "Integrációs teszt párhuzamos kérésekkel."

issue "[US-20] Visszaigazoló e-mail"            "story,area:notify,prio:must"  "M4 – Értesítés" "ADR-0008"
issue "[US-21] Emlékeztető e-mail"              "story,area:notify,prio:must"  "M4 – Értesítés" ""
issue "[US-22] Lemondási értesítés"             "story,area:notify,prio:should" "M4 – Értesítés" ""
issue "[US-17] .ics csatolmány"                 "story,area:notify,prio:could" "M4 – Értesítés" ""

issue "[US-30] Termek kezelése"                 "story,area:admin,prio:must"   "M5 – Admin, befejezés" ""
issue "[US-31] Helyek elhelyezése az alaprajzon" "story,area:admin,prio:should" "M5 – Admin, befejezés" ""
issue "[US-32] Terem/hely ideiglenes lezárása"  "story,area:admin,prio:could"  "M5 – Admin, befejezés" ""
issue "[US-33] Foglalási szabályok beállítása"  "story,area:admin,prio:should" "M5 – Admin, befejezés" ""
issue "[US-34] Kihasználtsági statisztika"      "story,area:admin,prio:could"  "M5 – Admin, befejezés" ""
issue "Éles docker-compose.prod.yml + Caddy"    "task,area:infra,prio:should"  "M5 – Admin, befejezés" ""

echo "Kész."
