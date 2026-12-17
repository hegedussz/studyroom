use axum::{
    Router,
    extract::{Query, State},
    response::Redirect,
    routing::{get, post},
};
use serde::Deserialize;
use tower_sessions::Session;

use super::{
    LoginError, Provider,
    oidc::PendingLogin,
    session::{ID_TOKEN, PENDING_LOGIN, USER_ID},
    sign_in,
};
use crate::{
    AppState,
    web::{AppError, AppResult},
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/logout", post(logout))
        .merge(super::profile::routes())
        .merge(super::delete::routes())
}

#[derive(Deserialize)]
struct LoginQuery {
    idp: String,
}

async fn login(
    State(state): State<AppState>,
    session: Session,
    Query(query): Query<LoginQuery>,
) -> AppResult<Redirect> {
    let provider = Provider::parse(&query.idp)
        .filter(|p| state.oidc.providers().contains(p))
        .ok_or_else(|| AppError::BadRequest("Ismeretlen belépési mód.".into()))?;
    let (url, pending) = state.oidc.begin(provider).await?;
    session.insert(PENDING_LOGIN, pending).await?;
    Ok(Redirect::to(url.as_str()))
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

async fn callback(
    State(state): State<AppState>,
    session: Session,
    Query(query): Query<CallbackQuery>,
) -> AppResult<Redirect> {
    let retry = || AppError::BadRequest("A belépés megszakadt vagy lejárt. Próbáld újra!".into());

    // Egyszer használatos: sikertelen kísérlet után is újra kell kezdeni.
    let pending = session
        .remove::<PendingLogin>(PENDING_LOGIN)
        .await?
        .ok_or_else(retry)?;
    if !pending.matches_state(query.state.as_deref().unwrap_or_default()) {
        return Err(retry());
    }
    if let Some(error) = query.error {
        tracing::info!(%error, "az identity broker elutasította a belépést");
        return Err(retry());
    }
    let (identity, id_token) = state
        .oidc
        .finish(query.code.ok_or_else(retry)?, pending)
        .await?;

    let user = sign_in(&state.db, &identity).await.map_err(|err| match err {
        LoginError::EmailTaken => AppError::Conflict(
            "Ezzel az e-mail-címmel már van fiók. Lépj be azzal a móddal, amelyet korábban használtál!"
                .into(),
        ),
        LoginError::NeptunTaken => AppError::Conflict(
            "A Neptun-kódodhoz már tartozik egy másik fiók. Kérd az üzemeltető segítségét!".into(),
        ),
        LoginError::Database(err) => err.into(),
    })?;

    session.cycle_id().await?; // session fixation ellen
    session.insert(USER_ID, user.id).await?;
    session.insert(ID_TOKEN, id_token).await?;
    tracing::info!(user_id = %user.id, provider = identity.provider.as_str(), "belépés");
    Ok(Redirect::to("/book")) // hiányos profillal onnan az adatbekérőre jut
}

async fn logout(State(state): State<AppState>, session: Session) -> AppResult<Redirect> {
    end_session(&state, session).await
}

/// A helyi session akkor is törlődik, ha a Keycloak nem érhető el.
pub(super) async fn end_session(state: &AppState, session: Session) -> AppResult<Redirect> {
    let id_token = session.get::<String>(ID_TOKEN).await?;
    session.flush().await?;
    let Some(id_token) = id_token else {
        return Ok(Redirect::to("/"));
    };
    match state.oidc.logout_url(&id_token).await {
        Ok(url) => Ok(Redirect::to(url.as_str())),
        Err(err) => {
            tracing::warn!(error = ?err, "a Keycloak-session lezárása sikertelen");
            Ok(Redirect::to("/"))
        }
    }
}
