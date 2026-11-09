//! Spell checking state of the session (PR 3.4, docs/architecture.md section 14): whether
//! checking is on, the user dictionary, the words ignored this session, and the lookup the
//! suggestion menu uses. The checker itself is `notecraft_markdown::spell`.

use std::ops::Range;

use notecraft_markdown::spell::{self, Speller};

use super::Session;

/// What the session keeps for spell checking.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SpellState {
    /// Checking is off (kept negated so the default is on, as OneNote's is).
    off: bool,
    speller: Speller,
    /// Goes up whenever the words the checker accepts change, so caches of results can tell.
    revision: u64,
    /// Goes up whenever the user dictionary changes, so the app knows to save it.
    user_revision: u64,
}

/// A misspelled word in the page source and what could replace it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellHit {
    /// Where the word is in the page source.
    pub range: Range<usize>,
    pub word: String,
    /// Corrections, closest first (may be empty).
    pub suggestions: Vec<String>,
}

impl Session {
    /// Whether misspellings are underlined (`review.spelling`, on by default).
    pub fn spelling_enabled(&self) -> bool {
        !self.spell.off
    }

    /// Turn spell checking on or off (restoring saved settings, or the command).
    pub fn set_spelling_enabled(&mut self, on: bool) {
        if self.spell.off == on {
            self.spell.off = !on;
            self.spell.revision = self.spell.revision.wrapping_add(1);
            self.mark_changed();
        }
    }

    /// The checker: the word list, the user's words, and the words ignored this session.
    pub fn speller(&self) -> &Speller {
        &self.spell.speller
    }

    /// A number that changes whenever the answer for some word may have changed.
    pub fn speller_revision(&self) -> u64 {
        self.spell.revision
    }

    /// A number that changes whenever the user dictionary does, for the app to save it.
    pub fn user_dictionary_revision(&self) -> u64 {
        self.spell.user_revision
    }

    /// The user dictionary, sorted.
    pub fn user_words(&self) -> Vec<String> {
        self.spell.speller.user_words().map(str::to_owned).collect()
    }

    /// Restore the user dictionary from the settings folder. Not a change to save.
    pub fn set_user_words<I, S>(&mut self, words: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.spell.speller.set_user_words(words);
        self.spell.revision = self.spell.revision.wrapping_add(1);
        self.mark_changed();
    }

    /// Add `word` to the user dictionary. Returns whether it was new.
    pub fn add_user_word(&mut self, word: &str) -> bool {
        let added = self.spell.speller.add_word(word);
        if added {
            self.spell.revision = self.spell.revision.wrapping_add(1);
            self.spell.user_revision = self.spell.user_revision.wrapping_add(1);
            self.mark_changed();
        }
        added
    }

    /// Ignore `word` until the app closes. Returns whether it was new.
    pub fn ignore_word(&mut self, word: &str) -> bool {
        let added = self.spell.speller.ignore_word(word);
        if added {
            self.spell.revision = self.spell.revision.wrapping_add(1);
            self.mark_changed();
        }
        added
    }

    /// The misspelled word at (or just before) byte `offset` of the page shown, with
    /// suggestions. `None` when spell checking is off, there is no such word, or it is spelled
    /// right.
    pub fn misspelling_at(&self, offset: usize) -> Option<SpellHit> {
        if !self.spelling_enabled() {
            return None;
        }
        let source = self.current_page_source()?;
        let text = source.visible_text();
        let found = spell::word_at(text, offset)?;
        let word = text.get(found.range.clone())?;
        if self.spell.speller.is_correct(word, found.sentence_start) {
            return None;
        }
        Some(SpellHit {
            range: found.range,
            suggestions: self.spell.speller.suggestions(word),
            word: word.to_owned(),
        })
    }
}
