//! Konfiguráció környezeti változókból (12-factor).

use std::net::SocketAddr;

use anyhow::Context;
use url::Url;

use crate::auth::Provider;

#[derive(Clone)]
pub struct Config {
    /// `DATABASE_URL` – kötelező.
    pub database_url: String,
    /// `BIND_ADDR` – alapértelmezés: `0.0.0.0:8080`.
    pub bind_addr: SocketAddr,
    pub oidc: OidcConfig,
    pub smtp: SmtpConfig,
    /// `DEMO_DATA=true` – üres adatbázisba mintatermeket tölt (fejlesztéshez).
    pub demo_data: bool,
}

/// Levélküldés (ADR-0008). Nincs `Debug`: az URL jelszót tartalmazhat.
#[derive(Clone)]
pub struct SmtpConfig {
    /// `SMTP_URL` – pl. `smtp://localhost:1025`, élesben
    /// `smtps://user:jelszo@smtp.example.hu` vagy `smtp://…:587?tls=required`.
    pub url: String,
    /// `MAIL_FROM` – pl. `StudyRoom <noreply@example.hu>`.
    pub from: String,
}

/// A Keycloak-kliens beállításai (ADR-0006).
#[derive(Clone)]
pub struct OidcConfig {
    /// `BASE_URL` – az alkalmazás böngészőből látható címe, pl. `http://localhost:8080`.
    pub base_url: Url,
    /// `OIDC_ISSUER` – a realm böngészőből látható címe.
    pub issuer: String,
    /// `OIDC_INTERNAL_URL` – a realm címe az alkalmazás felől, ha eltér az
    /// issuertől (pl. a compose-hálózaton `http://keycloak:8080/realms/studyroom`).
    pub internal_url: String,
    /// `OIDC_CLIENT_ID`
    pub client_id: String,
    /// `OIDC_CLIENT_SECRET`
    pub client_secret: String,
    /// `LOGIN_PROVIDERS` – a Keycloakban bekapcsolt belépési módok vesszővel
    /// elválasztva; alapértelmezés: `eduid`.
    pub providers: Vec<Provider>,
}

/// A titok ne kerülhessen a naplóba.
impl std::fmt::Debug for OidcConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcConfig")
            .field("base_url", &self.base_url.as_str())
            .field("issuer", &self.issuer)
            .field("internal_url", &self.internal_url)
            .field("client_id", &self.client_id)
            .field("providers", &self.providers)
            .finish_non_exhaustive()
    }
}

fn required(name: &str) -> anyhow::Result<String> {
    std::env::var(name).with_context(|| format!("a(z) {name} környezeti változó hiányzik"))
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let database_url = required("DATABASE_URL")?;
        let bind_addr = std::env::var("BIND_ADDR")
            .unwrap_or_else(|_| "0.0.0.0:8080".into())
            .parse()
            .context("a BIND_ADDR érvénytelen (pl. 0.0.0.0:8080)")?;
        let issuer = required("OIDC_ISSUER")?;
        let oidc = OidcConfig {
            base_url: required("BASE_URL")?
                .parse()
                .context("a BASE_URL érvénytelen (pl. http://localhost:8080)")?,
            internal_url: std::env::var("OIDC_INTERNAL_URL").unwrap_or_else(|_| issuer.clone()),
            issuer,
            client_id: required("OIDC_CLIENT_ID")?,
            client_secret: required("OIDC_CLIENT_SECRET")?,
            providers: std::env::var("LOGIN_PROVIDERS")
                .unwrap_or_else(|_| "eduid".into())
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(|p| {
                    Provider::parse(p)
                        .with_context(|| format!("ismeretlen LOGIN_PROVIDERS érték: {p}"))
                })
                .collect::<anyhow::Result<_>>()?,
        };
        Ok(Self {
            database_url,
            bind_addr,
            oidc,
            smtp: SmtpConfig {
                url: required("SMTP_URL")?,
                from: required("MAIL_FROM")?,
            },
            demo_data: std::env::var("DEMO_DATA").is_ok_and(|v| v == "true"),
        })
    }
}
