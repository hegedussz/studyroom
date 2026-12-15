//! Foglalási szabályok beállítása (US-33).

use askama::Template;
use axum::{
    Form, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use serde::Deserialize;

use crate::{
    AppState,
    auth::User,
    booking::BookingPolicy,
    slot::duration_hu,
    web::{AppResult, render},
};

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/admin/policy", get(show).post(save))
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PolicyForm {
    max_minutes: String,
    max_days_ahead: String,
    max_active: String,
}

impl PolicyForm {
    fn validate(&self) -> Option<BookingPolicy> {
        let number = |value: &str| value.trim().parse::<i64>().ok();
        let policy = BookingPolicy {
            max_minutes: number(&self.max_minutes)?,
            max_days_ahead: number(&self.max_days_ahead)?,
            max_active: number(&self.max_active)?,
            ..BookingPolicy::default()
        };
        policy.in_range().then_some(policy)
    }
}

#[derive(Template)]
#[template(path = "admin/policy.html")]
struct PolicyTemplate {
    user: User,
    form: PolicyForm,
    error: bool,
    /// (perc, felirat)
    lengths: Vec<(String, String)>,
}

fn page(user: User, form: PolicyForm, error: bool) -> AppResult<Response> {
    let grid = BookingPolicy::default().grid_minutes;
    let html = render(&PolicyTemplate {
        user,
        form,
        error,
        lengths: (1..=BookingPolicy::LONGEST_MINUTES / grid)
            .map(|i| ((i * grid).to_string(), duration_hu(i * grid)))
            .collect(),
    })?;
    let status = if error {
        StatusCode::UNPROCESSABLE_ENTITY
    } else {
        StatusCode::OK
    };
    Ok((status, html).into_response())
}

async fn show(State(state): State<AppState>, user: User) -> AppResult<Response> {
    let policy = BookingPolicy::load(&state.db).await?;
    let form = PolicyForm {
        max_minutes: policy.max_minutes.to_string(),
        max_days_ahead: policy.max_days_ahead.to_string(),
        max_active: policy.max_active.to_string(),
    };
    page(user, form, false)
}

async fn save(
    State(state): State<AppState>,
    user: User,
    Form(form): Form<PolicyForm>,
) -> AppResult<Response> {
    let Some(policy) = form.validate() else {
        return page(user, form, true);
    };
    policy.save(&state.db).await?;
    tracing::info!(?policy, admin_id = %user.id, "foglalási szabályok módosítva");
    Ok(Redirect::to("/admin/policy").into_response())
}
