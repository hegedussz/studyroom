//! Adminisztráció (US-30..34).

mod common;

use axum::http::StatusCode;
use common::{Browser, browser, location, text};
use lettre::transport::stub::AsyncStubTransport;
use serde_json::{Value, json};
use sqlx::{PgPool, types::Uuid};
use studyroom::{
    booking::{
        BookingError, BookingPolicy,
        closure::{Closed, Target, close},
        reserve,
    },
    notify::{Mailer, process_due},
    rooms::seed_demo,
    slot::{Slot, iso, to_local},
};
use time::{Duration, OffsetDateTime};

async fn admin(db: &PgPool) -> Browser {
    let browser = browser(db, "admin", "ADM001").await;
    sqlx::query("UPDATE users SET role = 'admin' WHERE email = 'admin@example.hu'")
        .execute(db)
        .await
        .unwrap();
    browser
}

const ROOM: [(&str, &str); 6] = [
    ("name", "Q-201 Olvasó"),
    ("building", "Q épület"),
    ("floor", "2"),
    ("opens_1", "08:00"),
    ("closes_1", "18:30"),
    ("active", "1"),
];

/// `form` a megadott mezők cseréjével.
fn with<'a>(
    form: &[(&'a str, &'a str)],
    changes: &[(&'a str, &'a str)],
) -> Vec<(&'a str, &'a str)> {
    let mut out: Vec<_> = form
        .iter()
        .filter(|(n, _)| !changes.iter().any(|(c, _)| c == n))
        .copied()
        .collect();
    out.extend_from_slice(changes);
    out
}

async fn create_room(admin: &mut Browser) -> String {
    let res = admin.post("/admin/rooms/new", &ROOM).await;
    assert_eq!(res.status(), 303, "{}", text(res).await);
    location(&res).trim_end_matches("/plan").to_owned()
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn only_admins_have_access(db: PgPool) {
    let mut guest = Browser::new(common::app(db.clone()));
    let mut student = browser(&db, "anna", "ABC123").await;
    for uri in [
        "/admin",
        "/admin/rooms",
        "/admin/rooms/new",
        "/admin/closures",
        "/admin/policy",
        "/admin/stats",
    ] {
        assert_eq!(location(&guest.get(uri).await), "/");
        assert_eq!(
            student.get(uri).await.status(),
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }
    let res = student.post("/admin/rooms/new", &ROOM).await;
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert!(!student.get_text("/book").await.contains("/admin"));

    let mut admin = admin(&db).await;
    assert_eq!(location(&admin.get("/admin").await), "/admin/rooms");
    assert!(
        admin
            .get_text("/admin/rooms")
            .await
            .contains("Még nincs terem")
    );
    assert!(admin.get_text("/book").await.contains("/admin/rooms"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn room_is_created_and_edited(db: PgPool) {
    let mut admin = admin(&db).await;
    let room = create_room(&mut admin).await;
    let page = admin.get_text(&room).await;
    assert!(page.contains("Q-201 Olvasó") && page.contains("18:30"));
    let hours: Vec<i16> = sqlx::query_scalar("SELECT weekday FROM opening_hours")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(hours, [1]);

    let changed = with(
        &ROOM,
        &[
            ("name", "Q-202"),
            ("opens_2", "09:00"),
            ("closes_2", "10:00"),
        ],
    );
    let inactive: Vec<_> = changed
        .into_iter()
        .filter(|(n, _)| *n != "active")
        .collect();
    assert_eq!(admin.post(&room, &inactive).await.status(), 303);
    let list = admin.get_text("/admin/rooms").await;
    assert!(list.contains("Q-202") && list.contains("Inaktív") && !list.contains("Q-201"));
    assert!(!admin.get_text("/book").await.contains("Q-202"));

    // A wifi alapból nincs megadva; bejelölve a foglalás oldalán is látszik.
    assert_eq!(admin.post(&room, &ROOM).await.status(), 303);
    assert!(!admin.get_text("/book").await.contains("· wifi"));
    let wifi = with(&ROOM, &[("wifi", "1")]);
    assert_eq!(admin.post(&room, &wifi).await.status(), 303);
    assert!(admin.get_text("/book").await.contains("· wifi"));
    let page = admin.get_text(&room).await;
    assert!(page.contains("name=\"wifi\" value=\"1\" checked"));

    let missing = format!("/admin/rooms/{}", Uuid::from_u128(1));
    assert_eq!(admin.get(&missing).await.status(), 404);
    assert_eq!(admin.post(&missing, &ROOM).await.status(), 404);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn invalid_rooms_are_rejected_with_the_input_kept(db: PgPool) {
    let mut admin = admin(&db).await;
    for (field, value, message) in [
        ("name", " ", "terem nevét"),
        ("floor", "második", "egész szám"),
        ("closes_1", "07:00", "Nyitvatartás (hétfő)"),
        ("closes_1", "", "Nyitvatartás (hétfő)"),
    ] {
        let res = admin
            .post("/admin/rooms/new", &with(&ROOM, &[(field, value)]))
            .await;
        assert_eq!(res.status(), 422, "{field}={value}");
        let page = text(res).await;
        assert!(page.contains(message), "{field}={value}");
        assert!(page.contains("Q épület"));
    }
    let rooms: i64 = sqlx::query_scalar("SELECT count(*) FROM rooms")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(rooms, 0);
}

/// Az alaprajz oldal rejtett `version` mezője.
async fn plan_version(admin: &mut Browser, plan: &str) -> String {
    let page = admin.get_text(plan).await;
    let (_, rest) = page.split_once("name=\"version\" value=\"").unwrap();
    rest.split_once('"').unwrap().0.to_owned()
}

/// Az alaprajz mentése a most érvényes verzióval.
async fn save_plan(admin: &mut Browser, plan: &str, svg: &str, seats: &Value) -> (u16, String) {
    let version = plan_version(admin, plan).await;
    let seats = seats.to_string();
    let form = [
        ("version", version.as_str()),
        ("plan", svg),
        ("seats", seats.as_str()),
    ];
    let res = admin.post(plan, &form).await;
    (res.status().as_u16(), text(res).await)
}

fn new_seat(label: &str, x: f32) -> Value {
    json!({"id": null, "label": label, "x": x, "y": 80, "features": ["ethernet", "usb", "power", "quiet"], "active": true})
}

const WALL: &str = "<rect x=\"10\" y=\"10\" class=\"wall\"/>";

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn plan_and_seats_are_saved_together(db: PgPool) {
    let mut admin = admin(&db).await;
    let room = create_room(&mut admin).await;
    let plan = format!("{room}/plan");
    let two = json!([new_seat("A1", 100.0), new_seat("A2", 200.0)]);
    let (status, _) = save_plan(&mut admin, &plan, WALL, &two).await;
    assert_eq!(status, 303);

    // Hibás mentésnél semmi nem változik, és a beküldött adat megmarad.
    let mut bad_id = new_seat("A3", 300.0);
    bad_id["id"] = json!(Uuid::from_u128(1));
    for (svg, seats, status, message) in [
        (
            "<script>alert(1)</script>",
            json!([]),
            422,
            "nem használható elem",
        ),
        ("<rect onclick=\"x\"/>", json!([]), 422, "nem megengedett"),
        (
            WALL,
            json!([new_seat("B1", 100.0), new_seat("B1", 200.0)]),
            422,
            "Több helynek is B1",
        ),
        (
            WALL,
            json!([new_seat("B1", 100.0), new_seat("B2", 120.0)]),
            422,
            "fedi egymást",
        ),
        (WALL, json!([new_seat("B1", 5.0)]), 422, "nem fér rá"),
        (WALL, json!([new_seat(" ", 100.0)]), 422, "1–6 karakter"),
        (
            WALL,
            json!([new_seat("ABCDEFG", 100.0)]),
            422,
            "1–6 karakter",
        ),
        (WALL, json!([{"label": "B1"}]), 422, "adatai hibásak"),
        (WALL, json!([bad_id]), 409, "közben más is módosította"),
    ] {
        let (got, page) = save_plan(&mut admin, &plan, svg, &seats).await;
        assert_eq!(got, status, "{message}");
        assert!(page.contains(message), "{message}");
        assert!(page.contains("data-unsaved"));
        assert!(!page.contains("<script>alert") && !page.contains("<rect onclick"));
    }
    let seats: Vec<(Uuid, String, Vec<String>)> =
        sqlx::query_as("SELECT id, label, features FROM seats ORDER BY label")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(seats.len(), 2);
    assert_eq!(seats[0].2, ["quiet", "power", "usb", "ethernet"]);

    // Két címke fel is cserélhető, a helyek azonosítója megmarad.
    let mut swapped = two.clone();
    swapped[0]["id"] = json!(seats[1].0);
    swapped[1]["id"] = json!(seats[0].0);
    swapped[1]["active"] = json!(false);
    let (status, _) = save_plan(&mut admin, &plan, WALL, &swapped).await;
    assert_eq!(status, 303);
    let first: (String, f32, bool) =
        sqlx::query_as("SELECT label, x, active FROM seats WHERE id = $1")
            .bind(seats[0].0)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(first, ("A2".into(), 200.0, false));

    // A terem adatainak mentése a rajzot nem érinti.
    assert_eq!(admin.post(&room, &ROOM).await.status(), 303);
    assert!(admin.get_text(&plan).await.contains("&#60;rect x="));

    // Másik terem útvonalán a hely nem módosítható.
    let other = create_room(&mut admin).await + "/plan";
    assert_eq!(save_plan(&mut admin, &other, WALL, &swapped).await.0, 409);
    let missing = format!("/admin/rooms/{}/plan", Uuid::from_u128(1));
    assert_eq!(admin.get(&missing).await.status(), 404);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn plan_changes_of_others_are_not_overwritten(db: PgPool) {
    let mut admin = admin(&db).await;
    let plan = create_room(&mut admin).await + "/plan";
    let old = plan_version(&mut admin, &plan).await;
    let seats = json!([new_seat("A1", 100.0)]);
    assert_eq!(save_plan(&mut admin, &plan, WALL, &seats).await.0, 303);

    let form = [("version", old.as_str()), ("plan", ""), ("seats", "[]")];
    let res = admin.post(&plan, &form).await;
    assert_eq!(res.status(), 409);
    assert_eq!(count(&db, "SELECT count(*) FROM seats").await, 1);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn seats_with_reservations_are_not_deleted(db: PgPool) {
    let mut admin = admin(&db).await;
    let plan = create_room(&mut admin).await + "/plan";
    let seats = json!([new_seat("A1", 100.0)]);
    assert_eq!(save_plan(&mut admin, &plan, WALL, &seats).await.0, 303);
    sqlx::query(
        "INSERT INTO reservations (user_id, seat_id, period)
         SELECT u.id, s.id, tstzrange(now(), now() + interval '1 hour') FROM users u, seats s",
    )
    .execute(&db)
    .await
    .unwrap();
    let (status, page) = save_plan(&mut admin, &plan, WALL, &json!([])).await;
    assert_eq!(status, 422);
    assert!(page.contains("A(z) A1 helyre már volt foglalás"));

    sqlx::query("DELETE FROM reservations")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(save_plan(&mut admin, &plan, WALL, &json!([])).await.0, 303);
    assert_eq!(count(&db, "SELECT count(*) FROM seats").await, 0);
}

fn tomorrow() -> String {
    iso(to_local(OffsetDateTime::now_utc()).date() + Duration::days(1))
}

async fn seat(db: &PgPool, label: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM seats WHERE label = $1")
        .bind(label)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn count(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

const CONFIRMED: &str = "SELECT count(*) FROM reservations WHERE status = 'confirmed'";

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn closure_cancels_after_confirmation_and_notifies(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let mut admin = admin(&db).await;
    let mut anna = browser(&db, "anna", "ABC123").await;
    let date = tomorrow();
    let book = |seat: Uuid, start: &'static str| {
        [
            ("date", date.clone()),
            ("start", start.to_owned()),
            ("minutes", "60".to_owned()),
            ("seat", seat.to_string()),
        ]
    };
    for (label, start) in [("A1", "10:00"), ("A2", "12:00"), ("A1", "14:00")] {
        let form = book(seat(&db, label).await, start);
        let form: Vec<_> = form.iter().map(|(n, v)| (*n, v.as_str())).collect();
        assert_eq!(anna.post("/reservations", &form).await.status(), 303);
    }

    let room: Uuid = sqlx::query_scalar("SELECT room_id FROM seats WHERE label = 'A1'")
        .fetch_one(&db)
        .await
        .unwrap();
    let (target, from, to) = (
        format!("room-{room}"),
        format!("{date}T10:30"),
        format!("{date}T14:00"), // a 14:00-s foglalást már nem érinti
    );
    let form = [
        ("target", target.as_str()),
        ("from", &from),
        ("to", &to),
        ("reason", "Takarítás <3"),
    ];
    for (field, value) in [
        ("target", ""),
        ("from", ""),
        ("to", from.as_str()),
        ("reason", " "),
    ] {
        let res = admin
            .post("/admin/closures", &with(&form, &[(field, value)]))
            .await;
        assert_eq!(res.status(), 422, "{field}");
    }

    // Jóváhagyás nélkül, vagy ha közben változott a szám, nem történik semmi.
    for changes in [vec![], vec![("confirm", "1")]] {
        let res = admin.post("/admin/closures", &with(&form, &changes)).await;
        assert_eq!(res.status(), 409);
        assert!(text(res).await.contains("2 foglalást töröl"));
    }
    assert_eq!(count(&db, CONFIRMED).await, 3);
    assert_eq!(count(&db, "SELECT count(*) FROM closures").await, 0);

    let res = admin
        .post("/admin/closures", &with(&form, &[("confirm", "2")]))
        .await;
    assert_eq!(res.status(), 303, "{}", text(res).await);
    assert_eq!(count(&db, CONFIRMED).await, 1);
    let mailer = Mailer {
        transport: AsyncStubTransport::new_ok(),
        from: "noreply@example.hu".parse().unwrap(),
        base_url: "https://studyroom.example".parse().unwrap(),
    };
    process_due(&db, &mailer, OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert_eq!(
        count(&db, "SELECT count(*) FROM email_jobs WHERE kind = 'closure' AND sent_at IS NOT NULL AND note = 'Takarítás <3'").await,
        2
    );
    // A megmaradt foglalás emlékeztetője él, a törölteké nem.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM email_jobs WHERE kind = 'reminder'"
        )
        .await,
        1
    );
    assert_eq!(mailer.transport.messages().await.len(), 3);

    // A lezárt helyre nem lehet foglalni, feloldás után igen.
    let again = book(seat(&db, "A3").await, "11:00");
    let again: Vec<_> = again.iter().map(|(n, v)| (*n, v.as_str())).collect();
    let res = anna.post("/reservations", &again).await;
    assert_eq!(res.status(), 409);
    assert!(text(res).await.contains("lezárták"));
    let page = admin.get_text("/admin/closures").await;
    assert!(page.contains("Takarítás") && page.contains("10:30–14:00"));
    let id: Uuid = sqlx::query_scalar("SELECT id FROM closures")
        .fetch_one(&db)
        .await
        .unwrap();
    let delete = format!("/admin/closures/{id}/delete");
    assert_eq!(admin.post(&delete, &[]).await.status(), 303);
    assert_eq!(admin.post(&delete, &[]).await.status(), 404);
    assert_eq!(anna.post("/reservations", &again).await.status(), 303);
}

/// Bármelyik ér oda előbb, lezárt időszakban nem maradhat érvényes foglalás.
#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn closure_and_booking_at_the_same_time(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let user: Uuid = sqlx::query_scalar(
        "INSERT INTO users (email, full_name, provider, external_subject)
         VALUES ('a@example.com', 'A', 'google', 'a') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let a1 = seat(&db, "A1").await;
    let now = OffsetDateTime::now_utc();
    let slot = Slot::parse(&tomorrow(), "10:00", "60").unwrap();
    let period = slot.period().unwrap();
    for round in 0..15 {
        let booking = tokio::spawn({
            let db = db.clone();
            async move { reserve(&db, &BookingPolicy::default(), user, a1, &slot, now).await }
        });
        let closing = async {
            let mut confirmed = 0;
            loop {
                match close(&db, Target::Seat(a1), period, "teszt", confirmed, now)
                    .await
                    .unwrap()
                {
                    Closed::Unconfirmed(n) => confirmed = n,
                    closed => break closed,
                }
            }
        };
        let (booked, closed) = tokio::join!(booking, closing);
        let cancelled = match booked.unwrap() {
            Ok(_) => 1,
            Err(BookingError::Closed) => 0,
            Err(err) => panic!("{round}: {err:?}"),
        };
        assert_eq!(closed, Closed::Done(cancelled), "{round}");
        assert_eq!(count(&db, CONFIRMED).await, 0, "{round}");
        sqlx::query("DELETE FROM closures")
            .execute(&db)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn policy_changes_apply_to_new_bookings(db: PgPool) {
    seed_demo(&db).await.unwrap();
    assert_eq!(
        BookingPolicy::load(&db).await.unwrap(),
        BookingPolicy::default()
    );
    let mut admin = admin(&db).await;
    let form = [
        ("max_minutes", "90"),
        ("max_days_ahead", "2"),
        ("max_active", "1"),
    ];
    for (field, value) in [
        ("max_minutes", "100"),
        ("max_minutes", "750"),
        ("max_days_ahead", "0"),
        ("max_active", "51"),
        ("max_active", "sok"),
    ] {
        let res = admin
            .post("/admin/policy", &with(&form, &[(field, value)]))
            .await;
        assert_eq!(res.status(), 422, "{field}={value}");
    }
    assert_eq!(admin.post("/admin/policy", &form).await.status(), 303);

    let (a1, date) = (seat(&db, "A1").await.to_string(), tomorrow());
    let mut anna = browser(&db, "anna", "ABC123").await;
    let booking = [
        ("date", date.as_str()),
        ("start", "10:00"),
        ("minutes", "90"),
        ("seat", &a1),
    ];
    let res = anna
        .post("/reservations", &with(&booking, &[("minutes", "120")]))
        .await;
    assert_eq!(res.status(), 422);
    assert!(text(res).await.contains("legfeljebb 1 óra 30 perc"));
    assert_eq!(anna.post("/reservations", &booking).await.status(), 303);
    let res = anna
        .post("/reservations", &with(&booking, &[("start", "14:00")]))
        .await;
    assert_eq!(res.status(), 409);
    assert!(anna.get_text("/book").await.contains("Max. 2 nappal előre"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn statistics_by_room_weekday_and_hour(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let mut admin = admin(&db).await;
    // 2026. november 2., hétfő 10:30–12:00 és 10:00–11:00 helyi idő; a lemondott nem számít.
    sqlx::query(
        "INSERT INTO reservations (seat_id, period, status, cancelled_at)
         SELECT s.id, tstzrange(v.a, v.b), v.status, v.cancelled
         FROM (VALUES
             ('A1', '2026-11-02 09:30Z'::timestamptz, '2026-11-02 11:00Z'::timestamptz, 'completed', NULL::timestamptz),
             ('A2', '2026-11-02 09:00Z', '2026-11-02 10:00Z', 'completed', NULL),
             ('A3', '2026-11-02 09:00Z', '2026-11-02 10:00Z', 'cancelled', now()),
             ('A4', '2026-11-03 09:00Z', '2026-11-03 10:00Z', 'completed', NULL)
         ) AS v (label, a, b, status, cancelled) JOIN seats s ON s.label = v.label",
    )
    .execute(&db)
    .await
    .unwrap();
    let room: Uuid = sqlx::query_scalar("SELECT room_id FROM seats WHERE label = 'A1'")
        .fetch_one(&db)
        .await
        .unwrap();

    // Egyetlen hétfő: 24 hely, 10–11 óra között 90 perc, 11–12 között 60 perc foglalt.
    let url = format!("/admin/stats?from=2026-11-02&to=2026-11-02&room={room}");
    let page = admin.get_text(&url).await;
    assert!(page.contains("hétfő 10:00–11:00 · 6% foglalt"));
    assert!(page.contains("hétfő 11:00–12:00 · 4% foglalt"));
    assert!(page.contains("hétfő 12:00–13:00 · 0% foglalt"));
    assert!(
        page.contains("kedd 10:00–11:00 · zárva"),
        "a tartományban nincs kedd"
    );
    assert!(page.contains("K-101 Csendes tanulószoba: 1% foglalt"));
    assert!(
        page.contains(r#"Foglalások">2</td><td data-label="Hely-órák">3</td>"#),
        "2 foglalás, 2,5 → 3 óra"
    );

    let week = admin
        .get_text("/admin/stats?from=2026-11-02&to=2026-11-08")
        .await;
    assert!(
        week.contains("Minden terem:")
            && week.contains(r#"Foglalások">3</td><td data-label="Hely-órák">4</td>"#)
    );
    assert!(
        admin
            .get_text("/admin/stats")
            .await
            .contains("class=\"heatmap\"")
    );
    for query in [
        "from=2026-11-02",
        "from=2026-11-02&to=2026-11-01",
        "from=2020-01-01&to=2026-01-01",
        "from=x&to=y",
    ] {
        let page = admin.get_text(&format!("/admin/stats?{query}")).await;
        assert!(page.contains("role=\"alert\""), "{query}");
    }
}
