use std::{sync::Arc, time::Instant};

use askama::Template;
use axum::{
    Extension, Form, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    middleware::from_fn_with_state,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;
use sqlx::types::Uuid;
use time::{Duration, OffsetDateTime};

use super::{
    BookingError, BookingPolicy, Cancel, Reservation, allocator, cancel as cancel_reservation,
    find, limit::RateLimiter, list_own, reserve,
};
use crate::{
    AppState,
    auth::{User, require_complete_profile},
    notify::{Details, calendar},
    rooms::{self, RoomAvailability, Seat},
    slot::{Slot, duration_hu, iso, to_local},
    web::{AppError, AppResult, render},
};

/// Ennyi foglalást kezdeményezhet egy felhasználó percenként.
const BOOKINGS_PER_MINUTE: usize = 10;

/// Minden foglalási útvonal csak kitöltött profillal érhető el (BR-6).
pub fn routes(state: &AppState) -> Router<AppState> {
    let limiter = RateLimiter::new(BOOKINGS_PER_MINUTE, std::time::Duration::from_secs(60));
    Router::new()
        .route("/book", get(book))
        .route("/reservations", get(my_reservations).post(create))
        .route("/reservations/{id}", get(show))
        .route("/reservations/{id}/cancel", post(cancel))
        .route("/reservations/{id}/foglalas.ics", get(ics))
        .layer(Extension(Arc::new(limiter)))
        .route_layer(from_fn_with_state(state.clone(), require_complete_profile))
}

/// A foglalási oldal teljes állapota az URL-ben van: könyvjelzőzhető, és
/// JavaScript nélkül is működik. A `POST /reservations` ugyanezt kapja.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct BookQuery {
    date: String,
    start: String,
    minutes: String,
    building: String,
    room: String,
    seat: String,
    /// Nem üres: automatikus helyválasztás.
    auto: String,
    quiet: String,
    power: String,
    usb: String,
    ethernet: String,
    window: String,
    any_room: String,
}

impl BookQuery {
    fn fields(&self) -> [(&'static str, &str); 13] {
        [
            ("date", &self.date),
            ("start", &self.start),
            ("minutes", &self.minutes),
            ("building", &self.building),
            ("room", &self.room),
            ("seat", &self.seat),
            ("auto", &self.auto),
            ("quiet", &self.quiet),
            ("power", &self.power),
            ("usb", &self.usb),
            ("ethernet", &self.ethernet),
            ("window", &self.window),
            ("any_room", &self.any_room),
        ]
    }

    /// `/book?…` a megadott mezők cseréjével; az üresek kimaradnak.
    fn url(&self, changes: &[(&str, &str)]) -> String {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (name, value) in self.fields() {
            let value = changes
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(value, |(_, v)| v);
            if !value.is_empty() {
                query.append_pair(name, value);
            }
        }
        format!("/book?{}", query.finish())
    }

    fn room_url(&self, id: &Uuid) -> String {
        self.url(&[("room", &id.to_string()), ("seat", "")])
    }

    fn seat_url(&self, id: &Uuid) -> String {
        self.url(&[("seat", &id.to_string()), ("auto", "")])
    }

    fn mode_url(&self, auto: &str) -> String {
        self.url(&[("auto", auto), ("seat", "")])
    }

    fn wanted(&self) -> Vec<&'static str> {
        [
            ("quiet", &self.quiet),
            ("power", &self.power),
            ("usb", &self.usb),
            ("ethernet", &self.ethernet),
            ("window", &self.window),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(name, _)| name)
        .collect()
    }
}

struct Suggested {
    matched: usize,
    wanted: usize,
}

#[derive(Template)]
#[template(path = "book.html")]
struct BookTemplate {
    user: User,
    q: BookQuery,
    slot: Slot,
    policy: BookingPolicy,
    error: Option<String>,
    min_date: String,
    max_date: String,
    starts: Vec<String>,
    /// (perc, felirat)
    lengths: Vec<(String, String)>,
    buildings: Vec<String>,
    rooms: Vec<RoomAvailability>,
    current: Option<RoomAvailability>,
    selected: Option<Seat>,
    suggested: Option<Suggested>,
}

impl BookTemplate {
    fn is_current(&self, room: &RoomAvailability) -> bool {
        self.current
            .as_ref()
            .is_some_and(|c| c.room.id == room.room.id)
    }

    fn is_selected(&self, seat: &Seat) -> bool {
        self.selected.as_ref().is_some_and(|s| s.id == seat.id)
    }
}

async fn book_page(
    state: &AppState,
    user: User,
    mut q: BookQuery,
    error: Option<String>,
) -> AppResult<Html<String>> {
    let policy = BookingPolicy::load(&state.db).await?;
    let now = OffsetDateTime::now_utc();
    let default = policy.default_slot(now);
    let requested = !q.date.is_empty();
    let parsed = Slot::parse(&q.date, &q.start, &q.minutes);
    let slot = parsed.unwrap_or(default);
    let error = error.or_else(|| {
        if requested && parsed.is_none() {
            return Some("Érvénytelen időpont.".into());
        }
        policy.validate(&slot, now).err()
    });
    q.date = slot.date_iso();
    q.start = slot.start_hm();
    q.minutes = slot.minutes.to_string();

    let mut rooms = rooms::availability(&state.db, &slot).await?;
    if policy.validate(&slot, now).is_err() {
        // Szabálytalan sávban egy hely se látszódjon foglalhatónak.
        for seat in rooms.iter_mut().flat_map(|r| &mut r.seats) {
            seat.free = false;
        }
    }
    let mut buildings: Vec<_> = rooms.iter().map(|r| r.room.building.clone()).collect();
    buildings.dedup();
    if buildings.contains(&q.building) {
        rooms.retain(|r| r.room.building == q.building);
    } else {
        q.building.clear();
    }

    let mut current = rooms
        .iter()
        .find(|r| r.room.id.to_string() == q.room)
        .or(rooms.first());
    let mut selected = None;
    let mut suggested = None;
    if q.auto == "go" {
        let candidates = rooms
            .iter()
            .filter(|r| !q.any_room.is_empty() || current.is_some_and(|c| c.room.id == r.room.id));
        if let Some(s) = allocator::suggest(candidates, &q.wanted()) {
            selected = Some(s.seat.clone());
            suggested = Some(Suggested {
                matched: s.matched,
                wanted: s.wanted,
            });
            current = Some(s.room);
        }
    } else if let Some(room) = current {
        selected = room
            .seats
            .iter()
            .find(|s| s.free && s.id.to_string() == q.seat)
            .cloned();
    }
    let current = current.cloned();
    q.room = current
        .as_ref()
        .map(|r| r.room.id.to_string())
        .unwrap_or_default();

    let today = to_local(now).date();
    let grid = policy.grid_minutes;
    render(&BookTemplate {
        user,
        slot,
        error,
        min_date: iso(today),
        max_date: iso(today + Duration::days(policy.max_days_ahead)),
        starts: (0..24 * 60 / grid)
            .map(|i| format!("{:02}:{:02}", i * grid / 60, i * grid % 60))
            .filter(|s| ("06:00".."22:00").contains(&s.as_str()) || *s == q.start)
            .collect(),
        lengths: (1..=policy.max_minutes / grid)
            .map(|i| ((i * grid).to_string(), duration_hu(i * grid)))
            .collect(),
        policy,
        buildings,
        rooms,
        current,
        selected,
        suggested,
        q,
    })
}

async fn book(
    State(state): State<AppState>,
    user: User,
    Query(q): Query<BookQuery>,
) -> AppResult<Html<String>> {
    book_page(&state, user, q, None).await
}

async fn create(
    State(state): State<AppState>,
    Extension(limiter): Extension<Arc<RateLimiter>>,
    user: User,
    Form(mut q): Form<BookQuery>,
) -> AppResult<Response> {
    limiter
        .check(user.id, Instant::now())
        .map_err(AppError::TooManyRequests)?;
    let (Some(slot), Ok(seat)) = (
        Slot::parse(&q.date, &q.start, &q.minutes),
        q.seat.parse::<Uuid>(),
    ) else {
        return Err(AppError::BadRequest("Hiányos foglalási adatok.".into()));
    };
    let policy = BookingPolicy::load(&state.db).await?;
    let now = OffsetDateTime::now_utc();
    let err = match reserve(&state.db, &policy, user.id, seat, &slot, now).await {
        Ok(id) => {
            tracing::info!(reservation_id = %id, "foglalás");
            return Ok(Redirect::to(&format!("/reservations/{id}")).into_response());
        }
        Err(BookingError::Database(err)) => return Err(err.into()),
        Err(err) => err,
    };
    let status = match err {
        BookingError::Policy(_) => StatusCode::UNPROCESSABLE_ENTITY,
        BookingError::SeatNotFound => StatusCode::NOT_FOUND,
        _ => StatusCode::CONFLICT,
    };
    // Friss alaprajz; automatikus módban egyben a következő legjobb javaslat.
    q.seat.clear();
    let page = book_page(&state, user, q, Some(err.to_string())).await?;
    Ok((status, page).into_response())
}

/// Naptárfájl; csak a foglalás tulajdonosának.
async fn ics(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
) -> AppResult<Response> {
    let details = Details::find(&state.db, id)
        .await?
        .filter(|d| d.email == user.email)
        .ok_or(AppError::NotFound)?;
    let headers = [(header::CONTENT_TYPE, "text/calendar; charset=utf-8")];
    Ok((headers, calendar(&details, OffsetDateTime::now_utc())).into_response())
}

#[derive(Template)]
#[template(path = "reservation.html")]
struct ReservationTemplate {
    user: User,
    now: OffsetDateTime,
    r: Reservation,
}

/// Egy foglalás visszaigazoló oldala, a lemondás gombbal.
async fn show(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
) -> AppResult<Html<String>> {
    let r = find(&state.db, user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    render(&ReservationTemplate {
        user,
        now: OffsetDateTime::now_utc(),
        r,
    })
}

async fn cancel(
    State(state): State<AppState>,
    user: User,
    Path(id): Path<Uuid>,
) -> AppResult<Redirect> {
    match cancel_reservation(&state.db, user.id, id, OffsetDateTime::now_utc()).await? {
        Cancel::Done => Ok(Redirect::to(&format!("/reservations/{id}"))),
        Cancel::NotFound => Err(AppError::NotFound),
        Cancel::TooLate => Err(AppError::Conflict(
            "Ez a foglalás már elkezdődött, vagy korábban lemondtad.".into(),
        )),
    }
}

#[derive(Template)]
#[template(path = "reservations.html")]
struct ReservationsTemplate {
    user: User,
    now: OffsetDateTime,
    upcoming: Vec<Reservation>,
    previous: Vec<Reservation>,
}

/// A bejelentkezett felhasználó saját foglalásai (US-14).
async fn my_reservations(State(state): State<AppState>, user: User) -> AppResult<Html<String>> {
    let now = OffsetDateTime::now_utc();
    let reservations = list_own(&state.db, user.id).await?;

    let (upcoming, mut previous): (Vec<_>, Vec<_>) = reservations
        .into_iter()
        .partition(|r| r.status == "confirmed" && r.end > now);

    previous.reverse();

    render(&ReservationsTemplate {
        user,
        now,
        upcoming,
        previous,
    })
}
