//! Terem vagy hely ideiglenes lezárása (US-32).

use sqlx::{PgPool, types::Uuid};
use time::OffsetDateTime;

use crate::{
    notify,
    slot::{Period, date_hu, hm, to_local},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Room(Uuid),
    Seat(Uuid),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Closed {
    /// Ennyi foglalás törlődött.
    Done(usize),
    /// Nem történt semmi: ennyi foglalás törlődne, és a hívó nem ennyit hagyott jóvá.
    Unconfirmed(usize),
    NotFound,
}

/// Rögzíti a lezárást, törli az érintett foglalásokat, és értesíti a foglalókat.
/// `confirmed`: hány foglalás törlését hagyta jóvá az adminisztrátor.
pub async fn close(
    db: &PgPool,
    target: Target,
    period: Period,
    reason: &str,
    confirmed: usize,
    now: OffsetDateTime,
) -> sqlx::Result<Closed> {
    let (room_id, seat_id) = match target {
        Target::Room(id) => (Some(id), None),
        Target::Seat(id) => (None, Some(id)),
    };
    let mut tx = db.begin().await?;
    // A `reserve` ugyanezt a sort zárolja: a lezárással egy időben érkező
    // foglalás vagy előbb elkészül és itt törlődik, vagy már látja a lezárást.
    let Some(room_id) = sqlx::query_scalar!(
        "SELECT id FROM rooms
         WHERE id = $1 OR id = (SELECT room_id FROM seats WHERE id = $2)
         FOR UPDATE",
        room_id,
        seat_id
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(Closed::NotFound);
    };
    sqlx::query!(
        "INSERT INTO closures (room_id, seat_id, period, reason)
         VALUES ($1, $2, tstzrange($3, $4), $5)",
        room_id,
        seat_id,
        period.start,
        period.end,
        reason
    )
    .execute(&mut *tx)
    .await?;
    let affected = sqlx::query_scalar!(
        "UPDATE reservations v SET status = 'cancelled', cancelled_at = $5
         FROM seats s
         WHERE s.id = v.seat_id AND s.room_id = $1 AND ($2::uuid IS NULL OR s.id = $2)
           AND v.status = 'confirmed' AND v.period && tstzrange($3, $4)
           AND upper(v.period) > $5
         RETURNING v.id",
        room_id,
        seat_id,
        period.start,
        period.end,
        now
    )
    .fetch_all(&mut *tx)
    .await?;
    if affected.len() != confirmed {
        tx.rollback().await?;
        return Ok(Closed::Unconfirmed(affected.len()));
    }
    notify::reservations_closed(&mut tx, &affected, reason, now).await?;
    tx.commit().await?;
    Ok(Closed::Done(affected.len()))
}

#[derive(Debug)]
pub struct Closure {
    pub id: Uuid,
    pub room: String,
    pub seat: Option<String>,
    pub start: OffsetDateTime,
    pub end: OffsetDateTime,
    pub reason: String,
}

impl Closure {
    pub fn when(&self) -> String {
        let (start, end) = (to_local(self.start), to_local(self.end));
        let from = format!("{} {}", date_hu(start.date()), hm(start.time()));
        if start.date() == end.date() {
            format!("{from}–{}", hm(end.time()))
        } else {
            format!("{from} – {} {}", date_hu(end.date()), hm(end.time()))
        }
    }
}

/// A folyamatban lévő és a jövőbeli lezárások.
pub async fn closures(db: &PgPool, now: OffsetDateTime) -> sqlx::Result<Vec<Closure>> {
    sqlx::query_as!(
        Closure,
        r#"SELECT c.id, r.name AS room, s.label AS "seat?", c.reason,
                  lower(c.period) AS "start!", upper(c.period) AS "end!"
           FROM closures c
           JOIN rooms r ON r.id = c.room_id
           LEFT JOIN seats s ON s.id = c.seat_id
           WHERE upper(c.period) > $1
           ORDER BY lower(c.period), r.name"#,
        now
    )
    .fetch_all(db)
    .await
}

/// Feloldás; a törölt foglalások nem állnak vissza. `false`, ha nincs ilyen.
pub async fn reopen(db: &PgPool, id: Uuid) -> sqlx::Result<bool> {
    let done = sqlx::query!("DELETE FROM closures WHERE id = $1", id)
        .execute(db)
        .await?;
    Ok(done.rows_affected() == 1)
}
