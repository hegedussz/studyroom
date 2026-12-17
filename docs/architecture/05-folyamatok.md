# Fő folyamatok

Szekvenciadiagramok; a résztvevők nevei a kód moduljai. Ahol egy művelet
tranzakcióban fut, a `BEGIN` és a `COMMIT` is szerepel.

## Belépés és adatbekérés

```mermaid
sequenceDiagram
    autonumber
    actor U as Felhasználó
    participant A as auth
    participant K as Keycloak
    participant I as eduID / Google
    participant D as PostgreSQL

    U->>A: GET /login?idp=eduid|google
    A->>K: OIDC-metaadatok és kulcsok lekérése
    A->>D: state, nonce, PKCE verifier a munkamenetbe
    A-->>U: 303 → Keycloak (kc_idp_hint)
    U->>K: authorize
    K-->>U: 302 → külső szolgáltató
    U->>I: hitelesítés
    I-->>K: SAML assertion / OIDC code
    K-->>U: 302 → /auth/callback?code&state
    U->>A: GET /auth/callback
    A->>D: a megkezdett belépés kivétele a munkamenetből (egyszer használható)
    alt hiányzó vagy hibás state, elutasított belépés
        A-->>U: 400, „A belépés megszakadt vagy lejárt”
    else rendben
        A->>K: token csere (code + verifier)
        K-->>A: id_token (sub, email, idp, display_name, neptun)
        A->>A: aláírás és nonce ellenőrzése
        A->>D: BEGIN
        opt az intézmény Neptun-kódot adott
            A->>D: a kód elvétele attól, aki csak önbevallással adta meg
        end
        A->>D: UPDATE users WHERE external_subject, ha nincs ilyen: INSERT
        alt az e-mail-cím vagy a hitelesített Neptun-kód már más fióké
            A->>D: ROLLBACK
            A-->>U: 409, az ütközés oka
        else siker
            A->>D: COMMIT
            A->>D: új munkamenet-azonosító, user_id mentése
            A-->>U: 303 → /book
        end
    end

    opt hiányos profil (nincs intézményi Neptun-kód)
        U->>A: GET /book
        A-->>U: 303 → /profile/complete (require_complete_profile)
        U->>A: POST /profile/complete (név, Neptun-kód, kar, emlékeztető, feltételek)
        alt hibás adat vagy foglalt Neptun-kód
            A-->>U: 422, hibák mezőnként
        else rendben
            A->>D: UPDATE users, profile_completed_at = now()
            A-->>U: 303 → /book
        end
    end
```

## Foglalás az alaprajzon

```mermaid
sequenceDiagram
    autonumber
    actor U as Felhasználó
    participant W as booking::routes
    participant B as booking::service
    participant P as BookingPolicy
    participant R as rooms
    participant N as notify
    participant D as PostgreSQL

    U->>W: GET /book?date&start&minutes&room
    W->>P: load, validate
    W->>R: availability(slot)
    R->>D: termek, nyitvatartás, foglalt és lezárt helyek
    W-->>U: alaprajz a szabad és foglalt helyekkel
    U->>W: GET /book?…&seat (hely kijelölése)
    W-->>U: összegzés, Foglalás gomb
    U->>W: POST /reservations
    W->>B: reserve(policy, user, seat, slot, now)
    B->>P: validate(slot, now) – BR-1..3, nem múltbeli
    B->>D: BEGIN, SELECT rooms … FOR SHARE (a hely terme)
    B->>R: availability_in(slot)
    R->>D: nyitvatartás, aktív termek és helyek, foglaltság
    B->>D: van-e lezárás a sávban?
    B->>D: SELECT users … FOR UPDATE
    B->>D: aktív foglalások száma
    B->>B: rules::check_request – nyitva (BR-5), nincs lezárva,<br/>szabad (BR-7), aktív foglalások száma (BR-4)
    B->>D: INSERT reservations – BR-7, BR-8
    alt valamelyik ellenőrzés vagy kényszer elutasítja
        B->>D: ROLLBACK
        B-->>W: BookingError
        W-->>U: 422 / 404 / 409, az ok és friss alaprajz
    else siker
        B->>N: reservation_created
        N->>D: INSERT email_jobs (visszaigazolás, emlékeztető)
        B->>D: COMMIT
        W-->>U: 303 → /reservations/{id}
    end
```

Állapotkódok: szabálysértés (BR-1..3) 422, ismeretlen hely 404, minden más
ütközés 409. Automatikus helyválasztásnál az út ugyanez, csak a helyet a
`suggest` ajánlja; ha közben elkelt, a friss oldal a következő legjobbat.

## Foglalás lemondása

```mermaid
sequenceDiagram
    autonumber
    actor U as Felhasználó
    participant W as booking::routes
    participant B as booking::service
    participant N as notify
    participant D as PostgreSQL

    U->>W: POST /reservations/{id}/cancel
    W->>B: cancel(user, id, now)
    B->>D: BEGIN
    B->>D: SELECT status, kezdés … FOR UPDATE (saját foglalás)
    alt nincs ilyen, vagy másé
        B-->>W: NotFound
        W-->>U: 404
    else rules::can_cancel: érvényes, és a kezdése > now
        B->>D: UPDATE reservations SET status = 'cancelled'
        B->>N: reservation_cancelled
        N->>D: DELETE email_jobs (még el nem küldött levelek)
        N->>D: INSERT email_jobs (lemondás)
        B->>D: COMMIT
        B-->>W: Done
        W-->>U: 303 → /reservations/{id}
        Note over D: a hely azonnal újra foglalható
    else már elkezdődött, vagy korábban lemondták
        B-->>W: TooLate
        W-->>U: 409, „Ez a foglalás már elkezdődött, vagy korábban lemondtad.”
    end
```

## Terem vagy hely lezárása

```mermaid
sequenceDiagram
    autonumber
    actor A as Adminisztrátor
    participant W as admin::closures
    participant C as booking::closure
    participant N as notify
    participant D as PostgreSQL

    A->>W: POST /admin/closures (terem vagy hely, időszak, indok)
    alt hibás űrlap
        W-->>A: 422, a hiba oka
    else rendben
        W->>C: close(target, period, reason, confirmed = 0, now)
        C->>D: BEGIN, SELECT rooms … FOR UPDATE
        C->>D: INSERT closures
        C->>D: UPDATE reservations SET status = 'cancelled'<br/>az érintett, még le nem járt foglalásokra
        alt az érintettek száma = confirmed
            C->>N: reservations_closed
            N->>D: DELETE a függő, INSERT a lezárásról szóló levelek
            C->>D: COMMIT
            W-->>A: 303 → /admin/closures
        else eltér
            C->>D: ROLLBACK
            C-->>W: Unconfirmed(n)
            W-->>A: 409, „n foglalás törlődik”, megerősítés kérése
            A->>W: POST ugyanaz, confirm = n
            Note over A,D: A folyamat elölről indul confirmed = n értékkel. Ha közben<br/>változott az érintettek száma, újra megerősítést kér.
        end
    end
```

A `rooms` sorának zárolása miatt az egyszerre érkező foglalás vagy előbb
elkészül, és a lezárás törli, vagy már látja a lezárást, és elutasítást kap.

## Alaprajz mentése

```mermaid
sequenceDiagram
    autonumber
    actor A as Adminisztrátor
    participant J as plan-editor.js
    participant W as admin::plan
    participant E as rooms::edit
    participant D as PostgreSQL

    A->>W: GET /admin/rooms/{id}/plan
    W->>E: plan(id)
    E->>D: alaprajz és helyek
    W-->>J: rajz, helyek, version (a látott állapot ujjlenyomata)
    A->>J: rajzolás, helyek mozgatása
    J->>W: POST /admin/rooms/{id}/plan (version, plan, seats)
    W->>W: plan::sanitize, a helyek ellenőrzése
    W->>E: save_plan(id, version, svg, seats)
    E->>E: layout::check_seats: rajzon belül, egyedi címke, nincs átfedés
    E->>D: BEGIN, SELECT rooms … FOR UPDATE
    E->>D: jelenlegi alaprajz és helyek
    alt version eltér: közben más módosította
        E->>D: ROLLBACK
        E-->>W: Changed
        W-->>J: 409, a beküldött rajz a szerkesztőben marad
    else törölt helyre már volt foglalás
        E->>D: ROLLBACK
        E-->>W: HasReservations
        W-->>J: 422, „Állítsd inaktívra!”
    else rendben
        E->>D: helyek törlése, módosítása, felvétele, alaprajz mentése
        E->>D: COMMIT
        W-->>J: 303 → …/plan?saved=1
    end
```

A hibás rajz vagy hely (`sanitize`, `check_seats`) szintén 422-es válasz, még
a tranzakció előtt.

## E-mail-küldés (transactional outbox)

```mermaid
sequenceDiagram
    autonumber
    participant W as notify::worker
    participant D as PostgreSQL
    participant M as notify::message
    participant S as SMTP

    loop 30 másodpercenként
        loop amíg van esedékes levél
            W->>D: BEGIN, SELECT email_jobs … LIMIT 1 FOR UPDATE SKIP LOCKED<br/>(el nem küldött, send_at <= now, attempts < 6)
            W->>D: attempts + 1, send_at = now + 2^attempts perc, COMMIT
            W->>D: a foglalás adatai
            alt okafogyott
                W->>D: DELETE email_jobs
            else küldendő
                W->>M: build (HTML, szöveg, visszaigazolásnál .ics)
                W->>S: küldés, legfeljebb 60 másodperc
                alt siker
                    W->>D: sent_at = now
                else hiba
                    W->>D: send_at = now + 2^attempts perc, last_error
                end
            end
        end
    end
```

- **Okafogyott:** visszaigazolás vagy emlékeztető már nem érvényes foglalásról,
  illetve emlékeztető a kezdés után.
- A levél lefoglalása rövid, külön tranzakció; küldés közben nincs zár, így a
  lemondás és a lezárás nem vár az SMTP-szerverre. Több példány azért nem küldi el
  ugyanazt, mert a lefoglalt levél csak a küldési időkorlát után lesz újra esedékes.
- Ha az alkalmazás küldés közben leáll, a levél később újra sorra kerül; ilyenkor
  ritkán kétszer is megérkezhet.
- Egy hiba nem érinti a többi levelet. Hat sikertelen kísérlet után a levél a
  táblában marad a hiba okával.
