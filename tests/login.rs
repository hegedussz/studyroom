//! Belépés és kijelentkezés (US-01, US-04) hamis OIDC-szolgáltatóval.

mod common;

use std::{collections::HashMap, sync::Arc};

use common::{Browser, FakeIdp, location, login, text};
use serde_json::{Value, json};
use sqlx::PgPool;
use studyroom::{
    AppState,
    auth::{Identity, LoginError, Oidc, Provider, sign_in},
    config::OidcConfig,
};
use url::Url;

fn query(url: &str) -> HashMap<String, String> {
    Url::parse(url)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

fn anna() -> Value {
    json!({
        "sub": "kc-anna",
        "idp": "eduid",
        "email": "kiss.anna@example.hu",
        "name": "Anna Kiss",
        "display_name": "Kiss Anna",
        "neptun": "ABC123",
    })
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn login_redirects_to_the_chosen_idp_with_pkce(db: PgPool) {
    let idp = FakeIdp::start().await;
    let mut browser = Browser::new(studyroom::app(common::state(db, &idp.issuer)));

    let res = browser.get("/login?idp=eduid").await;
    let cookie = res.headers()["set-cookie"].to_str().unwrap().to_owned();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));

    let q = query(&location(&res));
    assert_eq!(q["kc_idp_hint"], "eduid");
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["redirect_uri"], "http://localhost:8080/auth/callback");

    let q = query(&location(&browser.get("/login?idp=google").await));
    assert_eq!(q["kc_idp_hint"], "google");
    assert_eq!(browser.get("/login?idp=facebook").await.status(), 400);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn only_enabled_providers_are_offered(db: PgPool) {
    for (providers, eduid, google) in [
        (vec![Provider::Eduid, Provider::Google], true, true),
        (vec![Provider::Google], false, true),
        (vec![], false, false),
    ] {
        let state = AppState {
            db: db.clone(),
            oidc: Arc::new(
                Oidc::new(OidcConfig {
                    providers,
                    ..common::oidc_config("http://127.0.0.1:1/realms/none")
                })
                .unwrap(),
            ),
        };
        let mut browser = Browser::new(studyroom::app(state));
        let page = browser.get_text("/").await;
        assert_eq!(page.contains("Belépés eduID-val"), eduid);
        assert_eq!(page.contains("Belépés Google-fiókkal"), google);
        assert_eq!(page.contains("még nincs beállítva"), !eduid && !google);
        if !eduid {
            assert_eq!(browser.get("/login?idp=eduid").await.status(), 400);
        }
    }
}

/// Google-lal a Neptun-kódot a hallgató adja meg; a tokenben lévő nem számít.
#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn first_google_login_asks_for_the_profile(db: PgPool) {
    let idp = FakeIdp::start().await;
    let mut browser = Browser::new(studyroom::app(common::state(db.clone(), &idp.issuer)));
    let mut claims = anna();
    claims["idp"] = json!("google");
    assert_eq!(login(&mut browser, &idp, claims).await.status(), 303);
    assert_eq!(location(&browser.get("/book").await), "/profile/complete");
    let page = browser.get_text("/profile/complete").await;
    assert!(page.contains("Kiss Anna") && !page.contains("ABC123"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn eduid_login_and_logout(db: PgPool) {
    let idp = FakeIdp::start().await;
    let mut browser = Browser::new(studyroom::app(common::state(db.clone(), &idp.issuer)));

    browser.get("/login?idp=eduid").await;
    let before = browser.cookie.clone();
    let res = login(&mut browser, &idp, anna()).await;
    assert_eq!(res.status(), 303, "{}", text(res).await);
    assert_eq!(location(&res), "/book");
    assert_ne!(browser.cookie, before, "új session-azonosító kell");
    assert!(
        idp.token_request
            .lock()
            .unwrap()
            .iter()
            .any(|(k, _)| k == "code_verifier")
    );

    let page = browser.get_text("/book").await;
    assert!(page.contains(">Kiss Anna</a>"));
    let (neptun, complete): (String, bool) =
        sqlx::query_as("SELECT neptun_code, profile_completed_at IS NOT NULL FROM users")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!((neptun.as_str(), complete), ("ABC123", true));

    // Kijelentkezés: a helyi session és a Keycloak-session is lezárul.
    let old_cookie = browser.cookie.clone();
    let res = browser.send("POST", "/logout").await;
    let url = location(&res);
    assert!(url.starts_with(&format!("{}/logout?", idp.issuer)));
    let q = query(&url);
    assert_eq!(q["post_logout_redirect_uri"], "http://localhost:8080/");
    assert!(!q["id_token_hint"].is_empty());

    browser.cookie = old_cookie; // a régi süti sem érvényes többé
    assert!(browser.get_text("/").await.contains("Belépés eduID-val"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn forged_callbacks_are_rejected(db: PgPool) {
    let idp = FakeIdp::start().await;
    let mut browser = Browser::new(studyroom::app(common::state(db.clone(), &idp.issuer)));

    // Megkezdett belépés nélkül
    let res = browser.get("/auth/callback?code=abc&state=x").await;
    assert_eq!(res.status(), 400);

    // Idegen state; utána a jó state sem használható fel
    let state = query(&location(&browser.get("/login?idp=eduid").await))["state"].clone();
    for s in ["x", &state] {
        let res = browser
            .get(&format!("/auth/callback?code=abc&state={s}"))
            .await;
        assert_eq!(res.status(), 400);
    }

    // Hibás nonce, más kliensnek szóló, lejárt, idegen kiállítójú token
    for (claim, value) in [
        ("nonce", json!("x")),
        ("aud", json!("masik-kliens")),
        ("exp", json!(1)),
        ("iss", json!("http://evil.example")),
    ] {
        let mut claims = anna();
        claims[claim] = value;
        let res = login(&mut browser, &idp, claims).await;
        assert_eq!(res.status(), 500, "{claim}");
    }

    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(users, 0);
    assert!(browser.get_text("/").await.contains("Belépés eduID-val"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn cross_site_logout_is_blocked(db: PgPool) {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    let req = Request::post("/logout")
        .header("host", "localhost:8080")
        .header("sec-fetch-site", "cross-site")
        .header("origin", "http://evil.example")
        .body(Body::empty())
        .unwrap();
    assert_eq!(common::app(db).oneshot(req).await.unwrap().status(), 403);
}

fn identity(subject: &str, provider: Provider, email: &str, neptun: Option<&str>) -> Identity {
    Identity {
        subject: subject.into(),
        provider,
        email: email.into(),
        full_name: "Teszt Elek".into(),
        neptun_code: neptun.map(Into::into),
    }
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn google_login_keeps_user_supplied_data(db: PgPool) {
    let id = identity("g1", Provider::Google, "a@example.com", None);
    let first = sign_in(&db, &id).await.unwrap();
    assert!(!first.is_profile_complete());

    sqlx::query("UPDATE users SET full_name = 'Elek Teszt', profile_completed_at = now()")
        .execute(&db)
        .await
        .unwrap();
    let again = sign_in(&db, &id).await.unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(again.full_name, "Elek Teszt");
    assert!(again.is_profile_complete());
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn eduid_wins_a_self_declared_neptun_code(db: PgPool) {
    let squatter = sign_in(
        &db,
        &identity("g1", Provider::Google, "a@example.com", None),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE users SET neptun_code = 'ABC123', profile_completed_at = now()")
        .execute(&db)
        .await
        .unwrap();

    let owner = identity("e1", Provider::Eduid, "b@example.hu", Some("ABC123"));
    assert!(sign_in(&db, &owner).await.unwrap().is_profile_complete());

    let squatter = studyroom::auth::User::find(&db, squatter.id)
        .await
        .unwrap()
        .unwrap();
    assert!(!squatter.is_profile_complete());
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn same_email_on_another_account_is_a_conflict(db: PgPool) {
    sign_in(
        &db,
        &identity("g1", Provider::Google, "a@example.com", None),
    )
    .await
    .unwrap();
    let err = sign_in(&db, &identity("e1", Provider::Eduid, "A@example.com", None))
        .await
        .unwrap_err();
    assert!(matches!(err, LoginError::EmailTaken));
}

/// Ugyanaz a hallgató új Keycloak-azonosítóval és e-mail-címmel.
#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn verified_neptun_code_on_another_account_is_a_conflict(db: PgPool) {
    let first = identity("e1", Provider::Eduid, "a@example.hu", Some("ABC123"));
    sign_in(&db, &first).await.unwrap();

    let idp = FakeIdp::start().await;
    let mut browser = Browser::new(studyroom::app(common::state(db.clone(), &idp.issuer)));
    let res = login(&mut browser, &idp, anna()).await;
    assert_eq!(res.status(), 409);
    assert!(text(res).await.contains("már tartozik egy másik fiók"));
    assert!(browser.get_text("/").await.contains("Belépés eduID-val"));
}
