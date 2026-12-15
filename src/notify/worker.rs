//! Outbox-feldolgozó háttérfolyamat.

use anyhow::Context;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor, message::Mailbox};
use sqlx::PgPool;
use time::OffsetDateTime;
use url::Url;

use super::{
    Details, MAX_ATTEMPTS, backoff,
    message::{Kind, build},
};
use crate::config::SmtpConfig;

/// A levelek feladója, hivatkozásaik alapja és a küldés módja.
pub struct Mailer<T> {
    pub transport: T,
    pub from: Mailbox,
    pub base_url: Url,
}

impl Mailer<AsyncSmtpTransport<Tokio1Executor>> {
    pub fn smtp(config: &SmtpConfig, base_url: Url) -> anyhow::Result<Self> {
        Ok(Self {
            transport: AsyncSmtpTransport::<Tokio1Executor>::from_url(&config.url)
                .context("az SMTP_URL érvénytelen (pl. smtp://localhost:1025)")?
                .timeout(Some(std::time::Duration::from_secs(20)))
                .build(),
            from: config
                .from
                .parse()
                .context("a MAIL_FROM érvénytelen (pl. StudyRoom <noreply@example.hu>)")?,
            base_url,
        })
    }
}

/// 30 másodpercenként elküldi az esedékes leveleket.
pub async fn run<T>(db: PgPool, mailer: Mailer<T>)
where
    T: AsyncTransport + Sync,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(30));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        if let Err(err) = process_due(&db, &mailer, OffsetDateTime::now_utc()).await {
            tracing::error!(error = ?err, "az e-mail-sor feldolgozása sikertelen");
        }
    }
}

/// Feldolgozza a `now` időpontig esedékes feladatokat; visszaadja az elküldöttek számát.
///
/// Minden feladat külön tranzakció: a sorzár a küldés végéig él, így több
/// példány sem küldi el kétszer, és egy hiba nem érinti a többi levelet.
pub async fn process_due<T>(
    db: &PgPool,
    mailer: &Mailer<T>,
    now: OffsetDateTime,
) -> anyhow::Result<usize>
where
    T: AsyncTransport + Sync,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    let mut sent = 0;
    loop {
        let mut tx = db.begin().await?;
        let Some(job) = sqlx::query!(
            r#"SELECT id, kind, attempts, note, reservation_id AS "reservation_id!"
               FROM email_jobs
               WHERE sent_at IS NULL AND send_at <= $1 AND attempts < $2
                 AND reservation_id IS NOT NULL
               ORDER BY send_at
               LIMIT 1
               FOR UPDATE SKIP LOCKED"#,
            now,
            MAX_ATTEMPTS
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(sent);
        };

        let details = Details::find(&mut *tx, job.reservation_id).await?;
        let kind = Kind::parse(&job.kind).context("ismeretlen levéltípus")?;
        let Some(details) = details.filter(|d| kind.is_relevant(d, now)) else {
            sqlx::query!("DELETE FROM email_jobs WHERE id = $1", job.id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            continue;
        };

        match deliver(mailer, kind, &details, job.note.as_deref(), now).await {
            Ok(()) => {
                sent += 1;
                sqlx::query!(
                    "UPDATE email_jobs SET sent_at = $2, last_error = NULL WHERE id = $1",
                    job.id,
                    now
                )
                .execute(&mut *tx)
                .await?;
            }
            Err(err) => {
                let attempts = job.attempts + 1;
                tracing::warn!(job_id = %job.id, attempts, error = ?err, "e-mail-küldés sikertelen");
                sqlx::query!(
                    "UPDATE email_jobs SET attempts = $2, send_at = $3, last_error = $4
                     WHERE id = $1",
                    job.id,
                    attempts,
                    now + backoff(attempts),
                    format!("{err:#}")
                )
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
    }
}

async fn deliver<T>(
    mailer: &Mailer<T>,
    kind: Kind,
    details: &Details,
    note: Option<&str>,
    now: OffsetDateTime,
) -> anyhow::Result<()>
where
    T: AsyncTransport + Sync,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    let message = build(kind, details, note, &mailer.from, &mailer.base_url, now)?;
    mailer.transport.send(message).await?;
    Ok(())
}
