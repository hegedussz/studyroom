# ADR-0001: Az architekturális döntések rögzítése ADR-ekkel

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A projekt féléves; a döntések okai később (dokumentáció, védés, új
csapattag) könnyen elfelejtődnek. A tárgy követelménye is, hogy a
döntéseket dokumentáljuk.

## Megfontolt lehetőségek

1. Wiki-oldal a döntésekről
2. ADR-ek a repóban (Markdown, MADR)
3. Nincs formális rögzítés

## Döntés

**ADR-ek a repóban, MADR-formátumban** (`docs/adr/`). Minden ADR-hez issue
tartozik `adr` címkével, és a vita PR-ben zajlik.

## Következmények

- ✅ A döntések együtt verziózódnak a kóddal, és PR-ben véleményezhetők.
- ✅ A GitHub issue-k és az ADR-ek kereszthivatkozással összeköthetők.
- ⚠️ Fegyelmet igényel: minden jelentős döntésnél ADR-t kell írni.
