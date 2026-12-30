//! Reader policy enums for spec ambiguities in annotation appearance,
//! `/QuadPoints` order, rich-text style precedence and the derived FreeText
//! `/C`. Persisted and parsed by `pdfcer-settings`, which re-exports them;
//! `pdfcer-forms` re-exports the last two at their old paths.

/// What to paint for an annotation whose `/AP` `/N` is a subdictionary of
/// two or more entries and which carries **no `/AS`**
/// (spec ambiguity `AS-A1`).
///
/// # The gap being filled
///
/// Table 164 makes `/AS` *required* in exactly that configuration, so such
/// a file is **malformed**. §12.5.5 NOTE 3 covers only the neighbouring
/// case — `/AS` present but naming an absent state — and states no
/// recovery for `/AS` being absent altogether.
///
/// A single-entry subdictionary is **not** covered by this setting and
/// never was: with one entry there are no alternatives to choose between,
/// so painting it is not a guess. The forbidden case is specifically the
/// multi-entry one.
///
/// # Default: [`Self::PaintNothing`] — **EVIDENCE TIER (d)**
///
/// Tier (d) — **a guess**, and deliberately the conservative one. The spec
/// RAG's row is explicit that the other two options are *empirical*
/// guesses belonging to `C:\personal_rag\pdf\`: *"do NOT silently pick
/// first/`Off`/`On`."* Offering them as opt-ins is legitimate; making one
/// the installed default would be exactly the "sneaky" failure rule 4
/// forbids, because the operator would see a plausible appearance with no
/// indication that pdfcer chose it.
///
/// Whatever is chosen, the case stays **counted** — pdfcer never repairs
/// the file by writing an `/AS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum MissingAppearanceState {
    /// Paint nothing, and count the annotation as state-unresolved.
    ///
    /// **The shipped default.**
    #[default]
    PaintNothing,
    /// Paint the subdictionary's first entry in key order.
    ///
    /// "First" is the dictionary's own iteration order, which pdfcer
    /// preserves from the file, so this is *the producer's* first entry
    /// and not an alphabetical invention.
    FirstEntry,
    /// Paint the `/Off` entry if there is one, otherwise nothing.
    ///
    /// The checkbox-shaped guess: for a widget the unchecked state is the
    /// one that misleads least if it is wrong.
    OffElseNothing,
}

/// Which corner order pdfcer writes into `/QuadPoints` (§12.5.6.10) —
/// ambiguity **`QP-A1`**.
///
/// # The ambiguity
///
/// §12.5.6.10 states a corner order, and **essentially no producer follows
/// it.** Acrobat, PDFBox and pdf.js all emit `Z` / reading order — upper-left,
/// upper-right, lower-left, lower-right — while the clause describes a
/// counterclockwise walk, which swaps the last two corners.
///
/// The ambiguity register calls this the **worst case in its table**, and
/// the reason is worth keeping: it is a deliberate divergence from a
/// `shall`-adjacent normative statement, and it is **invisible at runtime**.
/// pdfcer bakes a full `/AP` (R44), so its own rendering never consults
/// `/QuadPoints` — the order matters only to a *third-party* consumer that
/// re-derives geometry from it, and a wrong order there produces a bow-tie
/// rather than a rectangle.
///
/// # Why this is a setting rather than a fixed choice
///
/// The two readings serve genuinely different operators. Someone marking up
/// a document for colleagues wants it to look right in **Acrobat**; someone
/// producing a file for conformance checking wants it to match **the clause**.
/// Neither is wrong, and the standard does not adjudicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum QuadPointOrder {
    /// `UL, UR, LL, LR` — what Acrobat, PDFBox and pdf.js emit and expect.
    ///
    /// **The shipped default**, chosen for interoperability: a markup
    /// annotation is read by whatever the recipient already has, and that is
    /// overwhelmingly one of these three. A file that is spec-literal and
    /// draws a bow-tie in the reader the recipient actually opened has
    /// helped nobody.
    #[default]
    ReadingOrder,
    /// `UL, UR, LR, LL` — the counterclockwise walk §12.5.6.10 describes.
    ///
    /// For output destined for a conformance checker or a consumer that
    /// implements the clause literally. Expect Acrobat to render markup
    /// geometry re-derived from these quads incorrectly.
    Counterclockwise,
}

impl MissingAppearanceState {
    /// The settings-file token for this policy.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    #[must_use]
    pub const fn settings_token(self) -> &'static str {
        match self {
            Self::PaintNothing => "paint_nothing",
            Self::FirstEntry => "first_entry",
            Self::OffElseNothing => "off_else_nothing",
        }
    }
}

impl QuadPointOrder {
    /// The settings-file token for this policy.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    #[must_use]
    pub const fn settings_token(self) -> &'static str {
        match self {
            Self::ReadingOrder => "reading_order",
            Self::Counterclockwise => "counterclockwise",
        }
    }
}

/// Which of `/DS` and `/DA` supplies the font, size or colour of a
/// rich-text run that does not set it itself, when both could (RT-A6:
/// ISO 32000-1 states no rule). Weight, slant, decoration and alignment
/// have no `/DA` form and always come from `/DS`.
///
/// Settings key `rich_style_precedence`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum RichStylePrecedence {
    /// `/DS` first; `/DA` fills only what `/DS` leaves unset.
    #[default]
    RichStyleFirst,
    /// `/DA` first; `/DS` fills only what `/DA` leaves unset. A `/DA` size
    /// of 0 (auto-size) counts as unset.
    DefaultAppearanceFirst,
}

impl RichStylePrecedence {
    /// The settings-file token for this policy.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    #[must_use]
    pub const fn settings_token(self) -> &'static str {
        match self {
            Self::DefaultAppearanceFirst => "default_appearance_first",
            Self::RichStyleFirst => "rich_style_first",
        }
    }
}

/// Which colour a `/FreeText`'s `/C` is when its look is derived and it has
/// no `/IC` (ISO 32000 defines no FreeText fill key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum FreeTextC {
    /// `/C` fills the box, as Acrobat reads it. The default.
    #[default]
    Fill,
    /// `/C` strokes the border, as pdfcer's own FreeText writes it.
    Border,
}

impl FreeTextC {
    /// The settings-file token for this policy.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    #[must_use]
    pub const fn settings_token(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Border => "border",
        }
    }
}

/// Whether an annotation's `/CA` is applied over its own appearance stream.
///
/// ISO 32000-1 §12.5.6.2 Table 170, `CA`: "The specified value shall not
/// used if the annotation has an appearance stream (see 12.5.5, "Appearance
/// Streams"); in that case, the appearance stream shall specify any
/// transparency." ISO 32000-2 §12.5.2 (as corrected by errata) agrees:
/// "When rendering the appearance dictionary, a PDF reader shall ignore the
/// values of the C, IC, Border, BS, BE, CA, ca, H, DA, Q, DS, LE, LL, LLE,
/// MK, and Sy keys." ISO 32000-2 §12.5.5 nonetheless composites the
/// appearance "using the values of the BM, ca and CA entries in the
/// annotation dictionary", and readers differ, so both readings are offered.
///
/// An annotation with no appearance stream, whose look pdfcer draws itself,
/// is painted at its `/CA` under either variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum AnnotationOpacity {
    /// The appearance stream alone specifies transparency; `/CA` is not
    /// applied over it (Table 170, §12.5.2). The default.
    #[default]
    AppearanceStreamOnly,
    /// `/CA` is also applied to the appearance stream, composited as one
    /// object (the ISO 32000-2 §12.5.5 reading). A stream that already
    /// carries the same opacity comes out fainter by that factor again.
    OverAppearanceStream,
}

impl AnnotationOpacity {
    /// The opacity to composite an existing appearance stream at, given the
    /// annotation's `/CA` (`None` when absent). `1.0` means "paint the
    /// stream as it is".
    #[must_use]
    pub fn over_appearance_stream(self, ca: Option<f64>) -> f64 {
        match self {
            Self::AppearanceStreamOnly => 1.0,
            Self::OverAppearanceStream => ca.unwrap_or(1.0),
        }
    }
}
