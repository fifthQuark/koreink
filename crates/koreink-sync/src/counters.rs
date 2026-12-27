// SPDX-License-Identifier: MIT OR Apache-2.0
//! This device's reading counters as CrossPoint Sync's global stats snapshot
//! (`PUT /api/v1/stats/counters/global`), worked out from its own sittings only, so the server's
//! summary has this device's reading days and streak (D91).

use koreink_library::Sitting;

/// Days of reading history the snapshot's bitmap holds.
pub const HISTORY_DAYS: i64 = 730;
/// Its size in bytes.
pub const HISTORY_BYTES: usize = 92;
/// Days from 1970-01-01 to 2000-01-01, where the server counts days from.
const EPOCH_2000: i64 = 10_957;
/// The most days a snapshot may carry in `daily`.
pub const MAX_DAILY: usize = 20;

/// This device's counters, in the shape of the server's `GlobalReadingStats`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalCounters {
    /// Sittings.
    pub sessions: i64,
    /// Seconds read.
    pub seconds: i64,
    /// Books marked Finished.
    pub completed: i64,
    /// Seconds in the morning (6 to 12), afternoon (12 to 18), evening (18 to 24) and night.
    pub tod: [i64; 4],
    /// Seconds on each weekday, Monday first.
    pub dow: [i64; 7],
    /// Today, as days since 2000-01-01, local time.
    pub anchor_day: i64,
    /// Bit N set when day `anchor_day - N` had reading, lowest bit first in each byte.
    pub history: [u8; HISTORY_BYTES],
    /// The most days in a row with reading, ever.
    pub streak: i64,
    /// Seconds read on each of the last days with reading, newest last, as `YYYY-MM-DD`.
    pub daily: Vec<(String, i64)>,
}

/// Work out the counters from this device's own `sittings`, at `offset` minutes from UTC, on the
/// day of `now`. `completed` is how many books were marked Finished here.
pub fn global_counters(
    sittings: &[Sitting],
    offset: i32,
    now: i64,
    completed: i64,
) -> GlobalCounters {
    let off = i64::from(offset) * 60;
    let mut c = GlobalCounters {
        sessions: 0,
        seconds: 0,
        completed: completed.max(0),
        tod: [0; 4],
        dow: [0; 7],
        anchor_day: (now + off).div_euclid(86_400) - EPOCH_2000,
        history: [0; HISTORY_BYTES],
        streak: 0,
        daily: Vec::new(),
    };
    let mut days: std::collections::BTreeMap<i64, i64> = std::collections::BTreeMap::new();
    for s in sittings.iter().filter(|s| s.seconds > 0) {
        c.sessions += 1;
        c.seconds += s.seconds;
        // A sitting's seconds are its span, so each local hour gets the seconds that fall in it.
        let mut at = s.start + off;
        let end = at + s.seconds;
        while at < end {
            let next = end.min((at.div_euclid(3600) + 1) * 3600);
            let part = next - at;
            let hour = at.rem_euclid(86_400) / 3600;
            let bucket = match hour {
                6..=11 => 0,
                12..=17 => 1,
                18..=23 => 2,
                _ => 3,
            };
            c.tod[bucket] += part;
            let day = at.div_euclid(86_400);
            // 1970-01-01 was a Thursday: index 3 with Monday as 0.
            let weekday = usize::try_from((day + 3).rem_euclid(7)).unwrap_or(0);
            c.dow[weekday] += part;
            *days.entry(day).or_default() += part;
            at = next;
        }
    }
    let mut run = 0;
    let mut last = None;
    for (&day, _) in days.iter().filter(|(_, s)| **s > 0) {
        run = if last == Some(day - 1) { run + 1 } else { 1 };
        c.streak = c.streak.max(run);
        last = Some(day);
        let n = c.anchor_day - (day - EPOCH_2000);
        if (0..HISTORY_DAYS).contains(&n) {
            let n = usize::try_from(n).unwrap_or(0);
            c.history[n / 8] |= 1 << (n % 8);
        }
    }
    let skip = days.len().saturating_sub(MAX_DAILY);
    c.daily = days
        .iter()
        .skip(skip)
        .map(|(&day, &s)| (date_of_day(day), s))
        .collect();
    c
}

/// Standard base64 with padding, for the history bitmap.
pub fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `YYYY-MM-DD` of local unix time `t` at `offset` minutes from UTC.
pub fn local_date(t: i64, offset: i32) -> String {
    date_of_day((t + i64::from(offset) * 60).div_euclid(86_400))
}

/// `YYYY-MM-DD` of a day counted from 1970-01-01 (Howard Hinnant's days-to-civil).
fn date_of_day(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}") // text-check: not for people (date for the server)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(start: i64, seconds: i64) -> Sitting {
        Sitting {
            book: "a".into(),
            start,
            seconds,
        }
    }

    #[test]
    fn dates_are_local_calendar_days() {
        assert_eq!(local_date(0, 0), "1970-01-01");
        assert_eq!(local_date(1_798_329_599, 0), "2026-12-26");
        // 23:59:59 UTC is already the next day two hours east.
        assert_eq!(local_date(1_798_329_599, 120), "2026-12-27");
        assert_eq!(local_date(951_782_400, 0), "2000-02-29");
    }

    #[test]
    fn base64_as_the_standard_has_it() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0; 92]).len(), 124);
    }

    #[test]
    fn counters_from_sittings() {
        // 2026-12-25, 26 and 27 (a Friday, Saturday and Sunday) at 11:30 UTC, then 2026-12-20.
        let day = 86_400;
        let fri = 1_798_198_200; // 2026-12-25 11:30 UTC
        let list = [
            s(fri - 5 * day, 600),
            s(fri, 3600),
            s(fri + day, 60),
            s(fri + 2 * day, 120),
        ];
        let now = fri + 2 * day + 3600;
        let c = global_counters(&list, 0, now, 2);
        assert_eq!((c.sessions, c.seconds, c.completed), (4, 4380, 2));
        // The hour on Friday from 11:30 is half morning, half afternoon.
        assert_eq!(c.tod, [600 + 1800 + 60 + 120, 1800, 0, 0]);
        // Sunday 2026-12-20, Friday, Saturday, Sunday.
        assert_eq!(c.dow, [0, 0, 0, 0, 3600, 60, 600 + 120]);
        assert_eq!(c.anchor_day, 9_857);
        assert_eq!(c.streak, 3);
        // Today, yesterday, the day before, and a week ago.
        assert_eq!(c.history[0], 0b1000_0111);
        assert_eq!(c.history[1..].iter().filter(|b| **b != 0).count(), 0);
        assert_eq!(
            c.daily,
            vec![
                ("2026-12-20".to_owned(), 600),
                ("2026-12-25".to_owned(), 3600),
                ("2026-12-26".to_owned(), 60),
                ("2026-12-27".to_owned(), 120)
            ]
        );
        // Two hours east, every sitting starts at 13:30: all afternoon.
        assert_eq!(global_counters(&list, 120, now, 2).tod[1], 4380);
    }
}
