//! Foglalási logika: foglalás, lemondás, automatikus helyválasztás.
//!
//! US-12..16 – a szabályok (BR-1..8) a `docs/01-kovetelmenyek.md`-ben.

mod allocator;
pub mod closure;
mod limit;
mod policy;
mod routes;
mod rules;
mod service;
pub mod stats;

pub use policy::BookingPolicy;
pub use routes::routes;
pub use service::{
    BookingError, Cancel, Reservation, cancel, count_active, find, list_own, release_all, reserve,
};
