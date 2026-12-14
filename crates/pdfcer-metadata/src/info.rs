//! Editing the document information dictionary (ISO 32000-1 §14.3.3) and
//! keeping the catalog's XMP packet (§14.3.2) in step with it
//! (`EditSession::set_info_field`, `EditSession::set_info_entry`,
//! `EditSession::info_entries`).
//!
//! `/Info` key → XMP property (spec RAG `xmp__ref__info_to_xmp_mapping.md`):
//! `Title` → `dc:title` (Alt), `Author` → `dc:creator` (Seq), `Subject` →
//! `dc:description` (Alt), `Keywords` → `pdf:Keywords`, `Creator` →
//! `xmp:CreatorTool`, any other key → `pdfx:<key>` (XMP Part 3 §2.2.1).
//! Dates are never written: pdfcer does not set `/ModDate` or
//! `xmp:ModifyDate` on its own (see [`InfoField`]).

use crate::xmp_rewrite::{self, Property, Shape};
use pdfcer_session::kind::InfoField;

const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
const PDF_NS: &str = "http://ns.adobe.com/pdf/1.3/";
const XMP_NS: &str = "http://ns.adobe.com/xap/1.0/";
const PDFX_NS: &str = "http://ns.adobe.com/pdfx/1.3/";
/// ISO 32000-1 Annex C: the longest name a conforming reader must accept.
pub const MAX_KEY_BYTES: usize = 127;

/// One entry of the document information dictionary, as
/// `EditSession::info_entries` returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InfoEntry {
    /// The key, without the leading `/`, as decoded name bytes.
    pub key: Vec<u8>,
    /// The value.
    pub value: InfoValue,
}

/// The value of an [`InfoEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum InfoValue {
    /// A text string (every standard key except `/Trapped`, and what
    /// `EditSession::set_info_entry` writes). Dates are text strings too.
    Text(InfoText),
    /// A name, such as `/Trapped`'s `/True`, `/False` or `/Unknown`.
    Name(Vec<u8>),
    /// Any other object, which no standard key uses.
    Other,
}

/// What an `/Info` edit did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InfoEditOutcome {
    /// Whether `/Info` changed. With [`XmpSync::Updated`] false or true,
    /// one undo entry was recorded when either changed, none otherwise.
    pub info_changed: bool,
    /// What happened to the XMP copy of the value.
    pub xmp: XmpSync,
}

impl InfoEditOutcome {
    /// Whether the edit recorded an undo entry.
    #[must_use]
    pub const fn recorded(&self) -> bool {
        self.info_changed || matches!(self.xmp, XmpSync::Updated { .. })
    }
}

/// What an `/Info` edit did to the catalog's XMP packet.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum XmpSync {
    /// The catalog has no `/Metadata`; there is nothing to keep in step.
    NoPacket,
    /// The property was set or removed, in the same undo entry.
    Updated {
        /// The XMP property, as `prefix:name`.
        property: String,
    },
    /// The packet already said this.
    InStep {
        /// The XMP property, as `prefix:name`.
        property: String,
    },
    /// The packet was left alone and may now disagree with `/Info`.
    Skipped {
        /// The XMP property, as `prefix:name`; `None` when the key has
        /// none (it is not UTF-8).
        property: Option<String>,
        /// Why.
        reason: XmpSkip,
    },
}

/// Why an `/Info` edit left the XMP packet alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum XmpSkip {
    /// [`XmpMirror::Never`] is set.
    Off,
    /// The packet is not a stream, does not decode, is not UTF-8 XML, or
    /// has no `rdf:RDF`.
    Unreadable,
    /// The document is signed and [`SignedPacket::Leave`] is set.
    Signed,
    /// The key is custom and the packet claims PDF/A-1, -2 or -3, where a
    /// `pdfx:` property without an extension schema breaks conformance
    /// (ISO 19005-1 §6.7.9, 19005-2 §6.6.2.3.1; `XI-A4`).
    PdfaCustomKey {
        /// The claimed `pdfaid:part`.
        part: u32,
    },
    /// The value holds a character XML 1.0 cannot carry, or the key is
    /// not UTF-8.
    Unrepresentable,
}

impl XmpSkip {
    /// A stable kebab-case token for a shell to print.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Unreadable => "unreadable",
            Self::Signed => "signed",
            Self::PdfaCustomKey { .. } => "pdfa-custom-key",
            Self::Unrepresentable => "unrepresentable",
        }
    }
}

/// How `/Info` edits treat the XMP packet; set with
/// `EditSession::set_xmp_sync`. The default is the safe answer to each
/// question the standards leave open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct XmpSyncOptions {
    /// Whether to mirror at all.
    pub mirror: XmpMirror,
    /// What to do when the document is signed.
    pub signed: SignedPacket,
    /// What happens to `dc:title`/`dc:description` items in other
    /// languages (`XI-A3`).
    pub languages: AltLanguages,
    /// How `Author` becomes `dc:creator` items (`XI-A2`).
    pub authors: AuthorItems,
}

/// Whether `/Info` edits are mirrored into XMP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum XmpMirror {
    /// Mirror (§14.3.2: the two should agree).
    #[default]
    Always,
    /// Write `/Info` only; the outcome says [`XmpSkip::Off`].
    Never,
}

/// Whether a signed document's packet is rewritten.
///
/// An incremental save leaves the signed bytes intact either way, but a
/// metadata change after signing is a change a validator may flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SignedPacket {
    /// Leave it; the outcome says [`XmpSkip::Signed`].
    #[default]
    Leave,
    /// Rewrite it like any other.
    Update,
}

/// What happens to a Language Alternative's non-`x-default` items when
/// its value is set (spec RAG `XI-A3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum AltLanguages {
    /// Drop the item that repeated the old `x-default` value; keep the
    /// rest (the recommended reading).
    #[default]
    ReplaceDuplicates,
    /// Keep every other item.
    Keep,
    /// Keep only the new `x-default` item.
    Drop,
}

/// How `Author` becomes `dc:creator` items (spec RAG `XI-A2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum AuthorItems {
    /// One item holding the whole string: lossless, and the only form
    /// PDF/A-1 allows.
    #[default]
    Whole,
    /// One item per `;`-separated name. Falls back to
    /// [`AuthorItems::Whole`] in a packet claiming PDF/A-1.
    SplitOnSemicolons,
}

/// An `/Info` key `EditSession::set_info_entry` will not write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReservedInfoKey {
    /// Governed by [`ProducerPolicy`](pdfcer_model::writer::ProducerPolicy) (R41).
    Producer,
    /// A §7.9.4 date with no editor yet.
    CreationDate,
    /// A §7.9.4 date pdfcer never sets on its own.
    ModDate,
    /// A name (`/True`, `/False`, `/Unknown`), not text.
    Trapped,
}

impl ReservedInfoKey {
    /// The reserved key `key` names, if any: exactly the keys
    /// `EditSession::set_info_entry` refuses with
    /// `EditError::InfoKeyReserved`, since it asks this. `key` is the
    /// decoded name bytes without `/`, as in [`InfoEntry::key`]; matching
    /// is exact and case-sensitive.
    ///
    /// ```
    /// use pdfcer_metadata::ReservedInfoKey;
    /// assert_eq!(ReservedInfoKey::from_key(b"ModDate"), Some(ReservedInfoKey::ModDate));
    /// assert_eq!(ReservedInfoKey::from_key(b"Department"), None);
    /// ```
    #[must_use]
    pub fn from_key(key: &[u8]) -> Option<Self> {
        Self::all().iter().copied().find(|r| r.key() == key)
    }

    /// The dictionary key, without `/`.
    #[must_use]
    pub const fn key(self) -> &'static [u8] {
        match self {
            Self::Producer => b"Producer",
            Self::CreationDate => b"CreationDate",
            Self::ModDate => b"ModDate",
            Self::Trapped => b"Trapped",
        }
    }

    /// Every reserved key.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Producer,
            Self::CreationDate,
            Self::ModDate,
            Self::Trapped,
        ]
    }
}

/// Why a key is not a usable `/Info` key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InfoKeyProblem {
    /// No bytes.
    Empty,
    /// A NUL byte, which no PDF name may hold (§7.3.5).
    ContainsNul,
    /// Longer than the 127 bytes ISO 32000-1 Annex C lets a reader limit
    /// names to.
    TooLong,
}

/// The standard `/Info` field whose key is `key`, or `None` for a custom key.
pub fn standard_field(key: &[u8]) -> Option<InfoField> {
    InfoField::all().iter().copied().find(|f| f.key() == key)
}

/// The XMP property `key` maps to; `None` for a custom key that is not
/// UTF-8.
pub fn property_for(key: &[u8]) -> Option<Property> {
    let (ns, prefix, local, shape) = match standard_field(key) {
        Some(InfoField::Title) => (DC_NS, "dc", "title", Shape::LangAlt),
        Some(InfoField::Author) => (DC_NS, "dc", "creator", Shape::Seq),
        Some(InfoField::Subject) => (DC_NS, "dc", "description", Shape::LangAlt),
        Some(InfoField::Keywords) => (PDF_NS, "pdf", "Keywords", Shape::Simple),
        Some(InfoField::Creator) => (XMP_NS, "xmp", "CreatorTool", Shape::Simple),
        // A key that is not a standard field, or a field added to the
        // non-exhaustive `InfoField` after this table, is a custom key.
        _ => {
            let local = xmp_rewrite::escape_key(std::str::from_utf8(key).ok()?);
            return Some(Property {
                ns: PDFX_NS,
                prefix: "pdfx",
                local,
                shape: Shape::Simple,
            });
        }
    };
    Some(Property {
        ns,
        prefix,
        local: local.to_owned(),
        shape,
    })
}

/// A decoded PDF text string, and whether the decode was exact.
///
/// Returned by `EditSession::info_text` so a front end can show the value
/// and know whether showing it back and saving it again would be lossless.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct InfoText {
    /// The text. Bytes with no known mapping appear as U+FFFD.
    pub text: String,
    /// `true` when every byte was decoded with certainty. When `false`,
    /// re-encoding [`InfoText::text`] would not reproduce the original
    /// bytes, so a front end must not write the field back unless the
    /// operator actually changed it.
    pub exact: bool,
}

impl InfoText {
    /// Decode `bytes` as a §7.9.2 text string through
    /// `pdfcer_fonts::textstring::decode_text_string`.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Self {
        let decoded = pdfcer_fonts::textstring::decode_text_string(bytes);
        Self {
            text: decoded.text,
            exact: decoded.exact,
        }
    }
}

#[cfg(test)]
mod tests;
