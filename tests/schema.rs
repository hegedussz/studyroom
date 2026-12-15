//! Az adatbázisséma kényszerei (BR-7, BR-8, NFR-2, NFR-4).

use sqlx::{PgPool, types::Uuid};

async fn user(db: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (email, full_name, provider, external_subject)
         VALUES ($1 || '@example.com', $1, 'google', $1) RETURNING id",
    )
    .bind(name)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn room(db: &PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO rooms (name, building, floor) VALUES ('Olvasó', 'A', 1) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

async fn seat(db: &PgPool, room: Uuid, label: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO seats (room_id, label, x, y) VALUES ($1, $2, 0, 0) RETURNING id",
    )
    .bind(room)
    .bind(label)
    .fetch_one(db)
    .await
    .unwrap()
}

/// Foglalás 2030-01-07-én; a `period` pl. `[10:00,12:00)`.
async fn reserve(db: &PgPool, user: Uuid, seat: Uuid, period: &str) -> sqlx::Result<Uuid> {
    let period = period
        .replace('[', "[2030-01-07 ")
        .replace(',', "+00,2030-01-07 ")
        .replace(')', "+00)")
        .replace(']', "+00]");
    sqlx::query_scalar(
        "INSERT INTO reservations (user_id, seat_id, period)
         VALUES ($1, $2, $3::tstzrange) RETURNING id",
    )
    .bind(user)
    .bind(seat)
    .bind(period)
    .fetch_one(db)
    .await
}

/// A megsértett kényszer neve.
fn constraint<T: std::fmt::Debug>(res: sqlx::Result<T>) -> String {
    let err = res.expect_err("a kényszernek el kellett volna utasítania");
    err.as_database_error()
        .and_then(|e| e.constraint())
        .unwrap_or_else(|| panic!("nem kényszerhiba: {err}"))
        .to_owned()
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn seat_cannot_be_double_booked(db: PgPool) {
    let (anna, bela) = (user(&db, "anna").await, user(&db, "bela").await);
    let s = seat(&db, room(&db).await, "A1").await;

    reserve(&db, anna, s, "[10:00,12:00)").await.unwrap();

    let err = reserve(&db, bela, s, "[11:00,13:00)").await.unwrap_err();
    assert_eq!(
        err.as_database_error().unwrap().code().as_deref(),
        Some("23P01")
    );
    assert_eq!(constraint::<Uuid>(Err(err)), "no_seat_overlap");

    // Közvetlenül utána viszont foglalható.
    reserve(&db, bela, s, "[12:00,13:00)").await.unwrap();
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn user_cannot_hold_two_seats_at_once(db: PgPool) {
    let anna = user(&db, "anna").await;
    let r = room(&db).await;
    let (s1, s2) = (seat(&db, r, "A1").await, seat(&db, r, "A2").await);

    reserve(&db, anna, s1, "[10:00,12:00)").await.unwrap();
    assert_eq!(
        constraint(reserve(&db, anna, s2, "[11:30,12:30)").await),
        "no_user_overlap"
    );
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn cancelled_reservation_frees_the_seat(db: PgPool) {
    let (anna, bela) = (user(&db, "anna").await, user(&db, "bela").await);
    let s = seat(&db, room(&db).await, "A1").await;

    let id = reserve(&db, anna, s, "[10:00,12:00)").await.unwrap();
    sqlx::query("UPDATE reservations SET status = 'cancelled', cancelled_at = now() WHERE id = $1")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();

    reserve(&db, bela, s, "[10:00,12:00)").await.unwrap();
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn concurrent_bookings_have_one_winner(db: PgPool) {
    let s = seat(&db, room(&db).await, "A1").await;
    let mut tasks = Vec::new();
    for i in 0..8 {
        let u = user(&db, &format!("user{i}")).await;
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            reserve(&db, u, s, "[10:00,12:00)").await.is_ok()
        }));
    }

    let mut winners = 0;
    for t in tasks {
        winners += usize::from(t.await.unwrap());
    }
    assert_eq!(winners, 1);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn period_must_be_half_open_and_non_empty(db: PgPool) {
    let anna = user(&db, "anna").await;
    let s = seat(&db, room(&db).await, "A1").await;

    for period in ["[10:00,12:00]", "[10:00,10:00)"] {
        assert_eq!(
            constraint(reserve(&db, anna, s, period).await),
            "reservations_period_valid"
        );
    }
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn deleting_user_anonymizes_only_inactive_reservations(db: PgPool) {
    let anna = user(&db, "anna").await;
    let s = seat(&db, room(&db).await, "A1").await;
    let id = reserve(&db, anna, s, "[10:00,12:00)").await.unwrap();
    let delete = || sqlx::query("DELETE FROM users WHERE id = $1").bind(anna);

    // Aktív foglalással a fiók nem törölhető.
    assert_eq!(
        constraint(delete().execute(&db).await),
        "reservations_confirmed_has_user"
    );

    sqlx::query("UPDATE reservations SET status = 'completed' WHERE id = $1")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    delete().execute(&db).await.unwrap();

    let owner: Option<Uuid> = sqlx::query_scalar("SELECT user_id FROM reservations WHERE id = $1")
        .bind(id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(owner, None);
}

#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn closure_seat_must_belong_to_room(db: PgPool) {
    let (r1, r2) = (room(&db).await, room(&db).await);
    let s = seat(&db, r1, "A1").await;
    let close = |room: Uuid, seat: Option<Uuid>| {
        sqlx::query(
            "INSERT INTO closures (room_id, seat_id, period, reason)
             VALUES ($1, $2, '[2030-01-07 08:00+00,2030-01-07 10:00+00)', 'takarítás')",
        )
        .bind(room)
        .bind(seat)
    };

    close(r1, Some(s)).execute(&db).await.unwrap();
    close(r2, None).execute(&db).await.unwrap();
    assert!(close(r2, Some(s)).execute(&db).await.is_err());
}

/// Visszaállás után a régi változatnak egy újabb sémával is el kell indulnia.
#[sqlx::test(migrator = "studyroom::db::MIGRATOR")]
async fn newer_migrations_do_not_block_an_older_version(db: PgPool) {
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES (99990101000000, 'jövőbeli', true, '', 0)",
    )
    .execute(&db)
    .await
    .unwrap();
    studyroom::db::migrate(&db).await.unwrap();
}
