//! The per-call options of the markup authoring verbs.

use pdfcer_annot::markup_note::MarkupNote;
use pdfcer_annot::style::BorderDash;

/// The slice of `pdfcer_core::edit::MarkupOptions` the authoring verbs read,
/// borrowed from it.
///
/// `opacity` is written as `/CA` on the annotation dictionary only, never into
/// the appearance stream, and `None` omits the key. `note` is written as
/// `/Contents`, `/T` and `/M`, `/M` verbatim: pdfcer reads no clock. `dash`
/// and `highlighter` shape the generated appearance.
#[derive(Debug, Clone, Copy, Default)]
pub struct MarkupAuthorOptions<'a> {
    /// Whole-annotation opacity (`/CA`), `None` to omit the key.
    pub opacity: Option<f64>,
    /// The note to write, if any; already validated by the caller.
    pub note: Option<&'a MarkupNote>,
    /// The border dash for the drawn shape or a `/FreeText` frame.
    pub dash: Option<&'a BorderDash>,
    /// Whether a text-markup highlight is drawn as a highlighter pen.
    pub highlighter: bool,
}
