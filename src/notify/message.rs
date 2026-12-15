//! A levelek összeállítása: HTML + szöveges változat, `.ics` melléklet.

use askama::Template;
use lettre::{
    Message,
    message::{Attachment, Mailbox, MultiPart, SinglePart, header::ContentType},
};
use sqlx::{PgExecutor, types::Uuid};
use time::OffsetDateTime;
use url::Url;

use super::calendar;
use crate::{
    rooms::floor_name,
    slot::{date_hu, hm, to_local},
};

/// Egy foglalás levélhez és naptárhoz szükséges adatai.
#[derive(Debug, Clone)]
pub struct Details {
    pub reservation_id: Uuid,
    pub email: String,
    pub full_name: String,
    pub status: String,
    pub room: String,
    pub building: String,
    pub floor: i16,
    pub seat: String,
    pub start: OffsetDateTime,
    pub end: OffsetDateTime,
}

impl Details {
    pub async fn find(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<Self>> {
        sqlx::query_as!(
            Self,
            r#"SELECT v.id AS reservation_id, u.email, u.full_name, v.status,
                      r.name AS room, r.building, r.floor, s.label AS seat,
                      lower(v.period) AS "start!", upper(v.period) AS "end!"
               FROM reservations v
               JOIN users u ON u.id = v.user_id
               JOIN seats s ON s.id = v.seat_id
               JOIN rooms r ON r.id = s.room_id
               WHERE v.id = $1"#,
            id
        )
        .fetch_optional(db)
        .await
    }

    pub fn place(&self) -> String {
        format!("{}, {}", self.building, floor_name(self.floor))
    }

    pub fn when(&self) -> String {
        let (start, end) = (to_local(self.start), to_local(self.end));
        format!(
            "{}, {}–{}",
            date_hu(start.date()),
            hm(start.time()),
            hm(end.time())
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Confirmation,
    Reminder,
    Cancellation,
    Closure,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "confirmation" => Some(Self::Confirmation),
            "reminder" => Some(Self::Reminder),
            "cancellation" => Some(Self::Cancellation),
            "closure" => Some(Self::Closure),
            _ => None,
        }
    }

    fn subject(self) -> &'static str {
        match self {
            Self::Confirmation => "Foglalás visszaigazolása",
            Self::Reminder => "Hamarosan kezdődik a foglalásod",
            Self::Cancellation => "Foglalás lemondva",
            Self::Closure => "A foglalásod törölve lett",
        }
    }

    fn intro(self) -> &'static str {
        match self {
            Self::Confirmation => "Sikeresen lefoglaltad az alábbi helyet:",
            Self::Reminder => "Emlékeztetünk, hogy hamarosan kezdődik a foglalásod:",
            Self::Cancellation => "Lemondtad az alábbi foglalást, a hely felszabadult:",
            Self::Closure => {
                "A termet vagy a helyet az üzemeltető lezárta, ezért az alábbi foglalásod törölve lett:"
            }
        }
    }

    /// Érvényes foglalásról szól-e; ilyenkor van lemondási link.
    fn is_active(self) -> bool {
        matches!(self, Self::Confirmation | Self::Reminder)
    }

    /// Időközben okafogyottá vált levelet nem küldünk.
    pub fn is_relevant(self, details: &Details, now: OffsetDateTime) -> bool {
        match self {
            Self::Confirmation => details.status == "confirmed",
            Self::Reminder => details.status == "confirmed" && details.start > now,
            Self::Cancellation | Self::Closure => true,
        }
    }
}

#[derive(Template)]
#[template(path = "email.html")]
struct HtmlTemplate<'a> {
    intro: &'a str,
    active: bool,
    d: &'a Details,
    note: Option<&'a str>,
    url: &'a str,
}

#[derive(Template)]
#[template(path = "email.txt")]
struct TextTemplate<'a> {
    intro: &'a str,
    active: bool,
    d: &'a Details,
    note: Option<&'a str>,
    url: &'a str,
}

pub(super) fn build(
    kind: Kind,
    d: &Details,
    note: Option<&str>,
    from: &Mailbox,
    base_url: &Url,
    now: OffsetDateTime,
) -> anyhow::Result<Message> {
    let url = if kind.is_active() {
        base_url.join(&format!("/reservations/{}", d.reservation_id))?
    } else {
        base_url.join("/book")?
    };
    let (intro, active, url) = (kind.intro(), kind.is_active(), url.as_str());
    let text = TextTemplate {
        intro,
        active,
        d,
        note,
        url,
    }
    .render()?;
    let html = HtmlTemplate {
        intro,
        active,
        d,
        note,
        url,
    }
    .render()?;

    let mut body = MultiPart::mixed().multipart(MultiPart::alternative_plain_html(text, html));
    if kind == Kind::Confirmation {
        body = body.singlepart(ics_part(d, now)?);
    }
    Ok(Message::builder()
        .from(from.clone())
        .to(Mailbox::new(Some(d.full_name.clone()), d.email.parse()?))
        .subject(format!("{} – {}, {}", kind.subject(), d.room, d.seat))
        .multipart(body)?)
}

fn ics_part(d: &Details, now: OffsetDateTime) -> anyhow::Result<SinglePart> {
    let content_type = ContentType::parse("text/calendar; charset=utf-8")?;
    Ok(Attachment::new("foglalas.ics".into()).body(calendar(d, now), content_type))
}
