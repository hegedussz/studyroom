//! Adatbekérő és profilszerkesztés (US-03, BR-6).

mod common;

use common::{Browser, FakeIdp, location, login, text};
use serde_json::{Value, json};
use sqlx::PgPool;

const VALID: [(&str, &str); 4] = [
    ("full_name", "Kiss  Anna"),
    ("neptun_code", "abc123"),
    ("reminder_minutes", "15"),
    ("terms", "1"),
];

fn google() -> Value {
    json!({ "sub": "g1", "idp": "google", "email": "anna@example.com", "name": "Anna" })
}

/// A `VALID` űrlap egy mező cseréjével.
fn with<'a>(name: &'a str, value: &'a str) -> Vec<(&'a str, &'a str)> {
    let mut form: Vec<_> = VALID.into_iter().filter(|(n, _)| *n != name).collect();
    form.push((name, value));
    form
}

async fn logged_in(db: &PgPool, claims: Value) -> Browser {
    let idp = FakeIdp::start().await;
    let mut browser = Browser::new(studyroom::app(common::state(db.clone(), &idp.issuer)));
    assert_eq!(login(&mut browser, &idp, claims).await.status(), 303);
    browser
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn anonymous_users_are_sent_to_the_login_page(db: PgPool) {
    let mut browser = Browser::new(common::app(db));
    for uri in ["/book", "/profile", "/profile/complete"] {
        assert_eq!(location(&browser.get(uri).await), "/", "{uri}");
    }
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn google_user_must_complete_the_profile_before_booking(db: PgPool) {
    let mut browser = logged_in(&db, google()).await;
    assert_eq!(location(&browser.get("/book").await), "/profile/complete");

    // Kar nélkül is menthető.
    let res = browser.post("/profile/complete", &VALID).await;
    assert_eq!(res.status(), 303, "{}", text(res).await);
    assert!(browser.get_text("/book").await.contains(">Kiss Anna</a>"));

    let row: (String, Option<String>, i32, bool) =
        sqlx::query_as("SELECT neptun_code, faculty, reminder_minutes, neptun_verified FROM users")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(row, ("ABC123".into(), None, 15, false));

    // Később a kar is megadható, az ÁSZF újbóli elfogadása nélkül.
    let mut form = with("faculty", "Informatikai Kar");
    form.retain(|(n, _)| *n != "terms");
    assert_eq!(browser.post("/profile", &form).await.status(), 303);
    let page = browser.get_text("/profile").await;
    assert!(page.contains("<option selected>Informatikai Kar</option>"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn invalid_fields_are_reported_one_by_one(db: PgPool) {
    let mut browser = logged_in(&db, google()).await;
    let no_terms: Vec<_> = VALID.into_iter().filter(|(n, _)| *n != "terms").collect();

    for (field, form) in [
        ("full_name", with("full_name", "Anna")),
        ("neptun_code", with("neptun_code", "ABC12")),
        ("faculty", with("faculty", "Varázslóképző")),
        ("reminder_minutes", with("reminder_minutes", "7")),
        ("terms", no_terms),
    ] {
        let res = browser.post("/profile/complete", &form).await;
        assert_eq!(res.status(), 422, "{field}");
        let page = text(res).await;
        assert_eq!(page.matches("class=\"error\"").count(), 1, "{field}");
        assert!(page.contains(&format!("id=\"{field}-error\"")), "{field}");
    }
    assert_eq!(location(&browser.get("/book").await), "/profile/complete");

    // A beírt érték megmarad, és escape-elve kerül vissza.
    let res = browser
        .post("/profile/complete", &with("full_name", "\"><script>"))
        .await;
    assert!(!text(res).await.contains("<script>"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn taken_neptun_code_is_a_field_error(db: PgPool) {
    sqlx::query(
        "INSERT INTO users (email, full_name, provider, external_subject, neptun_code)
         VALUES ('x@example.com', 'X Y', 'google', 'x', 'ABC123')",
    )
    .execute(&db)
    .await
    .unwrap();
    let mut browser = logged_in(&db, google()).await;
    let res = browser.post("/profile/complete", &VALID).await;
    assert_eq!(res.status(), 422);
    assert!(text(res).await.contains("már egy másik fiók használja"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn institutional_data_cannot_be_changed(db: PgPool) {
    let mut browser = logged_in(
        &db,
        json!({
            "sub": "e1", "idp": "eduid", "email": "nagy.bela@example.hu",
            "display_name": "Nagy Béla", "neptun": "XYZ789",
        }),
    )
    .await;
    // eduID-val nincs adatbekérés.
    assert_eq!(browser.get("/book").await.status(), 200);

    assert_eq!(browser.post("/profile", &VALID).await.status(), 303);
    let row: (String, String, i32) =
        sqlx::query_as("SELECT full_name, neptun_code, reminder_minutes FROM users")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(row, ("Nagy Béla".into(), "XYZ789".into(), 15));
}

/// Az eduID-s, de Neptun-kód nélkül érkező felhasználó is önbevalló:
/// a kód valódi gazdáját nem zárhatja ki a belépésből.
#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn verified_code_wins_over_self_declared_eduid_user(db: PgPool) {
    let user = |sub: &str, neptun: Value| {
        json!({ "sub": sub, "idp": "eduid", "email": format!("{sub}@example.hu"),
                "display_name": "Teszt Elek", "neptun": neptun })
    };
    let mut squatter = logged_in(&db, user("e1", Value::Null)).await;
    let res = squatter.post("/profile/complete", &VALID).await;
    assert_eq!(res.status(), 303);

    let mut owner = logged_in(&db, user("e2", json!("ABC123"))).await;
    assert_eq!(owner.get("/book").await.status(), 200);
    assert_eq!(location(&squatter.get("/book").await), "/profile/complete");
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn account_can_be_deleted(db: PgPool) {
    studyroom::rooms::seed_demo(&db).await.unwrap();
    // Ugyanaz a felhasználó két eszközön, és valaki más.
    let mut phone = common::browser(&db, "anna", "ABC123").await;
    let mut browser = common::browser(&db, "anna", "ABC123").await;
    let mut other = common::browser(&db, "bela", "XYZ789").await;
    // Múltbeli (le nem zárt), folyamatban lévő, jövőbeli és korábban lemondott foglalás.
    sqlx::query(
        "INSERT INTO reservations (user_id, seat_id, period, status, cancelled_at)
         SELECT u.id, s.id, tstzrange(now() + f, now() + f + interval '1 hour'), st,
                CASE WHEN st = 'cancelled' THEN now() - interval '9 days' END
         FROM users u, seats s, (VALUES
             (interval '-5 hours', 'confirmed'), (interval '-10 minutes', 'confirmed'),
             (interval '1 day', 'confirmed'), (interval '-8 days', 'cancelled')) AS v (f, st)
         WHERE u.email = 'anna@example.hu' AND s.label = 'A1'",
    )
    .execute(&db)
    .await
    .unwrap();

    assert!(
        browser
            .get_text("/profile")
            .await
            .contains("/profile/delete")
    );
    let page = browser.get_text("/profile/delete").await;
    assert!(page.contains("2 érvényes foglalásod"));

    let res = browser.post("/profile/delete", &[]).await;
    assert_eq!(res.status(), 303);
    assert!(
        location(&res).contains("/logout?"),
        "a Keycloak-session is lezárul"
    );

    let left: Vec<(String, bool, bool)> = sqlx::query_as(
        "SELECT status, user_id IS NULL, cancelled_at IS NOT NULL
         FROM reservations ORDER BY lower(period)",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    let expected = [
        ("cancelled", true),
        ("completed", false),
        ("cancelled", true),
        ("cancelled", true),
    ]
    .map(|(status, cancelled)| (status.to_owned(), true, cancelled));
    assert_eq!(left, expected);

    let users: Vec<String> = sqlx::query_scalar("SELECT email FROM users")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(users, ["bela@example.hu"]);
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(sessions, 1, "csak Béla munkamenete marad");
    assert_eq!(location(&phone.get("/book").await), "/");
    assert_eq!(other.get("/book").await.status(), 200);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn account_without_reservations_can_be_deleted_and_recreated(db: PgPool) {
    // Hiányos profillal is.
    let mut browser = logged_in(&db, google()).await;
    let page = browser.get_text("/profile/delete").await;
    assert!(!page.contains("érvényes foglalásod"));
    assert_eq!(browser.post("/profile/delete", &[]).await.status(), 303);

    let mut again = logged_in(&db, google()).await;
    assert_eq!(location(&again.get("/book").await), "/profile/complete");
}
