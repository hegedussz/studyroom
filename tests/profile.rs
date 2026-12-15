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
    assert!(browser.get_text("/book").await.contains("Szia, Kiss Anna!"));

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
