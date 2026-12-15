# ADR-0008: E-mail értesítések transactional outbox mintával

- **Állapot:** Elfogadva
- **Dátum:** 2026-12-13

## Kontextus és probléma

Foglaláskor visszaigazoló, a kezdés előtt emlékeztető, lemondáskor
értesítő e-mail kell. Az SMTP lassú vagy átmenetileg elérhetetlen is lehet,
ez azonban nem akadályozhatja a foglalást (NFR-7), és e-mail sem veszhet el
(pl. újraindításkor).

## Megfontolt lehetőségek

1. Szinkron küldés a request handlerben
2. `tokio::spawn` „tűzd el és felejtsd el” küldés
3. Külső üzenetsor (RabbitMQ, Redis) + worker
4. **Transactional outbox tábla (`email_jobs`) + háttér-worker**

## Döntés

**Transactional outbox.**

- A foglalással **ugyanabban a tranzakcióban** jön létre a `confirmation`
  (`send_at = now()`) és a `reminder` (`send_at = kezdés − reminder_minutes`) feladat.
- Az `OutboxWorker` 30 másodpercenként `FOR UPDATE SKIP LOCKED`-del felvesz
  az esedékes feladatokat egyesével, külön tranzakcióban; elküldi őket
  (`lettre`, async SMTP), majd beállítja a `sent_at` mezőt. Hiba esetén exponenciális visszalépéssel újrapróbál, legfeljebb 6 alkalommal.
- Lemondáskor a függő levelek törlődnek; az emlékeztető-beállítás módosításakor a függő emlékeztetők újraütemeződnek.
- Emlékeztető küldése előtt ellenőrzi, hogy a foglalás még `confirmed` állapotú-e.
- Sablonok: Askama (HTML + szöveges alternatíva); a visszaigazoló levél `.ics` csatolmányt kap.
- Fejlesztés: **Mailpit** (`smtp://mailpit:1025`, webes felület: `:8025`).

## Következmények

- ✅ Legalább egyszeri (at-least-once) kézbesítés; újraindítást is túlél.
- ✅ Nincs extra infrastruktúra; az emlékeztető egyszerűen egy jövőbeli `send_at`.
- ⚠️ Ritkán duplikált levél előfordulhat (küldés után, de commit előtt összeomlás) – elfogadható.
- ⚠️ A pontosság ~30 mp – emlékeztetőnél elfogadható.
