//! Termek, helyek, alaprajz, nyitvatartás és szabad helyek lekérdezése.
//!
//! US-10, US-11; szerkesztés: US-30, US-31.

pub mod edit;
mod layout;
pub mod plan;

use sqlx::{PgConnection, PgPool, types::Uuid};
use time::Time;

use crate::slot::{Slot, hm};

#[derive(Debug, Clone)]
pub struct Room {
    pub id: Uuid,
    pub name: String,
    pub building: String,
    pub floor: i16,
    /// SVG-részlet a 720×400-as alaprajzhoz (falak, ablakok, asztalok).
    pub floor_plan_svg: String,
    pub wifi: bool,
    /// Nyitvatartás a lekérdezett napon; `None`: zárva.
    pub opens: Option<Time>,
    pub closes: Option<Time>,
}

impl Room {
    /// BR-5: a sáv végig a nyitvatartáson belül van-e.
    fn is_open(&self, slot: &Slot) -> bool {
        matches!(
            (self.opens, self.closes, slot.end()),
            (Some(opens), Some(closes), Some(end)) if opens <= slot.start && end <= closes
        )
    }

    pub fn hours(&self) -> String {
        match (self.opens, self.closes) {
            (Some(opens), Some(closes)) => format!("{}–{}", hm(opens), hm(closes)),
            _ => "aznap zárva".into(),
        }
    }

    pub fn floor_name(&self) -> String {
        floor_name(self.floor)
    }
}

pub fn floor_name(floor: i16) -> String {
    match floor {
        ..0 => "alagsor".into(),
        0 => "földszint".into(),
        n => format!("{n}. emelet"),
    }
}

#[derive(Debug, Clone)]
pub struct Seat {
    pub id: Uuid,
    pub room_id: Uuid,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub features: Vec<String>,
    pub free: bool,
}

impl Seat {
    pub fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }

    pub fn feature_names(&self) -> Vec<&'static str> {
        FEATURES
            .iter()
            .filter(|(key, _)| self.has(key))
            .map(|(_, name)| *name)
            .collect()
    }
}

pub const FEATURES: [(&str, &str); 7] = [
    ("quiet", "csendes zóna"),
    ("power", "konnektor"),
    ("usb", "USB-töltő"),
    ("ethernet", "RJ45-port"),
    ("window", "ablak mellett"),
    ("monitor", "monitor"),
    ("accessible", "akadálymentes"),
];

/// Egy terem a helyeivel, az adott sávban érvényes foglaltsággal.
#[derive(Debug, Clone)]
pub struct RoomAvailability {
    pub room: Room,
    pub open: bool,
    pub seats: Vec<Seat>,
}

impl RoomAvailability {
    pub fn free(&self) -> usize {
        self.seats.iter().filter(|s| s.free).count()
    }

    pub fn free_percent(&self) -> usize {
        self.free() * 100 / self.seats.len().max(1)
    }
}

/// Minden aktív terem és hely foglaltsága a sávban. Érvénytelen sávban semmi sem szabad.
pub async fn availability(db: &PgPool, slot: &Slot) -> sqlx::Result<Vec<RoomAvailability>> {
    availability_in(&mut *db.acquire().await?, slot).await
}

/// Ugyanaz egy megkezdett tranzakcióban.
pub async fn availability_in(
    db: &mut PgConnection,
    slot: &Slot,
) -> sqlx::Result<Vec<RoomAvailability>> {
    let rooms = sqlx::query_as!(
        Room,
        r#"SELECT r.id, r.name, r.building, r.floor, r.floor_plan_svg, r.wifi,
                  h.opens AS "opens?", h.closes AS "closes?"
           FROM rooms r
           LEFT JOIN opening_hours h ON h.room_id = r.id AND h.weekday = $1
           WHERE r.active
           ORDER BY r.building, r.name"#,
        i16::from(slot.date.weekday().number_from_monday())
    )
    .fetch_all(&mut *db)
    .await?;

    let period = slot.period();
    let mut seats = sqlx::query_as!(
        Seat,
        r#"SELECT s.id, s.room_id, s.label, s.x, s.y, s.features,
                  (NOT EXISTS (
                      SELECT 1 FROM reservations v
                      WHERE v.seat_id = s.id AND v.status = 'confirmed'
                        AND v.period && tstzrange($1, $2))
                   AND NOT EXISTS (
                      SELECT 1 FROM closures c
                      WHERE c.room_id = s.room_id AND (c.seat_id IS NULL OR c.seat_id = s.id)
                        AND c.period && tstzrange($1, $2))) AS "free!"
           FROM seats s
           WHERE s.active
           ORDER BY s.y, s.x"#,
        period.map(|p| p.start),
        period.map(|p| p.end)
    )
    .fetch_all(&mut *db)
    .await?;

    Ok(rooms
        .into_iter()
        .map(|room| {
            let open = period.is_some() && room.is_open(slot);
            let mut own: Vec<Seat> = seats.extract_if(.., |s| s.room_id == room.id).collect();
            for seat in &mut own {
                seat.free &= open;
            }
            RoomAvailability {
                room,
                open,
                seats: own,
            }
        })
        .collect())
}

/// Mintatermek a prototípusból; csak üres adatbázisba kerülnek (`DEMO_DATA=true`).
pub async fn seed_demo(db: &PgPool) -> sqlx::Result<()> {
    let empty = sqlx::query_scalar!(r#"SELECT NOT EXISTS (SELECT 1 FROM rooms) AS "empty!""#)
        .fetch_one(db)
        .await?;
    if empty {
        sqlx::raw_sql(include_str!("demo.sql")).execute(db).await?;
        tracing::info!("mintatermek betöltve");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use time::macros::time;

    use super::*;

    fn is_open(hours: Option<(Time, Time)>, start: &str, minutes: &str) -> bool {
        let room = Room {
            id: Uuid::nil(),
            name: "T".into(),
            building: "K".into(),
            floor: 0,
            floor_plan_svg: String::new(),
            wifi: false,
            opens: hours.map(|h| h.0),
            closes: hours.map(|h| h.1),
        };
        room.is_open(&Slot::parse("2026-12-16", start, minutes).unwrap())
    }

    /// BR-5
    #[test]
    fn slot_must_be_within_opening_hours() {
        let hours = Some((time!(08:00), time!(20:00)));
        for (start, minutes, open) in [
            ("08:00", "60", true),  // pontosan nyitáskor kezdődik
            ("19:00", "60", true),  // pontosan záráskor végződik
            ("08:00", "720", true), // a teljes nyitvatartás
            ("07:30", "60", false), // egy rácsponttal a nyitás előtt
            ("19:30", "60", false), // egy rácsponttal a zárás után
            ("20:00", "30", false), // záráskor kezdődik
            ("23:30", "60", false), // átnyúlik a következő napra
        ] {
            assert_eq!(is_open(hours, start, minutes), open, "{start} {minutes}");
        }
        assert!(!is_open(None, "10:00", "60"), "aznap zárva");
    }
}
