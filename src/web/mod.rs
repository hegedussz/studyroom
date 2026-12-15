//! Webréteg: router, handlerek, Askama sablonok, hibakezelés.
//!
//! Új modul route-jai a saját `routes()` függvényükkel kerülnek be a
//! [`app`] routerbe (`.merge(...)`), hogy a modulok egymástól függetlenül
//! fejleszthetők legyenek.

mod error;
mod health;
mod pages;

use axum::Router;
use tower_http::{csrf::CsrfLayer, services::ServeDir, trace::TraceLayer};

pub use error::{AppError, AppResult};
pub use pages::render;

use crate::{AppState, admin, auth, booking};

/// A teljes alkalmazás routere.
pub fn app(state: AppState) -> Router {
    let sessions = auth::session::layer(state.db.clone(), state.oidc.uses_https());
    Router::new()
        .merge(pages::routes())
        .merge(auth::routes())
        .merge(booking::routes(&state))
        .merge(admin::routes(&state))
        .layer(sessions)
        .layer(CsrfLayer::new()) // NFR-3: idegen oldalról nem küldhető űrlap
        .merge(health::routes())
        .nest_service("/static", ServeDir::new("static"))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
