//! Munkamenetek PostgreSQL-ben, és a belépett felhasználó extractora.

use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts},
    http::request::Parts,
};
use sqlx::{PgPool, types::Uuid};
use time::Duration;
use tower_sessions::{Expiry, Session, SessionManagerLayer, cookie::SameSite};
use tower_sessions_sqlx_store::PostgresStore;

use super::User;
use crate::{AppState, web::AppError};

pub(super) const USER_ID: &str = "user_id";
pub(super) const ID_TOKEN: &str = "id_token";
pub(super) const PENDING_LOGIN: &str = "pending_login";

const LIFETIME: Duration = Duration::hours(8);

/// HttpOnly, `SameSite=Lax`, HTTPS alatt `Secure` süti (NFR-3).
pub fn layer(db: PgPool, secure: bool) -> SessionManagerLayer<PostgresStore> {
    let store = PostgresStore::new(db)
        .with_schema_name("public")
        .and_then(|s| s.with_table_name("sessions"))
        .expect("érvényes tábla- és sémanév");
    SessionManagerLayer::new(store)
        .with_name("studyroom_session")
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        .with_secure(secure)
        .with_expiry(Expiry::OnInactivity(LIFETIME))
}

/// Háttérfeladat: óránként törli a lejárt munkameneteket.
pub async fn delete_expired(db: PgPool) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        tick.tick().await;
        if let Err(err) = sqlx::query!("DELETE FROM sessions WHERE expiry_date < now()")
            .execute(&db)
            .await
        {
            tracing::warn!(error = %err, "a lejárt munkamenetek törlése sikertelen");
        }
    }
}

async fn current_user(parts: &mut Parts, state: &AppState) -> Result<Option<User>, AppError> {
    let session = <Session as FromRequestParts<AppState>>::from_request_parts(parts, state)
        .await
        .map_err(|(_, msg)| anyhow::anyhow!(msg))?;
    match session.get::<Uuid>(USER_ID).await? {
        Some(id) => Ok(User::find(&state.db, id).await?),
        None => Ok(None),
    }
}

/// `user: User` a handlerben: csak belépve érhető el.
impl FromRequestParts<AppState> for User {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        current_user(parts, state)
            .await?
            .ok_or(AppError::Unauthenticated)
    }
}

/// `user: Option<User>`: nyilvános oldal, amely belépve mást mutat.
impl OptionalFromRequestParts<AppState> for User {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Option<Self>, AppError> {
        current_user(parts, state).await
    }
}
