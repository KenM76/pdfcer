//! Adobe's predefined CMaps for the four CJK character collections
//! (ISO 32000-2 §9.7.5.2, the predefined CMap table), as bundled data.
//!
//! [`lookup`] returns a CMap file by its PDF name: zlib data (RFC 1950)
//! that inflates to the upstream CMap text with comments removed. Parsing
//! is the caller's (pdfcer-render's CMap reader), so this crate holds no
//! parser of untrusted input and has no dependencies.
//!
//! Also bundled are the `Uni*-UTF16-H` CMaps (Unicode code to CID). Upstream
//! publishes no `Adobe-<Ordering>-UCS2` (CID to Unicode) CMaps, which
//! §9.10.2 names for the reverse direction; a caller inverts the UTF-16 one.
//!
//! Data: `adobe-type-tools/cmap-resources` at [`UPSTREAM_COMMIT`],
//! BSD-3-Clause; see `assets/cmaps/PROVENANCE.md`.

#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::arithmetic_side_effects
)]

mod table;

pub use table::UPSTREAM_COMMIT;

/// A character collection one of the bundled CMaps maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Collection {
    /// `Adobe-Japan1` (Japanese).
    Japan1,
    /// `Adobe-GB1` (Simplified Chinese).
    Gb1,
    /// `Adobe-CNS1` (Traditional Chinese).
    Cns1,
    /// `Adobe-Korea1` (Korean).
    Korea1,
}

impl Collection {
    /// The collection named by a `CIDSystemInfo` `/Registry` and `/Ordering`
    /// (Table 116), or `None` for any other, `Adobe-Identity` included.
    #[must_use]
    pub fn from_registry_ordering(registry: &[u8], ordering: &[u8]) -> Option<Self> {
        if registry != b"Adobe" {
            return None;
        }
        match ordering {
            b"Japan1" => Some(Self::Japan1),
            b"GB1" => Some(Self::Gb1),
            b"CNS1" => Some(Self::Cns1),
            b"Korea1" => Some(Self::Korea1),
            _ => None,
        }
    }

    /// The `/Ordering` string.
    #[must_use]
    pub const fn ordering(self) -> &'static str {
        match self {
            Self::Japan1 => "Japan1",
            Self::Gb1 => "GB1",
            Self::Cns1 => "CNS1",
            Self::Korea1 => "Korea1",
        }
    }

    /// The name of this collection's horizontal UTF-16 CMap, which maps a
    /// UTF-16BE code to a CID; invert it for CID to Unicode.
    #[must_use]
    pub const fn utf16_cmap(self) -> &'static str {
        match self {
            Self::Japan1 => "UniJIS-UTF16-H",
            Self::Gb1 => "UniGB-UTF16-H",
            Self::Cns1 => "UniCNS-UTF16-H",
            Self::Korea1 => "UniKS-UTF16-H",
        }
    }
}

/// The zlib-compressed CMap file for a predefined CMap name such as
/// `90ms-RKSJ-H`, or `None` when none is bundled (`Identity-H`/`-V` need no
/// file and are not here).
///
/// # Examples
///
/// ```
/// assert!(pdfcer_cmap_data::lookup(b"90ms-RKSJ-H").is_some());
/// assert!(pdfcer_cmap_data::lookup(b"Identity-H").is_none());
/// ```
#[must_use]
pub fn lookup(name: &[u8]) -> Option<&'static [u8]> {
    table::TABLE
        .binary_search_by(|(n, _)| (*n).cmp(name))
        .ok()
        .and_then(|i| table::TABLE.get(i))
        .map(|(_, data)| *data)
}

/// Every bundled CMap name, sorted by bytes.
pub fn names() -> impl Iterator<Item = &'static [u8]> {
    table::TABLE.iter().map(|(n, _)| *n)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

    #[test]
    fn table_is_sorted_so_lookup_finds_every_name() {
        assert!(table::TABLE.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(names().all(|n| lookup(n).is_some()));
    }

    #[test]
    fn each_collection_has_its_utf16_cmap() {
        for c in [Collection::Japan1, Collection::Gb1, Collection::Cns1, Collection::Korea1] {
            assert!(lookup(c.utf16_cmap().as_bytes()).is_some(), "{c:?}");
        }
        assert_eq!(Collection::from_registry_ordering(b"Adobe", b"Identity"), None);
    }
}
