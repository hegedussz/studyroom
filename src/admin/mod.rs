//! Adminisztráció: termek, helyek, szabályok, statisztika.
//!
//! US-30..34. Itt csak a felület van; az adatokat a felelős modul kezeli.

mod closures;
mod policy;
mod rooms;
mod seats;
mod stats;

use axum::{
    Router,
    extract::Request,
    middleware::{Next, from_fn_with_state},
    response::{Redirect, Response},
    routing::get,
};

use crate::{
    AppState,
    auth::User,
    web::{AppError, AppResult},
};

/// Minden `/admin` útvonal csak `admin` szerepkörrel érhető el.
pub fn routes(state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/admin", get(|| async { Redirect::to("/admin/rooms") }))
        .merge(rooms::routes())
        .merge(seats::routes())
        .merge(closures::routes())
        .merge(policy::routes())
        .merge(stats::routes())
        .route_layer(from_fn_with_state(state.clone(), require_admin))
}

async fn require_admin(user: User, request: Request, next: Next) -> AppResult<Response> {
    if !user.is_admin() {
        return Err(AppError::Forbidden);
    }
    Ok(next.run(request).await)
}
