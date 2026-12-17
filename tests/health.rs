mod common;

use std::sync::{Arc, Mutex};

use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use sqlx::PgPool;
use tower::ServiceExt;

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn readiness_depends_on_the_database(db: PgPool) {
    let mut browser = common::Browser::new(common::app(db.clone()));
    assert_eq!(browser.get_text("/healthz").await, "ok");
    assert_eq!(browser.get_text("/readyz").await, "ok");

    db.close().await;
    assert_eq!(browser.get("/healthz").await.status(), 200);
    assert_eq!(browser.get("/readyz").await.status(), 503);
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn log_lines_carry_the_request_id(db: PgPool) {
    let log = Log::default();
    let writer = log.clone();
    // Globálisan: a helyi feliratkozás párhuzamos teszteknél lemaradhat a sorról.
    tracing_subscriber::fmt()
        .json()
        .with_writer(move || writer.clone())
        .init();
    let app = common::app(db.clone());
    db.close().await; // a /readyz így naplóz
    let request = Request::get("/readyz?code=titok")
        .header("x-request-id", "a-kliens-azonositoja")
        .body(Body::empty())
        .unwrap();
    let res = app.oneshot(request).await.unwrap();

    let id = res.headers()["x-request-id"].to_str().unwrap();
    assert_ne!(id, "a-kliens-azonositoja");
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    let line = log
        .lines()
        .find(|l| l.contains("readyz:") && l.contains(id))
        .unwrap();
    let line: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(line["span"]["request_id"], id);
    assert_eq!(line["span"]["path"], "/readyz");
    assert!(!log.contains("titok"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn index_renders(db: PgPool) {
    let app = common::app(db);

    let res = app
        .oneshot(Request::get("/").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(res.status(), 200);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let page = std::str::from_utf8(&body).unwrap();
    assert!(page.contains("StudyRoom – kezdőlap"));
    assert!(page.contains("rel=\"icon\" href=\"/static/img/mark.svg\""));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn logo_is_served_as_an_image(db: PgPool) {
    let res = common::app(db)
        .oneshot(
            Request::get("/static/img/mark.svg")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.headers()["content-type"], "image/svg+xml");
    assert_eq!(res.headers()["cache-control"], "no-cache");
}
