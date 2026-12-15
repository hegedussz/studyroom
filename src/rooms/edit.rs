//! Termek és helyek szerkesztése (US-30, US-31).

use sqlx::{PgPool, types::Uuid};
use time::{OffsetDateTime, Time};

use super::{floor_name, plan};

/// Nyitvatartás hétfőtől vasárnapig; `None`: aznap zárva.
pub type Hours = [Option<(Time, Time)>; 7];

#[derive(Debug, Clone)]
pub struct RoomData {
    pub name: String,
    pub building: String,
    pub floor: i16,
    /// A [`plan::sanitize`] kimenete.
    pub floor_plan_svg: String,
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
        "SELECT name, building, floor, floor_plan_svg, active FROM rooms WHERE id = $1",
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
        floor_plan_svg: room.floor_plan_svg,
        active: room.active,
        hours,
    }))
}

/// Új terem (`id: None`) vagy meglévő módosítása; `None`, ha nincs ilyen terem.
pub async fn save(db: &PgPool, id: Option<Uuid>, room: &RoomData) -> sqlx::Result<Option<Uuid>> {
    let mut tx = db.begin().await?;
    let saved = match id {
        None => Some(
            sqlx::query_scalar!(
                "INSERT INTO rooms (name, building, floor, floor_plan_svg, active)
                 VALUES ($1, $2, $3, $4, $5) RETURNING id",
                room.name,
                room.building,
                room.floor,
                room.floor_plan_svg,
                room.active
            )
            .fetch_one(&mut *tx)
            .await?,
        ),
        Some(id) => {
            sqlx::query_scalar!(
                "UPDATE rooms SET name = $2, building = $3, floor = $4,
                     floor_plan_svg = $5, active = $6
                 WHERE id = $1 RETURNING id",
                id,
                room.name,
                room.building,
                room.floor,
                room.floor_plan_svg,
                room.active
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

#[derive(Debug, Clone)]
pub struct SeatData {
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub features: Vec<String>,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct EditSeat {
    pub id: Uuid,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub features: Vec<String>,
    pub active: bool,
}

/// A terem összes helye, az inaktívak is.
pub async fn seats(db: &PgPool, room_id: Uuid) -> sqlx::Result<Vec<EditSeat>> {
    sqlx::query_as!(
        EditSeat,
        "SELECT id, label, x, y, features, active FROM seats
         WHERE room_id = $1 ORDER BY y, x, label",
        room_id
    )
    .fetch_all(db)
    .await
}

#[derive(Debug, thiserror::Error)]
pub enum SeatError {
    #[error("Ez a hely nem található.")]
    NotFound,
    #[error("A hely nem fér rá az alaprajzra.")]
    OutOfPlan,
    #[error("Ebben a teremben már van ilyen címkéjű hely.")]
    LabelTaken,
    #[error("Itt fedné a(z) {0} helyet. Válassz másik pontot!")]
    Overlaps(String),
    #[error("Erre a helyre már volt foglalás, ezért nem törölhető. Állítsd inaktívra!")]
    HasReservations,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for SeatError {
    fn from(err: sqlx::Error) -> Self {
        match err.as_database_error().and_then(|e| e.constraint()) {
            Some("seats_room_id_label_key") => Self::LabelTaken,
            Some("reservations_seat_id_fkey") => Self::HasReservations,
            Some("seats_room_id_fkey") => Self::NotFound,
            _ => Self::Database(err),
        }
    }
}

/// Egy hely mérete az alaprajzon.
const SEAT_WIDTH: f32 = 40.0;
const SEAT_HEIGHT: f32 = 32.0;

/// Új hely (`id: None`) vagy meglévő módosítása.
pub async fn save_seat(
    db: &PgPool,
    room_id: Uuid,
    id: Option<Uuid>,
    seat: &SeatData,
) -> Result<(), SeatError> {
    let (dx, dy) = (SEAT_WIDTH / 2.0, SEAT_HEIGHT / 2.0);
    if !(dx..=plan::WIDTH - dx).contains(&seat.x) || !(dy..=plan::HEIGHT - dy).contains(&seat.y) {
        return Err(SeatError::OutOfPlan);
    }
    // Az egymást fedő helyek közül az egyikre nem lehetne kattintani.
    if seat.active
        && let Some(other) = seats(db, room_id).await?.into_iter().find(|s| {
            s.active
                && Some(s.id) != id
                && (s.x - seat.x).abs() < SEAT_WIDTH
                && (s.y - seat.y).abs() < SEAT_HEIGHT
        })
    {
        return Err(SeatError::Overlaps(other.label));
    }
    let Some(id) = id else {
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
        .execute(db)
        .await?;
        return Ok(());
    };
    let updated = sqlx::query!(
        "UPDATE seats SET label = $3, x = $4, y = $5, features = $6, active = $7
         WHERE id = $1 AND room_id = $2",
        id,
        room_id,
        seat.label,
        seat.x,
        seat.y,
        &seat.features,
        seat.active
    )
    .execute(db)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(SeatError::NotFound);
    }
    Ok(())
}

/// Csak olyan hely törölhető, amelyre sosem volt foglalás.
pub async fn delete_seat(db: &PgPool, room_id: Uuid, id: Uuid) -> Result<(), SeatError> {
    let deleted = sqlx::query!(
        "DELETE FROM seats WHERE id = $1 AND room_id = $2",
        id,
        room_id
    )
    .execute(db)
    .await?
    .rows_affected();
    if deleted == 0 {
        return Err(SeatError::NotFound);
    }
    Ok(())
}
