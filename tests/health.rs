mod common;

use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use sqlx::PgPool;
use tower::ServiceExt;

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn healthz_ok_when_db_is_up(db: PgPool) {
    let app = common::app(db);

    let res = app
        .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(res.status(), 200);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"ok");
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
