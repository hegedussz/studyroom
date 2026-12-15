//! Adatbázis-kapcsolat és migrációk.

use std::time::Duration;

use anyhow::Context;
use sqlx::{PgPool, postgres::PgPoolOptions};

/// A `migrations/` mappa tartalma fordításkor beágyazódik a binárisba.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

pub async fn connect(database_url: &str) -> anyhow::Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
        .context("nem sikerült csatlakozni az adatbázishoz")
}

pub async fn migrate(pool: &PgPool) -> anyhow::Result<()> {
    // Visszaálláskor a régi változat egy újabb sémával indul: a számára
    // ismeretlen, már lefutott migráció nem hiba (ADR-0012).
    sqlx::migrate!("./migrations")
        .set_ignore_missing(true)
        .run(pool)
        .await
        .context("az adatbázis-migráció sikertelen")
}
