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

- Az alaprajz a szerveren generált `<svg>`: minden szabad hely egy `<a>`
  hivatkozás, a foglalt hely nem az; a színt a foglaltság határozza meg (CSS-osztály).
- A foglalási oldal teljes állapota (időpont, terem, hely, igények) az URL-ben
  van (`GET /book?…`), így JavaScript nélkül is működik. A HTMX (`hx-boost`)
  a szűrőnél és a teremlistánál a teljes újratöltést spórolja meg.
- Ütközéskor (409) a szerver a friss alaprajzot küldi vissza.

## Következmények

- ✅ Nincs külön frontend-build és API-verziózás; az üzleti logika egy helyen van.
- ✅ A sablonok fordítási időben ellenőrzöttek (Askama).
- ✅ Az SVG elemei billentyűzettel és képernyőolvasóval is elérhetők.
- ⚠️ Gazdag kliensoldali állapotot (pl. drag-and-drop alaprajz-szerkesztő) nehezebb így megvalósítani; az admin alaprajz-szerkesztő ezért saját, függőség nélküli JS (`static/js/plan-editor.js`). Az állapotát sima űrlap küldi be, és a szerver ellenőrzi.
