# ADR-0007: Profilkiegészítés (adatbekérő) nem eduID-s belépésnél

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

eduID-s belépésnél az IdP megadja a nevet, az e-mail-címet és a
Neptun-kódot (`cn`) is. Google-belépésnél csak a név és az
e-mail ismert; a hallgatói azonosító (Neptun-kód) és a kar hiányzik. Ezek
nélkül nem tudjuk, hogy hallgatóról van-e szó, és a statisztika sem
készíthető el.

## Megfontolt lehetőségek

1. Adatbekérés a Keycloak *First Broker Login* / *Required Actions* folyamatában
2. **Adatbekérés az alkalmazásban (`/profile/complete`) + middleware-guard**
3. Google-belépés tiltása

## Döntés

**Adatbekérés az alkalmazásban.**

- A `users.profile_completed_at` mező `NULL`, amíg a kötelező adatok hiányoznak.
- A `RequireCompleteProfile` middleware minden foglalási útvonalon a `/profile/complete` oldalra irányít.
- eduID-nél az IdP-től kapott adatokkal előtöltünk; ha minden megvan, a profil automatikusan kész.
- Mezők: teljes név (kötelező), Neptun-kód (`^[A-Z0-9]{6}$`, egyedi), kar (lista, nem kötelező), emlékeztető-beállítás, ÁSZF/adatkezelés elfogadása.
- Az intézménytől kapott név és Neptun-kód nem szerkeszthető. A `users.neptun_verified` jelzi, hogy a kód hiteles vagy önbevallás; ütközéskor a hiteles az erősebb.
- A validáció szerveroldali, külön crate nélkül (néhány egyszerű szabály); a hibák mezőnként jelennek meg, JavaScript nélkül is.
- A kész profil (kar, emlékeztető) később a `/profile` oldalon módosítható.

## Következmények

- ✅ Az űrlap az alkalmazás saját arculatát és nyelvét használja; sablonból könnyen tesztelhető.
- ✅ A szabály (BR-6) egy helyen, middleware-ben érvényesül.
- ⚠️ A Google-lal belépők által megadott Neptun-kód nem ellenőrzött (önbevallás); a kockázatot az admin felület (felhasználó tiltása) kezeli.
