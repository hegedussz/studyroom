use askama::Template;
use axum::{
    Router,
    extract::State,
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};

use super::AppResult;
use crate::{
    AppState,
    auth::{Provider, User},
};

pub fn routes() -> Router<AppState> {
    Router::new().route("/", get(index))
}

/// Askama sablon renderelése HTML válasszá.
pub fn render<T: Template>(tpl: &T) -> AppResult<Html<String>> {
    Ok(Html(tpl.render()?))
}

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate<'a> {
    providers: &'a [Provider],
}

/// Belépve a foglaláshoz irányít, különben a belépés gombokat mutatja.
async fn index(State(state): State<AppState>, user: Option<User>) -> AppResult<Response> {
    if user.is_some() {
        return Ok(Redirect::to("/book").into_response());
    }
    Ok(render(&IndexTemplate {
        providers: state.oidc.providers(),
    })?
    .into_response())
}
