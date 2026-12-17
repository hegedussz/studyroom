//! Webréteg: router, handlerek, Askama sablonok, hibakezelés.
//!
//! Új modul route-jai a saját `routes()` függvényükkel kerülnek be a
//! [`app`] routerbe (`.merge(...)`), hogy a modulok egymástól függetlenül
//! fejleszthetők legyenek.

mod error;
mod health;
mod pages;
mod request_id;

use axum::{
    Router,
    http::{HeaderValue, header::CACHE_CONTROL},
    middleware::from_fn,
};
use tower_http::{
    csrf::CsrfLayer, services::ServeDir, set_header::SetResponseHeaderLayer, trace::TraceLayer,
};

pub use error::{AppError, AppResult};
pub use pages::render;

use crate::{AppState, admin, auth, booking};

/// A böngésző minden betöltéskor rákérdez, változott-e a fájl (304, ha nem):
/// élesítés után a régi szkript nem futhat az új oldallal.
fn static_files() -> Router<AppState> {
    Router::new()
        .fallback_service(ServeDir::new("static"))
        .layer(SetResponseHeaderLayer::overriding(
            CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        ))
}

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
        .nest("/static", static_files())
        .layer(TraceLayer::new_for_http())
        .layer(from_fn(request_id::request_id))
        .with_state(state)
}
