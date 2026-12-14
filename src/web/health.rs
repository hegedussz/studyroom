use axum::{Router, extract::State, http::StatusCode, routing::get};

use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new().route("/healthz", get(healthz))
}

/// Docker healthcheck: 200, ha az adatbázis is elérhető, különben 503.
async fn healthz(State(state): State<AppState>) -> (StatusCode, &'static str) {
    match sqlx::query("SELECT 1").execute(&state.db).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(err) => {
            tracing::warn!(error = %err, "healthz: az adatbázis nem érhető el");
            (StatusCode::SERVICE_UNAVAILABLE, "db unavailable")
        }
    }
}
