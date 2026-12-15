//! Foglalási logika: foglalás, lemondás, saját foglalások, automatikus helyválasztás.
//!
//! US-12..16 – a szabályok (BR-1..8) a `docs/01-kovetelmenyek.md`-ben.

use askama::Template;
use axum::{Router, middleware::from_fn_with_state, response::Html, routing::get};

use crate::{
    AppState,
    auth::{User, require_complete_profile},
    web::{AppResult, render},
};

/// Minden foglalási útvonal csak kitöltött profillal érhető el (BR-6).
pub fn routes(state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/book", get(book))
        .route_layer(from_fn_with_state(state.clone(), require_complete_profile))
}

#[derive(Template)]
#[template(path = "book.html")]
struct BookTemplate {
    user: User,
}

async fn book(user: User) -> AppResult<Html<String>> {
    render(&BookTemplate { user })
}
