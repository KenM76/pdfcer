//! What a load noticed: the per-line notes and the load report.

use super::*;

/// One thing that happened while loading which the operator may want to
/// know about.
///
/// Every variant names the **line** where possible, because the whole
/// point of a hand-editable file is that a mistake in it is findable. A
/// note that says "a value was wrong" without saying which line is a note
/// that makes the operator re-read the entire file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SettingNote {
    /// The file exists but could not be read.
    Unreadable {
        /// The path that failed.
        path: PathBuf,
        /// The operating system's reason, already rendered.
        reason: String,
    },
    /// A key pdfcer does not recognise. Left alone, never deleted — it may
    /// belong to a newer version the operator also runs from the same
    /// folder.
    UnknownKey {
        /// The key as written.
        key: String,
        /// 1-based line number.
        line: usize,
    },
    /// A known key whose value could not be interpreted.
    BadValue {
        /// The key.
        key: String,
        /// The value as written.
        value: String,
        /// 1-based line number.
        line: usize,
        /// What pdfcer used instead, already rendered.
        using: String,
    },
    /// A numeric value outside the range the setting accepts.
    Clamped {
        /// The key.
        key: String,
        /// The value as written.
        value: String,
        /// 1-based line number.
        line: usize,
        /// The value actually used, already rendered.
        using: String,
    },
    /// A line that is neither blank, a comment, nor `key = value`.
    Malformed {
        /// 1-based line number.
        line: usize,
    },
    /// The same key set more than once. The last occurrence wins, which
    /// is the behaviour that makes appending to the file work.
    Duplicate {
        /// The key.
        key: String,
        /// 1-based line number of the occurrence that won.
        line: usize,
    },
}

/// Everything [`Settings::load`] wants to tell the caller.
///
/// Separate from [`Settings`] so that the settings themselves stay a plain
/// value with no diagnostic baggage: a caller that only wants to know what
/// the operator chose does not carry the story of how it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadReport {
    /// Where the file was looked for, and which home that is.
    pub location: StoreLocation,
    /// Whether a file was actually found.
    ///
    /// `false` on a first run, which is **not** a fault and produces no
    /// note.
    pub existed: bool,
    /// Everything worth telling the operator, in file order.
    pub notes: Vec<SettingNote>,
    /// The known keys the file actually set, by their file spelling.
    ///
    /// Separates "absent, so defaulted" from "stated at exactly the default
    /// value": the second is the operator's choice and a shell must not
    /// migrate or re-default it. A key counts once its value took effect,
    /// including a [`SettingNote::Clamped`] one; a [`SettingNote::BadValue`]
    /// or unknown key does not count. A file written by [`Settings::save`]
    /// states every key.
    pub stated: BTreeSet<String>,
}

impl LoadReport {
    /// Whether anything at all needs saying.
    #[must_use]
    pub fn is_quiet(&self) -> bool {
        self.notes.is_empty()
    }

    /// Whether the file set `key` (its file spelling, e.g. `"cmyk_intent"`).
    /// See [`Self::stated`].
    #[must_use]
    pub fn was_stated(&self, key: &str) -> bool {
        self.stated.contains(key)
    }
}
