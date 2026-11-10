//! NoteCraft L0: the string table.
//!
//! Every user-visible string lives in `locales/en-US.ftl` (Fluent). Code asks for a message by
//! its stable id with [`t`] or [`t_args`]. Lookup never panics: a missing id returns the id
//! itself and logs once. Counts and names are Fluent variables (with plural selectors in the
//! table), never string concatenation.
//!
//! A second locale, the pseudo-locale `en-XA`, is built at run time from en-US: letters get
//! accents and each message grows by about a third and is wrapped in brackets, so clipped or
//! overlapping text shows up in a layout check. Select it with the environment variable
//! `NOTECRAFT_LOCALE=en-XA` (hidden: there is no setting for it), or in a test with
//! [`with_locale`].
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

mod pseudo;

pub use pseudo::pseudo_localize;

/// Layer number, read by `cargo xtask layers`.
pub const LAYER: u8 = 0;

/// The en-US string table, embedded at build time.
pub const EN_US: &str = include_str!("../../../locales/en-US.ftl");

/// The environment variable that picks the locale (hidden; for testing).
pub const LOCALE_ENV: &str = "NOTECRAFT_LOCALE";

/// The locales this build can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    /// American English: the source table.
    EnUs,
    /// The pseudo-locale for layout testing (`en-XA`).
    Pseudo,
}

impl Locale {
    /// The locale named by a tag such as `en-US` or `en-XA`; anything unknown is en-US.
    pub fn from_tag(tag: &str) -> Self {
        if tag.trim().eq_ignore_ascii_case("en-xa") {
            Self::Pseudo
        } else {
            Self::EnUs
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::EnUs => "en-US",
            Self::Pseudo => "en-XA",
        }
    }
}

/// One argument value for a message.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Str(String),
    Int(i64),
    Num(f64),
}

impl From<&str> for Arg {
    fn from(v: &str) -> Self {
        Self::Str(v.to_owned())
    }
}

impl From<String> for Arg {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}

impl From<&String> for Arg {
    fn from(v: &String) -> Self {
        Self::Str(v.clone())
    }
}

impl From<i64> for Arg {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

impl From<i32> for Arg {
    fn from(v: i32) -> Self {
        Self::Int(i64::from(v))
    }
}

impl From<u32> for Arg {
    fn from(v: u32) -> Self {
        Self::Int(i64::from(v))
    }
}

impl From<u16> for Arg {
    fn from(v: u16) -> Self {
        Self::Int(i64::from(v))
    }
}

impl From<u64> for Arg {
    fn from(v: u64) -> Self {
        Self::Int(i64::try_from(v).unwrap_or(i64::MAX))
    }
}

impl From<usize> for Arg {
    fn from(v: usize) -> Self {
        Self::Int(i64::try_from(v).unwrap_or(i64::MAX))
    }
}

impl From<f64> for Arg {
    fn from(v: f64) -> Self {
        Self::Num(v)
    }
}

impl From<f32> for Arg {
    fn from(v: f32) -> Self {
        Self::Num(f64::from(v))
    }
}

type Bundle = FluentBundle<FluentResource>;

fn build_bundle() -> Bundle {
    let lang: LanguageIdentifier = "en-US".parse().unwrap_or_default();
    let mut bundle = FluentBundle::new_concurrent(vec![lang]);
    // Isolating marks around variables would show up as stray characters in egui text.
    bundle.set_use_isolating(false);
    let resource = match FluentResource::try_new(EN_US.to_owned()) {
        Ok(r) => r,
        Err((r, errors)) => {
            tracing::warn!("en-US.ftl has {} syntax errors", errors.len());
            r
        }
    };
    if bundle.add_resource(resource).is_err() {
        tracing::warn!("en-US.ftl has duplicate message ids");
    }
    bundle
}

fn bundle() -> &'static Bundle {
    static BUNDLE: OnceLock<Bundle> = OnceLock::new();
    BUNDLE.get_or_init(build_bundle)
}

thread_local! {
    static OVERRIDE: Cell<Option<Locale>> = const { Cell::new(None) };
}

/// The locale for this process: `NOTECRAFT_LOCALE`, read once.
pub fn process_locale() -> Locale {
    static LOCALE: OnceLock<Locale> = OnceLock::new();
    *LOCALE.get_or_init(|| {
        std::env::var(LOCALE_ENV)
            .map(|v| Locale::from_tag(&v))
            .unwrap_or(Locale::EnUs)
    })
}

/// The locale in effect on this thread.
pub fn current_locale() -> Locale {
    OVERRIDE.with(Cell::get).unwrap_or_else(process_locale)
}

/// Runs `f` with `locale` in effect on this thread (tests use this; other threads are not
/// affected). The previous locale returns afterwards, also if `f` unwinds.
pub fn with_locale<R>(locale: Locale, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Locale>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(OVERRIDE.with(|c| c.replace(Some(locale))));
    f()
}

fn warn_missing(id: &str) {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
    let first = match seen.lock() {
        Ok(mut set) => set.insert(id.to_owned()),
        Err(_) => false,
    };
    if first {
        tracing::warn!("missing string table id: {id}");
    }
}

/// The text for `id` with `args`, or `None` when the table has no such message.
pub fn lookup(id: &str, args: &[(&str, Arg)]) -> Option<String> {
    let bundle = bundle();
    let message = bundle.get_message(id)?;
    let pattern = message.value()?;
    let mut fluent_args = FluentArgs::new();
    for (name, value) in args {
        let v = match value {
            Arg::Str(s) => FluentValue::from(s.clone()),
            Arg::Int(i) => FluentValue::from(*i),
            Arg::Num(n) => FluentValue::from(*n),
        };
        fluent_args.set(*name, v);
    }
    let mut errors = Vec::new();
    let text = bundle.format_pattern(pattern, Some(&fluent_args), &mut errors);
    if !errors.is_empty() {
        tracing::debug!("formatting {id}: {} errors", errors.len());
    }
    let text = text.into_owned();
    Some(match current_locale() {
        Locale::EnUs => text,
        Locale::Pseudo => pseudo_localize(&text),
    })
}

/// The text for `id`. A missing id returns the id itself and logs once.
pub fn t(id: &str) -> String {
    t_args(id, &[])
}

/// The text for `id` with named arguments (`("count", 3.into())`). A missing id returns the id
/// itself and logs once.
pub fn t_args(id: &str, args: &[(&str, Arg)]) -> String {
    match lookup(id, args) {
        Some(text) => text,
        None => {
            warn_missing(id);
            id.to_owned()
        }
    }
}

/// Whether the table has a message with this id.
pub fn has(id: &str) -> bool {
    bundle().has_message(id)
}

/// Problems with the en-US table: syntax errors and duplicate ids. Empty when it is sound
/// (a test requires that).
pub fn table_problems() -> Vec<String> {
    let mut problems = Vec::new();
    let resource = match FluentResource::try_new(EN_US.to_owned()) {
        Ok(r) => r,
        Err((r, errors)) => {
            problems.extend(errors.iter().map(|e| format!("syntax: {e:?}")));
            r
        }
    };
    let lang: LanguageIdentifier = "en-US".parse().unwrap_or_default();
    let mut bundle: Bundle = FluentBundle::new_concurrent(vec![lang]);
    if let Err(errors) = bundle.add_resource(resource) {
        problems.extend(errors.iter().map(|e| format!("resource: {e:?}")));
    }
    problems
}

/// Every message id in the en-US table (for tests and tools).
pub fn message_ids() -> Vec<String> {
    let mut ids = Vec::new();
    for line in EN_US.lines() {
        let Some(first) = line.chars().next() else {
            continue;
        };
        if !first.is_ascii_alphabetic() {
            continue;
        }
        if let Some((id, _)) = line.split_once('=') {
            ids.push(id.trim().to_owned());
        }
    }
    ids
}

#[cfg(test)]
mod scan_tests;
#[cfg(test)]
mod tests;
