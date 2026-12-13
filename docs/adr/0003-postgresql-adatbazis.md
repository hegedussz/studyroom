# ADR-0003: PostgreSQL adatbázis (SQLite helyett)

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A tervben szerepelt a PostgreSQL és az SQLite is. A legfontosabb üzleti
invariáns: **ugyanarra a helyre nem lehet átfedő foglalás**, és egy
felhasználónak sem lehet egyszerre két helye – egyszerre érkező kérések
esetén sem (NFR-2).

## Döntési szempontok

- Az átfedés kizárásának garantálása versenyhelyzetben
- Párhuzamos írások (vizsgaidőszaki csúcs)
- Időintervallum-típusok és indexelés
- Konténeres üzemeltetés, mentés
- Tesztelhetőség a CI-ban

## Megfontolt lehetőségek

1. **SQLite** (fájl, WAL-mód)
2. **PostgreSQL 16**

## Döntés

**PostgreSQL 16**, mert:

- natív `tstzrange` típust és **`EXCLUDE USING gist`** kényszert kínál
  (`btree_gist`): az átfedő foglalást maga az adatbázis utasítja el,
  alkalmazásszintű zárolás nélkül;
- MVCC-vel jól kezeli a párhuzamos írást (az SQLite-ban egyszerre csak egy író lehet);
- `FOR UPDATE SKIP LOCKED` → biztonságos outbox-feldolgozás több workerrel is;
- a Keycloak is tudja használni, így egy DB-szerver elég;
- a `sqlx` fordítási időben ellenőrzi a lekérdezéseket.

## Következmények

- ✅ Az NFR-2 deklaratívan, adatbázisszinten teljesül.
- ✅ A CI-ban `services: postgres` konténerrel valódi integrációs tesztek futnak.
- ⚠️ Még egy futó konténer (lokálisan is); ezt a docker compose elfedi.
- ⚠️ A `sqlx` offline módhoz commitolni kell a `.sqlx/` mappát (`cargo sqlx prepare`).

## Lehetőségek összevetése

| Szempont | SQLite | PostgreSQL |
|----------|--------|------------|
| Átfedés-kizárás | Triggerrel, sorosítva | `EXCLUDE` constraint ✅ |
| Párhuzamos írás | 1 író | MVCC ✅ |
| Intervallumtípus | nincs | `tstzrange` ✅ |
| Üzemeltetés | fájl ✅ | külön konténer |
| Keycloak-támogatás | nem éles használatra | ✅ |
