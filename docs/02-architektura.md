# 2. Architektúra és modellezés

Az architektúrát a [C4-modell](https://c4model.com/) szintjei szerint írjuk le
(rendszerkörnyezet → konténer → komponens), majd a domainmodell, az
adatbázisséma, a fő folyamatok szekvenciadiagramjai, a foglalás
állapotgépe és a telepítési nézet következik. A diagramok Mermaid nyelven
készültek, a GitHub közvetlenül megjeleníti őket.

Architekturális stílus: **moduláris monolit** ([ADR-0002](adr/0002-modularis-monolit.md)).

---

## 2.1 Rendszerkörnyezet (C4 – 1. szint)

```mermaid
flowchart TB
    student["👤 Hallgató<br/><i>[Person]</i><br/>Helyet foglal, lemond"]
    admin["👤 Adminisztrátor<br/><i>[Person]</i><br/>Termeket és szabályokat kezel"]

    system["<b>StudyRoom</b><br/><i>[Software System]</i><br/>Tanulószoba-helyfoglaló rendszer"]

    eduid["eduID.hu föderáció<br/><i>[External System]</i><br/>Intézményi SAML IdP-k"]
    google["Google Identity<br/><i>[External System]</i><br/>OIDC"]
    smtp["SMTP szolgáltató<br/><i>[External System]</i><br/>E-mail kézbesítés"]

    student -- "Foglal, böngészik (HTTPS)" --> system
    admin -- "Adminisztrál (HTTPS)" --> system
    system -- "Azonosítás (SAML 2.0)" --> eduid
    system -- "Azonosítás (OIDC)" --> google
    system -- "E-mailt küld (SMTP/TLS)" --> smtp
    smtp -. "Visszaigazolás, emlékeztető" .-> student

    classDef person fill:#08427b,color:#fff,stroke:#052e56
    classDef sys fill:#1168bd,color:#fff,stroke:#0b4884
    classDef ext fill:#999,color:#fff,stroke:#6b6b6b
    class student,admin person
    class system sys
    class eduid,google,smtp ext
```

## 2.2 Konténerek (C4 – 2. szint)

```mermaid
flowchart TB
    user["👤 Hallgató / Admin"]

    subgraph boundary["StudyRoom (docker compose)"]
        proxy["<b>Reverse proxy</b><br/><i>[Caddy]</i><br/>TLS-lezárás, biztonsági fejlécek"]
        app["<b>Webalkalmazás</b><br/><i>[Rust, Axum, Askama, HTMX]</i><br/>UI, foglalási logika, REST/HTML végpontok,<br/>háttérfolyamat (e-mail outbox, ütemező)"]
        kc["<b>Identity broker</b><br/><i>[Keycloak]</i><br/>eduID SAML + Google OIDC → egységes OIDC"]
        db[("<b>Adatbázis</b><br/><i>[PostgreSQL 16]</i><br/>Felhasználók, termek, helyek,<br/>foglalások, e-mail outbox")]
        kcdb[("<b>Keycloak DB</b><br/><i>[PostgreSQL – külön séma]</i>")]
    end

    eduid["eduID IdP"]
    google["Google"]
    smtp["SMTP<br/>(dev: Mailpit)"]

    user -- "HTTPS" --> proxy
    proxy -- "HTTP :8080" --> app
    proxy -- "HTTP :8080 /kc" --> kc
    app -- "OIDC code flow + PKCE" --> kc
    app -- "SQL (sqlx, TLS)" --> db
    kc --> kcdb
    kc -- "SAML 2.0" --> eduid
    kc -- "OIDC" --> google
    app -- "SMTP (lettre)" --> smtp

    classDef c fill:#438dd5,color:#fff,stroke:#2e6295
    classDef d fill:#438dd5,color:#fff,stroke:#2e6295
    classDef ext fill:#999,color:#fff
    class proxy,app,kc c
    class db,kcdb d
    class eduid,google,smtp ext
```

| Konténer | Image | Felelősség |
| --- | --- | --- |
| `proxy` | `caddy:2` | HTTPS, automatikus tanúsítvány, `/kc/*` → Keycloak (csak a belépés útvonalai), minden más → app |
| `app` | saját (`ghcr.io/<user>/studyroom`) | Teljes üzleti logika és UI; a háttérfolyamatok ugyanebben a processzben futnak (tokio task) |
| `keycloak` | `quay.io/keycloak/keycloak:26` | Identity broker; a realm konfigurációja verziókövetve: `deploy/keycloak/realm.json` |
| `db` | `postgres:16-alpine` | Perzisztencia; két adatbázis: `studyroom`, `keycloak` |
| `mailpit` | `axllent/mailpit` | **Csak fejlesztéshez:** SMTP-csapda webes felülettel |

## 2.3 Komponensek – Webalkalmazás (C4 – 3. szint)

```mermaid
flowchart TB
    subgraph web["web (Axum réteg)"]
        routes["Router + handlerek"]
        mw["Middleware<br/>session, CSRF, auth guard,<br/>profile-complete guard, tracing"]
        tpl["Askama sablonok<br/>+ HTMX partialok"]
    end

    subgraph auth["auth modul"]
        oidc["OidcClient<br/>(openidconnect crate)"]
        sess["SessionStore<br/>(tower-sessions, PG)"]
        prof["ProfileService<br/>adatbekérő / validáció"]
    end

    subgraph booking["booking modul"]
        bsvc["BookingService<br/>foglal, lemond, listáz"]
        policy["BookingPolicy<br/>üzleti szabályok BR-1..8"]
        alloc["SeatAllocator<br/>automatikus helyválasztás"]
    end

    subgraph rooms["rooms modul"]
        rsvc["RoomService<br/>termek, helyek, nyitvatartás"]
        avail["AvailabilityQuery<br/>szabad helyek időintervallumra"]
    end

    subgraph notify["notify modul"]
        outbox["Outbox<br/>e-mail feladatok sorba állítása"]
        worker["OutboxWorker<br/>(tokio task, 30 s)"]
        mailer["Mailer<br/>(lettre + sablonok + .ics)"]
    end

    repo["Repository réteg<br/>(sqlx, PgPool)"]
    db[("PostgreSQL")]

    routes --> mw --> routes
    routes --> tpl
    routes --> oidc & prof & bsvc & rsvc & avail
    oidc --> sess
    bsvc --> policy & alloc & outbox
    alloc --> avail
    worker --> outbox & mailer
    prof & bsvc & rsvc & avail & outbox & sess --> repo --> db
```

**Függőségi szabály:** a domainmodulok (`booking`, `rooms`, `notify`,
`auth::ProfileService`) nem függenek az Axumtól; a `web` réteg hívja őket.
Így a domainlogika HTTP nélkül, egységtesztekkel tesztelhető.

### Automatikus helyválasztás (SeatAllocator)

Bemenet: időintervallum, opcionális terem, igények halmaza
(`quiet`, `power`, `usb`, `ethernet`, `window`).

1. `AvailabilityQuery` → az intervallumban szabad helyek (opcionálisan teremre szűrve).
2. Minden helyre pontszám: `score = 10 × teljesült_igények − 1 × hiányzó_igények + 0.1 × terem_szabad_aránya`
   (a szabad arány a terhelést teríti a termek között).
3. A legmagasabb pontszámú helyet felajánljuk (**nem foglaljuk le azonnal**);
   a felhasználó jóváhagyja → normál foglalási út.
4. Ha a foglaláskor időközben elkelt (constraint-hiba), a következő
   jelöltet ajánljuk fel.

## 2.4 Domainmodell

```mermaid
classDiagram
    direction LR
    class User {
        +Uuid id
        +String email
        +String full_name
        +AuthProvider provider
        +String external_subject
        +Option~String~ neptun_code
        +Option~String~ faculty
        +Role role
        +i32 reminder_minutes
        +Option~DateTime~ profile_completed_at
        +is_profile_complete() bool
    }
    class AuthProvider {
        <<enumeration>>
        EDUID
        GOOGLE
    }
    class Role {
        <<enumeration>>
        STUDENT
        ADMIN
    }
    class Room {
        +Uuid id
        +String name
        +String building
        +i16 floor
        +String floor_plan_svg
        +bool wifi
        +bool active
    }
    class OpeningHours {
        +Weekday weekday
        +Time opens
        +Time closes
    }
    class Seat {
        +Uuid id
        +String label
        +f32 x
        +f32 y
        +Set~SeatFeature~ features
        +bool active
    }
    class SeatFeature {
        <<enumeration>>
        QUIET
        POWER
        USB
        ETHERNET
        WINDOW
        MONITOR
        ACCESSIBLE
    }
    class Reservation {
        +Uuid id
        +TimeRange period
        +ReservationStatus status
        +DateTime created_at
        +Option~DateTime~ cancelled_at
        +cancel(now) Result
    }
    class ReservationStatus {
        <<enumeration>>
        CONFIRMED
        CANCELLED
        COMPLETED
    }
    class Closure {
        +TimeRange period
        +String reason
    }
    class EmailJob {
        +Uuid id
        +EmailKind kind
        +DateTime send_at
        +Option~DateTime~ sent_at
        +i32 attempts
        +Option~String~ last_error
    }
    class BookingPolicy {
        +Duration slot
        +Duration max_length
        +i32 max_days_ahead
        +i32 max_active
        +validate(req, user, now) Result
    }

    User "1" --> "*" Reservation : foglal
    Seat "1" --> "*" Reservation : foglalt
    Room "1" *-- "*" Seat
    Room "1" *-- "*" OpeningHours
    Room "1" --> "*" Closure
    Seat "0..1" --> "*" Closure
    Reservation "1" --> "*" EmailJob
    User --> AuthProvider
    User --> Role
    Seat --> SeatFeature
    Reservation --> ReservationStatus
```

## 2.5 Adatbázisséma (ER)

```mermaid
erDiagram
    users ||--o{ reservations : "foglal"
    rooms ||--|{ seats : "tartalmaz"
    rooms ||--o{ opening_hours : "nyitva"
    rooms ||--o{ closures : "lezárás"
    seats ||--o{ reservations : "foglalt"
    reservations ||--o{ email_jobs : "értesítés"
    users ||--o{ email_jobs : "címzett"

    users {
        uuid id PK
        text email "UK (lower(email))"
        text full_name
        text provider "eduid | google"
        text external_subject "UK(provider, external_subject)"
        text neptun_code "nullable, UK"
        bool neptun_verified "intézménytől jött"
        text faculty "nullable"
        text role "student | admin"
        int reminder_minutes "default 60, 0 = ki"
        timestamptz profile_completed_at "nullable"
        timestamptz created_at
    }
    rooms {
        uuid id PK
        text name
        text building
        smallint floor
        text floor_plan_svg
        bool wifi
        bool active
    }
    opening_hours {
        uuid room_id PK,FK
        smallint weekday PK "1..7"
        time opens
        time closes
    }
    seats {
        uuid id PK
        uuid room_id FK
        text label "UK(room_id, label)"
        real x
        real y
        text_arr features
        bool active
    }
    closures {
        uuid id PK
        uuid room_id FK
        uuid seat_id FK "nullable = egész terem"
        tstzrange period
        text reason
    }
    reservations {
        uuid id PK
        uuid user_id FK "nullable = anonimizált"
        uuid seat_id FK
        tstzrange period
        text status "confirmed | cancelled | completed"
        timestamptz created_at
        timestamptz cancelled_at
    }
    sessions {
        text id PK
        bytea data
        timestamptz expiry_date
    }
    email_jobs {
        uuid id PK
        uuid user_id FK
        uuid reservation_id FK "nullable"
        text kind "confirmation | reminder | cancellation | closure"
        timestamptz send_at
        timestamptz sent_at "nullable"
        int attempts
        text last_error
        text note "nullable, a lezárás indoka"
    }
    booking_policy {
        bool id PK "egyetlen sor"
        int max_minutes "default 240"
        int max_days_ahead "default 7"
        int max_active "default 3"
    }
```

### Kettős foglalás kizárása (BR-7, BR-8, NFR-2)

```sql
CREATE EXTENSION IF NOT EXISTS btree_gist;

ALTER TABLE reservations
  ADD CONSTRAINT no_seat_overlap
  EXCLUDE USING gist (seat_id WITH =, period WITH &&)
  WHERE (status = 'confirmed');

ALTER TABLE reservations
  ADD CONSTRAINT no_user_overlap
  EXCLUDE USING gist (user_id WITH =, period WITH &&)
  WHERE (status = 'confirmed');
```

Ez a [PostgreSQL választásának](adr/0003-postgresql-adatbazis.md) egyik fő oka:
a versenyhelyzetet az adatbázis atomikusan kezeli, nem az alkalmazás.
A `23P01` (exclusion_violation) hibakódot a `BookingService` domainhibára
(`SeatTaken` / `UserOverlap`) fordítja.

Az időintervallumok félig nyitottak (`[kezdés, vég)`), így az egymást követő
foglalások nem ütköznek. Fióktörléskor (NFR-4) a lezárt foglalások `user_id`
mezője `NULL` lesz; aktív foglalást előbb le kell mondani, ezt is kényszer
garantálja.

## 2.6 Fő folyamatok

### 2.6.1 Bejelentkezés és adatbekérés

```mermaid
sequenceDiagram
    autonumber
    actor U as Hallgató
    participant A as App (Axum)
    participant K as Keycloak
    participant I as eduID IdP / Google
    participant D as PostgreSQL

    U->>A: GET /login?idp=eduid|google
    A->>A: state, nonce, PKCE verifier → session
    A-->>U: 302 → Keycloak /auth?kc_idp_hint=...
    U->>K: authorize
    K-->>U: 302 → IdP
    U->>I: hitelesítés
    I-->>K: SAML assertion / OIDC code
    K-->>U: 302 → /auth/callback?code=...
    U->>A: GET /auth/callback
    A->>K: token csere (code + verifier)
    K-->>A: id_token (sub, email, name, idp, [neptun])
    A->>D: UPSERT users (provider, external_subject)
    alt profil hiányos (pl. Google)
        A-->>U: 302 → /profile/complete
        U->>A: POST /profile/complete (név, Neptun, kar, ÁSZF)
        A->>A: validáció
        A->>D: UPDATE users SET ..., profile_completed_at = now()
    end
    A-->>U: 302 → /book
```

### 2.6.2 Grafikus foglalás

```mermaid
sequenceDiagram
    autonumber
    actor U as Hallgató
    participant W as web (handler)
    participant B as BookingService
    participant P as BookingPolicy
    participant D as PostgreSQL

    U->>W: GET /book?date&start&minutes&room
    W->>D: szabad / foglalt helyek az intervallumban
    W-->>U: SVG-alaprajz (színezett helyek)
    U->>W: kattintás egy helyre (GET /book?…&seat), majd POST /reservations
    W->>B: reserve(user, seat, period)
    B->>P: validate(BR-1..6, BR-8 szám)
    P-->>B: OK
    B->>D: BEGIN; INSERT reservation; INSERT email_jobs (confirmation, reminder); COMMIT
    alt exclusion violation (23P01)
        D-->>B: hiba
        B-->>W: SeatTaken
        W-->>U: 409 + frissített alaprajz, „Ezt a helyet épp most foglalták le”
    else siker
        D-->>B: OK
        B-->>W: Reservation
        W-->>U: visszaigazoló oldal
    end
```

### 2.6.3 E-mail értesítés (transactional outbox)

```mermaid
sequenceDiagram
    autonumber
    participant Wk as OutboxWorker (30 s-onként)
    participant D as PostgreSQL
    participant M as Mailer (lettre)
    participant S as SMTP

    loop minden tick
        Wk->>D: SELECT ... FROM email_jobs WHERE sent_at IS NULL AND send_at <= now() FOR UPDATE SKIP LOCKED LIMIT 1
        loop minden feladat
            Wk->>D: foglalás állapota még confirmed? (emlékeztetőnél)
            Wk->>M: render(sablon, adatok, .ics)
            M->>S: SEND
            alt siker
                Wk->>D: UPDATE sent_at = now()
            else hiba
                Wk->>D: attempts += 1, send_at = now() + 2^attempts perc, last_error
            end
        end
    end
```

## 2.7 Foglalás állapotgépe

```mermaid
stateDiagram-v2
    [*] --> Confirmed : reserve() – sikeres
    Confirmed --> Cancelled : cancel() – kezdés előtt (hallgató)
    Confirmed --> Cancelled : terem/hely lezárása (admin)
    Confirmed --> Completed : ütemező – period vége után
    Cancelled --> [*]
    Completed --> [*]
```

## 2.8 Telepítési nézet

```mermaid
flowchart LR
    subgraph dev["Fejlesztői gép"]
        direction TB
        dc["docker compose<br/>(app, db, keycloak, mailpit)"]
    end

    subgraph gh["GitHub"]
        repo["Repository"]
        actions["GitHub Actions<br/>fmt · clippy · test · build"]
        ghcr["GHCR<br/>ghcr.io/&lt;user&gt;/studyroom:tag"]
    end

    subgraph prod["Szerver (VPS / egyetemi VM)"]
        direction TB
        caddy["caddy :443"]
        app2["app"]
        kc2["keycloak"]
        pg[("postgres<br/>volume: pgdata")]
        caddy --> app2 & kc2
        app2 --> pg
        kc2 --> pg
    end

    dev -- "git push / PR" --> repo --> actions -- "docker push (main, tag)" --> ghcr
    ghcr -- "image" --> prod
    actions -- "Deploy: jóváhagyás után Ansible SSH-n" --> prod
```

## 2.9 Keresztmetszeti szempontok

| Terület | Megoldás |
| --- | --- |
| Konfiguráció | 12-factor: környezeti változók (`DATABASE_URL`, `OIDC_ISSUER`, `OIDC_INTERNAL_URL`, `OIDC_CLIENT_ID/SECRET`, `SMTP_URL`, `BASE_URL`); `.env.example` a repóban |
| Hibakezelés | `thiserror` domainhibák → `IntoResponse` leképezés; felhasználóbarát hibaoldalak |
| Naplózás | `tracing` + `tracing-subscriber` (JSON), kérésenkénti request-id |
| Migrációk | `sqlx migrate`, induláskor automatikusan lefut |
| Időkezelés | `time` crate, DB-ben `timestamptz` (UTC), megjelenítés Europe/Budapest zónában |
| Biztonság | CSRF-védelem a `Sec-Fetch-Site`/`Origin` fejléc alapján (`tower-http`), szigorú CSP, `SameSite=Lax` süti, admin végpontok szerepkör-ellenőrzéssel, az alaprajz SVG-je mentéskor fehérlistával szűrve, rate limit a `/reservations` végponton (`tower-governor`) |
| Tesztelés | Egységtesztek (policy, allocator); integrációs tesztek valódi PostgreSQL-lel (`sqlx::test`, CI service container); az alaprajz-szerkesztő böngészős tesztje (Playwright); E2E füstteszt `docker compose` ellen |

## 2.10 HTTP végpontok (vázlat)

| Metódus | Útvonal | Leírás | Jogosultság |
| --- | --- | --- | --- |
| GET | `/` | Kezdőlap / bejelentkezés | nyilvános |
| GET | `/login?idp=` | OIDC flow indítása | nyilvános |
| GET | `/auth/callback` | OIDC visszahívás | nyilvános |
| POST | `/logout` | Kilépés | belépett |
| GET/POST | `/profile/complete` | Adatbekérő | belépett |
| GET/POST | `/profile` | Profil, emlékeztető beállítás, fióktörlés | belépett |
| GET | `/book` | Foglalás: szűrő, teremlista, alaprajz, automatikus javaslat (`auto=go`) | teljes profil |
| POST | `/reservations` | Foglalás létrehozása | teljes profil |
| GET | `/reservations` | Saját foglalások | teljes profil |
| GET | `/reservations/{id}` | Egy foglalás visszaigazoló oldala | tulajdonos |
| POST | `/reservations/{id}/cancel` | Lemondás | tulajdonos |
| GET | `/reservations/{id}/foglalas.ics` | Naptárfájl | tulajdonos |
| * | `/admin/**` | Termek, helyek, lezárások, szabályok, statisztika | admin |
| GET | `/healthz`, `/readyz` | Élő/kész állapot | nyilvános |
