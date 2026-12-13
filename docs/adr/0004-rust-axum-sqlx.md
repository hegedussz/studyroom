# ADR-0004: Rust + Axum + sqlx a backendhez

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A rendszer nyelve adott (Rust). Ki kell választani a webkeretrendszert és
az adatbázis-elérési réteget.

## Megfontolt lehetőségek

Webkeret: **Axum**, Actix Web, Rocket
DB-réteg: **sqlx**, Diesel, SeaORM

## Döntés

- **Axum 0.8**: a `tokio`/`tower` ökoszisztéma része, a middleware-ek
  (`tower-http`, `tower-sessions`, `tower-governor`) közvetlenül
  használhatók, makrómentes és ergonomikus routing, aktív fejlesztés.
- **sqlx**: aszinkron, nyers SQL fordítási idejű ellenőrzéssel; a
  PostgreSQL-specifikus elemek (`tstzrange`, `EXCLUDE`, `SKIP LOCKED`)
  ORM-absztrakció nélkül, közvetlenül írhatók; beépített migrációkezelés és
  `#[sqlx::test]`.

Kiegészítő crate-ek: `askama` (sablonok), `openidconnect` (OIDC),
`lettre` (SMTP), `time`, `uuid`, `serde`, `validator`, `thiserror`,
`anyhow`, `tracing`.

## Következmények

- ✅ Típusbiztos lekérdezések; a hibák nagy része már fordításkor kiderül.
- ✅ Kis, statikusan linkelt bináris → kis konténerimage.
- ⚠️ A Diesellel ellentétben nincs lekérdezésépítő; a dinamikus szűrésekhez `QueryBuilder` kell.
- ⚠️ A Rust fordítási ideje hosszú → a CI-ban `Swatinem/rust-cache` szükséges.
