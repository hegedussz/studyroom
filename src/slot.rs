//! Foglalási idősáv: helyi (Europe/Budapest) idő a felületen, UTC az adatbázisban (NFR-10).

use jiff::{civil, tz::TimeZone};
use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, Time, macros::format_description};

pub const WEEKDAYS: [&str; 7] = [
    "hétfő",
    "kedd",
    "szerda",
    "csütörtök",
    "péntek",
    "szombat",
    "vasárnap",
];

/// Keskeny képernyőre.
pub const WEEKDAYS_SHORT: [&str; 7] = ["H", "K", "Sze", "Cs", "P", "Szo", "V"];

/// Egy nap helyi idő szerinti sávja.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub date: Date,
    pub start: Time,
    pub minutes: i64,
}

/// Félig nyitott `[start, end)` intervallum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub start: OffsetDateTime,
    pub end: OffsetDateTime,
}

impl Slot {
    /// `date`: ÉÉÉÉ-HH-NN, `start`: ÓÓ:PP – ahogy az űrlap küldi.
    pub fn parse(date: &str, start: &str, minutes: &str) -> Option<Self> {
        Some(Self {
            date: parse_date(date)?,
            start: parse_hm(start)?,
            minutes: minutes.parse().ok().filter(|m| (1..=24 * 60).contains(m))?,
        })
    }

    /// Helyi befejezés; `None`, ha átnyúlik a következő napra.
    pub fn end(&self) -> Option<Time> {
        let end = PrimitiveDateTime::new(self.date, self.start)
            .checked_add(Duration::minutes(self.minutes))?;
        (end.date() == self.date).then(|| end.time())
    }

    /// `None`, ha éjfélen átnyúlik, vagy az óraátállításnál nem létező időpont.
    pub fn period(&self) -> Option<Period> {
        Some(Period {
            start: to_utc(self.date, self.start)?,
            end: to_utc(self.date, self.end()?)?,
        })
    }

    pub fn date_iso(&self) -> String {
        iso(self.date)
    }

    pub fn start_hm(&self) -> String {
        hm(self.start)
    }

    pub fn end_hm(&self) -> String {
        self.end().map(hm).unwrap_or_default()
    }

    pub fn date_hu(&self) -> String {
        date_hu(self.date)
    }
}

fn budapest() -> TimeZone {
    TimeZone::get("Europe/Budapest").expect("az időzóna-adatbázis a binárisba van fordítva")
}

fn to_utc(date: Date, time: Time) -> Option<OffsetDateTime> {
    let local = civil::date(
        i16::try_from(date.year()).ok()?,
        u8::from(date.month()) as i8,
        date.day() as i8,
    )
    .at(time.hour() as i8, time.minute() as i8, 0, 0);
    let zoned = budapest().to_ambiguous_zoned_datetime(local);
    let timestamp = zoned.compatible().ok()?;
    // Tavasszal a kihagyott órát a jiff eltolná; ilyen időpont nincs.
    if timestamp.datetime() != local {
        return None;
    }
    OffsetDateTime::from_unix_timestamp(timestamp.timestamp().as_second()).ok()
}

pub fn to_local(at: OffsetDateTime) -> PrimitiveDateTime {
    let offset = jiff::Timestamp::from_second(at.unix_timestamp())
        .map(|ts| budapest().to_offset(ts).seconds())
        .unwrap_or_default();
    let local = at + Duration::seconds(offset.into());
    PrimitiveDateTime::new(local.date(), local.time())
}

pub fn iso(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// ÉÉÉÉ-HH-NNTÓÓ:PP helyi idő, ahogy a `datetime-local` mező küldi.
pub fn parse_local(at: &str) -> Option<OffsetDateTime> {
    let (date, time) = at.split_once('T')?;
    to_utc(parse_date(date)?, parse_hm(time)?)
}

pub fn duration_hu(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} perc"),
        (h, 0) => format!("{h} óra"),
        (h, m) => format!("{h} óra {m} perc"),
    }
}

/// ÉÉÉÉ-HH-NN
pub fn parse_date(date: &str) -> Option<Date> {
    Date::parse(date, format_description!("[year]-[month]-[day]")).ok()
}

/// A helyi nap kezdete (Budapesten az éjfél minden napon létezik).
pub fn day_start(date: Date) -> Option<OffsetDateTime> {
    to_utc(date, Time::MIDNIGHT)
}

/// ÓÓ:PP
pub fn parse_hm(time: &str) -> Option<Time> {
    Time::parse(time, format_description!("[hour]:[minute]")).ok()
}

pub fn hm(time: Time) -> String {
    format!("{:02}:{:02}", time.hour(), time.minute())
}

pub fn date_hu(date: Date) -> String {
    const MONTHS: [&str; 12] = [
        "január",
        "február",
        "március",
        "április",
        "május",
        "június",
        "július",
        "augusztus",
        "szeptember",
        "október",
        "november",
        "december",
    ];
    format!(
        "{} {}., {}",
        MONTHS[usize::from(u8::from(date.month())) - 1],
        date.day(),
        WEEKDAYS[usize::from(date.weekday().number_days_from_monday())]
    )
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn local_time_follows_daylight_saving() {
        let winter = Slot::parse("2026-12-16", "10:00", "120").unwrap();
        let period = winter.period().unwrap();
        assert_eq!(period.start, datetime!(2026-12-16 09:00 UTC));
        assert_eq!(period.end, datetime!(2026-12-16 11:00 UTC));

        let summer = Slot::parse("2026-07-01", "10:00", "60").unwrap();
        let start = summer.period().unwrap().start;
        assert_eq!(start, datetime!(2026-07-01 08:00 UTC));
        assert_eq!(to_local(start), datetime!(2026-07-01 10:00));
    }

    #[test]
    fn impossible_slots_have_no_period() {
        // 2027. március 28-án 02:00 után 03:00 következik.
        for (date, start, minutes) in [
            ("2027-03-28", "02:30", "30"),
            ("2026-12-16", "23:00", "120"),
        ] {
            let slot = Slot::parse(date, start, minutes).unwrap();
            assert_eq!(slot.period(), None, "{date} {start}");
        }
        assert_eq!(Slot::parse("2026-02-30", "10:00", "60"), None);
        assert_eq!(Slot::parse("2026-12-16", "25:00", "60"), None);
        assert_eq!(Slot::parse("2026-12-16", "10:00", "-60"), None);
    }

    #[test]
    fn hungarian_date() {
        let slot = Slot::parse("2026-12-16", "10:00", "60").unwrap();
        assert_eq!(slot.date_hu(), "december 16., szerda");
    }
}
