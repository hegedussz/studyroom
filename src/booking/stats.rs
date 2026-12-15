//! Kihasználtsági statisztika (US-34).
//!
//! Kihasználtság = lefoglalt hely-percek / foglalható hely-percek a nyitvatartás
//! alatt. A nevező a *jelenlegi* nyitvatartásból és helyszámból számol, mert ezek
//! korábbi értékét nem tároljuk.

use std::collections::HashMap;

use sqlx::{PgPool, types::Uuid};
use time::{Date, Duration, PrimitiveDateTime, Time};

use crate::slot::{day_start, to_local};

/// Percek a hét napja (hétfő = 0) × óra szerint.
type Grid = [[i64; 24]; 7];

#[derive(Debug, Clone, Default)]
pub struct Usage {
    pub reservations: i64,
    used: Grid,
    capacity: Grid,
}

impl Usage {
    pub fn add(&mut self, other: &Self) {
        self.reservations += other.reservations;
        for (day, hour) in cells() {
            self.used[day][hour] += other.used[day][hour];
            self.capacity[day][hour] += other.capacity[day][hour];
        }
    }

    /// `None`: ebben az órában nincs nyitva.
    pub fn percent(&self, day: &usize, hour: &usize) -> Option<i64> {
        percent(self.used[*day][*hour], self.capacity[*day][*hour])
    }

    pub fn total_percent(&self) -> Option<i64> {
        let sum = |grid: &Grid| grid.iter().flatten().sum();
        percent(sum(&self.used), sum(&self.capacity))
    }

    /// Lefoglalt hely-órák.
    pub fn used_hours(&self) -> i64 {
        (self.used.iter().flatten().sum::<i64>() + 30) / 60
    }

    /// Az órák, amikor legalább egy napon nyitva van.
    pub fn open_hours(&self) -> Vec<usize> {
        let open = |h: &usize| self.capacity.iter().any(|day| day[*h] > 0);
        match ((0..24).find(open), (0..24).rfind(open)) {
            (Some(first), Some(last)) => (first..=last).collect(),
            _ => Vec::new(),
        }
    }
}

fn cells() -> impl Iterator<Item = (usize, usize)> {
    (0..7).flat_map(|day| (0..24).map(move |hour| (day, hour)))
}

/// Ami nem nulla, az legalább 1%. 100% fölé a helyek megszüntetése után mehetne.
fn percent(used: i64, capacity: i64) -> Option<i64> {
    match (used, capacity) {
        (_, ..=0) => None,
        (0, _) => Some(0),
        _ => Some(((used * 100 + capacity / 2) / capacity).clamp(1, 100)),
    }
}

/// `[start, end)` szétosztása órákra; mindkettő ugyanarra a napra esik.
fn spread(hours: &mut [i64; 24], start: Time, end: Time, weight: i64) {
    let minute = |t: Time| i64::from(t.hour()) * 60 + i64::from(t.minute());
    let (start, end) = (minute(start), minute(end));
    for (slot, hour) in hours.iter_mut().zip(0i64..) {
        let overlap = end.min((hour + 1) * 60) - start.max(hour * 60);
        *slot += overlap.max(0) * weight;
    }
}

fn weekday(date: Date) -> usize {
    usize::from(date.weekday().number_days_from_monday())
}

#[derive(Debug)]
pub struct RoomUsage {
    pub id: Uuid,
    pub name: String,
    pub usage: Usage,
}

/// Termenkénti kihasználtság a két nap között (mindkettő beleértve).
pub async fn usage(db: &PgPool, from: Date, to: Date) -> sqlx::Result<Vec<RoomUsage>> {
    let rooms = sqlx::query!(
        r#"SELECT r.id, r.name, r.active,
                  (SELECT count(*) FROM seats s WHERE s.room_id = r.id AND s.active) AS "seats!"
           FROM rooms r ORDER BY r.building, r.name"#
    )
    .fetch_all(db)
    .await?;
    let hours = sqlx::query!("SELECT room_id, weekday, opens, closes FROM opening_hours")
        .fetch_all(db)
        .await?;
    let reservations = sqlx::query!(
        r#"SELECT s.room_id, lower(v.period) AS "start!", upper(v.period) AS "end!"
           FROM reservations v JOIN seats s ON s.id = v.seat_id
           WHERE v.status <> 'cancelled' AND v.period && tstzrange($1, $2)"#,
        day_start(from),
        day_start(to + Duration::days(1))
    )
    .fetch_all(db)
    .await?;

    let mut days = [0i64; 7];
    let mut date = from;
    while date <= to {
        days[weekday(date)] += 1;
        date += Duration::days(1);
    }

    let mut by_room: HashMap<Uuid, Usage> = HashMap::new();
    for r in reservations {
        let usage = by_room.entry(r.room_id).or_default();
        let (start, end): (PrimitiveDateTime, _) = (to_local(r.start), to_local(r.end));
        usage.reservations += 1;
        spread(
            &mut usage.used[weekday(start.date())],
            start.time(),
            end.time(),
            1,
        );
    }
    Ok(rooms
        .into_iter()
        .filter_map(|room| {
            let mut usage = by_room.remove(&room.id).unwrap_or_default();
            for h in hours.iter().filter(|h| h.room_id == room.id) {
                let day = h.weekday as usize - 1;
                let weight = room.seats * days[day];
                spread(&mut usage.capacity[day], h.opens, h.closes, weight);
            }
            (room.active || usage.reservations > 0).then_some(RoomUsage {
                id: room.id,
                name: room.name,
                usage,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use time::macros::time;

    use super::*;

    #[test]
    fn minutes_are_spread_over_the_touched_hours() {
        let mut hours = [0; 24];
        spread(&mut hours, time!(09:30), time!(12:00), 2);
        assert_eq!(hours[8..13], [0, 60, 120, 120, 0]);
    }

    #[test]
    fn percentages() {
        assert_eq!(percent(0, 0), None);
        assert_eq!(percent(0, 600), Some(0));
        assert_eq!(percent(1, 6000), Some(1));
        assert_eq!(percent(150, 600), Some(25));
        assert_eq!(percent(900, 600), Some(100));
    }
}
