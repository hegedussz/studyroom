//! Kéréskorlátozás felhasználónként; a memóriában él, újraindításkor nullázódik.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use sqlx::types::Uuid;

/// Csúszó időablak: `max` kérés `window` idő alatt.
pub struct RateLimiter {
    max: usize,
    window: Duration,
    hits: Mutex<HashMap<Uuid, Vec<Instant>>>,
}

impl RateLimiter {
    pub fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            hits: Mutex::default(),
        }
    }

    /// Elkönyveli a kérést; `Err`: ennyi idő múlva próbálkozhat újra. Az
    /// elutasított kérés nem számít bele a korlátba.
    pub fn check(&self, user: Uuid, now: Instant) -> Result<(), Duration> {
        let mut hits = self.hits.lock().unwrap_or_else(PoisonError::into_inner);
        hits.retain(|_, times| {
            times.retain(|at| now.duration_since(*at) < self.window);
            !times.is_empty()
        });
        let own = hits.entry(user).or_default();
        if own.len() >= self.max {
            return Err(self.window - now.duration_since(own[0]));
        }
        own.push(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_slides_and_users_are_independent() {
        let limiter = RateLimiter::new(2, Duration::from_secs(60));
        let (anna, bela) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);

        assert_eq!(limiter.check(anna, at(0)), Ok(()));
        assert_eq!(limiter.check(anna, at(20)), Ok(()));
        assert_eq!(limiter.check(anna, at(30)), Err(Duration::from_secs(30)));
        assert_eq!(limiter.check(bela, at(30)), Ok(()));
        // Az első kérés kiesett az ablakból, a második még nem.
        assert_eq!(limiter.check(anna, at(60)), Ok(()));
        assert_eq!(limiter.check(anna, at(61)), Err(Duration::from_secs(19)));
    }
}
