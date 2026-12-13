# ADR-0005: Szerveroldali renderelés, HTMX és SVG-alaprajz

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

A grafikus helyfoglaláshoz interaktív alaprajz kell (kattintható helyek,
élő foglaltsági állapot). El kell dönteni, hogy külön SPA-frontend
(React/Vue, vagy Rust/WASM: Leptos, Yew) vagy szerveroldali renderelés
legyen-e.

## Döntési szempontok

- Egy nyelv, egy build, egy konténer
- Az interaktivitás mértéke: mérsékelt (szűrés, kattintás, részleges frissítés)
- Akadálymentesség, mobil
- Fejlesztési idő

## Megfontolt lehetőségek

1. React SPA + JSON API
2. Leptos / Yew (Rust → WASM)
3. **Askama SSR + HTMX + inline SVG**

## Döntés

**Askama SSR + HTMX + inline SVG.**

- Az alaprajz a szerveren generált `<svg>`: minden hely egy `<g role="button"
  tabindex="0">` elem `hx-post` attribútummal; a színt a foglaltság
  határozza meg (CSS-osztály).
- A szűrő változásakor a HTMX csak az alaprajz-partialt cseréli
  (`hx-get="/rooms/{id}/plan" hx-trigger="change"`).
- Ütközéskor (409) a szerver a friss alaprajzot küldi vissza.

## Következmények

- ✅ Nincs külön frontend-build és API-verziózás; az üzleti logika egy helyen van.
- ✅ A sablonok fordítási időben ellenőrzöttek (Askama).
- ✅ Az SVG elemei billentyűzettel és képernyőolvasóval is elérhetők.
- ⚠️ Gazdag kliensoldali állapotot (pl. drag-and-drop alaprajz-szerkesztő) nehezebb így megvalósítani; az admin hely-szerkesztőhöz kevés saját JS kell.
