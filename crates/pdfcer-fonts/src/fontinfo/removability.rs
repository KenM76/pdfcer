//! Whether a font's embedded program can be removed without destroying
//! its text, and the reason when it cannot (ISO 32000-1 §9.6–9.7).

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::Object;
use pdfcer_model::view::DocumentView;

use super::{Encoding, FontSubtype, Program};

/// Whether this font's embedded program could be removed without
/// destroying the text it draws.
///
/// **An enum carrying its reason, not a boolean.** The reason is the whole
/// deliverable: Acrobat reaches the same refusals and communicates them by
/// omitting the font from a list, which tells an operator nothing about
/// why their largest font is not on it. The unembedding Pass consumes this
/// exact value, so a font pdfcer shows as blocked and a font pdfcer declines
/// to unembed are the same set by construction.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Removability {
    /// There is no embedded program. Removal is a no-op, not a success.
    NotEmbedded,
    /// The program can be removed: the character codes' meaning is defined
    /// by the *standard* (a base encoding from Annex D, possibly with
    /// `/Differences` naming standard glyph names), so a substitute face
    /// draws the same characters for the same codes.
    Removable,
    /// **Blocked.** The codes are glyph indices into this exact program
    /// (§9.9's `Identity-H` writer directive), so nothing outside the
    /// program says what they mean. Removing it produces unrenderable or
    /// garbled text.
    BlockedIdentityEncoded {
        /// Whether a `/ToUnicode` CMap is present.
        ///
        /// Present, it means the *text* is recoverable — extraction and
        /// search keep working, and a future re-encoding Pass would have
        /// something to work from. It does **not** make removal safe: a
        /// substitute face's glyph order differs, so the drawing is still
        /// destroyed. Carried here because it changes what an operator can
        /// do next, not because it changes the verdict.
        to_unicode: bool,
    },
    /// **Blocked.** A Type 3 font's glyphs *are* content streams in this
    /// document (`/CharProcs`, §9.6.5). There is no font program to strip,
    /// and no installed face can substitute for procedures that draw
    /// arbitrary graphics.
    BlockedType3,
    /// pdfcer cannot tell. Reported as its own state rather than folded into
    /// either answer — see [`RemovabilityUnknown`].
    Unknown(RemovabilityUnknown),
}

/// Why a removability verdict could not be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RemovabilityUnknown {
    /// A simple font with no `/Encoding` (or an encoding dictionary with no
    /// `/BaseEncoding`) whose descriptor flags it **symbolic** (§9.8.2 bit
    /// 3). §9.6.6.1: the built-in encoding governs, and for a symbolic
    /// TrueType font the codes go through the program's own `cmap` — which
    /// is inside the program about to be deleted.
    SymbolicBuiltinEncoding,
    /// A composite font whose CMap is a *predefined* one other than
    /// Identity (e.g. `UniJIS-UCS2-H`). The codes map to CIDs in a named
    /// character collection, so a substitute font *of that collection*
    /// would work — but whether one is available is not knowable from the
    /// document.
    PredefinedCMap,
    /// A composite font with an **embedded** CMap stream. pdfcer does not
    /// parse it here, so what the codes mean is not established.
    EmbeddedCMap,
    /// The `/FontFile*` bytes could not be read, so the font could not be
    /// classified.
    ProgramUnreadable,
    /// A composite font whose `/DescendantFonts` entry is missing or
    /// malformed, so there is no descendant to classify.
    NoDescendant,
    /// The `/Subtype` is absent or one pdfcer does not model.
    UnknownSubtype,
    /// A simple font with an embedded program and no `/Widths` array: once
    /// the program is gone, text would take the substitute's advances
    /// (ISO 32000-1 §9.6.2.1, Table 111).
    NoWidths,
    /// A simple font whose `/Differences` names a glyph outside the
    /// standard Latin character set (ISO 32000-1 Annex D.2), such as
    /// `g0024`, `uni20AC` or a Greek name. Such names resolve only through
    /// the embedded program's charset; a substitute face cannot be relied
    /// on to have them (§9.6.6.1).
    NonstandardGlyphNames,
    /// A simple font whose `/Differences` is present but is not an array of
    /// character codes (0–255) each followed by glyph names (ISO 32000-1
    /// §9.6.6.1, Table 114; ISO 32000-2 §9.6.5.1): an out-of-range code, a
    /// name before any code, a run past code 255, or an element that is
    /// neither an integer nor a name. Which code a name takes is then a
    /// reader's guess, and a substitute face would draw the guess.
    MalformedDifferences,
}

impl Removability {
    /// Whether the verdict permits removal.
    ///
    /// `false` for everything except [`Self::Removable`] — including
    /// [`Self::NotEmbedded`], where removal is meaningless rather than
    /// permitted, and [`Self::Unknown`], where the conservative answer is
    /// the honest one.
    #[must_use]
    pub const fn is_removable(&self) -> bool {
        matches!(self, Self::Removable)
    }

    /// A stable, locale-invariant token for a machine-readable listing.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_fonts::fontinfo::Removability;
    ///
    /// assert_eq!(Removability::Removable.token(), "removable");
    /// assert_eq!(Removability::BlockedType3.token(), "blocked-type3");
    /// ```
    #[must_use]
    pub const fn token(&self) -> &'static str {
        match self {
            Self::NotEmbedded => "not-embedded",
            Self::Removable => "removable",
            Self::BlockedIdentityEncoded { .. } => "blocked-identity",
            Self::BlockedType3 => "blocked-type3",
            Self::Unknown(why) => match why {
                RemovabilityUnknown::SymbolicBuiltinEncoding => "unknown-symbolic-builtin",
                RemovabilityUnknown::PredefinedCMap => "unknown-predefined-cmap",
                RemovabilityUnknown::EmbeddedCMap => "unknown-embedded-cmap",
                RemovabilityUnknown::ProgramUnreadable => "unknown-program-unreadable",
                RemovabilityUnknown::NoDescendant => "unknown-no-descendant",
                RemovabilityUnknown::UnknownSubtype => "unknown-subtype",
                RemovabilityUnknown::NoWidths => "unknown-no-widths",
                RemovabilityUnknown::NonstandardGlyphNames => "unknown-nonstandard-glyph-names",
                RemovabilityUnknown::MalformedDifferences => "unknown-malformed-differences",
            },
        }
    }

    /// The sentence an operator reads — the whole reason this is an enum.
    ///
    /// Written as a statement about **the file**, never about pdfcer's
    /// abilities: "this font's text is stored as glyph indices" is
    /// actionable; "pdfcer cannot remove this" is not.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::NotEmbedded => {
                "No font program is embedded for this font, so there is nothing to remove. \
                 The document already relies on a viewer-side substitute."
            }
            Self::Removable => {
                "The character codes mean the same thing to any font, because the encoding \
                 is defined by the PDF standard rather than by the embedded program."
            }
            Self::BlockedIdentityEncoded { to_unicode: true } => {
                "This font's text is stored as glyph indices into this exact embedded \
                 program. A /ToUnicode map means the text can still be extracted, but no \
                 substitute font would draw it correctly — a different build of the same \
                 typeface numbers its glyphs differently."
            }
            Self::BlockedIdentityEncoded { to_unicode: false } => {
                "This font's text is stored as glyph indices into this exact embedded \
                 program, and there is no /ToUnicode map. Removing the program would make \
                 the text neither renderable nor recoverable."
            }
            Self::BlockedType3 => {
                "A Type 3 font's glyphs are drawing procedures inside this document, not an \
                 embedded font program. There is no program to remove, and no installed \
                 font could stand in for them."
            }
            Self::Unknown(RemovabilityUnknown::SymbolicBuiltinEncoding) => {
                "This font declares no standard encoding and is flagged symbolic, so what \
                 its character codes mean is defined inside the embedded program itself."
            }
            Self::Unknown(RemovabilityUnknown::PredefinedCMap) => {
                "This font uses a predefined CMap for a named character collection. A \
                 substitute font built for the same collection would work; whether one is \
                 installed is not something this document can say."
            }
            Self::Unknown(RemovabilityUnknown::EmbeddedCMap) => {
                "This font's encoding is an embedded CMap stream, which pdfcer does not \
                 interpret here, so what the character codes mean has not been established."
            }
            Self::Unknown(RemovabilityUnknown::ProgramUnreadable) => {
                "A font program is declared but its bytes could not be read, so this font \
                 could not be classified. The document is damaged in this respect."
            }
            Self::Unknown(RemovabilityUnknown::NoDescendant) => {
                "This is a composite font whose descendant CIDFont is missing or malformed, \
                 so there is no glyph source to classify."
            }
            Self::Unknown(RemovabilityUnknown::UnknownSubtype) => {
                "This font dictionary declares no /Subtype, or one pdfcer does not model, so \
                 how its character codes reach glyphs is not established."
            }
            Self::Unknown(RemovabilityUnknown::NoWidths) => {
                "This font has an embedded program but no /Widths array, so its glyph \
                 advances come from that program. A substitute font would space the text \
                 with its own advances, moving every line."
            }
            Self::Unknown(RemovabilityUnknown::NonstandardGlyphNames) => {
                "This font's /Differences names glyphs outside the standard Latin set, \
                 which only its own program can resolve. A substitute font would draw \
                 those characters as blanks or wrong glyphs."
            }
            Self::Unknown(RemovabilityUnknown::MalformedDifferences) => {
                "its /Differences is not an array of character codes (0-255) with glyph names \
                 after them"
            }
        }
    }
}

/// Decide a font's removability.
///
/// The order of the branches is the argument, so it is written out rather
/// than compressed:
///
/// 1. **Type 3 first**, before embedding is even considered. Its glyphs are
///    content streams in this document, so "is a program embedded" is the
///    wrong question about it.
/// 2. **Unreadable program** next, because a font pdfcer could not read is a
///    font pdfcer cannot classify — and saying "removable" about one would
///    be a guess dressed as a verdict.
/// 3. **Not embedded** next: no program, nothing to remove. Reported as its
///    own verdict rather than as "removable", because an unembed action
///    that reported success here would have done nothing.
/// 4. **Composite fonts** by their CMap. Identity is the blocking case and
///    the common one; a named non-Identity CMap and an embedded CMap stream
///    are both `Unknown`, for different stated reasons.
/// 5. **Simple fonts** first by `/Widths`: without them the advances come
///    from the program being removed (§9.6.2.1, Table 111). Then by the
///    shape of `/Differences`: if it does not say which code each name
///    takes, nothing outside the program does (§9.6.6.1). Then by whether
///    the *standard* defines their codes. A base encoding from Annex D
///    does; a built-in encoding on a symbolic font does not.
pub(super) fn classify(
    subtype: &FontSubtype,
    descendant: Option<&FontSubtype>,
    encoding: &Encoding,
    program: &Program,
    symbolic: Option<bool>,
    keys: KeysPresent,
    descendant_missing: bool,
) -> Removability {
    if *subtype == FontSubtype::Type3 {
        return Removability::BlockedType3;
    }
    if matches!(program, Program::Unreadable { .. }) {
        return Removability::Unknown(RemovabilityUnknown::ProgramUnreadable);
    }
    if !program.is_embedded() {
        return Removability::NotEmbedded;
    }

    if subtype.is_composite() {
        if descendant_missing || descendant.is_none() {
            return Removability::Unknown(RemovabilityUnknown::NoDescendant);
        }
        if encoding.is_identity() {
            return Removability::BlockedIdentityEncoded {
                to_unicode: keys.to_unicode,
            };
        }
        return match encoding {
            Encoding::CMapStream { .. } => Removability::Unknown(RemovabilityUnknown::EmbeddedCMap),
            Encoding::Predefined(_) => Removability::Unknown(RemovabilityUnknown::PredefinedCMap),
            // Table 121 makes `/Encoding` required on a Type 0 font; an
            // absent or malformed one leaves the code→CID mapping
            // undefined, which is exactly "not established".
            _ => Removability::Unknown(RemovabilityUnknown::EmbeddedCMap),
        };
    }

    match subtype {
        FontSubtype::Type1 | FontSubtype::MmType1 | FontSubtype::TrueType => {
            if !keys.widths {
                Removability::Unknown(RemovabilityUnknown::NoWidths)
            } else if matches!(
                encoding,
                Encoding::Dictionary {
                    differences_well_formed: false,
                    ..
                }
            ) {
                Removability::Unknown(RemovabilityUnknown::MalformedDifferences)
            } else if matches!(
                encoding,
                Encoding::Dictionary {
                    differences_standard: false,
                    ..
                }
            ) {
                Removability::Unknown(RemovabilityUnknown::NonstandardGlyphNames)
            } else if encoding.is_standard_base() {
                Removability::Removable
            } else if symbolic == Some(true) {
                // §9.6.6.1: with no base encoding the program's built-in
                // encoding governs, and for a symbolic font that is the
                // program's own `cmap` — inside the bytes being removed.
                Removability::Unknown(RemovabilityUnknown::SymbolicBuiltinEncoding)
            } else {
                // Non-symbolic with no explicit base encoding: §9.6.6.1
                // resolves this to the standard encoding for the font's
                // type, which every substitute face shares.
                Removability::Removable
            }
        }
        // CIDFontType0/2 appearing as a top-level font is malformed; an
        // absent or unmodelled `/Subtype` is too.
        _ => Removability::Unknown(RemovabilityUnknown::UnknownSubtype),
    }
}

/// Which optional font-dictionary keys [`classify`] reads are present.
#[derive(Clone, Copy)]
pub(super) struct KeysPresent {
    /// `/ToUnicode` (§9.10.3).
    pub(super) to_unicode: bool,
    /// `/Widths`, resolved to an array (§9.6.2.1, Table 111).
    pub(super) widths: bool,
}

/// Whether a `/Differences` value is an array of codes and standard Latin
/// glyph names only (ISO 32000-1 §9.6.6.1, Table 114; Annex D.2). Stops at
/// the first element that is neither.
pub(super) fn differences_standard(view: &DocumentView<'_>, differences: &Object) -> bool {
    differences.as_array().is_some_and(|items| {
        items.iter().all(|item| match view.resolve(item) {
            Object::Integer(_) => true,
            Object::Name(n) => std::str::from_utf8(n.as_bytes())
                .is_ok_and(crate::fontdata::glyph_names::is_standard_latin_glyph),
            _ => false,
        })
    })
}

/// Whether a resolved `/Differences` value is an array of character codes
/// (0–255, simple-font codes are one byte) each followed by glyph names,
/// every name taking a code at or below 255 (ISO 32000-1 §9.6.6.1,
/// Table 114; ISO 32000-2 §9.6.5.1). `Null` counts as absent; any other
/// non-array is malformed.
pub(super) fn differences_well_formed(view: &DocumentView<'_>, value: &Object) -> bool {
    if matches!(value, Object::Null) {
        return true;
    }
    let Some(items) = value.as_array() else {
        return false;
    };
    // The code the next name takes: an integer sets it, each name moves it
    // on by one, and a name past 255 leaves it `None`.
    let mut code: Option<u8> = None;
    for item in items {
        match view.resolve(item) {
            Object::Integer(n) => match u8::try_from(*n) {
                Ok(n) => code = Some(n),
                Err(_) => return false,
            },
            Object::Name(_) => {
                let Some(c) = code else { return false };
                code = c.checked_add(1);
            }
            _ => return false,
        }
    }
    true
}
