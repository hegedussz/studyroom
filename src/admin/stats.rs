//! Kihasználtsági statisztika: terem × nap/óra hőtérkép (US-34).

use askama::Template;
use axum::{
    Router,
    extract::{Query, State},
    response::Html,
    routing::get,
};
use serde::Deserialize;
use time::{Date, Duration, OffsetDateTime};

use crate::{
    AppState,
    auth::User,
    booking::stats::{RoomUsage, Usage, usage},
    slot::{WEEKDAYS, WEEKDAYS_SHORT, iso, parse_date, to_local},
    web::{AppResult, render},
};

const DEFAULT_DAYS: i64 = 28;
const MAX_DAYS: i64 = 366;

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/admin/stats", get(show))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct StatsQuery {
    from: String,
    to: String,
    /// Üres: minden terem együtt.
    room: String,
}

#[derive(Template)]
#[template(path = "admin/stats.html")]
struct StatsTemplate {
    user: User,
    from: String,
    to: String,
    room: String,
    error: Option<&'static str>,
    rooms: Vec<RoomUsage>,
    total: Usage,
    /// A hőtérképen látható adatok és a címük.
    shown: Usage,
    title: String,
    hours: Vec<usize>,
    weekdays: &'static [&'static str; 7],
}

impl StatsTemplate {
    fn room_url(&self, id: &str) -> String {
        format!("/admin/stats?from={}&to={}&room={id}", self.from, self.to)
    }
}

fn percent_label(percent: Option<i64>) -> String {
    percent.map_or_else(|| "–".into(), |p| format!("{p}%"))
}

/// Színfokozat: 0, majd 20 százalékpontonként 1–5.
fn level(percent: &i64) -> i64 {
    (percent + 19) / 20
}

fn range(q: &StatsQuery, today: Date) -> Result<(Date, Date), &'static str> {
    if q.from.is_empty() && q.to.is_empty() {
        return Ok((today - Duration::days(DEFAULT_DAYS - 1), today));
    }
    let (Some(from), Some(to)) = (parse_date(&q.from), parse_date(&q.to)) else {
        return Err("Add meg az időszak első és utolsó napját.");
    };
    if from > to {
        return Err("Az időszak vége nem lehet korábban, mint az eleje.");
    }
    if (to - from).whole_days() >= MAX_DAYS || !(2000..=2100).contains(&from.year()) {
        return Err("Legfeljebb egy évnyi időszak választható.");
    }
    Ok((from, to))
}

async fn show(
    State(state): State<AppState>,
    user: User,
    Query(q): Query<StatsQuery>,
) -> AppResult<Html<String>> {
    let today = to_local(OffsetDateTime::now_utc()).date();
    let (chosen, error) = match range(&q, today) {
        Ok(chosen) => (chosen, None),
        Err(err) => (
            range(&StatsQuery::default(), today).unwrap_or((today, today)),
            Some(err),
        ),
    };
    let (from, to) = chosen;
    let rooms = usage(&state.db, from, to).await?;
    let mut total = Usage::default();
    for room in &rooms {
        total.add(&room.usage);
    }
    let (shown, title, room) = match rooms.iter().find(|r| r.id.to_string() == q.room) {
        Some(r) => (r.usage.clone(), r.name.clone(), q.room),
        None => (total.clone(), "Minden terem".into(), String::new()),
    };
    render(&StatsTemplate {
        user,
        from: iso(from),
        to: iso(to),
        room,
        error,
        hours: shown.open_hours(),
        rooms,
        total,
        shown,
        title,
        weekdays: &WEEKDAYS,
    })
}
