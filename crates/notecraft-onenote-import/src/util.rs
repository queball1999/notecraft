//! Small helpers: times, colors, units, and names.

use std::collections::HashSet;

use notecraft_onenote::tree::Rgb;

/// One half inch ([MS-ONE] 2.3.18) in the page units of the canvas block (96 per inch).
pub(crate) const PX_PER_HALF_INCH: f32 = 48.0;

/// A color as 0xRRGGBB.
pub(crate) fn rgb(c: Rgb) -> u32 {
    (u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2)
}

/// Half inches to page units. `None` for a value that is not a finite number.
pub(crate) fn px(half_inches: Option<f32>) -> Option<f32> {
    half_inches
        .filter(|v| v.is_finite())
        .map(|v| (v * PX_PER_HALF_INCH).clamp(-100_000.0, 100_000.0))
}

/// `2026-11-05T15:07:00Z` for `secs` after the Unix epoch, or `None` outside years 0 to 9999.
pub(crate) fn rfc3339(secs: i64) -> Option<String> {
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
    if !(0..=9999).contains(&year) {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    ))
}

/// Names taken inside one folder, compared ignoring case (Windows and macOS volumes usually
/// do).
#[derive(Default)]
pub(crate) struct Taken(HashSet<String>);

impl Taken {
    /// `base`, or `base 2`, `base 3`, ... for the first one not taken yet; the answer is taken.
    pub(crate) fn claim(&mut self, base: &str) -> String {
        let mut name = base.to_owned();
        let mut n = 1usize;
        while self.0.contains(&name.to_lowercase()) {
            n += 1;
            name = format!("{base} {n}");
        }
        self.0.insert(name.to_lowercase());
        name
    }
}

/// A page, section, or group name made fit to show and to use as a file name: the object
/// replacement character (U+FFFC, where OneNote put ink or another object in the text),
/// control characters, and invisible format characters are dropped, runs of blanks become one
/// space, and the ends are trimmed. `None` when nothing is left (a title made of ink only), so
/// the caller picks its own name.
pub(crate) fn clean_name(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut blank = true;
    for c in text.chars() {
        if c.is_whitespace() {
            if !blank {
                out.push(' ');
                blank = true;
            }
            continue;
        }
        if is_invisible(c) {
            continue;
        }
        out.push(c);
        blank = false;
    }
    let out = out.trim_end().to_owned();
    (!out.is_empty()).then_some(out)
}

/// Characters that show nothing and make a poor name: controls, the object replacement and
/// replacement characters, zero width and bidirectional format characters, and the byte order
/// mark.
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{FFFC}' | '\u{FFFD}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{00AD}'
        )
}

/// Whether a file name stem has nothing in it a person could read: only the substitute
/// characters the name sanitizer writes, dots, and blanks.
pub(crate) fn is_hollow_stem(stem: &str) -> bool {
    stem.chars()
        .all(|c| matches!(c, '-' | '.' | '_') || c.is_whitespace())
}

/// `text` cut to at most `max` characters.
pub(crate) fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_rfc_3339_in_utc() {
        assert_eq!(rfc3339(0).as_deref(), Some("1970-01-01T00:00:00Z"));
        assert_eq!(
            rfc3339(1_262_347_200).as_deref(),
            Some("2010-01-01T12:00:00Z")
        );
        assert_eq!(rfc3339(-86_400).as_deref(), Some("1969-12-31T00:00:00Z"));
        assert_eq!(rfc3339(i64::MAX), None);
    }

    #[test]
    fn claimed_names_get_numbers_ignoring_case() {
        let mut taken = Taken::default();
        assert_eq!(taken.claim("Plan"), "Plan");
        assert_eq!(taken.claim("plan"), "plan 2");
        assert_eq!(taken.claim("PLAN"), "PLAN 3");
        assert_eq!(taken.claim("Other"), "Other");
    }

    #[test]
    fn names_lose_object_characters_and_invisible_ones() {
        assert_eq!(
            clean_name("  Plan \u{FFFC}\u{FFFC} A\tB  ").as_deref(),
            Some("Plan A B")
        );
        assert_eq!(clean_name("\u{FFFC}\u{FFFC}\u{FFFC}"), None);
        assert_eq!(clean_name("\u{0}\u{200B} \u{FEFF}"), None);
        assert_eq!(clean_name("\u{FFFD}"), None);
        assert_eq!(clean_name("Caf\u{e9} 2"), Some("Caf\u{e9} 2".to_owned()));
        assert!(is_hollow_stem("--- "));
        assert!(!is_hollow_stem("-a-"));
    }

    #[test]
    fn units_follow_half_inches() {
        assert_eq!(px(Some(2.0)), Some(96.0));
        assert_eq!(px(Some(f32::NAN)), None);
        assert_eq!(rgb(Rgb(0x12, 0x34, 0x56)), 0x0012_3456);
    }
}
