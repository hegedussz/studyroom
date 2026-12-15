//! Profilkiegészítés és -szerkesztés (US-03, ADR-0007).

use askama::Template;
use axum::{
    Form, Router,
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use serde::Deserialize;
use sqlx::PgPool;
use time::OffsetDateTime;

use super::{User, users::parse_neptun};
use crate::{
    AppState, notify,
    web::{AppError, AppResult, render},
};

pub const FACULTIES: [&str; 4] = [
    "Gépészmérnöki Kar",
    "Informatikai Kar",
    "Gazdaságtudományi Kar",
    "Bölcsészettudományi Kar",
];

/// Választható emlékeztetők percben (US-21).
const REMINDERS: [(i32, &str); 4] = [
    (0, "Nincs"),
    (15, "15 perccel előtte"),
    (60, "1 órával előtte"),
    (1440, "1 nappal előtte"),
];

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/profile/complete", get(complete_page).post(save))
        .route("/profile", get(edit_page).post(save))
}

/// BR-6: hiányos profillal az adatbekérőre, belépés nélkül a kezdőlapra irányít.
pub async fn require_complete_profile(user: User, request: Request, next: Next) -> Response {
    if user.is_profile_complete() {
        next.run(request).await
    } else {
        Redirect::to("/profile/complete").into_response()
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ProfileForm {
    full_name: String,
    neptun_code: String,
    faculty: String,
    reminder_minutes: String,
    terms: Option<String>,
}

#[derive(Debug, Default)]
struct Errors {
    full_name: Option<&'static str>,
    neptun_code: Option<&'static str>,
    faculty: Option<&'static str>,
    reminder_minutes: Option<&'static str>,
    terms: Option<&'static str>,
}

impl Errors {
    fn any(&self) -> bool {
        [
            self.full_name,
            self.neptun_code,
            self.faculty,
            self.reminder_minutes,
            self.terms,
        ]
        .iter()
        .any(Option::is_some)
    }
}

struct Profile {
    full_name: String,
    neptun_code: String,
    faculty: Option<String>,
    reminder_minutes: i32,
}

impl ProfileForm {
    fn from_user(user: &User) -> Self {
        Self {
            full_name: user.full_name.clone(),
            neptun_code: user.neptun_code.clone().unwrap_or_default(),
            faculty: user.faculty.clone().unwrap_or_default(),
            reminder_minutes: user.reminder_minutes.to_string(),
            terms: None,
        }
    }

    /// Az intézménytől kapott adatok nem írhatók át, akkor sem, ha az űrlapot módosítják.
    fn lock_institutional_data(&mut self, user: &User) {
        if user.is_eduid() {
            self.full_name.clone_from(&user.full_name);
        }
        if let Some(code) = user.neptun_code.as_ref().filter(|_| user.neptun_verified) {
            self.neptun_code.clone_from(code);
        }
    }

    fn validate(&self, user: &User) -> Result<Profile, Errors> {
        let mut errors = Errors::default();

        let full_name = self
            .full_name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !user.is_eduid() && (!full_name.contains(' ') || full_name.chars().count() > 200) {
            errors.full_name = Some("Add meg a teljes neved.");
        }
        let neptun_code = parse_neptun(&self.neptun_code);
        if neptun_code.is_none() {
            errors.neptun_code = Some("Pontosan 6 karakter: ékezet nélküli betűk és számok.");
        }
        let faculty = Some(self.faculty.clone()).filter(|f| !f.is_empty());
        if faculty.as_deref().is_some_and(|f| !FACULTIES.contains(&f)) {
            errors.faculty = Some("Válassz a listából, vagy hagyd üresen.");
        }
        let reminder_minutes = self
            .reminder_minutes
            .parse()
            .ok()
            .filter(|m| REMINDERS.iter().any(|(r, _)| r == m));
        if reminder_minutes.is_none() {
            errors.reminder_minutes = Some("Válassz a listából.");
        }
        if !user.is_profile_complete() && self.terms.is_none() {
            errors.terms = Some("A foglaláshoz el kell fogadnod.");
        }

        match (neptun_code, reminder_minutes) {
            (Some(neptun_code), Some(reminder_minutes)) if !errors.any() => Ok(Profile {
                full_name,
                neptun_code,
                faculty,
                reminder_minutes,
            }),
            _ => Err(errors),
        }
    }
}

#[derive(Template)]
#[template(path = "profile.html")]
struct ProfileTemplate<'a> {
    user: &'a User,
    form: &'a ProfileForm,
    errors: &'a Errors,
    faculties: &'static [&'static str],
    reminders: &'static [(i32, &'static str)],
}

fn page(user: &User, form: &ProfileForm, errors: &Errors) -> AppResult<Response> {
    Ok(render(&ProfileTemplate {
        user,
        form,
        errors,
        faculties: &FACULTIES,
        reminders: &REMINDERS,
    })?
    .into_response())
}

async fn complete_page(user: User) -> AppResult<Response> {
    if user.is_profile_complete() {
        return Ok(Redirect::to("/profile").into_response());
    }
    page(&user, &ProfileForm::from_user(&user), &Errors::default())
}

async fn edit_page(user: User) -> AppResult<Response> {
    if !user.is_profile_complete() {
        return Ok(Redirect::to("/profile/complete").into_response());
    }
    page(&user, &ProfileForm::from_user(&user), &Errors::default())
}

async fn save(
    State(state): State<AppState>,
    user: User,
    Form(mut form): Form<ProfileForm>,
) -> AppResult<Response> {
    form.lock_institutional_data(&user);
    let errors = match form.validate(&user) {
        Ok(profile) => match update(&state.db, &user, &profile).await {
            Ok(()) => return Ok(Redirect::to("/book").into_response()),
            Err(err) if is_neptun_taken(&err) => Errors {
                neptun_code: Some("Ezt a Neptun-kódot már egy másik fiók használja."),
                ..Errors::default()
            },
            Err(err) => return Err(AppError::Database(err)),
        },
        Err(errors) => errors,
    };
    let page = page(&user, &form, &errors)?;
    Ok((StatusCode::UNPROCESSABLE_ENTITY, page).into_response())
}

fn is_neptun_taken(err: &sqlx::Error) -> bool {
    err.as_database_error().and_then(|e| e.constraint()) == Some("users_neptun_code_key")
}

async fn update(db: &PgPool, user: &User, profile: &Profile) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query!(
        "UPDATE users SET
             full_name = $2,
             neptun_code = $3,
             faculty = $4,
             reminder_minutes = $5,
             profile_completed_at = COALESCE(profile_completed_at, now())
         WHERE id = $1",
        user.id,
        profile.full_name,
        profile.neptun_code,
        profile.faculty,
        profile.reminder_minutes
    )
    .execute(&mut *tx)
    .await?;
    if profile.reminder_minutes != user.reminder_minutes {
        notify::reminder_setting_changed(&mut tx, user.id, OffsetDateTime::now_utc()).await?;
    }
    tx.commit().await
}
