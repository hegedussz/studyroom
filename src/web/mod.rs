//! Webréteg: router, handlerek, Askama sablonok, hibakezelés.
//!
//! Új modul route-jai a saját `routes()` függvényükkel kerülnek be a
//! [`app`] routerbe (`.merge(...)`), hogy a modulok egymástól függetlenül
//! fejleszthetők legyenek.

mod error;
mod health;
mod pages;

use axum::Router;
use tower_http::{services::ServeDir, trace::TraceLayer};

pub use error::{AppError, AppResult};
pub use pages::render;

use crate::AppState;

/// A teljes alkalmazás routere.
pub fn app(state: AppState) -> Router {
    Router::new()
        .merge(health::routes())
        .merge(pages::routes())
        .nest_service("/static", ServeDir::new("static"))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
