//! Automatikus helyválasztás (US-12; docs/02-architektura.md 2.3).

use crate::rooms::{RoomAvailability, Seat};

#[derive(Debug)]
pub struct Suggestion<'a> {
    pub room: &'a RoomAvailability,
    pub seat: &'a Seat,
    /// Ennyi igény teljesül a kértek közül.
    pub matched: usize,
    pub wanted: usize,
}

/// A legjobb szabad hely, vagy `None`, ha nincs szabad hely.
///
/// Pont: `10 × teljesült − 1 × hiányzó + 0,1 × a terem szabad aránya`; az
/// utolsó tag a termek között teríti a terhelést. Egyenlőségnél az első nyer.
pub fn suggest<'a>(
    rooms: impl IntoIterator<Item = &'a RoomAvailability>,
    wanted: &[&str],
) -> Option<Suggestion<'a>> {
    let mut best: Option<(f64, Suggestion<'a>)> = None;
    for room in rooms {
        let free_ratio = room.free() as f64 / room.seats.len().max(1) as f64;
        for seat in room.seats.iter().filter(|s| s.free) {
            let matched = wanted.iter().filter(|w| seat.has(w)).count();
            let missing = wanted.len() - matched;
            let score = 10.0 * matched as f64 - missing as f64 + 0.1 * free_ratio;
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((
                    score,
                    Suggestion {
                        room,
                        seat,
                        matched,
                        wanted: wanted.len(),
                    },
                ));
            }
        }
    }
    best.map(|(_, suggestion)| suggestion)
}

#[cfg(test)]
mod tests {
    use sqlx::types::Uuid;

    use super::*;
    use crate::rooms::Room;

    fn room(seats: &[(&str, &[&str], bool)]) -> RoomAvailability {
        let id = Uuid::nil();
        RoomAvailability {
            room: Room {
                id,
                name: "T".into(),
                building: "K".into(),
                floor: 0,
                floor_plan_svg: String::new(),
                wifi: false,
                opens: None,
                closes: None,
            },
            open: true,
            seats: seats
                .iter()
                .map(|(label, features, free)| Seat {
                    id,
                    room_id: id,
                    label: (*label).into(),
                    x: 0.0,
                    y: 0.0,
                    features: features.iter().map(|f| (*f).into()).collect(),
                    free: *free,
                })
                .collect(),
        }
    }

    #[test]
    fn best_match_wins_and_taken_seats_are_skipped() {
        let rooms = [room(&[
            ("A1", &["quiet", "power"], false),
            ("A2", &["power"], true),
            ("A3", &["quiet", "power", "window"], true),
        ])];
        let s = suggest(&rooms, &["quiet", "power"]).unwrap();
        assert_eq!((s.seat.label.as_str(), s.matched, s.wanted), ("A3", 2, 2));
    }

    #[test]
    fn partial_match_is_offered() {
        let rooms = [room(&[("A1", &[], true), ("A2", &["power"], true)])];
        let s = suggest(&rooms, &["quiet", "power"]).unwrap();
        assert_eq!((s.seat.label.as_str(), s.matched), ("A2", 1));
    }

    #[test]
    fn emptier_room_is_preferred() {
        let rooms = [
            room(&[("A1", &[], true), ("A2", &[], false)]),
            room(&[("B1", &[], true), ("B2", &[], true)]),
        ];
        assert_eq!(suggest(&rooms, &[]).unwrap().seat.label, "B1");
    }

    #[test]
    fn nothing_when_full() {
        assert!(suggest(&[room(&[("A1", &[], false)])], &[]).is_none());
    }
}
