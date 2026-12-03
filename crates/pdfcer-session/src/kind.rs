//! The labels the command log records: [`CommandKind`] and the small enums
//! its variants carry. Pure data, no behaviour beyond naming; `pdfcer-core`
//! re-exports each from its historical path.

mod command;

pub use command::CommandKind;

/// The standard document-information-dictionary text fields an operator
/// may edit (§14.3.3, Table 317). Any other key goes through
/// `EditSession::set_info_entry`.
///
/// A closed enum rather than an arbitrary key, for two reasons. The
/// first is ordinary API hygiene: a typo'd key would silently create a
/// dead entry. The second is R41 — `/Producer` is deliberately **absent
/// from this list**, because pdfcer's producer identity is governed by
/// `ProducerPolicy` and is the one
/// field whose no-fingerprint rule must not be reachable through a
/// general-purpose metadata editor.
///
/// `/CreationDate` and `/ModDate` are absent for a different reason:
/// they are §7.9.4 date strings, which need their own encoder and their
/// own "does pdfcer set `/ModDate` automatically?" policy question (it
/// should not, silently — that is a fingerprint). Both belong to a later
/// Pass with the Acrobat-parity scoping the metadata bucket will get.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum InfoField {
    /// `/Title` — the document's title.
    Title,
    /// `/Author` — the name of the person who created the document.
    Author,
    /// `/Subject` — the subject of the document.
    Subject,
    /// `/Keywords` — keywords associated with the document.
    Keywords,
    /// `/Creator` — the program that created the original document, as
    /// distinct from `/Producer`, the one that converted it to PDF.
    Creator,
}

impl InfoField {
    /// The dictionary key this field is stored under.
    #[must_use]
    pub const fn key(self) -> &'static [u8] {
        match self {
            Self::Title => b"Title",
            Self::Author => b"Author",
            Self::Subject => b"Subject",
            Self::Keywords => b"Keywords",
            Self::Creator => b"Creator",
        }
    }

    /// [`key`](Self::key) as text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Author => "Author",
            Self::Subject => "Subject",
            Self::Keywords => "Keywords",
            Self::Creator => "Creator",
        }
    }

    /// Every editable field, in the order a properties panel should show
    /// them. Provided so a front end enumerates the real list instead of
    /// hard-coding one that drifts when a field is added.
    ///
    /// Returns a **slice**, not `[Self; 4]` (`Pass 301.1`), and the doc
    /// sentence above is why it had to change: this accessor's whole purpose
    /// is that a front end not hard-code a list that drifts — and
    /// `-> [Self; 4]` put the cardinality **into the signature**, so the
    /// front end hard-coded it anyway, in a type, where it is harder to see.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Title,
            Self::Author,
            Self::Subject,
            Self::Keywords,
            Self::Creator,
        ]
    }
}

/// Which geometric-markup subtype `EditSession::add_markup` authored,
/// for a [`CommandKind::AddAnnotation`] undo label. A projection of
/// `crate::annot_author::MarkupSpec`'s variant, kept `Copy` so it fits
/// the `Copy` [`CommandKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnnotKind {
    /// `/Square`.
    Square,
    /// `/Circle`.
    Circle,
    /// `/Line`.
    Line,
    /// `/Ink`.
    Ink,
    /// `/Polygon`.
    Polygon,
    /// `/PolyLine`.
    PolyLine,
    /// `/Highlight`.
    Highlight,
    /// `/Underline`.
    Underline,
    /// `/StrikeOut`.
    StrikeOut,
    /// `/Squiggly`.
    Squiggly,
    /// `/FreeText` (Pass 6.2).
    FreeText,
    /// `/Text` (sticky note, Pass 6.2).
    Text,
    /// `/Stamp` (Pass 6.2).
    Stamp,
    /// `/Redact` — a redaction mark (Pass 8, §12.5.6.23). The
    /// non-destructive MARK phase; removal is
    /// `crate::redact::apply_redactions`.
    Redact,
    /// `/FileAttachment` (Pass 261.0, §12.5.6.15).
    FileAttachment,
    /// `/Caret` (Pass 261.1, §12.5.6.11).
    Caret,
    /// A `/Caret` plus its grouped `/StrikeOut` — one Replace Text edit.
    ReplaceText,
    /// `/Sound` (Pass 261.2, §12.5.6.16).
    Sound,
    /// `/Screen` with its rendition chain (Pass 261.3, §12.5.6.18).
    Screen,
    /// `/3D` with its 3D stream (§13.6.2).
    ThreeD,
    /// `/Link` (§12.5.6.5).
    Link,
}

/// Which of the three vertex edits an undo entry performed (`Pass 107.0`) —
/// `VertexEdit` with the payload removed.
///
/// Exists because [`CommandKind`] is `Eq` and `VertexEdit` carries `f64`
/// displacements, so the full value cannot ride in the command log. See
/// [`CommandKind::EditDimensionVertex`] for why the narrower type is also the
/// more honest one for that use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexEditKind {
    /// A vertex was moved. The only one of the three that can change the
    /// measured value without changing the vertex count.
    Moved,
    /// A vertex was inserted.
    Inserted,
    /// A vertex was removed.
    Removed,
}

impl VertexEditKind {
    /// The operation as the lowercase verb a message or a CLI token uses
    /// — `"move"`, `"insert"`, `"remove"`. Stable; the CLI prints it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Moved => "move",      // ui-text-exempt: stable output token
            Self::Inserted => "insert", // ui-text-exempt: stable output token
            Self::Removed => "remove",  // ui-text-exempt: stable output token
        }
    }
}

/// Which of the six `InkEdit` operations an undo entry performed
/// (`Pass 278.0`) — `InkEdit` with the payload removed.
///
/// Exists for the reason [`VertexEditKind`] does: [`CommandKind`] is `Eq`,
/// and `InkEdit` carries `f64` displacements and an owned point list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum InkEditKind {
    /// One point of one stroke was moved.
    PointMoved,
    /// A point was inserted into a stroke.
    PointInserted,
    /// A point was removed from a stroke.
    PointRemoved,
    /// A stroke's whole point list was replaced.
    StrokeReplaced,
    /// A whole stroke was translated.
    StrokeMoved,
    /// A whole stroke was removed from the `/InkList`.
    StrokeRemoved,
}

impl InkEditKind {
    /// The operation as the stable lowercase token a message or a CLI prints.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PointMoved => "move-point", // ui-text-exempt: stable output token
            Self::PointInserted => "insert-point", // ui-text-exempt: stable output token
            Self::PointRemoved => "remove-point", // ui-text-exempt: stable output token
            Self::StrokeReplaced => "replace-stroke", // ui-text-exempt: stable output token
            Self::StrokeMoved => "move-stroke", // ui-text-exempt: stable output token
            Self::StrokeRemoved => "remove-stroke", // ui-text-exempt: stable output token
        }
    }

    /// Whether this edit changes the number of strokes in the `/InkList`.
    #[must_use]
    pub const fn changes_stroke_count(self) -> bool {
        matches!(self, Self::StrokeRemoved)
    }
}

/// One end of a linear ce dimension: [`Self::A`] is the end whose extension
/// line reaches back to the first picked point `a`, [`Self::B`] the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DimensionEnd {
    /// The end at the first picked point.
    A,
    /// The end at the second picked point.
    B,
}

impl DimensionEnd {
    /// The index of this end in `DimensionKind::Linear`'s `extension_gap`
    /// and in `DimensionKind::extension_segments`'s result.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::A => 0,
            Self::B => 1,
        }
    }
}

/// Which `/AA` trigger a script hangs off (§12.6.3).
///
/// Carried alongside the classification because the *same* helper text means
/// different things on different triggers, and the difference decides
/// whether a value may be written at all. The pairing is checked rather than
/// assumed: a format helper found on the calculate trigger is a
/// contradiction, and pdfcer treats a contradiction as a reason not to act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trigger {
    /// `/C` — calculate. The only trigger whose helper may change `/V`.
    Calculate,
    /// `/F` — format. Display only, never `/V`.
    Format,
    /// `/V` — validate. Advisory in pdfcer; never enforced by execution.
    Validate,
    /// `/K` — keystroke. Advisory; pdfcer's fills are operator-reviewed.
    Keystroke,
}

impl Trigger {
    /// The `/AA` dictionary key this trigger is stored under.
    #[must_use]
    pub const fn key(self) -> &'static [u8] {
        match self {
            Self::Calculate => b"C",
            Self::Format => b"F",
            Self::Validate => b"V",
            Self::Keystroke => b"K",
        }
    }

    /// A stable, locale-invariant token for CLI output and disclosure lines.
    #[must_use]
    pub const fn token(self) -> &'static str {
        match self {
            Self::Calculate => "calculate",
            Self::Format => "format",
            Self::Validate => "validate",
            Self::Keystroke => "keystroke",
        }
    }
}
