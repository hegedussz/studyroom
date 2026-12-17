//! A foglalás és a lemondás szabályai adatbázis nélkül; az időt paraméterként kapják.
//!
//! A párhuzamos kérések ellen nem ezek védenek, hanem a hívó zárolásai és az
//! adatbázis `EXCLUDE` kényszerei (BR-7, BR-8).

use time::OffsetDateTime;

use super::{BookingError, BookingPolicy};

/// Amit a foglalás eldöntéséhez a helyről és a felhasználóról tudni kell.
#[derive(Debug, Clone, Copy)]
pub struct SeatRequest {
    /// A terem a teljes sávban nyitva van.
    pub open: bool,
    /// A termet vagy a helyet a sávban lezárták.
    pub closed: bool,
    /// A helynek a sávban nincs érvényes foglalása.
    pub free: bool,
    /// A felhasználó még le nem járt, érvényes foglalásai.
    pub active: i64,
}

/// Lefoglalható-e a hely: nyitvatartás (BR-5), lezárás (US-32), foglaltság
/// (BR-7), aktív foglalások száma (BR-4). Több akadály közül az első a hiba.
///
/// Magát a sávot (BR-1..3) a [`BookingPolicy::validate`] ellenőrzi.
pub fn check_request(policy: &BookingPolicy, request: SeatRequest) -> Result<(), BookingError> {
    if !request.open {
        return Err(BookingError::RoomClosed);
    }
    if request.closed {
        return Err(BookingError::Closed);
    }
    if !request.free {
        return Err(BookingError::SeatTaken);
    }
    if request.active >= policy.max_active {
        return Err(BookingError::TooManyActive(request.active));
    }
    Ok(())
}

/// US-13: érvényes foglalás a kezdése előtt mondható le.
pub fn can_cancel(status: &str, start: OffsetDateTime, now: OffsetDateTime) -> bool {
    status == "confirmed" && start > now
}

#[cfg(test)]
mod tests {
    use time::{Duration, macros::datetime};

    use super::*;

    const OK: SeatRequest = SeatRequest {
        open: true,
        closed: false,
        free: true,
        active: 0,
    };

    fn check(request: SeatRequest) -> Result<(), BookingError> {
        check_request(&BookingPolicy::default(), request)
    }

    #[test]
    fn free_seat_in_an_open_room_is_bookable() {
        assert!(check(OK).is_ok());
    }

    #[test]
    fn each_obstacle_is_reported_in_order() {
        let mut request = SeatRequest {
            open: false,
            closed: true,
            free: false,
            active: 3,
        };
        assert!(matches!(check(request), Err(BookingError::RoomClosed)));
        request.open = true;
        assert!(matches!(check(request), Err(BookingError::Closed)));
        request.closed = false;
        assert!(matches!(check(request), Err(BookingError::SeatTaken)));
        request.free = true;
        assert!(matches!(
            check(request),
            Err(BookingError::TooManyActive(3))
        ));
    }

    /// BR-4: a korlát alatt, a korláton és (a szabály szigorítása után) felette.
    #[test]
    fn active_reservations_are_limited() {
        for (active, allowed) in [(2, true), (3, false), (4, false)] {
            assert_eq!(
                check(SeatRequest { active, ..OK }).is_ok(),
                allowed,
                "{active}"
            );
        }
    }

    #[test]
    fn only_confirmed_reservations_can_be_cancelled_before_the_start() {
        let start = datetime!(2026-12-16 09:00 UTC);
        let second = Duration::seconds(1);
        assert!(can_cancel("confirmed", start, start - second));
        assert!(!can_cancel("confirmed", start, start));
        assert!(!can_cancel("confirmed", start, start + second));
        for status in ["cancelled", "completed"] {
            assert!(!can_cancel(status, start, start - second), "{status}");
        }
    }
}
