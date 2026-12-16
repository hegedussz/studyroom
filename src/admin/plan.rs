//! Alaprajz és helyek szerkesztése egy közös rajzon (US-30, US-31).

use askama::Template;
use axum::{
    Form, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use serde::Deserialize;
use sqlx::types::Uuid;

use crate::{
    AppState,
    auth::User,
    rooms::{
        FEATURES,
        edit::{self, PlanError, SeatData},
        plan,
    },
    web::{AppError, AppResult, render},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/admin/rooms/{id}/plan", get(plan_page).post(save))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PlanForm {
    version: String,
    /// SVG-elemek.
    plan: String,
    /// A helyek JSON-tömbje.
    seats: String,
}

#[derive(Debug, Deserialize)]
struct SeatInput {
    id: Option<Uuid>,
    label: String,
    x: f32,
    y: f32,
    features: Vec<String>,
    active: bool,
}

impl SeatInput {
    fn validate(self) -> Result<SeatData, String> {
        let label = self.label.trim();
        if label.is_empty() || label.chars().count() > 6 {
            return Err(format!(
                "Hibás címke: „{label}”. A címke 1–6 karakter legyen, hogy kiférjen az alaprajzon."
            ));
        }
        Ok(SeatData {
            id: self.id,
            label: label.into(),
            x: self.x,
            y: self.y,
            features: FEATURES
                .iter()
                .filter(|(name, _)| self.features.iter().any(|f| f == name))
                .map(|(name, _)| (*name).to_owned())
                .collect(),
            active: self.active,
        })
    }
}

impl PlanForm {
    fn validate(&self) -> Result<(String, Vec<SeatData>), String> {
        let svg = plan::sanitize(&self.plan)?;
        let seats: Vec<SeatInput> =
            serde_json::from_str(&self.seats).map_err(|_| "A helyek adatai hibásak.")?;
        let seats = seats
            .into_iter()
            .map(SeatInput::validate)
            .collect::<Result<_, _>>()?;
        Ok((svg, seats))
    }
}

#[derive(Template)]
#[template(path = "admin/plan.html")]
struct PlanTemplate {
    user: User,
    id: Uuid,
    room_name: String,
    form: PlanForm,
    error: Option<String>,
    saved: bool,
    features: &'static [(&'static str, &'static str)],
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PlanQuery {
    saved: Option<String>,
}

async fn plan_page(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
    Query(q): Query<PlanQuery>,
) -> AppResult<Response> {
    let room = edit::plan(&state.db, id).await?.ok_or(AppError::NotFound)?;
    let form = PlanForm {
        version: room.version(),
        seats: serde_json::to_string(&room.seats).map_err(anyhow::Error::from)?,
        // Soronként egy elem, hogy kódként is olvasható legyen.
        plan: plan::sanitize(&room.svg).unwrap_or(room.svg),
    };
    let html = render(&PlanTemplate {
        user,
        id,
        room_name: room.room_name,
        form,
        error: None,
        saved: q.saved.is_some(),
        features: &FEATURES,
    })?;
    Ok(html.into_response())
}

async fn save(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
    Form(form): Form<PlanForm>,
) -> AppResult<Response> {
    let (status, error) = match form.validate() {
        Ok((svg, seats)) => {
            match edit::save_plan(&state.db, id, &form.version, &svg, &seats).await {
                Ok(()) => {
                    tracing::info!(room_id = %id, admin_id = %user.id, "alaprajz mentve");
                    let next = format!("/admin/rooms/{id}/plan?saved=1");
                    return Ok(Redirect::to(&next).into_response());
                }
                Err(PlanError::NotFound) => return Err(AppError::NotFound),
                Err(PlanError::Database(err)) => return Err(err.into()),
                Err(err @ PlanError::Changed) => (StatusCode::CONFLICT, err.to_string()),
                Err(err) => (StatusCode::UNPROCESSABLE_ENTITY, err.to_string()),
            }
        }
        Err(err) => (StatusCode::UNPROCESSABLE_ENTITY, err),
    };
    // A beküldött rajz marad a szerkesztőben, hogy javítható legyen.
    let room = edit::plan(&state.db, id).await?.ok_or(AppError::NotFound)?;
    let html = render(&PlanTemplate {
        user,
        id,
        room_name: room.room_name,
        form,
        error: Some(error),
        saved: false,
        features: &FEATURES,
    })?;
    Ok((status, html).into_response())
}
