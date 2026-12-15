use askama::Template;
use axum::{
    Router,
    response::{Html, IntoResponse, Redirect, Response},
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
struct IndexTemplate;

/// Belépve a foglaláshoz irányít, különben a belépés gombot mutatja.
async fn index(user: Option<User>) -> AppResult<Response> {
    if user.is_some() {
        return Ok(Redirect::to("/book").into_response());
    }
    Ok(render(&IndexTemplate)?.into_response())
}
