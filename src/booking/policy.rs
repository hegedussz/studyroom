//! Üzleti szabályok (BR-1..4); a nyitvatartást (BR-5) a `rooms` modul ellenőrzi.

use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use crate::slot::{Period, Slot, duration_hu, to_local};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookingPolicy {
    /// BR-1: időrács percben
    pub grid_minutes: i64,
    /// BR-2
    pub max_minutes: i64,
    /// BR-3
    pub max_days_ahead: i64,
    /// BR-4
    pub max_active: i64,
}

impl Default for BookingPolicy {
    fn default() -> Self {
        Self {
            grid_minutes: 30,
            max_minutes: 240,
            max_days_ahead: 7,
            max_active: 3,
        }
    }
}

impl BookingPolicy {
    /// A beállítható leghosszabb foglalás.
    pub const LONGEST_MINUTES: i64 = 720;

    /// Az adminisztrátor által beállított szabályok (US-33).
    pub async fn load(db: &PgPool) -> sqlx::Result<Self> {
        let row =
            sqlx::query!("SELECT max_minutes, max_days_ahead, max_active FROM booking_policy")
                .fetch_one(db)
                .await?;
        Ok(Self {
            max_minutes: row.max_minutes.into(),
            max_days_ahead: row.max_days_ahead.into(),
            max_active: row.max_active.into(),
            ..Self::default()
        })
    }

    /// A beállítható értékek; ugyanezt ellenőrzi az adatbázis is.
    pub fn in_range(&self) -> bool {
        (self.grid_minutes..=Self::LONGEST_MINUTES).contains(&self.max_minutes)
            && self.max_minutes % self.grid_minutes == 0
            && (1..=90).contains(&self.max_days_ahead)
            && (1..=50).contains(&self.max_active)
    }

    pub async fn save(&self, db: &PgPool) -> sqlx::Result<()> {
        sqlx::query!(
            "UPDATE booking_policy SET max_minutes = $1::bigint::int,
                 max_days_ahead = $2::bigint::int, max_active = $3::bigint::int",
            self.max_minutes,
            self.max_days_ahead,
            self.max_active
        )
        .execute(db)
        .await?;
        Ok(())
    }

    /// A sáv önmagában foglalható-e: rács (BR-1), hossz (BR-2), előre foglalhatóság
    /// (BR-3), és a kezdés még nem múlt el. A hiba szövege a felhasználónak szól.
    pub fn validate(&self, slot: &Slot, now: OffsetDateTime) -> Result<Period, String> {
        let start_minute = i64::from(slot.start.hour()) * 60 + i64::from(slot.start.minute());
        if start_minute % self.grid_minutes != 0 || slot.minutes % self.grid_minutes != 0 {
            return Err(format!(
                "A foglalás csak {} perces rácsra illeszkedhet.",
                self.grid_minutes
            ));
        }
        if slot.minutes > self.max_minutes {
            return Err(format!(
                "Egy foglalás legfeljebb {} lehet.",
                duration_hu(self.max_minutes)
            ));
        }
        let period = slot
            .period()
            .ok_or("A foglalásnak egy napon belül kell véget érnie.")?;
        if period.start <= now {
            return Err("Ez az időpont már elmúlt. Válassz későbbi kezdést!".into());
        }
        if slot.date > to_local(now).date() + Duration::days(self.max_days_ahead) {
            return Err(format!(
                "Legfeljebb {} nappal előre foglalhatsz.",
                self.max_days_ahead
            ));
        }
        Ok(period)
    }

    /// A kezdőoldal alapértelmezése: a következő rácspont, este a másnap délelőtt.
    pub fn default_slot(&self, now: OffsetDateTime) -> Slot {
        let local = to_local(now);
        let minute = i64::from(local.hour()) * 60 + i64::from(local.minute());
        let next = (minute / self.grid_minutes + 1) * self.grid_minutes;
        let (date, start) = match next {
            ..480 => (local.date(), 480),
            480..=1200 => (local.date(), next),
            _ => (local.date() + Duration::days(1), 600),
        };
        Slot {
            date,
            start: time::Time::MIDNIGHT + Duration::minutes(start),
            minutes: 120.min(self.max_minutes),
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{datetime, time};

    use super::*;

    /// 2026. december 15., 15:10 helyi idő
    const NOW: OffsetDateTime = datetime!(2026-12-15 14:10 UTC);

    fn check(date: &str, start: &str, minutes: &str) -> Result<Period, String> {
        BookingPolicy::default().validate(&Slot::parse(date, start, minutes).unwrap(), NOW)
    }

    #[test]
    fn valid_slots() {
        for (date, start, minutes) in [
            ("2026-12-15", "15:30", "30"),
            ("2026-12-16", "10:00", "240"),
            ("2026-12-22", "08:00", "60"),
        ] {
            assert!(check(date, start, minutes).is_ok(), "{date} {start}");
        }
    }

    #[test]
    fn each_rule_is_enforced() {
        for (date, start, minutes, message) in [
            ("2026-12-16", "10:15", "60", "rács"),
            ("2026-12-16", "10:00", "45", "rács"),
            ("2026-12-16", "10:00", "270", "4 óra"),
            ("2026-12-16", "23:00", "120", "egy napon belül"),
            ("2026-12-15", "15:00", "60", "elmúlt"),
            ("2026-12-23", "08:00", "60", "7 nappal"),
        ] {
            let err = check(date, start, minutes).unwrap_err();
            assert!(err.contains(message), "{date} {start} {minutes}: {err}");
        }
    }

    #[test]
    fn slot_must_start_in_the_future() {
        let slot = Slot::parse("2026-12-15", "15:30", "30").unwrap();
        let start = datetime!(2026-12-15 14:30 UTC);
        let policy = BookingPolicy::default();
        assert!(policy.validate(&slot, start - Duration::SECOND).is_ok());
        assert!(policy.validate(&slot, start).is_err());
    }

    /// 2027. március 28-án 02:00 után 03:00 jön, 2026. október 25-én 03:00 után újra 02:00.
    #[test]
    fn slots_on_the_day_of_the_clock_change() {
        let check = |date: &str, start: &str, now| {
            let slot = Slot::parse(date, start, "120").unwrap();
            BookingPolicy::default().validate(&slot, now)
        };
        let spring = datetime!(2027-03-27 12:00 UTC);
        let period = check("2027-03-28", "10:00", spring).unwrap();
        assert_eq!(period.start, datetime!(2027-03-28 08:00 UTC));
        assert_eq!(period.end, datetime!(2027-03-28 10:00 UTC));
        assert!(check("2027-03-28", "02:00", spring).is_err(), "nem létező");

        let autumn = datetime!(2026-10-24 12:00 UTC);
        let period = check("2026-10-25", "10:00", autumn).unwrap();
        assert_eq!(period.start, datetime!(2026-10-25 09:00 UTC));
        assert_eq!(period.end, datetime!(2026-10-25 11:00 UTC));
    }

    #[test]
    fn default_slot_is_always_bookable() {
        let policy = BookingPolicy::default();
        for (now, start) in [
            (datetime!(2026-12-15 03:00 UTC), time!(08:00)),
            (NOW, time!(15:30)),
            (datetime!(2026-12-15 21:00 UTC), time!(10:00)),
        ] {
            let slot = policy.default_slot(now);
            assert_eq!(slot.start, start);
            assert!(policy.validate(&slot, now).is_ok());
        }
    }
}
