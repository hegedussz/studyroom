//! Naptárbejegyzés (RFC 5545) a foglalásokhoz (US-17).

use time::{OffsetDateTime, UtcOffset};

use super::Details;

/// A foglalás `.ics` fájlja. Az `UID` állandó, így az ismételt importálás nem dupláz.
pub fn calendar(details: &Details, now: OffsetDateTime) -> String {
    let lines = [
        "BEGIN:VCALENDAR".into(),
        "VERSION:2.0".into(),
        "PRODID:-//StudyRoom//StudyRoom//HU".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{}@studyroom", details.reservation_id),
        format!("DTSTAMP:{}", utc(now)),
        format!("DTSTART:{}", utc(details.start)),
        format!("DTEND:{}", utc(details.end)),
        format!(
            "SUMMARY:{}",
            escape(&format!("Tanulószoba: {}, {}", details.room, details.seat))
        ),
        format!("LOCATION:{}", escape(&details.place())),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
    ];
    lines.iter().map(|l: &String| fold(l)).collect()
}

fn utc(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' | ';' | ',' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Egy sor legfeljebb 75 bájt; a folytatás szóközzel kezdődik.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut width = 0;
    for c in line.chars() {
        if width + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += c.len_utf8();
    }
    out + "\r\n"
}

#[cfg(test)]
mod tests {
    use sqlx::types::Uuid;
    use time::macros::datetime;

    use super::*;

    #[test]
    fn event_is_in_utc_escaped_and_folded() {
        let details = Details {
            reservation_id: Uuid::nil(),
            email: "a@example.com".into(),
            full_name: "Kiss Anna".into(),
            status: "confirmed".into(),
            room: "K-101; hosszú nevű, csendes tanulószoba az első emelet végén".into(),
            building: "K épület".into(),
            floor: 1,
            seat: "A1".into(),
            start: datetime!(2026-12-16 10:00 +1),
            end: datetime!(2026-12-16 12:00 +1),
        };
        let ics = calendar(&details, datetime!(2026-12-15 12:00 UTC));
        assert!(ics.contains("DTSTART:20261216T090000Z\r\nDTEND:20261216T110000Z\r\n"));
        assert!(ics.contains(r"K-101\; hosszú nevű\, csendes"));
        assert!(ics.split("\r\n").all(|l| l.len() <= 75));
        assert!(ics.replace("\r\n ", "").contains("végén\\, A1\r\n"));
    }
}
