//! What a trailer `/Size` that under-reports does to the cross-reference
//! entries above it — a load policy, because the standard and every other
//! reader disagree (`Pass 970.0`).
//!
//! ISO 32000-2 §7.5.5 Table 15: `/Size` is *"1 greater than the highest
//! object number defined in the file"*, and *"any object in a
//! cross-reference section whose number is greater than this value shall be
//! ignored and defined to be missing by a PDF reader."* Read literally, a
//! file whose `/Size` is too small loses every object above it — in the PDF
//! Arena's real-PDF corpus that is the catalog or the page tree in 53 files,
//! all of which other readers open. The entries are listed in the file's own
//! cross-reference sections, so keeping them invents nothing; the literal
//! reading is kept reachable as [`SizePolicy::HideAboveSize`].

use super::XrefTable;
use crate::object::{Dict, Object};

/// What to do with cross-reference entries numbered at or above the newest
/// trailer's `/Size` (§7.5.5 Table 15).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SizePolicy {
    /// Keep every entry the cross-reference sections list, and record a
    /// [`crate::document::LoadAnomaly::SizeUnderReported`] saying `/Size`
    /// under-reports. The default.
    #[default]
    KeepListedEntries,
    /// Ignore entries numbered at or above `/Size`, as Table 15 says a
    /// reader shall. The file then reports them through
    /// [`crate::document::Document::suppressed_object_count`], and object
    /// creation on it is refused.
    HideAboveSize,
}

/// The trailer's `/Size`, when it is a non-negative integer that fits `u32`.
#[must_use]
pub fn trailer_size(trailer: &Dict) -> Option<u32> {
    match trailer.get(b"Size") {
        Some(Object::Integer(size)) => u32::try_from(*size).ok(),
        _ => None,
    }
}

/// Apply `policy` to `table`, returning how many entries it removed.
impl super::LoadedXref {
    /// Ignore entries numbered at or above the newest trailer's `/Size`, as
    /// Table 15 says, and count them in [`super::LoadedXref::suppressed_by_size`].
    /// A hybrid-hidden entry it removes is dropped from the partition too, so
    /// the writer does not re-emit it.
    pub fn hide_above_size(&mut self) {
        let Some(size) = trailer_size(&self.trailer) else {
            return;
        };
        let before = self.table.entries.len();
        self.table.entries.retain(|&num, _| num < size);
        self.suppressed_by_size += before - self.table.entries.len();
        let table = &self.table;
        self.hidden_objects
            .retain(|n| table.entries.contains_key(n));
    }

    /// Apply `policy`: [`SizePolicy::HideAboveSize`] calls
    /// [`Self::hide_above_size`]; the default keeps every entry.
    pub fn apply_size_policy(&mut self, policy: SizePolicy) {
        if policy == SizePolicy::HideAboveSize {
            self.hide_above_size();
        }
    }
}

/// How many of `table`'s entries are numbered at or above `trailer`'s
/// `/Size` — the entries Table 15 says to ignore. 0 when `/Size` is absent.
#[must_use]
pub fn entries_at_or_above_size(table: &XrefTable, trailer: &Dict) -> usize {
    trailer_size(trailer).map_or(0, |size| {
        table.entries.keys().filter(|&&n| n >= size).count()
    })
}
