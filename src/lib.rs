//! StudyRoom – moduláris monolit (ADR-0002).
//!
//! A modulok egymásra csak a publikus interfészeiken át hivatkozhatnak:
//!
//! | Modul | Felelősség |
//! | --- | --- |
//! | [`auth`] | OIDC kliens, session, profilkiegészítés |
//! | [`booking`] | foglalási logika, automatikus helyválasztás |
//! | [`rooms`] | termek, helyek, alaprajz, elérhetőség |
//! | [`maintenance`] | óránkénti karbantartás |
//! | [`notify`] | e-mail outbox + háttérfolyamat |
//! | [`admin`] | adminisztrációs funkciók |
//! | [`slot`] | foglalási idősáv, időzóna-kezelés |
//! | [`web`] | Axum router, handlerek, sablonok, hibakezelés |

pub mod admin;
pub mod auth;
pub mod booking;
pub mod config;
pub mod db;
pub mod maintenance;
pub mod notify;
pub mod rooms;
pub mod slot;
pub mod web;

pub use web::app;

use std::sync::Arc;

/// A handlerek által megosztott állapot. Új szolgáltatás (pl. OIDC kliens,
/// mailer) ide kerül mezőként.
#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::PgPool,
    pub oidc: Arc<auth::Oidc>,
}
