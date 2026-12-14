use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub type AppResult<T> = Result<T, AppError>;

/// Egységes hibatípus a handlerekhez. A belső részletek csak a logba
/// kerülnek, a felhasználó általános üzenetet kap.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("nem található")]
    NotFound,
    #[error("{0}")]
    BadRequest(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Template(#[from] askama::Error),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => {
                (StatusCode::NOT_FOUND, "A keresett oldal nem található.").into_response()
            }
            Self::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
            err => {
                tracing::error!(error = ?err, "belső hiba");
                (StatusCode::INTERNAL_SERVER_ERROR, "Belső hiba történt.").into_response()
            }
        }
    }
}
