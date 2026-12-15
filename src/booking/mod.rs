//! Foglalási logika: foglalás, lemondás, saját foglalások, automatikus helyválasztás.
//!
//! US-12..16 – a szabályok (BR-1..8) a `docs/01-kovetelmenyek.md`-ben.

mod allocator;
mod policy;
mod routes;
mod service;

pub use policy::BookingPolicy;
pub use routes::routes;
pub use service::{BookingError, Cancel, Reservation, cancel, list, reserve};
