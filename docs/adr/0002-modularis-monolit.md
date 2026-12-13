# ADR-0002: Moduláris monolit architektúra

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A rendszer funkciói (belépés, foglalás, értesítés, admin) jól elkülönülnek.
Kérdés, hogy külön szolgáltatásként (mikroszolgáltatások) vagy egyetlen
telepíthető egységként valósuljanak-e meg.

## Döntési szempontok

- Kis csapat, egy félév
- Konzisztencia: a foglalás és az értesítési feladat egy tranzakcióban jöjjön létre
- Egyszerű üzemeltetés konténerben
- Később szétbonthatónak kell maradnia

## Megfontolt lehetőségek

1. Mikroszolgáltatások (auth-, booking-, notification-service + üzenetsor)
2. Moduláris monolit, egy processz, belső modulhatárokkal
3. Strukturálatlan monolit

## Döntés

**Moduláris monolit.** Egy Rust bináris; a modulok (`auth`, `booking`,
`rooms`, `notify`, `admin`, `web`) csak a publikus interfészeiken át
hivatkoznak egymásra. A háttérfeladatok (outbox worker, ütemező) ugyanabban a
processzben, külön `tokio` taskként futnak.

## Következmények

- ✅ Egy telepíthető egység, egy adatbázis, egyszerű ACID-tranzakciók.
- ✅ Nincs szükség üzenetsorra és elosztott tranzakcióra.
- ✅ A `notify` modul az outboxon keresztül lazán csatolt, így később könnyen kiemelhető.
- ⚠️ Vízszintes skálázásnál (több app-példány) a worker párhuzamos futását `FOR UPDATE SKIP LOCKED` kezeli; ezt figyelembe kell venni.
