use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use sqlx::PgPool;
use studyroom::AppState;
use tower::ServiceExt;

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn healthz_ok_when_db_is_up(db: PgPool) {
    let app = studyroom::app(AppState { db });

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
    let app = studyroom::app(AppState { db });

    let res = app
        .oneshot(Request::get("/").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(res.status(), 200);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(std::str::from_utf8(&body).unwrap().contains("StudyRoom"));
}
