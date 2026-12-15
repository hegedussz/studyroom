use askama::Template;
use axum::{
    Router,
    response::{Html, IntoResponse},
    routing::get,
};

use super::AppResult;
use crate::{AppState, auth::User};

pub fn routes() -> Router<AppState> {
    Router::new().route("/", get(index))
}

/// Askama sablon renderelése HTML válasszá.
pub fn render<T: Template>(tpl: &T) -> AppResult<Html<String>> {
    Ok(Html(tpl.render()?))
}

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate {
    user: Option<User>,
}

async fn index(user: Option<User>) -> AppResult<impl IntoResponse> {
    render(&IndexTemplate { user })
}
