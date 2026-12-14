//! Konfiguráció környezeti változókból (12-factor).

use std::net::SocketAddr;

use anyhow::Context;

#[derive(Debug, Clone)]
pub struct Config {
    /// `DATABASE_URL` – kötelező.
    pub database_url: String,
    /// `BIND_ADDR` – alapértelmezés: `0.0.0.0:8080`.
    pub bind_addr: SocketAddr,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url =
            std::env::var("DATABASE_URL").context("a DATABASE_URL környezeti változó hiányzik")?;
        let bind_addr = std::env::var("BIND_ADDR")
            .unwrap_or_else(|_| "0.0.0.0:8080".into())
            .parse()
            .context("a BIND_ADDR érvénytelen (pl. 0.0.0.0:8080)")?;
        Ok(Self {
            database_url,
            bind_addr,
        })
    }
}
