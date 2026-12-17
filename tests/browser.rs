//! Böngészős tesztek: alaprajz-szerkesztő (US-30, US-31) és megjelenés (NFR-8).
//!
//! Chrome és Node kell hozzájuk, ezért külön kell indítani őket:
//! `npm ci --prefix tests/browser && cargo test --test browser -- --ignored`.
//! A `CHROME` változó egy nem szabványos helyen lévő böngészőre mutathat.

mod common;

use common::{browser, location};
use sqlx::PgPool;
use studyroom::rooms::seed_demo;

/// Elindítja az alkalmazást a mintatermekkel, és lefuttat rajta egy szkriptet adminként.
async fn run(db: PgPool, script: &'static str) {
    seed_demo(&db).await.unwrap();
    let mut admin = browser(&db, "admin", "ADM001").await;
    sqlx::query("UPDATE users SET role = 'admin'")
        .execute(&db)
        .await
        .unwrap();
    let reservation: sqlx::types::Uuid = sqlx::query_scalar(
        "INSERT INTO reservations (user_id, seat_id, period)
         SELECT u.id, s.id, tstzrange(now() + interval '1 day', now() + interval '25 hours')
         FROM users u, seats s WHERE s.label = 'A1' RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    // Korábbi foglalás egy asztal mellett.
    sqlx::query(
        "INSERT INTO reservations (user_id, seat_id, period)
         SELECT u.id, s.id, tstzrange(now() - interval '2 hours', now() - interval '1 hour')
         FROM users u, seats s WHERE s.label = 'S1-1'",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO closures (room_id, period, reason)
         SELECT id, tstzrange(now() + interval '3 days', now() + interval '4 days'), 'Festés'
         FROM rooms",
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(location(&admin.get("/").await), "/book");

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://localhost:{}", listener.local_addr().unwrap().port());
    let app = common::app(db.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let status = tokio::task::spawn_blocking(move || {
        std::process::Command::new("node")
            .arg(format!("tests/browser/{script}"))
            .env("BASE_URL", url)
            .env("COOKIE", admin.cookie.unwrap())
            .env("RESERVATION", reservation.to_string())
            .status()
            .expect("a Node nem indítható")
    })
    .await
    .unwrap();
    assert!(status.success());
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
#[ignore = "böngésző kell hozzá"]
async fn plan_is_drawn_saved_and_reopened(db: PgPool) {
    run(db, "plan-editor.mjs").await;
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
#[ignore = "böngésző kell hozzá"]
async fn pages_are_accessible_and_fit_small_screens(db: PgPool) {
    run(db, "pages.mjs").await;
}
