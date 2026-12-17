# Domainmodell

Az attribútumok az adatbázissémát, a műveletek a Rust-kódot követik. A
felsorolások közül a `Provider` a kódban is `enum`; a többi szövegként
tárolódik, az értékkészletüket `CHECK` kényszer rögzíti
([adatmodell](04-adatmodell.md#kényszerek)).

```mermaid
classDiagram
    direction LR

    class User {
        +Uuid id
        +String email
        +String full_name
        +Provider provider
        +String external_subject
        +Option~String~ neptun_code
        +bool neptun_verified
        +Option~String~ faculty
        +Role role
        +i32 reminder_minutes
        +Option~DateTime~ profile_completed_at
        +DateTime created_at
        +is_eduid() bool
        +is_admin() bool
        +is_profile_complete() bool
    }
    class Room {
        +Uuid id
        +String name
        +String building
        +i16 floor
        +String floor_plan_svg
        +bool wifi
        +bool active
        -is_open(slot) bool
    }
    class OpeningHours {
        +i16 weekday
        +Time opens
        +Time closes
    }
    class Seat {
        +Uuid id
        +String label
        +f32 x
        +f32 y
        +Vec~Feature~ features
        +bool active
        +has(feature) bool
    }
    class Closure {
        +Uuid id
        +Period period
        +String reason
    }
    class Reservation {
        +Uuid id
        +Period period
        +Status status
        +DateTime created_at
        +Option~DateTime~ cancelled_at
        +can_cancel(now) bool
        +status_name(now) String
    }
    class EmailJob {
        +Uuid id
        +Kind kind
        +DateTime send_at
        +Option~DateTime~ sent_at
        +i32 attempts
        +Option~String~ last_error
        +Option~String~ note
    }
    class BookingPolicy {
        +i64 grid_minutes
        +i64 max_minutes
        +i64 max_days_ahead
        +i64 max_active
        +validate(slot, now) Result~Period~
        +default_slot(now) Slot
        +in_range() bool
    }
    class Slot {
        +Date date
        +Time start
        +i64 minutes
        +end() Option~Time~
        +period() Option~Period~
    }
    class Period {
        +DateTime start
        +DateTime end
    }
    class booking {
        <<module>>
        +reserve(policy, user, seat, slot, now) Result~Uuid~
        +cancel(user, reservation, now) Cancel
        +check_request(policy, request) Result
        +can_cancel(status, start, now) bool
        +suggest(rooms, wanted) Option~Suggestion~
        +close(target, period, reason, confirmed, now) Closed
    }

    class Provider {
        <<enumeration>>
        eduid
        google
    }
    class Role {
        <<enumeration>>
        student
        admin
    }
    class Feature {
        <<enumeration>>
        quiet
        power
        usb
        ethernet
        window
        monitor
        accessible
    }
    class Status {
        <<enumeration>>
        confirmed
        cancelled
        completed
    }
    class Kind {
        <<enumeration>>
        confirmation
        reminder
        cancellation
        closure
    }

    User "0..1" --> "0..*" Reservation : foglal
    Seat "1" --> "0..*" Reservation : lefoglalt
    Room "1" *-- "0..*" Seat
    Room "1" *-- "0..7" OpeningHours
    Room "1" *-- "0..*" Closure
    Seat "0..1" --> "0..*" Closure : lezárt
    User "1" --> "0..*" EmailJob : címzett
    Reservation "0..1" --> "0..*" EmailJob : értesítés

    User --> Provider
    User --> Role
    Seat --> Feature
    Reservation --> Status
    EmailJob --> Kind
    Slot ..> Period : UTC-re váltva
    BookingPolicy ..> Slot : ellenőrzi
    booking ..> BookingPolicy
    booking ..> Reservation : létrehozza, lemondja
    booking ..> Closure : létrehozza
```

- A foglalás és a lemondás nem a `Reservation` metódusa, hanem a `booking` modul
  függvénye, mert adatbázis-tranzakcióban több táblát érint. A szabályok (`check_request`,
  `can_cancel`) adatbázis nélkül, a `booking::rules` fájlban vannak, a `suggest` a
  `booking::allocator`, a `close` a `booking::closure` fájlban van. Az
  adatbázis-kapcsolat paramétere a diagramon nem szerepel.
- A `Slot` a felületen választott **helyi** idő (Europe/Budapest), a `Period`
  ugyanez UTC-ben, félig nyitott `[kezdés, vég)` intervallumként.
- Az anonimizált foglalásnak nincs felhasználója (NFR-4), ezért `0..1`.
- `Closure` hely nélkül: az egész terem zárva van.
