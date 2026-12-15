//! Termek és helyek lezárása (US-32).

use askama::Template;
use axum::{
    Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;
use sqlx::types::Uuid;
use time::OffsetDateTime;

use crate::{
    AppState,
    auth::User,
    booking::closure::{Closed, Closure, Target, close, closures, reopen},
    rooms::edit::{self, EditSeat, RoomSummary},
    slot::{Period, parse_local},
    web::{AppError, AppResult, render},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/closures", get(show).post(create))
        .route("/admin/closures/{id}/delete", post(delete))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ClosureForm {
    /// `room-<id>` vagy `seat-<id>`
    target: String,
    from: String,
    to: String,
    reason: String,
    /// Ennyi foglalás törlését hagyta jóvá az adminisztrátor.
    confirm: String,
}

impl ClosureForm {
    fn validate(&self, now: OffsetDateTime) -> Result<(Target, Period), &'static str> {
        let target = match self.target.split_once('-') {
            Some(("room", id)) => id.parse().ok().map(Target::Room),
            Some(("seat", id)) => id.parse().ok().map(Target::Seat),
            _ => None,
        }
        .ok_or("Válaszd ki, mit szeretnél lezárni.")?;
        let (Some(start), Some(end)) = (parse_local(&self.from), parse_local(&self.to)) else {
            return Err("Add meg a lezárás kezdetét és végét.");
        };
        if start >= end {
            return Err("A lezárás vége legyen későbbi, mint a kezdete.");
        }
        if end <= now {
            return Err("A lezárás vége már elmúlt.");
        }
        let length = self.reason.trim().chars().count();
        if !(1..=200).contains(&length) {
            return Err(
                "Add meg az indokot (legfeljebb 200 karakter); az érintettek is megkapják.",
            );
        }
        Ok((target, Period { start, end }))
    }
}

#[derive(Template)]
#[template(path = "admin/closures.html")]
struct ClosuresTemplate {
    user: User,
    closures: Vec<Closure>,
    rooms: Vec<(RoomSummary, Vec<EditSeat>)>,
    form: ClosureForm,
    error: Option<String>,
    /// Jóváhagyásra vár: ennyi foglalás törlődne.
    affected: Option<usize>,
}

async fn page(
    state: &AppState,
    user: User,
    form: ClosureForm,
    error: Option<String>,
    affected: Option<usize>,
) -> AppResult<Response> {
    let now = OffsetDateTime::now_utc();
    let mut rooms = Vec::new();
    for room in edit::list(&state.db, now).await? {
        let seats = edit::seats(&state.db, room.id).await?;
        rooms.push((room, seats));
    }
    let status = match (&error, affected) {
        (Some(_), _) => StatusCode::UNPROCESSABLE_ENTITY,
        (None, Some(_)) => StatusCode::CONFLICT,
        (None, None) => StatusCode::OK,
    };
    let html = render(&ClosuresTemplate {
        user,
        closures: closures(&state.db, now).await?,
        rooms,
        form,
        error,
        affected,
    })?;
    Ok((status, html).into_response())
}

async fn show(State(state): State<AppState>, user: User) -> AppResult<Response> {
    page(&state, user, ClosureForm::default(), None, None).await
}

async fn create(
    State(state): State<AppState>,
    user: User,
    Form(form): Form<ClosureForm>,
) -> AppResult<Response> {
    let now = OffsetDateTime::now_utc();
    let (target, period) = match form.validate(now) {
        Ok(valid) => valid,
        Err(err) => return page(&state, user, form, Some(err.into()), None).await,
    };
    let confirmed = form.confirm.parse().unwrap_or(0);
    match close(
        &state.db,
        target,
        period,
        form.reason.trim(),
        confirmed,
        now,
    )
    .await?
    {
        Closed::Done(cancelled) => {
            tracing::info!(?target, cancelled, admin_id = %user.id, "lezárás");
            Ok(Redirect::to("/admin/closures").into_response())
        }
        Closed::Unconfirmed(affected) => page(&state, user, form, None, Some(affected)).await,
        Closed::NotFound => Err(AppError::NotFound),
    }
}

async fn delete(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
) -> AppResult<Redirect> {
    if !reopen(&state.db, id).await? {
        return Err(AppError::NotFound);
    }
    tracing::info!(closure_id = %id, admin_id = %user.id, "lezárás feloldva");
    Ok(Redirect::to("/admin/closures"))
}
