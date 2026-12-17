//! E-mail értesítések (US-17, US-20..22, NFR-7) és karbantartás (NFR-4).

use std::{
    pin::Pin,
    sync::atomic::{AtomicUsize, Ordering},
};

use lettre::{AsyncTransport, address::Envelope, transport::stub::AsyncStubTransport};
use sqlx::{PgPool, types::Uuid};
use studyroom::{
    booking::{BookingPolicy, Cancel, cancel, reserve},
    maintenance::tidy,
    notify::{Mailer, process_due, reminder_setting_changed},
    rooms::seed_demo,
    slot::{Slot, iso, to_local},
};
use time::{Duration, OffsetDateTime};

fn mailer(transport: AsyncStubTransport) -> Mailer<AsyncStubTransport> {
    Mailer {
        transport,
        from: "StudyRoom <noreply@example.hu>".parse().unwrap(),
        base_url: "https://studyroom.example".parse().unwrap(),
    }
}

/// Egy foglalás két nap múlva 10:00-ra: (felhasználó, foglalás, kezdés).
async fn booked(db: &PgPool, now: OffsetDateTime) -> (Uuid, Uuid, OffsetDateTime) {
    seed_demo(db).await.unwrap();
    let user: Uuid = sqlx::query_scalar(
        "INSERT INTO users (email, full_name, provider, external_subject, profile_completed_at)
         VALUES ('anna@example.com', 'Kiss Anna', 'google', 'a', now()) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let seat: Uuid = sqlx::query_scalar("SELECT id FROM seats WHERE label = 'A1'")
        .fetch_one(db)
        .await
        .unwrap();
    let date = to_local(now).date() + Duration::days(2);
    let slot = Slot::parse(&iso(date), "10:00", "60").unwrap();
    let id = reserve(db, &BookingPolicy::default(), user, seat, &slot, now)
        .await
        .unwrap();
    (user, id, slot.period().unwrap().start)
}

/// (típus, mikor) a még el nem küldött levelekről
async fn pending(db: &PgPool) -> Vec<(String, OffsetDateTime)> {
    sqlx::query_as("SELECT kind, send_at FROM email_jobs WHERE sent_at IS NULL ORDER BY send_at")
        .fetch_all(db)
        .await
        .unwrap()
}

/// Az elküldött levelek nyers szövege.
async fn raw(mailer: &Mailer<AsyncStubTransport>) -> Vec<String> {
    let sent = mailer.transport.messages().await;
    sent.into_iter().map(|(_, body)| body).collect()
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn confirmation_then_reminder(db: PgPool) {
    let now = OffsetDateTime::now_utc();
    let (_, _, start) = booked(&db, now).await;
    let m = mailer(AsyncStubTransport::new_ok());

    assert_eq!(process_due(&db, &m, now).await.unwrap(), 1);
    assert_eq!(
        process_due(&db, &m, now).await.unwrap(),
        0,
        "nincs duplázás"
    );
    let mails = raw(&m).await;
    assert!(mails[0].contains("anna@example.com"));
    assert!(mails[0].contains("text/calendar") && mails[0].contains("foglalas.ics"));

    let hour = Duration::hours(1);
    let early = start - hour - Duration::minutes(1);
    assert_eq!(process_due(&db, &m, early).await.unwrap(), 0);
    assert_eq!(process_due(&db, &m, start - hour).await.unwrap(), 1);
    assert!(!raw(&m).await[1].contains("text/calendar"));
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn cancellation_replaces_pending_mails(db: PgPool) {
    let now = OffsetDateTime::now_utc();
    let (user, id, start) = booked(&db, now).await;
    let m = mailer(AsyncStubTransport::new_ok());
    process_due(&db, &m, now).await.unwrap();

    cancel(&db, user, id, now).await.unwrap();
    let kinds: Vec<_> = pending(&db).await.into_iter().map(|(k, _)| k).collect();
    assert_eq!(kinds, ["cancellation"]);
    assert_eq!(process_due(&db, &m, start).await.unwrap(), 1);
}

/// Az első levél küldése közben a felhasználó lemondja a foglalást, és egy
/// másik példány is feldolgozza a sort.
struct SlowTransport {
    db: PgPool,
    user: Uuid,
    reservation: Uuid,
    now: OffsetDateTime,
    calls: AtomicUsize,
}

impl AsyncTransport for SlowTransport {
    type Ok = ();
    type Error = std::io::Error;

    fn send_raw<'a, 'b, 'c, 'r>(
        &'a self,
        _: &'b Envelope,
        _: &'c [u8],
    ) -> Pin<Box<dyn Future<Output = Result<(), std::io::Error>> + Send + 'r>>
    where
        'a: 'r,
        'b: 'r,
        'c: 'r,
        Self: 'r,
    {
        Box::pin(async {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                let other = mailer(AsyncStubTransport::new_ok());
                let sent = process_due(&self.db, &other, self.now).await.unwrap();
                assert_eq!(sent, 0, "a másik példány nem küldi el újra");

                let cancelling = cancel(&self.db, self.user, self.reservation, self.now);
                let done = tokio::time::timeout(std::time::Duration::from_secs(5), cancelling)
                    .await
                    .expect("a lemondás nem várhat a levélküldésre");
                assert_eq!(done.unwrap(), Cancel::Done);
            }
            Ok(())
        })
    }
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn sending_does_not_block_cancellation(db: PgPool) {
    let now = OffsetDateTime::now_utc();
    let (user, reservation, _) = booked(&db, now).await;
    let m = Mailer {
        transport: SlowTransport {
            db: db.clone(),
            user,
            reservation,
            now,
            calls: AtomicUsize::new(0),
        },
        from: "StudyRoom <noreply@example.hu>".parse().unwrap(),
        base_url: "https://studyroom.example".parse().unwrap(),
    };
    // A visszaigazolás, majd a közben sorba állított lemondási értesítés.
    assert_eq!(process_due(&db, &m, now).await.unwrap(), 2);
    assert!(pending(&db).await.is_empty());
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn failures_back_off_and_give_up(db: PgPool) {
    let mut now = OffsetDateTime::now_utc();
    booked(&db, now).await;
    sqlx::query("DELETE FROM email_jobs WHERE kind = 'reminder'")
        .execute(&db)
        .await
        .unwrap();
    let m = mailer(AsyncStubTransport::new_error());

    for attempt in 1..=6 {
        assert_eq!(process_due(&db, &m, now).await.unwrap(), 0);
        assert_eq!(raw(&m).await.len(), attempt);
        // A várakozási idő lejárta előtt nincs új kísérlet.
        let wait = Duration::minutes(1 << attempt);
        process_due(&db, &m, now + wait - Duration::seconds(1))
            .await
            .unwrap();
        assert_eq!(raw(&m).await.len(), attempt);
        now += wait;
    }
    process_due(&db, &m, now + Duration::days(1)).await.unwrap();
    assert_eq!(raw(&m).await.len(), 6);
    let error: Option<String> = sqlx::query_scalar("SELECT last_error FROM email_jobs")
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(error.is_some());
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn reminder_follows_the_profile_setting(db: PgPool) {
    let now = OffsetDateTime::now_utc();
    let (user, _, start) = booked(&db, now).await;
    let m = mailer(AsyncStubTransport::new_ok());
    process_due(&db, &m, now).await.unwrap();

    for (minutes, expected) in [(15, Some(15)), (0, None), (1440, Some(1440))] {
        sqlx::query("UPDATE users SET reminder_minutes = $1")
            .bind(minutes)
            .execute(&db)
            .await
            .unwrap();
        let mut conn = db.acquire().await.unwrap();
        reminder_setting_changed(&mut conn, user, now)
            .await
            .unwrap();
        let due: Vec<_> = pending(&db).await.into_iter().map(|(_, at)| at).collect();
        let expected: Vec<_> = expected
            .map(|m| start - Duration::minutes(m))
            .into_iter()
            .collect();
        assert_eq!(due, expected, "{minutes}");
    }

    // A kezdés után (pl. hosszú leállás miatt) már nincs értelme elküldeni.
    assert_eq!(process_due(&db, &m, start).await.unwrap(), 0);
    assert!(pending(&db).await.is_empty());
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn old_reservations_are_completed_then_anonymized(db: PgPool) {
    let now = OffsetDateTime::now_utc();
    let (user, id, start) = booked(&db, now).await;
    let row = || async {
        sqlx::query_as::<_, (String, Option<Uuid>)>(
            "SELECT status, user_id FROM reservations WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&db)
        .await
        .unwrap()
    };

    tidy(&db, start).await.unwrap();
    assert_eq!(row().await, ("confirmed".into(), Some(user)));
    tidy(&db, start + Duration::hours(1)).await.unwrap();
    assert_eq!(row().await, ("completed".into(), Some(user)));
    tidy(&db, start + Duration::days(190)).await.unwrap();
    assert_eq!(row().await, ("completed".into(), None));
    assert!(pending(&db).await.is_empty());
}
