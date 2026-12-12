//! Unix seconds (as stored in `Node`) -> local time text.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// Local time of a unix timestamp. `None` for 0 (unknown) or an out-of-range value.
pub fn local_time(unix: i64) -> Option<LocalTime> {
    if unix == 0 {
        return None;
    }
    let ticks = (unix.checked_add(11_644_473_600)?).checked_mul(10_000_000)?;
    if ticks < 0 {
        return None;
    }
    let ft = FILETIME {
        dwLowDateTime: (ticks as u64 & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (ticks as u64 >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: valid pointers to stack values for the duration of the calls.
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(LocalTime {
        year: local.wYear,
        month: local.wMonth,
        day: local.wDay,
        hour: local.wHour,
        minute: local.wMinute,
        second: local.wSecond,
    })
}

/// `2026-12-11 14:03` ("" when unknown). For tables on screen.
pub fn format_time(unix: i64) -> String {
    match local_time(unix) {
        Some(t) => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            t.year, t.month, t.day, t.hour, t.minute
        ),
        None => String::new(),
    }
}

/// `2026-12-11 14:03:27` ("" when unknown). For exports.
pub fn format_time_full(unix: i64) -> String {
    match local_time(unix) {
        Some(t) => format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        ),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_is_empty() {
        assert_eq!(format_time(0), "");
        assert_eq!(format_time_full(0), "");
        assert!(local_time(i64::MAX).is_none());
        assert!(local_time(-20_000_000_000).is_none());
    }

    #[test]
    fn epoch_plus_offset_matches_local_zone() {
        // 2000-01-01 12:00:00 UTC; the local hour differs only by the zone offset (whole or half hours)
        let t = local_time(946_728_000).unwrap();
        assert_eq!((t.year, t.month), (2000, 1));
        assert!(t.day == 1 || t.day == 2);
        assert!(format_time_full(946_728_000).len() == 19);
        assert_eq!(
            &format_time_full(946_728_000)[..16],
            &format_time(946_728_000)
        );
    }
}
