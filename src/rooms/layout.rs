//! A helyek elhelyezésének szabályai az alaprajzon (US-31); adatbázis nélkül.

use sqlx::types::Uuid;

use super::plan;

/// Egy mentendő hely; `id: None`: új.
#[derive(Debug, Clone)]
pub struct SeatData {
    pub id: Option<Uuid>,
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub features: Vec<String>,
    pub active: bool,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum LayoutError {
    #[error("A(z) {0} hely nem fér rá az alaprajzra.")]
    OutOfPlan(String),
    #[error("Több helynek is {0} a címkéje.")]
    LabelTaken(String),
    #[error("A(z) {0} és a(z) {1} hely fedi egymást. Húzd őket távolabb!")]
    Overlaps(String, String),
}

/// Egy hely mérete az alaprajzon.
const SEAT_WIDTH: f32 = 40.0;
const SEAT_HEIGHT: f32 = 32.0;

/// A helyek elhelyezésének szabálya (US-31): a hely teljes egészében a rajzon
/// van, a címke a termen belül egyedi, és két aktív hely nem fedi egymást.
pub fn check_seats(seats: &[SeatData]) -> Result<(), LayoutError> {
    let (dx, dy) = (SEAT_WIDTH / 2.0, SEAT_HEIGHT / 2.0);
    for (i, seat) in seats.iter().enumerate() {
        if !(dx..=plan::WIDTH - dx).contains(&seat.x) || !(dy..=plan::HEIGHT - dy).contains(&seat.y)
        {
            return Err(LayoutError::OutOfPlan(seat.label.clone()));
        }
        for other in &seats[..i] {
            if other.label == seat.label {
                return Err(LayoutError::LabelTaken(seat.label.clone()));
            }
            // Az egymást fedő helyek közül az egyikre nem lehetne kattintani.
            if seat.active
                && other.active
                && (other.x - seat.x).abs() < SEAT_WIDTH
                && (other.y - seat.y).abs() < SEAT_HEIGHT
            {
                return Err(LayoutError::Overlaps(
                    other.label.clone(),
                    seat.label.clone(),
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(label: &str, x: f32, y: f32) -> SeatData {
        SeatData {
            id: None,
            label: label.into(),
            x,
            y,
            features: Vec::new(),
            active: true,
        }
    }

    #[test]
    fn seat_must_be_entirely_on_the_plan() {
        for (x, y) in [(20.0, 16.0), (700.0, 384.0)] {
            assert_eq!(check_seats(&[seat("A1", x, y)]), Ok(()), "{x} {y}");
        }
        for (x, y) in [
            (19.0, 200.0),
            (701.0, 200.0),
            (360.0, 15.0),
            (360.0, 385.0),
            (f32::NAN, 200.0),
        ] {
            let err = check_seats(&[seat("A1", x, y)]);
            assert_eq!(err, Err(LayoutError::OutOfPlan("A1".into())), "{x} {y}");
        }
    }

    #[test]
    fn labels_are_unique_even_for_inactive_seats() {
        let mut other = seat("A1", 300.0, 100.0);
        other.active = false;
        assert_eq!(
            check_seats(&[seat("A1", 100.0, 100.0), other]),
            Err(LayoutError::LabelTaken("A1".into()))
        );
    }

    #[test]
    fn touching_seats_are_allowed_overlapping_ones_are_not() {
        let first = seat("A1", 100.0, 100.0);
        for (x, y) in [(140.0, 100.0), (100.0, 132.0), (139.0, 132.0)] {
            let seats = [first.clone(), seat("A2", x, y)];
            assert_eq!(check_seats(&seats), Ok(()), "{x} {y}");
        }
        for (x, y) in [(139.0, 100.0), (100.0, 131.0), (100.0, 100.0)] {
            let seats = [first.clone(), seat("A2", x, y)];
            assert_eq!(
                check_seats(&seats),
                Err(LayoutError::Overlaps("A1".into(), "A2".into())),
                "{x} {y}"
            );
        }
    }

    #[test]
    fn inactive_seat_may_be_covered() {
        let mut inactive = seat("A2", 100.0, 100.0);
        inactive.active = false;
        assert_eq!(check_seats(&[seat("A1", 100.0, 100.0), inactive]), Ok(()));
    }
}
