//! Óránkénti karbantartás: lejárt munkamenetek, lezárt és régi foglalások.

use sqlx::PgPool;
use time::OffsetDateTime;

pub async fn run(db: PgPool) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
    loop {
        tick.tick().await;
        if let Err(err) = tidy(&db, OffsetDateTime::now_utc()).await {
            tracing::warn!(error = %err, "a karbantartás sikertelen");
        }
    }
}

pub async fn tidy(db: &PgPool, now: OffsetDateTime) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM sessions WHERE expiry_date < $1", now)
        .execute(db)
        .await?;
    // Confirmed → Completed (docs/02-architektura.md 2.7)
    sqlx::query!(
        "UPDATE reservations SET status = 'completed'
         WHERE status = 'confirmed' AND upper(period) <= $1",
        now
    )
    .execute(db)
    .await?;
    // NFR-4: a 6 hónapnál régebbi foglalások anonimizálása, a hozzájuk tartozó levelekkel.
    sqlx::query!(
        "DELETE FROM email_jobs j USING reservations v
         WHERE v.id = j.reservation_id AND upper(v.period) < $1::timestamptz - interval '6 months'",
        now
    )
    .execute(db)
    .await?;
    sqlx::query!(
        "UPDATE reservations SET user_id = NULL
         WHERE user_id IS NOT NULL AND status <> 'confirmed'
           AND upper(period) < $1::timestamptz - interval '6 months'",
        now
    )
    .execute(db)
    .await?;
    Ok(())
}
