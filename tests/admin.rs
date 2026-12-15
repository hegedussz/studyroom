//! Adminisztráció (US-30..34).

mod common;

use axum::http::StatusCode;
use common::{Browser, browser, location, text};
use sqlx::{PgPool, types::Uuid};

async fn admin(db: &PgPool) -> Browser {
    let browser = browser(db, "admin", "ADM001").await;
    sqlx::query("UPDATE users SET role = 'admin' WHERE email = 'admin@example.hu'")
        .execute(db)
        .await
        .unwrap();
    browser
}

const ROOM: [(&str, &str); 7] = [
    ("name", "Q-201 Olvasó"),
    ("building", "Q épület"),
    ("floor", "2"),
    ("opens_1", "08:00"),
    ("closes_1", "18:30"),
    ("plan", "<rect x=\"10\" y=\"10\" class=\"wall\"/>"),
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
    location(&res).trim_end_matches("/seats").to_owned()
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn only_admins_have_access(db: PgPool) {
    let mut guest = Browser::new(common::app(db.clone()));
    let mut student = browser(&db, "anna", "ABC123").await;
    for uri in ["/admin", "/admin/rooms", "/admin/rooms/new"] {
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
        ("plan", "<script>alert(1)</script>", "nem használható elem"),
        ("plan", "<rect onclick=\"x\"/>", "nem megengedett"),
    ] {
        let res = admin
            .post("/admin/rooms/new", &with(&ROOM, &[(field, value)]))
            .await;
        assert_eq!(res.status(), 422, "{field}={value}");
        let page = text(res).await;
        assert!(page.contains(message), "{field}={value}");
        assert!(page.contains("Q épület"));
        assert!(!page.contains("<script>alert") && !page.contains("<rect onclick"));
    }
    let rooms: i64 = sqlx::query_scalar("SELECT count(*) FROM rooms")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(rooms, 0);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn seats_are_placed_moved_and_deleted(db: PgPool) {
    let mut admin = admin(&db).await;
    let seats = create_room(&mut admin).await + "/seats";
    let a1 = [
        ("label", "A1"),
        ("x", "100"),
        ("y", "80"),
        ("active", "1"),
        ("power", "1"),
        ("quiet", "1"),
    ];
    assert_eq!(admin.post(&seats, &a1).await.status(), 303);

    for (changes, message) in [
        (vec![("x", "300")], "már van ilyen címkéjű"),
        (vec![("label", "A2"), ("x", "120")], "fedné a(z) A1 helyet"),
        (vec![("label", "A2"), ("x", "5")], "nem fér rá"),
        (vec![("label", "A2"), ("x", "NaN")], "nem fér rá"),
        (vec![("label", "A2"), ("x", "")], "Jelöld ki"),
        (vec![("label", ""), ("x", "300")], "1–6 karakter"),
    ] {
        let res = admin.post(&seats, &with(&a1, &changes)).await;
        assert_eq!(res.status(), 422, "{changes:?}");
        assert!(text(res).await.contains(message), "{changes:?}");
    }

    let id: Uuid = sqlx::query_scalar("SELECT id FROM seats")
        .fetch_one(&db)
        .await
        .unwrap();
    let id = id.to_string();
    let page = admin.get_text(&format!("{seats}?seat={id}")).await;
    assert!(page.contains("translate(100 80)") && page.contains("Hely szerkesztése"));
    // Saját magát nem fedi.
    let moved = with(&a1, &[("seat", id.as_str()), ("x", "110"), ("label", "B1")]);
    assert_eq!(admin.post(&seats, &moved).await.status(), 303);
    let (label, x, features): (String, f32, Vec<String>) =
        sqlx::query_as("SELECT label, x, features FROM seats")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!((label.as_str(), x), ("B1", 110.0));
    assert_eq!(features, ["quiet", "power"]);

    // Másik terem útvonalán nem módosítható.
    let other = create_room(&mut admin).await + "/seats";
    assert_eq!(admin.post(&other, &moved).await.status(), 404);
    assert_eq!(
        admin
            .post(&format!("{other}/{id}/delete"), &[])
            .await
            .status(),
        404
    );

    sqlx::query(
        "INSERT INTO reservations (user_id, seat_id, period)
         SELECT u.id, s.id, tstzrange(now(), now() + interval '1 hour') FROM users u, seats s",
    )
    .execute(&db)
    .await
    .unwrap();
    let delete = format!("{seats}/{id}/delete");
    let res = admin.post(&delete, &[]).await;
    assert_eq!(res.status(), 409);
    assert!(text(res).await.contains("inaktívra"));
    sqlx::query("DELETE FROM reservations")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(admin.post(&delete, &[]).await.status(), 303);
    assert_eq!(admin.post(&delete, &[]).await.status(), 404);
}
