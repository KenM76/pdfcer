//! Rich text (`/RC`), reply types and appearance rotation.

use super::*;

/// Decompose a `[a b c d e f]` matrix into **degrees anticlockwise**, or
/// `None` when it is not a rotation with an optional uniform scale
/// (`Pass 155.2`).
///
/// # One function, two callers, on purpose
///
/// [`Annotation::appearance_rotation_degrees`] (the read side) and
/// `crate::edit::EditSession::set_annotation_rotation` (the write side)
/// must agree **exactly** about what the current angle is: the setter
/// computes its delta as `wanted − current`, and a shell seeds the field it
/// types into from the reader. If the two disagreed by so much as a
/// tolerance, an operator could open a properties panel showing `30°`, press
/// Enter without editing, and watch the object move.
///
/// That is the `R243` shape — two call sites that must agree about a value
/// neither can read back from the file — and `R243` says the agreement goes
/// in one function they both call rather than in a comment. This is that
/// function.
///
/// # The test
///
/// `[a b c d]` is `s·R(θ)` exactly when `a = d = s·cos θ`, `b = −c = s·sin θ`
/// and `s > 0`. Checked as: the two column norms agree (uniform scale),
/// `a = d` and `b = −c` (a rotation, not a mirror — a reflection has the
/// same column norms and the opposite determinant). Tolerances are relative
/// to the scale so they hold for a 0.01× appearance as well as a 100× one.
///
/// A shear, a non-uniform scale and a mirror all return `None` rather than
/// the nearest angle: an appearance that is skewed still *looks* turned, so
/// a confident wrong number here would be seeded into a field the operator
/// is about to commit.
///
/// # SIGNED, and pdfcer's OTHER rotation reader is NOT — read this
///
/// This returns **`(−180, 180]`**. `crate::edit::WidgetRotation` reports
/// `/MK /R` reduced into **`[0, 360)`**. Two rotation readers, one crate,
/// **different conventions**, and a consumer who learns one and generalises
/// to the other is wrong about every clockwise angle.
///
/// That is not hypothetical. `pdfcer-gui` consumed this function within an
/// hour of it shipping (2026-09-07) and its adapter's doc comment — carried
/// over from a local implementation that *had* normalised — still claimed
/// `[0, 360)`. **Every clockwise rotation reported itself upright**, and
/// 3,860 of their in-process tests stayed green; only a driven UI test whose
/// drag happened to go clockwise caught it.
///
/// **The two ranges differ for a real reason, not by accident.** `/MK /R` is
/// a *stored declaration* constrained to multiples of 90, and reducing it
/// into `[0, 360)` is pdfcer normalising a value the file carries. This
/// function *decomposes a matrix* through `atan2`, whose natural range is
/// signed — and forcing it positive would make a 1° clockwise nudge read as
/// `359`, which is the wrong thing to show in a properties field and the
/// wrong thing to subtract in `crate::edit::EditSession::set_annotation_rotation`.
///
/// **A caller wanting `[0, 360)` writes `θ.rem_euclid(360.0)`** — one
/// expression, at the boundary where the convention actually changes. pdfcer
/// deliberately does **not** ship a second accessor for it: two functions
/// answering "what angle is this" is the `R243` shape, and the one that got
/// called less would be the one that drifted.
///
/// # Returns
///
/// `Some(θ)` in `(−180, 180]`, `0.0` for the identity; `None` for a
/// non-finite, degenerate (`s ≈ 0`) or non-rotation matrix.
#[must_use]
pub fn rotation_degrees(matrix: [f64; 6]) -> Option<f64> {
    let [a, b, c, d, _, _] = matrix;
    if !(a.is_finite() && b.is_finite() && c.is_finite() && d.is_finite()) {
        return None;
    }
    let s = a.hypot(b);
    let tol = 1e-9 * s.max(1.0);
    if s <= f64::EPSILON || (c.hypot(d) - s).abs() > tol {
        return None;
    }
    if (a - d).abs() > tol || (b + c).abs() > tol {
        return None;
    }
    Some(b.atan2(a).to_degrees())
}

/// An annotation's `/RC` rich text (ISO 32000-1 §12.7.3.4, Table 170), in
/// whichever of its two permitted forms the file uses.
///
/// §12.7.3.4 lets rich text be a text string **or** a text stream (§7.9.3).
/// The read model decodes the string form directly; the stream form is
/// reported by id because decoding a stream needs the document's bytes,
/// which [`page_annotations`] does not take. [`rich_text_in`] resolves
/// either form to text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RichText {
    /// Given as a text string, decoded per §7.9.2 (PDFDocEncoding, or
    /// UTF-16BE / UTF-8 with a byte-order mark).
    Inline(String),
    /// Given as a text stream: the stream object's id.
    Stream(ObjId),
}

/// The text of an annotation's `/RC` rich text, whichever form it takes.
///
/// A [`RichText::Inline`] value is returned as is. A [`RichText::Stream`] is
/// decoded through its filters and then as a text string (§7.9.3: a text
/// stream's bytes use the text-string encodings). `None` when the id does
/// not name a stream or its bytes cannot be sliced from `source`; a filter
/// that fails to decode yields the raw bytes, matching how appearance
/// streams are read elsewhere in this module.
///
/// ```no_run
/// use pdfcer_annot::annot::{page_annotations, rich_text_in};
/// use pdfcer_model::document::Document;
/// use pdfcer_model::page_tree::pages;
/// use pdfcer_model::view::StreamSource;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let doc = Document::load(std::path::Path::new("input.pdf"))?;
/// for page in pages(&doc)? {
///     for annot in page_annotations(&doc, page.id) {
///         if let Some(rich) = &annot.rich_contents {
///             let xhtml = rich_text_in(&doc, StreamSource::Contiguous(doc.bytes()), rich);
///             println!("{xhtml:?}");
///         }
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn rich_text_in<G: ObjectGraph + ?Sized>(
    graph: &G,
    source: pdfcer_model::view::StreamSource<'_>,
    rich: &RichText,
) -> Option<String> {
    match rich {
        RichText::Inline(text) => Some(text.clone()),
        RichText::Stream(id) => {
            let Some(Object::Stream(stream)) = graph.value(*id) else {
                return None;
            };
            let raw = source.slice(stream.data_span)?;
            let decoded = pdfcer_model::filters::decode_stream(&stream.dict, raw)
                .unwrap_or_else(|_| raw.to_vec());
            Some(pdfcer_fonts::textstring::decode_text_string(&decoded).text)
        }
    }
}

/// `/RT` — the relationship [`Annotation::in_reply_to`] expresses
/// (ISO 32000-1 §12.5.6.2, Table 170, PDF 1.6).
///
/// Two values are defined by the standard; anything else is preserved
/// rather than coerced, because a name pdfcer does not recognise is a
/// document fact and flattening it to the default would make the model
/// claim the file said something it did not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyType {
    /// `/R` — a threaded **reply**. Table 170's default value.
    Reply,
    /// `/Group` — this annotation is a **subordinate** of the primary named
    /// by `/IRT`, and §12.5.6.2's group-attribute rule applies: its own
    /// `Contents` (or `RC`+`DS`), `M`, `C`, `T`, `Popup`, `CreationDate`,
    /// `Subj` and `Open` *"shall be ignored"* in favour of the primary's.
    Group,
    /// A `/RT` name that is neither `/R` nor `/Group`. Carried verbatim.
    Other(Vec<u8>),
}
