//! Saját fiók törlése (NFR-4).

use askama::Template;
use axum::{
    Router,
    extract::State,
    response::{Html, Redirect},
    routing::get,
};
use sqlx::{PgPool, types::Uuid};
use time::OffsetDateTime;
use tower_sessions::Session;

use super::{User, routes::end_session};
use crate::{
    AppState, booking,
    web::{AppResult, render},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/profile/delete", get(confirm).post(delete))
}

#[derive(Template)]
#[template(path = "delete.html")]
struct DeleteTemplate {
    user: User,
    /// Ennyi érvényes foglalás szűnik meg.
    active: i64,
}

async fn confirm(State(state): State<AppState>, user: User) -> AppResult<Html<String>> {
    let active = booking::count_active(&state.db, user.id, OffsetDateTime::now_utc()).await?;
    render(&DeleteTemplate { user, active })
}

async fn delete(
    State(state): State<AppState>,
    user: User,
    session: Session,
) -> AppResult<Redirect> {
    if let Some(subject) = delete_user(&state.db, user.id, OffsetDateTime::now_utc()).await? {
        // A Keycloak-fiók törléséhez kell (docs/04-telepites.md).
        tracing::info!(user_id = %user.id, %subject, "fiók törölve");
    }
    end_session(&state, session).await
}

/// Törli a felhasználót; visszaadja a Keycloak-azonosítóját. A korábbi
/// foglalásai név nélkül megmaradnak a statisztikához.
async fn delete_user(db: &PgPool, id: Uuid, now: OffsetDateTime) -> sqlx::Result<Option<String>> {
    let mut tx = db.begin().await?;
    // Előbb a foglalások, mint a lemondásnál és a lezárásnál, különben holtpont
    // lehetne; a zárolás után pedig az időközben létrejöttek.
    booking::release_all(&mut tx, id, now).await?;
    sqlx::query!("SELECT id FROM users WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *tx)
        .await?;
    booking::release_all(&mut tx, id, now).await?;
    let subject = sqlx::query_scalar!(
        "DELETE FROM users WHERE id = $1 RETURNING external_subject",
        id
    )
    .fetch_optional(&mut *tx)
    .await?;
    // A munkamenet bináris adatában a felhasználó azonosítója szövegként szerepel;
    // a benne lévő id_token nevet és e-mail-címet is tartalmaz.
    sqlx::query!(
        "DELETE FROM sessions WHERE position(convert_to($1, 'UTF8') IN data) > 0",
        id.to_string()
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(subject)
}
