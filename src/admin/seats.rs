//! Helyek elhelyezése az alaprajzon (US-31).

use std::collections::HashSet;

use askama::Template;
use axum::{
    Form, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;
use sqlx::types::Uuid;

use crate::{
    AppState,
    auth::User,
    rooms::{
        FEATURES,
        edit::{self, EditSeat, RoomData, SeatData, SeatError},
    },
    web::{AppError, AppResult, render},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/rooms/{id}/seats", get(seats_page).post(save))
        .route("/admin/rooms/{id}/seats/{seat}/delete", post(delete))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SeatForm {
    /// Üres: új hely.
    seat: String,
    label: String,
    x: String,
    y: String,
    active: Option<String>,
    quiet: Option<String>,
    power: Option<String>,
    window: Option<String>,
    monitor: Option<String>,
    accessible: Option<String>,
}

impl SeatForm {
    fn from_seat(seat: &EditSeat) -> Self {
        let has = |name: &str| {
            seat.features
                .iter()
                .any(|f| f == name)
                .then(|| "1".to_owned())
        };
        Self {
            seat: seat.id.to_string(),
            label: seat.label.clone(),
            x: seat.x.to_string(),
            y: seat.y.to_string(),
            active: seat.active.then(|| "1".into()),
            quiet: has("quiet"),
            power: has("power"),
            window: has("window"),
            monitor: has("monitor"),
            accessible: has("accessible"),
        }
    }

    fn features(&self) -> HashSet<&'static str> {
        [
            ("quiet", &self.quiet),
            ("power", &self.power),
            ("window", &self.window),
            ("monitor", &self.monitor),
            ("accessible", &self.accessible),
        ]
        .into_iter()
        .filter(|(_, v)| v.is_some())
        .map(|(name, _)| name)
        .collect()
    }

    fn validate(&self) -> Result<SeatData, String> {
        let label = self.label.trim();
        if label.is_empty() || label.chars().count() > 6 {
            return Err("A címke 1–6 karakter legyen, hogy kiférjen az alaprajzon.".into());
        }
        let (Ok(x), Ok(y)) = (self.x.trim().parse(), self.y.trim().parse()) else {
            return Err(
                "Jelöld ki a hely pontját az alaprajzon, vagy add meg az x és y értéket.".into(),
            );
        };
        let chosen = self.features();
        Ok(SeatData {
            label: label.into(),
            x,
            y,
            features: FEATURES
                .iter()
                .filter(|(name, _)| chosen.contains(name))
                .map(|(name, _)| (*name).to_owned())
                .collect(),
            active: self.active.is_some(),
        })
    }
}

#[derive(Template)]
#[template(path = "admin/seats.html")]
struct SeatsTemplate {
    user: User,
    id: Uuid,
    room: RoomData,
    seats: Vec<EditSeat>,
    form: SeatForm,
    error: Option<String>,
    features: &'static [(&'static str, &'static str)],
}

impl SeatsTemplate {
    /// A szerkesztett hely jelölője; hibás vagy üres koordinátánál nincs.
    fn marker(&self) -> Option<(f32, f32)> {
        Some((self.form.x.parse().ok()?, self.form.y.parse().ok()?))
            .filter(|(x, y): &(f32, f32)| x.is_finite() && y.is_finite())
    }

    fn is_edited(&self, seat: &EditSeat) -> bool {
        seat.id.to_string() == self.form.seat
    }

    fn checked(&self, feature: &str) -> bool {
        self.form.features().contains(feature)
    }
}

async fn page(
    state: &AppState,
    user: User,
    id: Uuid,
    form: SeatForm,
    error: Option<String>,
) -> AppResult<Response> {
    let room = edit::get(&state.db, id).await?.ok_or(AppError::NotFound)?;
    let status = if error.is_some() {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        StatusCode::OK
    };
    let html = render(&SeatsTemplate {
        user,
        id,
        room,
        seats: edit::seats(&state.db, id).await?,
        form,
        error,
        features: &FEATURES,
    })?;
    Ok((status, html).into_response())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct SeatQuery {
    seat: String,
}

async fn seats_page(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
    Query(q): Query<SeatQuery>,
) -> AppResult<Response> {
    let form = if q.seat.is_empty() {
        SeatForm {
            active: Some("1".into()),
            ..SeatForm::default()
        }
    } else {
        let seats = edit::seats(&state.db, id).await?;
        let seat = seats.iter().find(|s| s.id.to_string() == q.seat);
        SeatForm::from_seat(seat.ok_or(AppError::NotFound)?)
    };
    page(&state, user, id, form, None).await
}

async fn save(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
    Form(form): Form<SeatForm>,
) -> AppResult<Response> {
    let seat_id = match form.seat.as_str() {
        "" => None,
        s => Some(s.parse().map_err(|_| AppError::NotFound)?),
    };
    let error = match form.validate() {
        Ok(seat) => match edit::save_seat(&state.db, id, seat_id, &seat).await {
            Ok(()) => {
                tracing::info!(room_id = %id, admin_id = %user.id, "hely mentve");
                return Ok(Redirect::to(&format!("/admin/rooms/{id}/seats")).into_response());
            }
            Err(SeatError::NotFound) => return Err(AppError::NotFound),
            Err(SeatError::Database(err)) => return Err(err.into()),
            Err(err) => err.to_string(),
        },
        Err(err) => err,
    };
    page(&state, user, id, form, Some(error)).await
}

async fn delete(
    State(state): State<AppState>,
    user: User,
    Path((id, seat)): Path<(Uuid, Uuid)>,
) -> AppResult<Redirect> {
    match edit::delete_seat(&state.db, id, seat).await {
        Ok(()) => {
            tracing::info!(seat_id = %seat, admin_id = %user.id, "hely törölve");
            Ok(Redirect::to(&format!("/admin/rooms/{id}/seats")))
        }
        Err(SeatError::NotFound) => Err(AppError::NotFound),
        Err(SeatError::Database(err)) => Err(err.into()),
        Err(err) => Err(AppError::Conflict(err.to_string())),
    }
}
