//! Szabad helyek, foglalás, lemondás (US-10..16, BR-4, BR-5, BR-7, BR-8, NFR-2).

mod common;

use common::{browser, location, text};
use sqlx::{PgPool, types::Uuid};
use studyroom::{
    booking::{BookingError, BookingPolicy, Cancel, cancel, find, reserve},
    rooms::{availability, seed_demo},
    slot::{Slot, iso, to_local},
};
use time::{Duration, OffsetDateTime};

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

/// `days` nap múlva, helyi idő szerint.
fn slot(days: i64, start: &str, minutes: &str) -> Slot {
    let date = to_local(now()).date() + Duration::days(days);
    Slot::parse(&iso(date), start, minutes).unwrap()
}

async fn user(db: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (email, full_name, provider, external_subject, profile_completed_at)
         VALUES ($1 || '@example.com', $1, 'google', $1, now()) RETURNING id",
    )
    .bind(name)
    .fetch_one(db)
    .await
    .unwrap()
}

/// Hely a mintatermekből.
async fn seat(db: &PgPool, label: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM seats WHERE label = $1")
        .bind(label)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn book(db: &PgPool, user: Uuid, seat: Uuid, slot: &Slot) -> Result<Uuid, BookingError> {
    reserve(db, &BookingPolicy::default(), user, seat, slot, now()).await
}

/// (szabad, összes, nyitva) a megadott nevű teremben
async fn counts(db: &PgPool, room: &str, slot: &Slot) -> (usize, usize, bool) {
    let rooms = availability(db, slot).await.unwrap();
    let r = rooms.iter().find(|r| r.room.name.contains(room)).unwrap();
    (r.free(), r.seats.len(), r.open)
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn availability_counts_reservations_closures_and_opening_hours(db: PgPool) {
    seed_demo(&db).await.unwrap();
    seed_demo(&db).await.unwrap(); // másodszor nem tölt be semmit
    let s = slot(1, "10:00", "120");
    assert_eq!(counts(&db, "K-101", &s).await, (24, 24, true));

    let anna = user(&db, "anna").await;
    book(&db, anna, seat(&db, "A1").await, &s).await.unwrap();
    assert_eq!(counts(&db, "K-101", &s).await, (23, 24, true));
    // Közvetlenül utána már szabad.
    let after = slot(1, "12:00", "60");
    assert_eq!(counts(&db, "K-101", &after).await, (24, 24, true));

    let p = s.period().unwrap();
    for seat in [Some("S1-1"), None] {
        sqlx::query(
            "INSERT INTO closures (room_id, seat_id, period, reason)
             SELECT r.id, (SELECT id FROM seats WHERE label = $1), tstzrange($2, $3), 'teszt'
             FROM rooms r WHERE r.name LIKE 'K-205%'",
        )
        .bind(seat)
        .bind(p.start)
        .bind(p.end)
        .execute(&db)
        .await
        .unwrap();
        let free = if seat.is_some() { 15 } else { 0 };
        assert_eq!(counts(&db, "K-205", &s).await, (free, 16, true));
    }

    // A K-205 20:00-kor zár.
    let late = slot(1, "19:00", "120");
    assert_eq!(counts(&db, "K-205", &late).await, (0, 16, false));
    let err = book(&db, anna, seat(&db, "S2-1").await, &late).await;
    assert!(matches!(err, Err(BookingError::RoomClosed)));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn one_winner_among_parallel_requests_for_a_seat(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let (a1, s) = (seat(&db, "A1").await, slot(1, "10:00", "60"));
    let mut tasks = Vec::new();
    for i in 0..10 {
        let u = user(&db, &format!("user{i}")).await;
        let db = db.clone();
        tasks.push(tokio::spawn(async move { book(&db, u, a1, &s).await }));
    }
    let mut winners = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => winners += 1,
            Err(BookingError::SeatTaken) => {}
            Err(err) => panic!("váratlan hiba: {err:?}"),
        }
    }
    assert_eq!(winners, 1);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn active_limit_holds_for_parallel_requests(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let (anna, a1) = (user(&db, "anna").await, seat(&db, "A1").await);
    let mut tasks = Vec::new();
    for hour in 8..16 {
        let db = db.clone();
        let s = slot(1, &format!("{hour:02}:00"), "60");
        tasks.push(tokio::spawn(async move { book(&db, anna, a1, &s).await }));
    }
    let mut ok = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => ok += 1,
            Err(BookingError::TooManyActive(3)) => {}
            Err(err) => panic!("váratlan hiba: {err:?}"),
        }
    }
    assert_eq!(ok, 3);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn user_cannot_be_in_two_places(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let anna = user(&db, "anna").await;
    book(&db, anna, seat(&db, "A1").await, &slot(1, "10:00", "120"))
        .await
        .unwrap();
    let err = book(&db, anna, seat(&db, "L1").await, &slot(1, "11:00", "60")).await;
    assert!(matches!(err, Err(BookingError::UserOverlap)));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn cancelling_frees_the_seat(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let (anna, bela) = (user(&db, "anna").await, user(&db, "bela").await);
    let (a1, s) = (seat(&db, "A1").await, slot(1, "10:00", "60"));
    let id = book(&db, anna, a1, &s).await.unwrap();

    // Másét nem lehet, elkezdődöttet sem.
    assert_eq!(
        cancel(&db, bela, id, now()).await.unwrap(),
        Cancel::NotFound
    );
    let started = s.period().unwrap().start;
    assert_eq!(
        cancel(&db, anna, id, started).await.unwrap(),
        Cancel::TooLate
    );

    assert_eq!(cancel(&db, anna, id, now()).await.unwrap(), Cancel::Done);
    assert_eq!(cancel(&db, anna, id, now()).await.unwrap(), Cancel::TooLate);
    book(&db, bela, a1, &s).await.unwrap();

    let mine = find(&db, anna, id).await.unwrap().unwrap();
    assert_eq!(mine.status_name(&now()), "Lemondva");
    assert!(find(&db, bela, id).await.unwrap().is_none());
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn booking_through_the_pages(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let mut anna = browser(&db, "anna", "ABC123").await;
    let a1 = seat(&db, "A1").await.to_string();
    let date = slot(1, "10:00", "60").date_iso();
    let url = format!("/book?date={date}&start=10%3A00&minutes=60");

    let page = anna.get_text(&url).await;
    assert!(page.contains("<b class=\"free\">24</b> / 24 szabad hely"));
    assert!(page.contains(&format!("id=\"seat-{a1}\"")));
    assert!(!page.contains("Lefoglalom"));
    let page = anna.get_text(&format!("{url}&seat={a1}")).await;
    assert!(page.contains("Kiválasztott hely: A1") && page.contains("Lefoglalom"));

    let form = [
        ("date", date.as_str()),
        ("start", "10:00"),
        ("minutes", "60"),
        ("seat", a1.as_str()),
    ];
    let res = anna.post("/reservations", &form).await;
    assert_eq!(res.status(), 303, "{}", text(res).await);
    let shown = location(&res);
    let page = anna.get_text(&shown).await;
    assert!(page.contains("10:00–11:00") && page.contains("Lemondás"));

    // Más ugyanoda: 409, friss alaprajzzal, ahol a hely már nem választható.
    let mut bela = browser(&db, "bela", "XYZ789").await;
    let res = bela.post("/reservations", &form).await;
    assert_eq!(res.status(), 409);
    assert_eq!(bela.get(&shown).await.status(), 404);
    let page = text(res).await;
    assert!(page.contains("épp most foglalták le"));
    assert!(page.contains("A1 hely, nem foglalható"));
    assert!(!page.contains(&format!("id=\"seat-{a1}\"")));

    // Lemondás
    let id: Uuid = sqlx::query_scalar("SELECT id FROM reservations")
        .fetch_one(&db)
        .await
        .unwrap();
    let ics = format!("/reservations/{id}/foglalas.ics");
    assert!(anna.get_text(&ics).await.starts_with("BEGIN:VCALENDAR"));
    assert_eq!(bela.get(&ics).await.status(), 404);
    let uri = format!("/reservations/{id}/cancel");
    assert_eq!(bela.post(&uri, &[]).await.status(), 404);
    assert_eq!(anna.post(&uri, &[]).await.status(), 303);
    assert_eq!(anna.post(&uri, &[]).await.status(), 409);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn automatic_suggestion_and_invalid_input(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let mut anna = browser(&db, "anna", "ABC123").await;
    let date = slot(1, "10:00", "60").date_iso();

    let page = anna
        .get_text(&format!(
            "/book?date={date}&start=10:00&minutes=60&auto=go&quiet=1&power=1&window=1"
        ))
        .await;
    // A K-101-ben a C1 az első hely, amely mindhármat tudja.
    assert!(page.contains("Javaslat: C1") && page.contains("3/3 igény teljesül"));

    sqlx::query("UPDATE seats SET features = '{usb,ethernet}' WHERE label = 'B5'")
        .execute(&db)
        .await
        .unwrap();
    let page = anna
        .get_text(&format!(
            "/book?date={date}&start=10:00&minutes=60&auto=go&usb=1&ethernet=1"
        ))
        .await;
    assert!(page.contains("Javaslat: B5") && page.contains("USB-töltő, RJ45-port"));

    let past = iso(to_local(now()).date() - Duration::days(1));
    for query in [
        format!("date={past}&start=10:00&minutes=60"),
        format!("date={date}&start=10:10&minutes=60"),
        "date=x&start=y&minutes=z".into(),
    ] {
        let page = anna.get_text(&format!("/book?{query}")).await;
        assert!(page.contains("role=\"alert\""), "{query}");
    }
    let page = anna
        .get_text(&format!("/book?date={past}&start=10:00&minutes=60"))
        .await;
    assert!(
        !page.contains("id=\"seat-"),
        "múltbeli sávban nincs szabad hely"
    );
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn own_reservations_are_private_and_empty_lists_work(db: PgPool) {
    seed_demo(&db).await.unwrap();

    let mut anna = browser(&db, "anna", "ABC123").await;
    let mut bela = browser(&db, "bela", "XYZ789").await;

    // Kezdetben mindkét foglalási lista üres.
    let res = anna.get("/reservations").await;
    assert_eq!(res.status(), 200);
    let page = text(res).await;

    assert!(page.contains("Saját foglalások"));
    assert!(page.contains("Közelgő foglalások"));
    assert!(page.contains("Korábbi foglalások"));
    assert!(page.contains("Nincs aktív foglalásod."));
    assert!(page.contains("Nincsenek korábbi foglalásaid."));

    // Anna létrehoz egy foglalást.
    let a1 = seat(&db, "A1").await.to_string();
    let date = slot(1, "10:00", "60").date_iso();

    let form = [
        ("date", date.as_str()),
        ("start", "10:00"),
        ("minutes", "60"),
        ("seat", a1.as_str()),
    ];

    let res = anna.post("/reservations", &form).await;
    assert_eq!(res.status(), 303);
    let shown = location(&res);

    // Anna látja a saját foglalását.
    let page = anna.get_text("/reservations").await;
    assert!(page.contains(&format!("href=\"{shown}\"")));
    assert!(!page.contains("Nincs aktív foglalásod."));
    assert!(page.contains("Nincsenek korábbi foglalásaid."));

    // Béla nem láthatja Anna foglalását.
    let page = bela.get_text("/reservations").await;
    assert!(!page.contains(&format!("href=\"{shown}\"")));
    assert!(page.contains("Nincs aktív foglalásod."));
    assert!(page.contains("Nincsenek korábbi foglalásaid."));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn own_reservations_are_grouped_correctly(db: PgPool) {
    seed_demo(&db).await.unwrap();

    let mut anna = browser(&db, "anna", "ABC123").await;

    let anna_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM users WHERE provider = 'eduid' AND external_subject = $1",
    )
    .bind("anna")
    .fetch_one(&db)
    .await
    .unwrap();

    let a1 = seat(&db, "A1").await;

    // Közelgő, aktív foglalás.
    let upcoming_id = book(&db, anna_id, a1, &slot(1, "10:00", "60"))
        .await
        .unwrap();

    // Múltbeli, már lejárt foglalás.
    let past_id: Uuid = sqlx::query_scalar(
        "INSERT INTO reservations (user_id, seat_id, period, status)
         VALUES ($1, $2, tstzrange($3, $4), 'confirmed')
         RETURNING id",
    )
    .bind(anna_id)
    .bind(a1)
    .bind(now() - Duration::days(2))
    .bind(now() - Duration::days(2) + Duration::hours(1))
    .fetch_one(&db)
    .await
    .unwrap();

    // Jövőbeli, de lemondott foglalás.
    let cancelled_id = book(&db, anna_id, a1, &slot(1, "12:00", "60"))
        .await
        .unwrap();

    assert_eq!(
        cancel(&db, anna_id, cancelled_id, now()).await.unwrap(),
        Cancel::Done
    );

    // A saját foglalások oldalának lekérése.
    let res = anna.get("/reservations").await;
    assert_eq!(res.status(), 200);
    let page = text(res).await;

    // A két lista elkülönítése a HTML-ben.
    let (_, lists) = page.split_once("<h2>Közelgő foglalások</h2>").unwrap();

    let (upcoming, previous) = lists.split_once("<h2>Korábbi foglalások</h2>").unwrap();

    let upcoming_link = format!("href=\"/reservations/{upcoming_id}\"");
    let past_link = format!("href=\"/reservations/{past_id}\"");
    let cancelled_link = format!("href=\"/reservations/{cancelled_id}\"");

    // A közelgő listában csak az aktív foglalás szerepel.
    assert!(upcoming.contains(&upcoming_link));
    assert!(!upcoming.contains(&past_link));
    assert!(!upcoming.contains(&cancelled_link));
    assert!(upcoming.contains("<dd><span class=\"badge good\">Aktív</span></dd>"));

    // A korábbi listában a lejárt és a lemondott foglalás szerepel.
    assert!(!previous.contains(&upcoming_link));
    assert!(previous.contains(&past_link));
    assert!(previous.contains(&cancelled_link));
    assert!(previous.contains("<dd><span class=\"badge\">Teljesült</span></dd>"));
    assert!(previous.contains("<dd><span class=\"badge\">Lemondva</span></dd>"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn own_reservations_require_login(db: PgPool) {
    let mut browser = common::Browser::new(common::app(db));

    let res = browser.get("/reservations").await;

    assert_eq!(location(&res), "/");
}

/// A terem szerkesztésével egy időben érkező foglalás már az új állapotot látja.
#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn booking_waits_for_a_concurrent_room_change(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let anna = user(&db, "anna").await;
    let s = slot(1, "10:00", "60");
    for (label, change, expected) in [
        (
            "A1",
            "DELETE FROM opening_hours WHERE room_id = $1",
            "nincs nyitva",
        ),
        (
            "L1",
            "DELETE FROM seats WHERE room_id = $1",
            "nem található",
        ),
        (
            "S1-1",
            "UPDATE rooms SET active = false WHERE id = $1",
            "nem található",
        ),
    ] {
        let a1 = seat(&db, label).await;
        let mut tx = db.begin().await.unwrap();
        let room: Uuid = sqlx::query_scalar(
            "SELECT id FROM rooms WHERE id = (SELECT room_id FROM seats WHERE id = $1) FOR UPDATE",
        )
        .bind(a1)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        sqlx::query(change)
            .bind(room)
            .execute(&mut *tx)
            .await
            .unwrap();

        let booking = tokio::spawn({
            let db = db.clone();
            async move { book(&db, anna, a1, &s).await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert!(
            !booking.is_finished(),
            "{label}: várnia kell a szerkesztésre"
        );
        tx.commit().await.unwrap();

        let err = booking.await.unwrap().unwrap_err().to_string();
        assert!(err.contains(expected), "{label}: {err}");
    }
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn booking_requests_are_limited_per_user(db: PgPool) {
    let idp = common::FakeIdp::start().await;
    let app = studyroom::app(common::state(db.clone(), &idp.issuer));
    let mut browsers = Vec::new();
    for (sub, neptun) in [("anna", "ABC123"), ("bela", "XYZ789")] {
        let mut browser = common::Browser::new(app.clone());
        let claims = serde_json::json!({
            "sub": sub, "idp": "eduid", "email": format!("{sub}@example.hu"),
            "display_name": "Teszt Elek", "neptun": neptun,
        });
        common::login(&mut browser, &idp, claims).await;
        browsers.push(browser);
    }
    let [anna, bela] = &mut browsers[..] else {
        unreachable!()
    };

    for _ in 0..10 {
        assert_eq!(anna.post("/reservations", &[]).await.status(), 400);
    }
    let res = anna.post("/reservations", &[]).await;
    assert_eq!(res.status(), 429);
    let wait: u64 = res.headers()["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&wait));
    assert!(common::text(res).await.contains("Túl sok foglalási kérést"));

    // A böngészést és a többi felhasználót nem érinti.
    assert_eq!(anna.get("/reservations").await.status(), 200);
    assert_eq!(bela.post("/reservations", &[]).await.status(), 400);
}
