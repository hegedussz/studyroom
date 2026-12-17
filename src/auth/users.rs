//! Felhasználók létrehozása és frissítése belépéskor.

use sqlx::{PgPool, types::Uuid};
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Eduid,
    Google,
}

impl Provider {
    /// Egyben a Keycloak identity provider aliasa és az adatbázisbeli érték.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eduid => "eduid",
            Self::Google => "google",
        }
    }

    /// A belépés gomb felirata.
    pub fn login_label(self) -> &'static str {
        match self {
            Self::Eduid => "Belépés eduID-val",
            Self::Google => "Belépés Google-fiókkal",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "eduid" => Some(Self::Eduid),
            "google" => Some(Self::Google),
            _ => None,
        }
    }
}

/// Az identity brokertől kapott, ellenőrzött adatok.
#[derive(Debug, Clone)]
pub struct Identity {
    /// A Keycloak-felhasználó azonosítója (`sub`).
    pub subject: String,
    pub provider: Provider,
    pub email: String,
    pub full_name: String,
    pub neptun_code: Option<String>,
}

#[derive(Debug, Clone)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub full_name: String,
    pub role: String,
    pub provider: String,
    pub neptun_code: Option<String>,
    /// A Neptun-kód az intézménytől jött, nem önbevallás.
    pub neptun_verified: bool,
    pub faculty: Option<String>,
    pub reminder_minutes: i32,
    pub profile_completed_at: Option<OffsetDateTime>,
}

impl User {
    pub async fn find(db: &PgPool, id: Uuid) -> sqlx::Result<Option<Self>> {
        sqlx::query_as!(
            Self,
            "SELECT id, email, full_name, role, provider, neptun_code, neptun_verified,
                 faculty, reminder_minutes, profile_completed_at FROM users WHERE id = $1",
            id
        )
        .fetch_optional(db)
        .await
    }

    pub fn is_eduid(&self) -> bool {
        self.provider == Provider::Eduid.as_str()
    }

    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }

    pub fn is_profile_complete(&self) -> bool {
        self.profile_completed_at.is_some()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("ezzel az e-mail-címmel már létezik másik fiók")]
    EmailTaken,
    #[error("ez a Neptun-kód már egy másik, hitelesített fiókhoz tartozik")]
    NeptunTaken,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for LoginError {
    fn from(err: sqlx::Error) -> Self {
        match err.as_database_error().and_then(|e| e.constraint()) {
            Some("users_email_key") => Self::EmailTaken,
            Some("users_neptun_code_key") => Self::NeptunTaken,
            _ => Self::Database(err),
        }
    }
}

/// Belépéskor létrehozza vagy frissíti a felhasználót.
///
/// A `subject` a Keycloakban összekapcsolt eduID- és Google-fióknál azonos,
/// ezért a keresés a providertől független. Az eduID adatai hitelesek, felülírják
/// a korábbiakat; Google-belépésnél a felhasználó által megadott adatok maradnak.
pub async fn sign_in(db: &PgPool, identity: &Identity) -> Result<User, LoginError> {
    let eduid = identity.provider == Provider::Eduid;
    let neptun = identity.neptun_code.as_deref().filter(|_| eduid);
    let mut tx = db.begin().await?;

    // Ha ezt a Neptun-kódot egy másik fiók önbevallással már elfoglalta,
    // az intézménytől kapott adat az erősebb; a másik fiók újra megadja a sajátját.
    if let Some(neptun) = neptun {
        sqlx::query!(
            "UPDATE users SET neptun_code = NULL, profile_completed_at = NULL
             WHERE neptun_code = $1 AND NOT neptun_verified AND external_subject <> $2",
            neptun,
            identity.subject
        )
        .execute(&mut *tx)
        .await?;
    }

    let updated = sqlx::query_as!(
        User,
        "UPDATE users SET
             email = $2,
             provider = CASE WHEN $5 THEN 'eduid' ELSE provider END,
             full_name = CASE WHEN $5 THEN $3 ELSE full_name END,
             neptun_code = COALESCE($4, neptun_code),
             neptun_verified = neptun_verified OR $4::text IS NOT NULL,
             profile_completed_at = COALESCE(
                 profile_completed_at,
                 CASE WHEN $4::text IS NOT NULL THEN now() END
             )
         WHERE external_subject = $1
         RETURNING id, email, full_name, role, provider, neptun_code, neptun_verified,
                 faculty, reminder_minutes, profile_completed_at",
        identity.subject,
        identity.email,
        identity.full_name,
        neptun,
        eduid
    )
    .fetch_optional(&mut *tx)
    .await?;

    let user = match updated {
        Some(user) => user,
        None => {
            sqlx::query_as!(
                User,
                "INSERT INTO users
                     (external_subject, email, full_name, neptun_code, provider, neptun_verified,
                      profile_completed_at)
                 VALUES ($1, $2, $3, $4, $5, $4::text IS NOT NULL,
                         CASE WHEN $4::text IS NOT NULL THEN now() END)
                 RETURNING id, email, full_name, role, provider, neptun_code, neptun_verified,
                 faculty, reminder_minutes, profile_completed_at",
                identity.subject,
                identity.email,
                identity.full_name,
                neptun,
                identity.provider.as_str()
            )
            .fetch_one(&mut *tx)
            .await?
        }
    };
    tx.commit().await?;
    Ok(user)
}

/// Az intézmény a Neptun-kódot a `cn` attribútumban adja át. Ha ott más
/// formátumú érték áll, nem vesszük át: az adatbekérő kéri be.
pub(super) fn parse_neptun(value: &str) -> Option<String> {
    let code = value.trim();
    (code.len() == 6 && code.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| code.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::parse_neptun;

    #[test]
    fn only_well_formed_neptun_codes_are_accepted() {
        for ok in ["ABC123", " abc123 "] {
            assert_eq!(parse_neptun(ok).as_deref(), Some("ABC123"), "{ok}");
        }
        for bad in ["", "ABC12", "ABC1234", "ABC-12", "Kiss Anna", "Ábc12"] {
            assert_eq!(parse_neptun(bad), None, "{bad}");
        }
    }
}
