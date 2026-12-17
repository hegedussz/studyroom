use askama::Template;
use axum::{
    http::{StatusCode, header::RETRY_AFTER},
    response::{Html, IntoResponse, Redirect, Response},
};

#[derive(Template)]
#[template(path = "error.html")]
struct ErrorTemplate<'a> {
    message: &'a str,
}

fn page(status: StatusCode, message: &str) -> Response {
    match (ErrorTemplate { message }).render() {
        Ok(html) => (status, Html(html)).into_response(),
        Err(_) => (status, message.to_owned()).into_response(),
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// Egységes hibatípus a handlerekhez. A belső részletek csak a logba
/// kerülnek, a felhasználó általános üzenetet kap.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("nem található")]
    NotFound,
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Conflict(String),
    /// Ennyi idő múlva próbálkozhat újra.
    #[error("túl sok kérés")]
    TooManyRequests(std::time::Duration),
    #[error("nincs jogosultság")]
    Forbidden,
    /// Nincs belépve: a kezdőlapra irányítjuk, ott vannak a belépés gombok.
    #[error("bejelentkezés szükséges")]
    Unauthenticated,
    #[error(transparent)]
    Session(#[from] tower_sessions::session::Error),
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
            Self::NotFound => page(StatusCode::NOT_FOUND, "A keresett oldal nem található."),
            Self::Forbidden => page(
                StatusCode::FORBIDDEN,
                "Ehhez az oldalhoz nincs jogosultságod.",
            ),
            Self::BadRequest(msg) => page(StatusCode::BAD_REQUEST, &msg),
            Self::Conflict(msg) => page(StatusCode::CONFLICT, &msg),
            Self::TooManyRequests(wait) => {
                let seconds = wait.as_secs() + 1;
                let message = format!(
                    "Túl sok foglalási kérést küldtél. Próbáld újra {seconds} másodperc múlva!"
                );
                let headers = [(RETRY_AFTER, seconds.to_string())];
                (headers, page(StatusCode::TOO_MANY_REQUESTS, &message)).into_response()
            }
            Self::Unauthenticated => Redirect::to("/").into_response(),
            err => {
                tracing::error!(error = ?err, "belső hiba");
                page(StatusCode::INTERNAL_SERVER_ERROR, "Belső hiba történt.")
            }
        }
    }
}
