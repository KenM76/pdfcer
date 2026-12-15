//! Annotation note and style-support types shared by the authoring verbs.

use thiserror::Error;

/// A [`MarkupNote::modified`] date string is not a PDF date (ISO 32000-1
/// §7.9.4). Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("the /M date {value:?} is not a PDF date string: {why}. Nothing was written.")]
pub struct MarkupDateError {
    /// The string as supplied, so the refusal shows what was rejected.
    pub value: String,
    /// Which part of §7.9.4's grammar it failed.
    pub why: &'static str,
}

/// Which `MarkupStyle` properties a given `/Subtype` can actually take.
///
/// # Why this exists rather than a shell matching on `MarkupSpec`
///
/// Before `Pass 258.0`, `set_markup_style` accepted a `width` for a
/// `/Highlight` and **silently discarded it**: `MarkupSpec::TextMarkup` has
/// no border-width field, so there was nothing to apply it to, and the call
/// returned `Ok` with an empty `dropped` list. A shell that trusted that
/// pair was entitled to tell the operator the width took.
///
/// `pdfcer-gui` worked around it by hiding the width control for the four
/// text-markup subtypes — correct today, and a copy of **this crate's**
/// knowledge living in a shell. It said so when it filed the request:
///
/// > *"That list is the engine's to know. The first subtype that gains or
/// > loses a border is the day our copy is wrong and nothing tells us."*
///
/// So the list is published here, next to the verb it governs, and the
/// refusal below makes a drifted copy loud rather than silent. A shell
/// asks; it does not re-derive.
///
/// # The matrix
///
/// | `/Subtype` | border (`width`, `dash`) | interior | endings |
/// |---|---|---|---|
/// | `/Square`, `/Circle` | yes | yes | no |
/// | `/Polygon` (incl. cloudy) | yes | yes | no |
/// | `/PolyLine`, `/Ink` | yes | no | no |
/// | `/Line` | yes | yes (fills closed endings) | **yes** |
/// | `/Highlight`, `/Underline`, `/StrikeOut`, `/Squiggly` | **no** | no | no |
///
/// `stroke` and `opacity` are omitted because every subtype takes both —
/// a field that is always `true` is a field a caller learns to ignore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MarkupStyleSupport {
    /// The subtype draws a `/BS` border, so `MarkupStyle::width` and
    /// `MarkupStyle::dash` mean something. False for the text-markup
    /// family: a highlight is a colour wash and an underline is its own
    /// line, and neither is drawn from a border style.
    pub takes_border: bool,
    /// The subtype has an `/IC` interior, so `MarkupStyle::interior`
    /// means something (§12.5.6.7, §12.5.6.8, §12.5.6.13).
    pub takes_interior: bool,
    /// The subtype has `/LE` line endings, so `MarkupStyle::endings`
    /// means something: `/Line` and `/PolyLine` (1.7 Tables 175 and 178).
    pub takes_endings: bool,
    /// The subtype can be made cloudy, so `MarkupStyle::border_effect`
    /// means something: `/Square` and `/Polygon`. Table 167 also allows
    /// `/BE` on `/Circle` and `/FreeText`, which pdfcer does not bake
    /// cloudy.
    pub takes_border_effect: bool,
}

impl MarkupStyleSupport {
    /// What the given `/Subtype` name supports (§12.5.6).
    ///
    /// An unrecognised subtype answers `false` to everything, which is the
    /// conservative direction: a caller is told a property is unavailable
    /// rather than being told one is available on a shape pdfcer cannot
    /// restyle at all.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_annot::markup_note::MarkupStyleSupport;
    ///
    /// assert!(MarkupStyleSupport::for_subtype(b"Square").takes_border);
    /// assert!(!MarkupStyleSupport::for_subtype(b"Highlight").takes_border);
    /// assert!(MarkupStyleSupport::for_subtype(b"Line").takes_endings);
    /// assert!(MarkupStyleSupport::for_subtype(b"PolyLine").takes_endings);
    /// assert!(!MarkupStyleSupport::for_subtype(b"Ink").takes_endings);
    /// assert!(MarkupStyleSupport::for_subtype(b"Polygon").takes_border_effect);
    /// assert!(!MarkupStyleSupport::for_subtype(b"Circle").takes_border_effect);
    /// ```
    #[must_use]
    pub fn for_subtype(subtype: &[u8]) -> Self {
        match subtype {
            b"Square" | b"Polygon" => Self {
                takes_border: true,
                takes_interior: true,
                takes_endings: false,
                takes_border_effect: true,
            },
            b"Circle" => Self {
                takes_border: true,
                takes_interior: true,
                takes_endings: false,
                takes_border_effect: false,
            },
            b"Ink" => Self {
                takes_border: true,
                takes_interior: false,
                takes_endings: false,
                takes_border_effect: false,
            },
            // A polyline's `/IC` fills its closed endings (1.7 Table 178).
            b"Line" | b"PolyLine" => Self {
                takes_border: true,
                takes_interior: true,
                takes_endings: true,
                takes_border_effect: false,
            },
            _ => Self {
                takes_border: false,
                takes_interior: false,
                takes_endings: false,
                takes_border_effect: false,
            },
        }
    }
}

/// The note an annotation carries: its text, who wrote it, and when
/// (`Pass 150.0`) — `/Contents`, `/T` and `/M` (§12.5.2 Table 164, §12.5.6.4
/// Table 170).
///
/// # Why the three travel together
///
/// Because a comment panel lists them together. An annotation with
/// `/Contents` and no `/T` renders in every reviewer UI as a note from
/// nobody, which reads as a broken panel rather than as an anonymous
/// comment — and pdfcer's own `list-annotations` prints `author=none` beside
/// it. Offering the text without the other two would ship exactly that.
///
/// # pdfcer does NOT invent the timestamp, and that is a decision
///
/// [`Self::modified`] is the PDF date string **the caller supplies**, written
/// verbatim. pdfcer never reads a wall clock here. Two reasons, and the second
/// is the load-bearing one:
///
/// - **Determinism.** Byte-identical output for identical input is an
///   acceptance criterion across this project; a wall-clock `/M` would make
///   every authored annotation unreproducible and every byte-comparison test
///   impossible to write. The `/PieceInfo` sidecar already took this position
///   with a fixed constant rather than a clock.
/// - **Rule 4.** A timestamp pdfcer chose is a value pdfcer *inferred* and then
///   wrote silently into the operator's document. A shell that wants "now"
///   knows what "now" is and passes it; the same shape as `R61`'s
///   shell-owns-font-discovery.
///
/// `None` omits the key. Table 164 makes `/M` optional, and an absent `/M` is
/// honest where a fabricated one is not.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct MarkupNote {
    /// `/Contents` — the note text (§12.5.2 Table 164).
    ///
    /// Empty is permitted and is not the same as no note: an annotation whose
    /// author cleared the text still carries the author and the date, and
    /// refusing empty would make "delete what I wrote" impossible without
    /// deleting the annotation.
    pub text: String,
    /// `/T` — the text label, which for a markup annotation §12.5.6.4 Table
    /// 170 defines as *"the name of the person who created the annotation"*.
    ///
    /// `None` omits the key, which is legal and which every reviewer UI shows
    /// as an anonymous note.
    pub author: Option<String>,
    /// `/M` — the modification date, as a **PDF date string** (§7.9.4,
    /// `D:YYYYMMDDHHmmSSOHH'mm`), supplied by the caller.
    ///
    /// Validated for shape and **refused by name** if malformed — see
    /// [`MarkupNote::validate`]. pdfcer will not write a date it cannot parse
    /// back, because the read side hands this string straight to a caller and
    /// a garbage `/M` is a value that looks authoritative and is not.
    pub modified: Option<String>,
}

impl MarkupNote {
    /// A note with just text, no author and no date.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            author: None,
            modified: None,
        }
    }

    /// Set `/T`, the author name, returning `self`.
    #[must_use]
    pub fn by(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }

    /// Set `/M`, the modification date, as a PDF date string.
    ///
    /// See the type's own note on why pdfcer does not supply one for you.
    #[must_use]
    pub fn at(mut self, pdf_date: impl Into<String>) -> Self {
        self.modified = Some(pdf_date.into());
        self
    }

    /// Check the `/M` date string's shape (§7.9.4).
    ///
    /// # What is checked, and what deliberately is not
    ///
    /// The **prefix and the digits**: `D:` followed by at least a four-digit
    /// year, then optional pairs, then an optional offset (`Z`, `+`, `-`)
    /// which §7.9.4 spells with apostrophes. Every trailing part of a PDF
    /// date is optional — `D:2026` is a conforming date — so the check is a
    /// shape test, not a calendar test.
    ///
    /// It does **not** validate that the date exists. `D:20260231` is
    /// February 31st and is refused by no clause of §7.9.4; rejecting it here
    /// would be pdfcer inventing a conformance rule, and accepting a caller's
    /// nonsense date is their claim about their own document, not pdfcer's.
    ///
    /// # Errors
    ///
    /// [`MarkupDateError`] with the offending string, so the
    /// refusal names what was wrong rather than saying "invalid date".
    pub fn validate(&self) -> Result<(), MarkupDateError> {
        let Some(d) = self.modified.as_deref() else {
            return Ok(());
        };
        let bad = |why: &'static str| {
            Err(MarkupDateError {
                value: d.to_owned(),
                why,
            })
        };
        let Some(rest) = d.strip_prefix("D:") else {
            return bad("a PDF date string starts with `D:` (§7.9.4)");
        };
        // Year is the only mandatory component, and it is four digits.
        //
        // `.get(..4)` rather than `[..4]`: this string is operator input, and
        // a panicking slice on a short one would turn a malformed date into a
        // crash — which is the opposite of refusing by name.
        let Some(year) = rest.as_bytes().get(..4) else {
            return bad("the year must be four digits immediately after `D:`");
        };
        if !year.iter().all(u8::is_ascii_digit) {
            return bad("the year must be four digits immediately after `D:`");
        }
        // After the year, digits in pairs up to the seconds, then an
        // optional offset. Anything else is malformed.
        let Some(tail) = rest.get(4..) else {
            return bad("the year must be four digits immediately after `D:`");
        };
        let digits = tail
            .as_bytes()
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits % 2 != 0 || digits > 10 {
            return bad(
                "after the year, the month/day/hour/minute/second components come in \
                 two-digit pairs (§7.9.4)",
            );
        }
        // Same reasoning as the year slice above: never index operator input
        // with a range the input might not have. `digits` is derived from
        // `tail` so this cannot fail today, and that is exactly the kind of
        // "cannot fail today" that a later edit turns into a panic.
        let offset = tail.get(digits..).unwrap_or("");
        if !offset.is_empty()
            && !(offset == "Z"
                || offset.starts_with('Z')
                || offset.starts_with('+')
                || offset.starts_with('-'))
        {
            return bad("the UT offset must begin with `Z`, `+` or `-` (§7.9.4)");
        }
        Ok(())
    }
}
