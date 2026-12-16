//! Az alaprajz-szerkesztő böngészős tesztje (US-30, US-31).
//!
//! Chrome és Node kell hozzá, ezért külön kell indítani:
//! `npm ci --prefix tests/browser && cargo test --test plan_editor -- --ignored`.
//! A `CHROME` változó egy nem szabványos helyen lévő böngészőre mutathat.

mod common;

use common::browser;
use sqlx::PgPool;
use studyroom::rooms::seed_demo;

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
#[ignore = "böngésző kell hozzá"]
async fn plan_is_drawn_saved_and_reopened(db: PgPool) {
    seed_demo(&db).await.unwrap();
    let admin = browser(&db, "admin", "ADM001").await;
    sqlx::query("UPDATE users SET role = 'admin'")
        .execute(&db)
        .await
        .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://localhost:{}", listener.local_addr().unwrap().port());
    let app = common::app(db.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg("tests/browser/plan-editor.mjs")
            .env("BASE_URL", url)
            .env("COOKIE", admin.cookie.unwrap())
            .status()
            .expect("a Node nem indítható")
    })
    .await
    .unwrap();
    assert!(status.success());
}
