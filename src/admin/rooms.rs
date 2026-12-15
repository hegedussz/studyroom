//! Termek listája és szerkesztése (US-30).

use std::collections::HashMap;

use askama::Template;
use axum::{
    Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use serde::Deserialize;
use sqlx::types::Uuid;
use time::OffsetDateTime;

use crate::{
    AppState,
    auth::User,
    rooms::{
        edit::{self, Hours, RoomData, RoomSummary},
        plan,
    },
    slot::{WEEKDAYS, hm, parse_hm},
    web::{AppError, AppResult, render},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/rooms", get(list))
        .route("/admin/rooms/new", get(new_page).post(create))
        .route("/admin/rooms/{id}", get(edit_page).post(update))
}

#[derive(Template)]
#[template(path = "admin/rooms.html")]
struct ListTemplate {
    user: User,
    rooms: Vec<RoomSummary>,
}

async fn list(State(state): State<AppState>, user: User) -> AppResult<Html<String>> {
    let rooms = edit::list(&state.db, OffsetDateTime::now_utc()).await?;
    render(&ListTemplate { user, rooms })
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RoomForm {
    name: String,
    building: String,
    floor: String,
    plan: String,
    active: Option<String>,
    /// `opens_1`…`closes_7`
    #[serde(flatten)]
    hours: HashMap<String, String>,
}

impl RoomForm {
    fn empty() -> Self {
        let mut form = Self {
            floor: "0".into(),
            plan: plan::EMPTY_PLAN.into(),
            active: Some("1".into()),
            ..Self::default()
        };
        for day in 1..=5 {
            form.hours.insert(format!("opens_{day}"), "08:00".into());
            form.hours.insert(format!("closes_{day}"), "20:00".into());
        }
        form
    }

    fn from_room(room: RoomData) -> Self {
        let mut hours = HashMap::new();
        for (day, h) in (1..).zip(room.hours) {
            if let Some((opens, closes)) = h {
                hours.insert(format!("opens_{day}"), hm(opens));
                hours.insert(format!("closes_{day}"), hm(closes));
            }
        }
        Self {
            name: room.name,
            building: room.building,
            floor: room.floor.to_string(),
            // Soronként egy elem, hogy szerkeszthető legyen.
            plan: plan::sanitize(&room.floor_plan_svg).unwrap_or(room.floor_plan_svg),
            active: room.active.then(|| "1".into()),
            hours,
        }
    }

    fn hour(&self, field: &str, day: &usize) -> &str {
        self.hours
            .get(&format!("{field}_{day}"))
            .map_or("", String::as_str)
    }

    fn validate(&self) -> Result<RoomData, Vec<String>> {
        let mut errors = Vec::new();
        let mut text = |value: &str, message: &str| {
            let value = value.trim();
            if value.is_empty() || value.chars().count() > 100 {
                errors.push(message.to_owned());
            }
            value.to_owned()
        };
        let name = text(
            &self.name,
            "Add meg a terem nevét (legfeljebb 100 karakter).",
        );
        let building = text(
            &self.building,
            "Add meg az épületet (legfeljebb 100 karakter).",
        );
        let floor = self
            .floor
            .trim()
            .parse()
            .ok()
            .filter(|f| (-9..=99).contains(f));
        if floor.is_none() {
            errors.push("Az emelet egész szám legyen; 0 a földszint, negatív az alagsor.".into());
        }
        let mut hours = Hours::default();
        for (i, name) in WEEKDAYS.iter().enumerate() {
            let (opens, closes) = (self.hour("opens", &(i + 1)), self.hour("closes", &(i + 1)));
            if opens.is_empty() && closes.is_empty() {
                continue;
            }
            match (parse_hm(opens), parse_hm(closes)) {
                (Some(opens), Some(closes)) if opens < closes => hours[i] = Some((opens, closes)),
                _ => errors.push(format!(
                    "Nyitvatartás ({name}): a nyitás legyen korábban, mint a zárás, vagy hagyd mindkettőt üresen."
                )),
            }
        }
        let floor_plan_svg = plan::sanitize(&self.plan).unwrap_or_else(|err| {
            errors.push(err);
            String::new()
        });
        match floor {
            Some(floor) if errors.is_empty() => Ok(RoomData {
                name,
                building,
                floor,
                floor_plan_svg,
                active: self.active.is_some(),
                hours,
            }),
            _ => Err(errors),
        }
    }
}

#[derive(Template)]
#[template(path = "admin/room.html")]
struct RoomTemplate {
    user: User,
    id: Option<Uuid>,
    form: RoomForm,
    errors: Vec<String>,
    weekdays: &'static [&'static str; 7],
}

fn page(user: User, id: Option<Uuid>, form: RoomForm, errors: Vec<String>) -> AppResult<Response> {
    let status = if errors.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::UNPROCESSABLE_ENTITY
    };
    let html = render(&RoomTemplate {
        user,
        id,
        form,
        errors,
        weekdays: &WEEKDAYS,
    })?;
    Ok((status, html).into_response())
}

async fn new_page(user: User) -> AppResult<Response> {
    page(user, None, RoomForm::empty(), Vec::new())
}

async fn edit_page(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    let room = edit::get(&state.db, id).await?.ok_or(AppError::NotFound)?;
    page(user, Some(id), RoomForm::from_room(room), Vec::new())
}

async fn save(
    state: &AppState,
    user: User,
    id: Option<Uuid>,
    form: RoomForm,
) -> AppResult<Response> {
    let room = match form.validate() {
        Ok(room) => room,
        Err(errors) => return page(user, id, form, errors),
    };
    let saved = edit::save(&state.db, id, &room)
        .await?
        .ok_or(AppError::NotFound)?;
    tracing::info!(room_id = %saved, admin_id = %user.id, "terem mentve");
    let next = match id {
        None => format!("/admin/rooms/{saved}/seats"),
        Some(_) => "/admin/rooms".into(),
    };
    Ok(Redirect::to(&next).into_response())
}

async fn create(
    State(state): State<AppState>,
    user: User,
    Form(form): Form<RoomForm>,
) -> AppResult<Response> {
    save(&state, user, None, form).await
}

async fn update(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
    Form(form): Form<RoomForm>,
) -> AppResult<Response> {
    save(&state, user, Some(id), form).await
}
