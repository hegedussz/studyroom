//! E-mail értesítések: outbox, háttérfolyamat, `.ics` (ADR-0008).
//!
//! US-17, US-20..22. A feladatokat a kiváltó művelet saját tranzakciójában kell
//! sorba állítani, így értesítés csak valóban rögzített eseményről megy ki.

mod ics;
mod message;
mod worker;

use sqlx::{PgConnection, types::Uuid};
use time::{Duration, OffsetDateTime};

pub use ics::calendar;
pub use message::Details;
pub use worker::{Mailer, process_due, run};

/// Foglaláskor: visszaigazolás azonnal, emlékeztető a profil beállítása szerint.
pub async fn reservation_created(
    conn: &mut PgConnection,
    reservation_id: Uuid,
    now: OffsetDateTime,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO email_jobs (user_id, reservation_id, kind, send_at)
         SELECT user_id, id, 'confirmation', $2 FROM reservations
         WHERE id = $1 AND user_id IS NOT NULL",
        reservation_id,
        now
    )
    .execute(&mut *conn)
    .await?;
    schedule_reminders(conn, None, Some(reservation_id), now).await
}

/// Lemondáskor: a függő levelek törlése, és értesítés a lemondásról.
pub async fn reservation_cancelled(
    conn: &mut PgConnection,
    reservation_id: Uuid,
    now: OffsetDateTime,
) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM email_jobs WHERE reservation_id = $1 AND sent_at IS NULL",
        reservation_id
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO email_jobs (user_id, reservation_id, kind, send_at)
         SELECT user_id, id, 'cancellation', $2 FROM reservations
         WHERE id = $1 AND user_id IS NOT NULL",
        reservation_id,
        now
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Lezáráskor: a függő levelek törlése, és értesítés az indokkal (US-32).
pub async fn reservations_closed(
    conn: &mut PgConnection,
    reservation_ids: &[Uuid],
    reason: &str,
    now: OffsetDateTime,
) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM email_jobs WHERE reservation_id = ANY($1) AND sent_at IS NULL",
        reservation_ids
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO email_jobs (user_id, reservation_id, kind, send_at, note)
         SELECT user_id, id, 'closure', $2, $3 FROM reservations
         WHERE id = ANY($1) AND user_id IS NOT NULL",
        reservation_ids,
        now,
        reason
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Az emlékeztető-beállítás módosításakor a függő emlékeztetők újraütemezése.
pub async fn reminder_setting_changed(
    conn: &mut PgConnection,
    user_id: Uuid,
    now: OffsetDateTime,
) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM email_jobs WHERE user_id = $1 AND kind = 'reminder' AND sent_at IS NULL",
        user_id
    )
    .execute(&mut *conn)
    .await?;
    schedule_reminders(conn, Some(user_id), None, now).await
}

/// Emlékeztető minden érintett, még hátralévő foglaláshoz. Ha az emlékeztető
/// ideje már elmúlt (pl. 10 perccel a kezdés előtt foglalt), nem küldünk.
async fn schedule_reminders(
    conn: &mut PgConnection,
    user_id: Option<Uuid>,
    reservation_id: Option<Uuid>,
    now: OffsetDateTime,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO email_jobs (user_id, reservation_id, kind, send_at)
         SELECT u.id, v.id, 'reminder', lower(v.period) - make_interval(mins => u.reminder_minutes)
         FROM reservations v JOIN users u ON u.id = v.user_id
         WHERE (u.id = $1 OR v.id = $2)
           AND v.status = 'confirmed' AND u.reminder_minutes > 0
           AND lower(v.period) - make_interval(mins => u.reminder_minutes) > $3
           AND NOT EXISTS (SELECT 1 FROM email_jobs j
                           WHERE j.reservation_id = v.id AND j.kind = 'reminder')",
        user_id,
        reservation_id,
        now
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Ennyi sikertelen kísérlet után nem próbálkozunk tovább.
const MAX_ATTEMPTS: i32 = 6;

/// Várakozás a következő kísérletig: 2, 4, 8, … perc.
fn backoff(attempts: i32) -> Duration {
    Duration::minutes(1 << attempts.clamp(0, MAX_ATTEMPTS))
}
