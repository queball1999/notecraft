//! Date and time stamps for Insert > Date, Time, and Date & Time (TX-13), and the clock they
//! read.
//!
//! The format is US English by default: `11/5/2026` and `3:07 PM`. A pure-Rust, wasm-safe way
//! to read the OS locale's date and time patterns does not exist without a locale database, so
//! the format is fixed; only the clock follows the machine (see [`Clock`]).
//!
//! The clock is injectable so tests are deterministic. A [`Session`](crate::Session) starts
//! with the machine's local-time clock ([`Clock::local`], which reads the OS time zone), so
//! the desktop app, the command line, and the MCP server all stamp local time; tests install a
//! zone with [`Clock::zoned`] or a fixed time with [`Clock::fixed`]. Files that record a time
//! (page frontmatter) write it with its offset (RFC 3339), so it stays an exact instant.

use std::fmt;
use std::sync::Arc;

/// A civil date and time of day to the minute, in whatever zone the clock reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: i32,
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
    /// 0 to 23.
    pub hour: u8,
    /// 0 to 59.
    pub minute: u8,
}

impl Stamp {
    /// A stamp, or `None` when a field is out of range.
    pub fn new(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> Option<Self> {
        let ok = (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && hour < 24
            && minute < 60
            && (0..=9999).contains(&year);
        ok.then_some(Self {
            year,
            month,
            day,
            hour,
            minute,
        })
    }

    /// `11/5/2026`: month, day, and year, with no leading zeros.
    pub fn date(&self) -> String {
        format!("{}/{}/{}", self.month, self.day, self.year)
    }

    /// `3:07 PM`: a 12-hour clock with two-digit minutes.
    pub fn time(&self) -> String {
        let hour = match self.hour % 12 {
            0 => 12,
            h => h,
        };
        let half = if self.hour < 12 { "AM" } else { "PM" };
        format!("{hour}:{:02} {half}", self.minute)
    }

    /// `2026-11-05T15:07:00Z` or `2026-11-05T15:07:00-05:00`: RFC 3339 with the zone offset
    /// (`Z` for 0) the stamp is in.
    pub fn rfc3339(&self, offset_minutes: i16) -> String {
        let zone = if offset_minutes == 0 {
            "Z".to_owned()
        } else {
            let sign = if offset_minutes < 0 { '-' } else { '+' };
            let abs = offset_minutes.unsigned_abs();
            format!("{sign}{:02}:{:02}", abs / 60, abs % 60)
        };
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:00{zone}",
            self.year, self.month, self.day, self.hour, self.minute
        )
    }

    /// `Thursday, November 5, 2026`: the long date OneNote shows under a page title.
    pub fn long_date(&self) -> String {
        const DAYS: [&str; 7] = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        // 1970-01-01 was a Thursday.
        let days = self.to_unix(0).div_euclid(86_400);
        let weekday = usize::try_from((days + 4).rem_euclid(7)).unwrap_or(0);
        let month = MONTHS
            .get(usize::from(self.month).saturating_sub(1))
            .copied()
            .unwrap_or("");
        format!(
            "{}, {month} {}, {}",
            DAYS.get(weekday).copied().unwrap_or(""),
            self.day,
            self.year
        )
    }

    /// `11/5/2026 3:07 PM`: the date, a space, then the time.
    pub fn date_time(&self) -> String {
        format!("{} {}", self.date(), self.time())
    }

    /// Seconds since 1970-01-01 00:00:00 UTC of this stamp, read in a zone `offset_minutes`
    /// ahead of UTC (the inverse of [`Self::from_unix`] for an offset of 0).
    pub fn to_unix(&self, offset_minutes: i16) -> i64 {
        // Days from a civil date (proleptic Gregorian).
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let yoe = year.rem_euclid(400);
        let month = i64::from(self.month);
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        days * 86_400 + i64::from(self.hour) * 3_600 + i64::from(self.minute) * 60
            - i64::from(offset_minutes) * 60
    }

    /// Read an RFC 3339 time (`2026-11-05T15:07:30-05:00`, `...Z`, a space for the `T`, or no
    /// zone at all) to the minute: the wall-clock stamp and the zone's offset from UTC in
    /// minutes (`None` when the text names no zone). Anything else is `None`.
    pub fn parse_rfc3339(text: &str) -> Option<(Self, Option<i16>)> {
        let text = text.trim();
        let (date, rest) = text.split_once(['T', 't', ' '])?;
        let mut parts = date.split('-');
        let year: i32 = parts.next()?.parse().ok()?;
        let month: u8 = parts.next()?.parse().ok()?;
        let day: u8 = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        let split = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
        let (clock, zone) = rest.split_at(split);
        let mut parts = clock.split(':');
        let hour: u8 = parts.next()?.parse().ok()?;
        let minute: u8 = parts.next()?.parse().ok()?;
        let offset = match zone.chars().next() {
            None => None,
            Some('Z' | 'z') => Some(0),
            Some(sign) => {
                let body = zone.get(1..)?;
                let (h, m) = body
                    .split_once(':')
                    .unwrap_or((body.get(..2)?, body.get(2..)?));
                let hours: u16 = h.parse().ok().filter(|h| *h < 24)?;
                let mins: u16 = m.parse().ok().filter(|m| *m < 60)?;
                let minutes = i16::try_from(hours * 60 + mins).ok()?;
                let minutes = if sign == '-' { -minutes } else { minutes };
                Some(minutes)
            }
        };
        Some((Self::new(year, month, day, hour, minute)?, offset))
    }

    /// The same instant read in another zone: this stamp is `from` minutes ahead of UTC, the
    /// result `to` minutes ahead. `None` when the result is outside years 0 to 9999.
    pub fn in_zone(&self, from: i16, to: i16) -> Option<Self> {
        Self::from_unix(self.to_unix(from).checked_add(i64::from(to) * 60)?)
    }

    /// The stamp for `secs` seconds after 1970-01-01 00:00:00 (UTC when the offset is 0),
    /// or `None` when it is outside years 0 to 9999.
    pub fn from_unix(secs: i64) -> Option<Self> {
        let days = secs.div_euclid(86_400);
        let rest = secs.rem_euclid(86_400);
        // Civil date from a day count (proleptic Gregorian).
        let z = days.checked_add(719_468)?;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self::new(
            i32::try_from(year).ok()?,
            u8::try_from(month).ok()?,
            u8::try_from(day).ok()?,
            u8::try_from(rest / 3_600).ok()?,
            u8::try_from(rest % 3_600 / 60).ok()?,
        )
    }
}

type ClockFn = Arc<dyn Fn() -> Option<Stamp> + Send + Sync>;
type OffsetFn = Arc<dyn Fn() -> i16 + Send + Sync>;
type IdFn = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Where the current time comes from. Cheap to clone.
#[derive(Clone)]
pub struct Clock {
    now: ClockFn,
    /// Minutes the clock's zone is ahead of UTC, read with each stamp so a daylight saving
    /// change is followed. Page files record it (RFC 3339).
    offset: OffsetFn,
}

/// An offset kept only when it is less than a day either way.
fn sane_offset(minutes: i16) -> i16 {
    if minutes.abs() < 24 * 60 {
        minutes
    } else {
        0
    }
}

impl Clock {
    /// A clock that calls `now`, reading UTC. It returns `None` when the time is not
    /// available. A clock that reads local time says so with [`Self::with_offset_minutes`].
    pub fn new(now: impl Fn() -> Option<Stamp> + Send + Sync + 'static) -> Self {
        Self {
            now: Arc::new(now),
            offset: Arc::new(|| 0),
        }
    }

    /// The same clock, saying its stamps are `minutes` ahead of UTC (negative when behind).
    /// Values outside a day either way are ignored.
    #[must_use]
    pub fn with_offset_minutes(mut self, minutes: i16) -> Self {
        if minutes.abs() < 24 * 60 {
            self.offset = Arc::new(move || minutes);
        }
        self
    }

    /// The same clock, reading its offset from UTC from `offset` each time it is asked (the
    /// desktop app reads the OS time zone, so a daylight saving change is followed). Values
    /// outside a day either way count as 0.
    #[must_use]
    pub fn with_offset_fn(mut self, offset: impl Fn() -> i16 + Send + Sync + 'static) -> Self {
        self.offset = Arc::new(move || sane_offset(offset()));
        self
    }

    /// Minutes the stamps are ahead of UTC.
    pub fn offset_minutes(&self) -> i16 {
        (self.offset)()
    }

    /// A clock that always reads `stamp` (for tests).
    pub fn fixed(stamp: Stamp) -> Self {
        Self::new(move || Some(stamp))
    }

    /// The UTC time from the system clock. Not available in a browser build, where the
    /// system clock is not readable from the engine.
    pub fn utc() -> Self {
        Self::new(utc_now)
    }

    /// A clock for a time zone: `utc_secs` gives the instant (seconds since the Unix epoch, in
    /// UTC) and `offset` the minutes the zone is ahead of UTC at that moment. The stamps read
    /// the zone's wall time and the clock reports the offset, so what a page file records and
    /// what Insert > Time types agree. An offset outside a day either way counts as 0.
    pub fn zoned(
        utc_secs: impl Fn() -> Option<i64> + Send + Sync + 'static,
        offset: impl Fn() -> i16 + Send + Sync + 'static,
    ) -> Self {
        let offset: OffsetFn = Arc::new(move || sane_offset(offset()));
        let shift = Arc::clone(&offset);
        Self {
            now: Arc::new(move || {
                let secs = utc_secs()?.checked_add(i64::from(shift()) * 60)?;
                Stamp::from_unix(secs)
            }),
            offset,
        }
    }

    /// The machine's local time, read from the OS time zone each time (so a daylight saving
    /// change is followed). Where the zone cannot be read, the OS layer reports UTC and so
    /// does this clock: it never fails. A browser build has no readable clock and gives none.
    pub fn local() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self::zoned(system_unix_secs, os_offset_minutes)
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::utc()
        }
    }

    /// The time now, if it can be read.
    pub fn now(&self) -> Option<Stamp> {
        (self.now)()
    }

    /// The time now as seconds since the Unix epoch (to the minute, as the stamp is), if it
    /// can be read. History snapshots and the trash use it to date what they keep.
    pub fn unix_now(&self) -> Option<i64> {
        self.now().map(|stamp| stamp.to_unix(self.offset_minutes()))
    }
}

/// A session reads the machine's local time unless a front end installs another clock.
impl Default for Clock {
    fn default() -> Self {
        Self::local()
    }
}

impl fmt::Debug for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Clock")
    }
}

/// Clocks are behavior, not state: two sessions are equal whatever clock they read.
impl PartialEq for Clock {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Where new page ids come from. Cheap to clone. A source may have no entropy to draw on (a
/// browser build), then it gives none and pages are saved without an id.
#[derive(Clone)]
pub struct IdSource(IdFn);

impl IdSource {
    /// A source that calls `make` with the id of the page that needs an id.
    pub fn new(make: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> Self {
        Self(Arc::new(make))
    }

    /// Random ids from the standard library's per-process random keys and the system time.
    pub fn random() -> Self {
        Self::new(random_page_id)
    }

    /// A new id for the page `page`: `pg_` and 12 Crockford base32 characters.
    pub fn next(&self, page: &str) -> Option<String> {
        (self.0)(page)
    }
}

impl Default for IdSource {
    fn default() -> Self {
        Self::random()
    }
}

impl fmt::Debug for IdSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("IdSource")
    }
}

/// Sources are behavior, not state.
impl PartialEq for IdSource {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// `pg_` plus the low 60 bits of `bits` as 12 Crockford base32 characters.
pub fn page_id_from_bits(bits: u64) -> String {
    let mut out = String::from("pg_");
    for i in (0..12).rev() {
        let digit = usize::try_from((bits >> (i * 5)) & 31).unwrap_or(0);
        out.push(char::from(CROCKFORD.get(digit).copied().unwrap_or(b'0')));
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn random_page_id(page: &str) -> Option<String> {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hash, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let mut hasher = RandomState::new().build_hasher();
    nanos.hash(&mut hasher);
    COUNTER.fetch_add(1, Ordering::Relaxed).hash(&mut hasher);
    page.hash(&mut hasher);
    Some(page_id_from_bits(hasher.finish()))
}

/// A browser build has no entropy source here: no ids are made.
#[cfg(target_arch = "wasm32")]
fn random_page_id(_page: &str) -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn utc_now() -> Option<Stamp> {
    Stamp::from_unix(system_unix_secs()?)
}

/// Seconds since the Unix epoch by the system clock.
#[cfg(not(target_arch = "wasm32"))]
fn system_unix_secs() -> Option<i64> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    i64::try_from(secs).ok()
}

/// Minutes the OS time zone is ahead of UTC now (0 when it cannot be told).
#[cfg(not(target_arch = "wasm32"))]
fn os_offset_minutes() -> i16 {
    let seconds = chrono::Local::now().offset().local_minus_utc();
    i16::try_from(seconds / 60).unwrap_or(0)
}

#[cfg(target_arch = "wasm32")]
fn utc_now() -> Option<Stamp> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(y: i32, mo: u8, d: u8, h: u8, mi: u8) -> Stamp {
        Stamp::new(y, mo, d, h, mi).expect("valid stamp")
    }

    #[test]
    fn formats_are_us_english() {
        let s = stamp(2026, 11, 5, 15, 7);
        assert_eq!(s.date(), "11/5/2026");
        assert_eq!(s.time(), "3:07 PM");
        assert_eq!(s.date_time(), "11/5/2026 3:07 PM");
    }

    #[test]
    fn the_twelve_hour_clock_wraps_at_midnight_and_noon() {
        assert_eq!(stamp(2026, 1, 1, 0, 0).time(), "12:00 AM");
        assert_eq!(stamp(2026, 1, 1, 0, 59).time(), "12:59 AM");
        assert_eq!(stamp(2026, 1, 1, 11, 59).time(), "11:59 AM");
        assert_eq!(stamp(2026, 1, 1, 12, 0).time(), "12:00 PM");
        assert_eq!(stamp(2026, 1, 1, 23, 5).time(), "11:05 PM");
        assert_eq!(stamp(2026, 12, 31, 9, 5).date(), "12/31/2026");
    }

    #[test]
    fn a_stamp_round_trips_through_unix_seconds() {
        for secs in [0, 951_782_400, 1_793_976_060, 86_399 * 3, 4_102_444_800] {
            let stamp = Stamp::from_unix(secs).expect("in range");
            assert_eq!(stamp.to_unix(0), secs - secs % 60);
        }
        // A zone ahead of UTC reads a later wall time for the same instant.
        let local = stamp(2026, 11, 5, 15, 7);
        assert_eq!(local.to_unix(-300), local.to_unix(0) + 5 * 3_600);
        assert_eq!(Clock::fixed(local).unix_now(), Some(local.to_unix(0)));
    }

    #[test]
    fn unix_seconds_become_civil_time() {
        assert_eq!(Stamp::from_unix(0), Some(stamp(1970, 1, 1, 0, 0)));
        assert_eq!(
            Stamp::from_unix(951_782_400),
            Some(stamp(2000, 2, 29, 0, 0))
        );
        assert_eq!(
            Stamp::from_unix(1_793_891_220),
            Some(stamp(2026, 11, 5, 15, 7))
        );
        assert_eq!(Stamp::from_unix(-1), Some(stamp(1969, 12, 31, 23, 59)));
        assert_eq!(Stamp::from_unix(i64::MAX), None);
        assert_eq!(Stamp::from_unix(i64::MIN), None);
    }

    #[test]
    fn out_of_range_fields_are_refused() {
        assert_eq!(Stamp::new(2026, 0, 1, 0, 0), None);
        assert_eq!(Stamp::new(2026, 13, 1, 0, 0), None);
        assert_eq!(Stamp::new(2026, 1, 32, 0, 0), None);
        assert_eq!(Stamp::new(2026, 1, 1, 24, 0), None);
        assert_eq!(Stamp::new(2026, 1, 1, 0, 60), None);
        assert_eq!(Stamp::new(-1, 1, 1, 0, 0), None);
    }

    #[test]
    fn stamps_write_rfc_3339_with_their_offset() {
        let s = stamp(2026, 11, 5, 15, 7);
        assert_eq!(s.rfc3339(0), "2026-11-05T15:07:00Z");
        assert_eq!(s.rfc3339(-300), "2026-11-05T15:07:00-05:00");
        assert_eq!(s.rfc3339(330), "2026-11-05T15:07:00+05:30");
        let clock = Clock::fixed(s).with_offset_minutes(-300);
        assert_eq!(clock.offset_minutes(), -300);
        assert_eq!(clock.with_offset_minutes(5_000).offset_minutes(), -300);
    }

    #[test]
    fn page_ids_are_pg_and_twelve_crockford_characters() {
        assert_eq!(page_id_from_bits(0), "pg_000000000000");
        assert_eq!(page_id_from_bits(31), "pg_00000000000Z");
        let id = IdSource::random().next("nb/Sec/A.notecraft");
        #[cfg(not(target_arch = "wasm32"))]
        {
            let id = id.expect("an id");
            assert_eq!(id.len(), 15);
            assert!(id.starts_with("pg_"));
            assert!(id[3..].bytes().all(|b| CROCKFORD.contains(&b)));
            assert_ne!(Some(id), IdSource::random().next("nb/Sec/A.notecraft"));
        }
        #[cfg(target_arch = "wasm32")]
        assert_eq!(id, None);
    }

    #[test]
    fn a_zoned_clock_reads_the_wall_time_of_its_zone() {
        // 22:15 UTC on 11/5 is 3:15 PM the same day in US Mountain time (-07:00), and the
        // date rolls back for a zone behind UTC after midnight UTC.
        let utc = stamp(2026, 11, 5, 22, 15).to_unix(0);
        let mountain = Clock::zoned(move || Some(utc), || -420);
        let now = mountain.now().expect("time");
        assert_eq!(now.time(), "3:15 PM");
        assert_eq!(now.date(), "11/5/2026");
        assert_eq!(mountain.offset_minutes(), -420);
        assert_eq!(mountain.unix_now(), Some(utc));
        let late = stamp(2026, 11, 6, 1, 30).to_unix(0);
        let evening = Clock::zoned(move || Some(late), || -420)
            .now()
            .expect("time");
        assert_eq!(evening.date_time(), "11/5/2026 6:30 PM");
        // A zone ahead of UTC reads the next day.
        let ahead = Clock::zoned(move || Some(late), || 330)
            .now()
            .expect("time");
        assert_eq!(ahead.date_time(), "11/6/2026 7:00 AM");
        // An offset of a day or more is ignored, and a clock that reads nothing says so.
        assert_eq!(
            Clock::zoned(move || Some(utc), || 5_000).offset_minutes(),
            0
        );
        assert_eq!(Clock::zoned(|| None, || 0).now(), None);
    }

    #[test]
    fn rfc_3339_times_are_read_and_moved_between_zones() {
        let (s, offset) = Stamp::parse_rfc3339("2026-11-05T22:15:42Z").expect("parse");
        assert_eq!((s, offset), (stamp(2026, 11, 5, 22, 15), Some(0)));
        assert_eq!(s.in_zone(0, -420), Some(stamp(2026, 11, 5, 15, 15)));
        let (s, offset) = Stamp::parse_rfc3339("2026-11-05 15:15:00-07:00").expect("parse");
        assert_eq!((s, offset), (stamp(2026, 11, 5, 15, 15), Some(-420)));
        let (_, offset) = Stamp::parse_rfc3339("2026-11-05T09:30:00+05:30").expect("parse");
        assert_eq!(offset, Some(330));
        let (_, offset) = Stamp::parse_rfc3339("2026-11-05T09:30").expect("parse");
        assert_eq!(offset, None);
        for bad in [
            "",
            "yesterday",
            "2026-13-01T00:00Z",
            "2026-11-05T25:00Z",
            "2026-11-05T10:00+99:00",
        ] {
            assert_eq!(Stamp::parse_rfc3339(bad), None, "{bad}");
        }
        // The format a stamp writes reads back as the same instant.
        let local = stamp(2026, 11, 5, 15, 15);
        assert_eq!(
            Stamp::parse_rfc3339(&local.rfc3339(-420)),
            Some((local, Some(-420)))
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_default_clock_is_the_local_clock() {
        // Whatever zone the machine is in, the clock and its offset agree with the system
        // time: the stamp read as that zone is the same instant as the system time.
        let clock = Clock::default();
        let (now, offset) = (clock.now().expect("time"), clock.offset_minutes());
        let system = system_unix_secs().expect("system time");
        assert!((now.to_unix(offset) - system).abs() <= 120);
    }

    #[test]
    fn clocks_can_be_fixed_or_missing() {
        let s = stamp(2026, 11, 5, 15, 7);
        assert_eq!(Clock::fixed(s).now(), Some(s));
        assert_eq!(Clock::new(|| None).now(), None);
        #[cfg(not(target_arch = "wasm32"))]
        assert!(Clock::utc().now().is_some());
    }
}
