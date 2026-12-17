//! Azonosítás: OIDC kliens (Keycloak), session, profilkiegészítés.
//!
//! US-01..04 – lásd ADR-0006, ADR-0007.

mod delete;
mod oidc;
mod profile;
mod routes;
pub mod session;
mod users;

pub use oidc::Oidc;
pub use profile::require_complete_profile;
pub use routes::routes;
pub use users::{Identity, LoginError, Provider, User, sign_in};
