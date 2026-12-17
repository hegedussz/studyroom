//! Foglalás, lemondás (US-13, US-15, US-16).

use sqlx::{PgConnection, PgExecutor, PgPool, types::Uuid};
use time::OffsetDateTime;

use super::{
    BookingPolicy,
    rules::{SeatRequest, can_cancel, check_request},
};
use crate::{
    notify, rooms,
    slot::{Slot, date_hu, hm, to_local},
};

#[derive(Debug, thiserror::Error)]
pub enum BookingError {
    /// A sáv megsért egy szabályt; a szöveg a felhasználónak szól.
    #[error("{0}")]
    Policy(String),
    #[error("Ez a hely nem található.")]
    SeatNotFound,
    #[error("A terem ebben az időszakban nincs nyitva.")]
    RoomClosed,
    #[error("Ezt a helyet erre az időszakra lezárták. Válassz másikat!")]
    Closed,
    #[error("Ezt a helyet épp most foglalták le. Válassz másikat!")]
    SeatTaken,
    #[error("Ebben az időszakban már van foglalásod.")]
    UserOverlap,
    #[error("Már {0} aktív foglalásod van, ennél több nem lehet. Előbb mondj le egyet!")]
    TooManyActive(i64),
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for BookingError {
    fn from(err: sqlx::Error) -> Self {
        // A versenyhelyzetet az EXCLUDE kényszerek döntik el (ADR-0003).
        match err.as_database_error().and_then(|e| e.constraint()) {
            Some("no_seat_overlap") => Self::SeatTaken,
            Some("no_user_overlap") => Self::UserOverlap,
            _ => Self::Database(err),
        }
    }
}

pub async fn reserve(
    db: &PgPool,
    policy: &BookingPolicy,
    user_id: Uuid,
    seat_id: Uuid,
    slot: &Slot,
    now: OffsetDateTime,
) -> Result<Uuid, BookingError> {
    let period = policy.validate(slot, now).map_err(BookingError::Policy)?;

    let mut tx = db.begin().await?;
    // Egyszerre érkező lezárás (`closure::close`) és teremszerkesztés ellen: a döntés
    // adatait a zárolás után olvassuk. A felhasználó sora előtt kell zárolni, különben
    // a lezárással holtpontba kerülhetne.
    sqlx::query!(
        "SELECT r.id FROM rooms r JOIN seats s ON s.room_id = r.id
         WHERE s.id = $1 FOR SHARE OF r",
        seat_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(BookingError::SeatNotFound)?;

    let rooms = rooms::availability_in(&mut tx, slot).await?;
    let (room, seat) = rooms
        .iter()
        .find_map(|r| Some((r, r.seats.iter().find(|s| s.id == seat_id)?)))
        .ok_or(BookingError::SeatNotFound)?;

    let closed = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM closures
               WHERE room_id = $1 AND (seat_id IS NULL OR seat_id = $2)
                 AND period && tstzrange($3, $4)) AS "closed!""#,
        room.room.id,
        seat_id,
        period.start,
        period.end
    )
    .fetch_one(&mut *tx)
    .await?;
    // A felhasználó sorának zárolása nélkül párhuzamos kérésekkel túlléphető lenne a BR-4.
    sqlx::query!("SELECT id FROM users WHERE id = $1 FOR UPDATE", user_id)
        .fetch_one(&mut *tx)
        .await?;
    let active = count_active(&mut *tx, user_id, now).await?;
    let request = SeatRequest {
        open: room.open,
        closed,
        free: seat.free,
        active,
    };
    check_request(policy, request)?;
    let id = sqlx::query_scalar!(
        "INSERT INTO reservations (user_id, seat_id, period)
         VALUES ($1, $2, tstzrange($3, $4)) RETURNING id",
        user_id,
        seat_id,
        period.start,
        period.end
    )
    .fetch_one(&mut *tx)
    .await?;
    notify::reservation_created(&mut tx, id, now).await?;
    tx.commit().await?;
    Ok(id)
}

/// A felhasználó érvényes, még le nem járt foglalásainak száma.
pub async fn count_active(
    db: impl PgExecutor<'_>,
    user_id: Uuid,
    now: OffsetDateTime,
) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM reservations
           WHERE user_id = $1 AND status = 'confirmed' AND upper(period) > $2"#,
        user_id,
        now
    )
    .fetch_one(db)
    .await
}

/// Fióktörlés előtt: az érvényes foglalások megszűnnek, a már elkezdődött is. Ami
/// lejárt, de a karbantartás még nem zárta le, teljesültnek számít.
pub async fn release_all(
    conn: &mut PgConnection,
    user_id: Uuid,
    now: OffsetDateTime,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE reservations SET
             status = CASE WHEN upper(period) > $2 THEN 'cancelled' ELSE 'completed' END,
             cancelled_at = CASE WHEN upper(period) > $2 THEN $2::timestamptz END
         WHERE user_id = $1 AND status = 'confirmed'",
        user_id,
        now
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Cancel {
    Done,
    /// Nincs ilyen foglalása a felhasználónak.
    NotFound,
    /// Már elkezdődött, vagy korábban lemondták.
    TooLate,
}

/// Lemondás a kezdés előtt; a hely azonnal felszabadul.
pub async fn cancel(
    db: &PgPool,
    user_id: Uuid,
    id: Uuid,
    now: OffsetDateTime,
) -> sqlx::Result<Cancel> {
    let mut tx = db.begin().await?;
    // A sor zárolva marad, így a döntés és a módosítás között nem változhat.
    let Some(r) = sqlx::query!(
        r#"SELECT status, lower(period) AS "start!" FROM reservations
           WHERE id = $1 AND user_id = $2 FOR UPDATE"#,
        id,
        user_id
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(Cancel::NotFound);
    };
    if !can_cancel(&r.status, r.start, now) {
        return Ok(Cancel::TooLate);
    }
    sqlx::query!(
        "UPDATE reservations SET status = 'cancelled', cancelled_at = $2 WHERE id = $1",
        id,
        now
    )
    .execute(&mut *tx)
    .await?;
    notify::reservation_cancelled(&mut tx, id, now).await?;
    tx.commit().await?;
    Ok(Cancel::Done)
}

#[derive(Debug)]
pub struct Reservation {
    pub id: Uuid,
    pub room: String,
    pub seat: String,
    pub start: OffsetDateTime,
    pub end: OffsetDateTime,
    pub status: String,
}

impl Reservation {
    pub fn can_cancel(&self, now: &OffsetDateTime) -> bool {
        can_cancel(&self.status, self.start, *now)
    }

    pub fn when(&self) -> String {
        let (start, end) = (to_local(self.start), to_local(self.end));
        format!(
            "{}, {}–{}",
            date_hu(start.date()),
            hm(start.time()),
            hm(end.time())
        )
    }

    pub fn status_name(&self, now: &OffsetDateTime) -> &'static str {
        match self.status.as_str() {
            "cancelled" => "Lemondva",
            "confirmed" if self.end > *now => "Aktív",
            _ => "Teljesült",
        }
    }
}

/// A felhasználó egy foglalása; másé nem látható.
pub async fn find(db: &PgPool, user_id: Uuid, id: Uuid) -> sqlx::Result<Option<Reservation>> {
    sqlx::query_as!(
        Reservation,
        r#"SELECT v.id, r.name AS room, s.label AS seat, v.status,
                  lower(v.period) AS "start!", upper(v.period) AS "end!"
           FROM reservations v
           JOIN seats s ON s.id = v.seat_id
           JOIN rooms r ON r.id = s.room_id
           WHERE v.id = $1 AND v.user_id = $2"#,
        id,
        user_id
    )
    .fetch_optional(db)
    .await
}

/// A felhasználó összes saját foglalásának lekérdezése (US-14).
pub async fn list_own(db: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<Reservation>> {
    sqlx::query_as!(
        Reservation,
        r#"SELECT v.id, r.name AS room, s.label AS seat, v.status,
                  lower(v.period) AS "start!", upper(v.period) AS "end!"
           FROM reservations v
           JOIN seats s ON s.id = v.seat_id
           JOIN rooms r ON r.id = s.room_id
           WHERE v.user_id = $1
           ORDER BY lower(v.period) ASC, v.id ASC"#,
        user_id
    )
    .fetch_all(db)
    .await
}
