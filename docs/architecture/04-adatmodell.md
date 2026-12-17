# Adatmodell

A séma forrása a `migrations/` mappa; ez a leírás azt követi.

## ER-diagram

```mermaid
erDiagram
    users |o--o{ reservations : "foglal"
    seats ||--o{ reservations : "lefoglalt"
    rooms ||--o{ seats : "tartalmaz"
    rooms ||--o{ opening_hours : "nyitva"
    rooms ||--o{ closures : "lezárás"
    seats |o--o{ closures : "lezárt hely"
    users ||--o{ email_jobs : "címzett"
    reservations |o--o{ email_jobs : "értesítés"

    users {
        uuid id PK
        text email UK "kis- és nagybetűtől függetlenül"
        text full_name
        text provider "eduid, google; UK a subjecttel"
        text external_subject "UK a providerrel"
        text neptun_code UK "nullable"
        boolean neptun_verified "az intézménytől jött"
        text faculty "nullable"
        text role "student, admin"
        integer reminder_minutes "alap: 60, 0 = ki"
        timestamptz profile_completed_at "nullable"
        timestamptz created_at
    }
    rooms {
        uuid id PK
        text name
        text building
        smallint floor
        text floor_plan_svg
        boolean active
        boolean wifi
    }
    opening_hours {
        uuid room_id PK,FK
        smallint weekday PK "1 = hétfő … 7"
        time opens
        time closes
    }
    seats {
        uuid id PK
        uuid room_id FK "UK a címkével"
        text label
        real x
        real y
        text_array features
        boolean active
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
        text status "confirmed, cancelled, completed"
        timestamptz created_at
        timestamptz cancelled_at "nullable"
    }
    email_jobs {
        uuid id PK
        uuid user_id FK
        uuid reservation_id FK "nullable"
        text kind "confirmation, reminder, cancellation, closure"
        timestamptz send_at
        timestamptz sent_at "nullable"
        integer attempts
        text last_error "nullable"
        text note "nullable, a lezárás indoka"
    }
    booking_policy {
        boolean id PK "mindig true: egyetlen sor"
        integer max_minutes "alap: 240"
        integer max_days_ahead "alap: 7"
        integer max_active "alap: 3"
    }
    sessions {
        text id PK
        bytea data
        timestamptz expiry_date
    }
```

A `booking_policy` és a `sessions` önálló tábla. A munkamenet a felhasználó
azonosítóját a bináris `data` mezőben tárolja, ezért nincs rá idegen kulcs.

## Kapcsolatok

| Kapcsolat | Számosság | Idegen kulcs | Törléskor |
| --- | --- | --- | --- |
| `users` – `reservations` | 0..1 – 0..n | `reservations_user_id_fkey` | `SET NULL`: a foglalás név nélkül marad meg |
| `seats` – `reservations` | 1 – 0..n | `reservations_seat_id_fkey` | `RESTRICT`: lefoglalt hely nem törölhető, csak inaktiválható |
| `rooms` – `seats` | 1 – 0..n | `seats_room_id_fkey` | `CASCADE` |
| `rooms` – `opening_hours` | 1 – 0..7 | `opening_hours_room_id_fkey` | `CASCADE` |
| `rooms` – `closures` | 1 – 0..n | `closures_room_id_fkey` | `CASCADE` |
| `seats` – `closures` | 0..1 – 0..n | `closures_seat_id_room_id_fkey` (`seat_id`, `room_id`) | `CASCADE` |
| `users` – `email_jobs` | 1 – 0..n | `email_jobs_user_id_fkey` | `CASCADE` |
| `reservations` – `email_jobs` | 0..1 – 0..n | `email_jobs_reservation_id_fkey` | `CASCADE` |

Termet a felület nem töröl, csak inaktivál. Ha egy helyére már volt foglalás, a
terem az adatbázisban sem törölhető, mert a `RESTRICT` a `CASCADE` törlést is
megállítja.

## Kényszerek

| Tábla | Kényszer | Típus | Mit biztosít | Szabály |
| --- | --- | --- | --- | --- |
| `users` | `users_pkey` | PK | `id` | – |
| | `users_provider_external_subject_key` | UNIQUE | egy külső azonosítóhoz egy fiók | US-01, US-02 |
| | `users_email_key` | UNIQUE index | `lower(email)` egyedi | US-01, US-02 |
| | `users_neptun_code_key` | UNIQUE | egy Neptun-kód egy fiókhoz tartozik | US-03 |
| | `users_neptun_code_check` | CHECK | 6 karakter, `A–Z` és `0–9` | US-03 |
| | `users_neptun_verified_valid` | CHECK | hitelesített jelzés csak Neptun-kóddal | US-01 |
| | `users_provider_check` | CHECK | `eduid`, `google` | US-01, US-02 |
| | `users_role_check` | CHECK | `student`, `admin` | NFR-3 |
| | `users_reminder_minutes_check` | CHECK | nem negatív | US-21 |
| `rooms` | `rooms_pkey` | PK | `id` | – |
| `opening_hours` | `opening_hours_pkey` | PK | naponta egy sáv (`room_id`, `weekday`) | BR-5 |
| | `opening_hours_weekday_check` | CHECK | 1–7 | BR-5 |
| | `opening_hours_check` | CHECK | `opens < closes` | BR-5 |
| `seats` | `seats_pkey` | PK | `id` | – |
| | `seats_room_id_label_key` | UNIQUE | a címke a termen belül egyedi | US-31 |
| | `seats_id_room_id_key` | UNIQUE | a `closures` összetett idegen kulcsának célja | US-32 |
| | `seats_features_check` | CHECK | csak ismert jellemző | US-12, US-31 |
| `closures` | `closures_pkey` | PK | `id` | – |
| | `closures_seat_id_room_id_fkey` | FK | a lezárt hely a megadott teremé | US-32 |
| | `closures_period_valid` | CHECK | nem üres, véges végű `[kezdés, vég)` | US-32 |
| `reservations` | `reservations_pkey` | PK | `id` | – |
| | `no_seat_overlap` | EXCLUDE | egy helyre nincs két átfedő érvényes foglalás | **BR-7**, US-15, NFR-2 |
| | `no_user_overlap` | EXCLUDE | egy felhasználónak nincs két átfedő érvényes foglalása | **BR-8**, US-16 |
| | `reservations_status_check` | CHECK | `confirmed`, `cancelled`, `completed` | US-13, US-14 |
| | `reservations_period_valid` | CHECK | nem üres, véges végű `[kezdés, vég)` | BR-7, BR-8 |
| | `reservations_cancelled_at_valid` | CHECK | lemondási idő pontosan a lemondottaknál van | US-13 |
| | `reservations_confirmed_has_user` | CHECK | gazdátlan foglalás nem tarthat helyet | NFR-4 |
| `email_jobs` | `email_jobs_pkey` | PK | `id` | – |
| | `email_jobs_kind_check` | CHECK | `confirmation`, `reminder`, `cancellation`, `closure` | US-20..22, US-32 |
| | `email_jobs_attempts_check` | CHECK | nem negatív | NFR-7 |
| `booking_policy` | `booking_policy_pkey`, `booking_policy_id_check` | PK, CHECK | legfeljebb egy sor | US-33 |
| | `booking_policy_max_minutes_check` | CHECK | 30–720, 30-cal osztható | BR-1, BR-2 |
| | `booking_policy_max_days_ahead_check` | CHECK | 1–90 | BR-3 |
| | `booking_policy_max_active_check` | CHECK | 1–50 | BR-4 |
| `sessions` | `sessions_pkey` | PK | `id` | US-04 |

Az idegen kulcsok a [Kapcsolatok](#kapcsolatok) táblázatban vannak. A
`booking_policy` kényszerei csak a beállítható értékeket korlátozzák; azt, hogy
egy foglalás megfelel-e nekik, az alkalmazás ellenőrzi.

## Melyik üzleti szabályt mi biztosítja

| Szabály | Alkalmazás | Adatbázis | Teszt |
| --- | --- | --- | --- |
| BR-1 – 30 perces rács | `BookingPolicy::validate` | – | `policy`: `valid_slots`, `each_rule_is_enforced` |
| BR-2 – leghosszabb foglalás | `BookingPolicy::validate` | – | `policy`: `valid_slots`, `each_rule_is_enforced` |
| BR-3 – előre foglalhatóság | `BookingPolicy::validate` | – | `policy`: `valid_slots`, `each_rule_is_enforced` |
| BR-4 – aktív foglalások száma | `rules::check_request`; a felhasználó sorának zárolása miatt párhuzamos kéréssel sem léphető túl | – | `rules`: `active_reservations_are_limited`; `tests/booking.rs`: `active_limit_holds_for_parallel_requests` |
| BR-5 – nyitvatartás | `Room::is_open`, `rules::check_request` | – | `rooms`: `slot_must_be_within_opening_hours` |
| BR-6 – kitöltött profil | `require_complete_profile` (útvonal szintjén) | – | `tests/profile.rs`: `google_user_must_complete_the_profile_before_booking` |
| BR-7 – egy hely, egy foglalás | `rules::check_request` a barátságos üzenethez | `no_seat_overlap` | `tests/booking.rs`: `one_winner_among_parallel_requests_for_a_seat`; `tests/schema.rs`: `seat_cannot_be_double_booked` |
| BR-8 – egy felhasználó, egy foglalás | a hiba lefordítása üzenetté | `no_user_overlap` | `tests/booking.rs`: `user_cannot_be_in_two_places`; `tests/schema.rs`: `user_cannot_hold_two_seats_at_once` |

A `policy`, a `rules` (`src/booking/`) és a `rooms` (`src/rooms/mod.rs`) tesztjei
adatbázis nélküli egységtesztek. Ugyanígy tesztelt a lemondhatóság
(`rules::can_cancel`, US-13) és a helyek elhelyezése (`rooms::layout`, US-31).

Csak az alkalmazás ellenőrzi tehát a BR-1..6 szabályokat, valamint a lezárást
(US-32) és a kezdés előtti lemondást (US-13).

## Kettős foglalás kizárása (BR-7, BR-8, NFR-2)

```sql
CONSTRAINT no_seat_overlap
    EXCLUDE USING gist (seat_id WITH =, period WITH &&) WHERE (status = 'confirmed'),
CONSTRAINT no_user_overlap
    EXCLUDE USING gist (user_id WITH =, period WITH &&) WHERE (status = 'confirmed')
```

Az `uuid` egyenlőséghez a GiST-indexben a `btree_gist` bővítmény kell. Ez a
[PostgreSQL választásának](../adr/0003-postgresql-adatbazis.md) egyik fő oka: a
versenyhelyzetet az adatbázis atomikusan dönti el. A kényszer megsértését a
`BookingError` a kényszer neve alapján fordítja le (`SeatTaken`, `UserOverlap`).

Az időintervallumok félig nyitottak, így az egymást követő foglalások nem
ütköznek.

## Indexek

| Index | Mire |
| --- | --- |
| `closures_room_period_idx` (GiST) | egy terem lezárásai egy sávban |
| `reservations_user_idx` | saját foglalások |
| `email_jobs_pending_idx` (részleges) | esedékes, el nem küldött levelek |
| `email_jobs_user_idx`, `email_jobs_reservation_idx` | egy felhasználó, illetve foglalás levelei |
| `sessions_expiry_date_idx` | lejárt munkamenetek törlése |

A kulcsok és az `EXCLUDE` kényszerek saját indexet kapnak.
