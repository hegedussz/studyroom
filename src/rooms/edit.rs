//! Termek és helyek szerkesztése (US-30, US-31).

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use serde::Serialize;
use sqlx::{PgConnection, PgExecutor, PgPool, types::Uuid};
use time::{OffsetDateTime, Time};

use super::{floor_name, plan};

/// Nyitvatartás hétfőtől vasárnapig; `None`: aznap zárva.
pub type Hours = [Option<(Time, Time)>; 7];

#[derive(Debug, Clone)]
pub struct RoomData {
    pub name: String,
    pub building: String,
    pub floor: i16,
    pub wifi: bool,
    pub active: bool,
    pub hours: Hours,
}

#[derive(Debug)]
pub struct RoomSummary {
    pub id: Uuid,
    pub name: String,
    pub building: String,
    pub floor: i16,
    pub active: bool,
    pub seats: i64,
    /// Még le nem járt, érvényes foglalások.
    pub upcoming: i64,
}

impl RoomSummary {
    pub fn floor_name(&self) -> String {
        floor_name(self.floor)
    }
}

pub async fn list(db: &PgPool, now: OffsetDateTime) -> sqlx::Result<Vec<RoomSummary>> {
    sqlx::query_as!(
        RoomSummary,
        r#"SELECT r.id, r.name, r.building, r.floor, r.active,
                  (SELECT count(*) FROM seats s WHERE s.room_id = r.id AND s.active) AS "seats!",
                  (SELECT count(*) FROM reservations v JOIN seats s ON s.id = v.seat_id
                   WHERE s.room_id = r.id AND v.status = 'confirmed'
                     AND upper(v.period) > $1) AS "upcoming!"
           FROM rooms r ORDER BY r.building, r.name"#,
        now
    )
    .fetch_all(db)
    .await
}

pub async fn get(db: &PgPool, id: Uuid) -> sqlx::Result<Option<RoomData>> {
    let Some(room) = sqlx::query!(
        "SELECT name, building, floor, wifi, active FROM rooms WHERE id = $1",
        id
    )
    .fetch_optional(db)
    .await?
    else {
        return Ok(None);
    };
    let mut hours = Hours::default();
    for h in sqlx::query!(
        "SELECT weekday, opens, closes FROM opening_hours WHERE room_id = $1",
        id
    )
    .fetch_all(db)
    .await?
    {
        hours[h.weekday as usize - 1] = Some((h.opens, h.closes));
    }
    Ok(Some(RoomData {
        name: room.name,
        building: room.building,
        floor: room.floor,
        wifi: room.wifi,
        active: room.active,
        hours,
    }))
}

/// Új terem (`id: None`) vagy meglévő módosítása; `None`, ha nincs ilyen terem.
/// Az alaprajzot a [`save_plan`] menti.
pub async fn save(db: &PgPool, id: Option<Uuid>, room: &RoomData) -> sqlx::Result<Option<Uuid>> {
    let mut tx = db.begin().await?;
    let saved = match id {
        None => Some(
            sqlx::query_scalar!(
                "INSERT INTO rooms (name, building, floor, floor_plan_svg, active, wifi)
                 VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
                room.name,
                room.building,
                room.floor,
                plan::EMPTY_PLAN,
                room.active,
                room.wifi
            )
            .fetch_one(&mut *tx)
            .await?,
        ),
        Some(id) => {
            sqlx::query_scalar!(
                "UPDATE rooms SET name = $2, building = $3, floor = $4, active = $5, wifi = $6
                 WHERE id = $1 RETURNING id",
                id,
                room.name,
                room.building,
                room.floor,
                room.active,
                room.wifi
            )
            .fetch_optional(&mut *tx)
            .await?
        }
    };
    let Some(id) = saved else { return Ok(None) };
    sqlx::query!("DELETE FROM opening_hours WHERE room_id = $1", id)
        .execute(&mut *tx)
        .await?;
    for (weekday, hours) in (1i16..).zip(room.hours) {
        if let Some((opens, closes)) = hours {
            sqlx::query!(
                "INSERT INTO opening_hours (room_id, weekday, opens, closes)
                 VALUES ($1, $2, $3, $4)",
                id,
                weekday,
                opens,
                closes
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Some(id))
}

/// Egy mentendő hely; `id: None`: új.
#[derive(Debug, Clone)]
pub struct SeatData {
    pub id: Option<Uuid>,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub features: Vec<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EditSeat {
    pub id: Uuid,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub features: Vec<String>,
    pub active: bool,
    /// Volt már rá foglalás, ezért nem törölhető.
    pub reserved: bool,
}

/// A terem összes helye, az inaktívak is.
pub async fn seats(db: impl PgExecutor<'_>, room_id: Uuid) -> sqlx::Result<Vec<EditSeat>> {
    sqlx::query_as!(
        EditSeat,
        r#"SELECT id, label, x, y, features, active,
                  EXISTS (SELECT 1 FROM reservations v WHERE v.seat_id = s.id) AS "reserved!"
           FROM seats s WHERE room_id = $1 ORDER BY y, x, label"#,
        room_id
    )
    .fetch_all(db)
    .await
}

/// Egy terem alaprajza az összes helyével, az inaktívakkal együtt.
#[derive(Debug, Clone)]
pub struct RoomPlan {
    pub room_name: String,
    pub svg: String,
    pub seats: Vec<EditSeat>,
}

impl RoomPlan {
    /// A szerkesztés kezdetén látott állapot ujjlenyomata.
    pub fn version(&self) -> String {
        let mut hasher = DefaultHasher::new();
        self.svg.hash(&mut hasher);
        for s in &self.seats {
            (s.id, &s.label, s.x.to_bits(), s.y.to_bits()).hash(&mut hasher);
            (&s.features, s.active).hash(&mut hasher);
        }
        format!("{:016x}", hasher.finish())
    }
}

pub async fn plan(db: &PgPool, room_id: Uuid) -> sqlx::Result<Option<RoomPlan>> {
    load_plan(&mut *db.acquire().await?, room_id).await
}

async fn load_plan(db: &mut PgConnection, room_id: Uuid) -> sqlx::Result<Option<RoomPlan>> {
    let Some(room) = sqlx::query!(
        "SELECT name, floor_plan_svg FROM rooms WHERE id = $1",
        room_id
    )
    .fetch_optional(&mut *db)
    .await?
    else {
        return Ok(None);
    };
    let seats = seats(db, room_id).await?;
    Ok(Some(RoomPlan {
        room_name: room.name,
        svg: room.floor_plan_svg,
        seats,
    }))
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("Ez a terem nem található.")]
    NotFound,
    #[error(
        "Az alaprajzot közben más is módosította, ezért a változtatásaid nem lettek mentve. Töltsd be újra az oldalt!"
    )]
    Changed,
    #[error("A(z) {0} hely nem fér rá az alaprajzra.")]
    OutOfPlan(String),
    #[error("Több helynek is {0} a címkéje.")]
    LabelTaken(String),
    #[error("A(z) {0} és a(z) {1} hely fedi egymást. Húzd őket távolabb!")]
    Overlaps(String, String),
    #[error("A(z) {0} helyre már volt foglalás, ezért nem törölhető. Állítsd inaktívra!")]
    HasReservations(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Egy hely mérete az alaprajzon.
const SEAT_WIDTH: f32 = 40.0;
const SEAT_HEIGHT: f32 = 32.0;

fn check_seats(seats: &[SeatData]) -> Result<(), PlanError> {
    let (dx, dy) = (SEAT_WIDTH / 2.0, SEAT_HEIGHT / 2.0);
    for (i, seat) in seats.iter().enumerate() {
        if !(dx..=plan::WIDTH - dx).contains(&seat.x) || !(dy..=plan::HEIGHT - dy).contains(&seat.y)
        {
            return Err(PlanError::OutOfPlan(seat.label.clone()));
        }
        for other in &seats[..i] {
            if other.label == seat.label {
                return Err(PlanError::LabelTaken(seat.label.clone()));
            }
            // Az egymást fedő helyek közül az egyikre nem lehetne kattintani.
            if seat.active
                && other.active
                && (other.x - seat.x).abs() < SEAT_WIDTH
                && (other.y - seat.y).abs() < SEAT_HEIGHT
            {
                return Err(PlanError::Overlaps(other.label.clone(), seat.label.clone()));
            }
        }
    }
    Ok(())
}

/// A teljes alaprajz mentése: a `seats`-ből hiányzó helyek törlődnek.
///
/// `svg` a [`plan::sanitize`] kimenete, `version` a [`RoomPlan::version`]
/// értéke a szerkesztés kezdetén.
pub async fn save_plan(
    db: &PgPool,
    room_id: Uuid,
    version: &str,
    svg: &str,
    seats: &[SeatData],
) -> Result<(), PlanError> {
    check_seats(seats)?;
    let mut tx = db.begin().await?;
    sqlx::query!("SELECT id FROM rooms WHERE id = $1 FOR UPDATE", room_id)
        .fetch_optional(&mut *tx)
        .await?;
    let current = load_plan(&mut tx, room_id)
        .await?
        .ok_or(PlanError::NotFound)?;
    let kept: HashMap<Uuid, &SeatData> = seats.iter().filter_map(|s| Some((s.id?, s))).collect();
    let known = kept
        .keys()
        .all(|id| current.seats.iter().any(|s| s.id == *id));
    let unique = kept.len() == seats.iter().filter(|s| s.id.is_some()).count();
    if current.version() != version || !known || !unique {
        return Err(PlanError::Changed);
    }

    let mut relabelled = Vec::new();
    for old in &current.seats {
        match kept.get(&old.id) {
            Some(new) if new.label != old.label => relabelled.push(old.id),
            Some(_) => {}
            None if old.reserved => return Err(PlanError::HasReservations(old.label.clone())),
            None => {
                sqlx::query!("DELETE FROM seats WHERE id = $1", old.id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|err| match &err {
                        // Épp most foglalták le.
                        sqlx::Error::Database(e) if e.is_foreign_key_violation() => {
                            PlanError::HasReservations(old.label.clone())
                        }
                        _ => err.into(),
                    })?;
            }
        }
    }
    // Átmeneti címke, hogy két hely címkéje fel is cserélhető legyen.
    sqlx::query!(
        "UPDATE seats SET label = id::text WHERE id = ANY($1)",
        &relabelled
    )
    .execute(&mut *tx)
    .await?;
    for seat in seats {
        match seat.id {
            Some(id) => {
                sqlx::query!(
                    "UPDATE seats SET label = $2, x = $3, y = $4, features = $5, active = $6
                     WHERE id = $1",
                    id,
                    seat.label,
                    seat.x,
                    seat.y,
                    &seat.features,
                    seat.active
                )
                .execute(&mut *tx)
                .await?
            }
            None => {
                sqlx::query!(
                    "INSERT INTO seats (room_id, label, x, y, features, active)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                    room_id,
                    seat.label,
                    seat.x,
                    seat.y,
                    &seat.features,
                    seat.active
                )
                .execute(&mut *tx)
                .await?
            }
        };
    }
    sqlx::query!(
        "UPDATE rooms SET floor_plan_svg = $2 WHERE id = $1",
        room_id,
        svg
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}
