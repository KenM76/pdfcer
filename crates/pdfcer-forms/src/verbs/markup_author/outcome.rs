//! What the markup authoring verbs report: the note change, the text
//! annotation, and the reply.

use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree;

use crate::annot_author::StampLabelFit;

/// What a `EditSession::set_markup_note` or
/// `EditSession::clear_markup_note` call did
/// (`Pass 154.0`).
///
/// # Why the REPLACED text is measured rather than merely overwritten
///
/// A note is **content the operator usually cannot recover from the canvas**.
/// A shape still shows its geometry after a restyle, so `set_markup_style`
/// can be undone by eye; a comment that has been overwritten leaves no trace
/// on the page at all. Rule 4's disclosure obligation therefore bites here in
/// a way it does not there.
///
/// **`/FreeText` IS THE EXCEPTION, and the word "usually" is carrying it
/// (`Pass 258.1`).** For that one subtype the note IS on the canvas — it is
/// the string the appearance is baked from — and this sentence read as flatly
/// backwards there for as long as the appearance went stale. It no longer
/// does: the note now re-bakes `/AP`, and [`Self::appearance_rebaked`] says
/// whether it did.
///
/// `pdfcer-gui` asked for exactly this and framed it well: *"if a rule-4
/// disclosure is owed anywhere here, it is on the case where the annotation
/// HAD a note and it was replaced."* [`Self::replaced`] is that case, and it
/// carries the previous text rather than a count, so a shell can offer it
/// back rather than only mention its size.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MarkupNoteChange {
    /// The annotation that was edited.
    pub annot_id: ObjId,
    /// `/Subtype`, for the operator's message.
    pub subtype: String,
    /// The note text this call REPLACED, if the annotation already had one.
    ///
    /// `None` means the annotation had no `/Contents` and this call added the
    /// first note. `Some` is the disclosure case: those words are gone from
    /// the document and nothing on the page shows that they were ever there.
    pub replaced: Option<String>,
    /// The author (`/T`) this call replaced, if any — same reasoning.
    pub replaced_author: Option<String>,
    /// Which keys the call wrote, in the order written: `Contents`, `T`, `M`.
    ///
    /// Shorter than you might expect on purpose: `MarkupNote::author` and
    /// `MarkupNote::modified` are optional, and a call that omits them
    /// leaves any existing `/T` and `/M` **untouched** rather than clearing
    /// them. This names what actually moved.
    pub keys_written: Vec<String>,
    /// Whether the annotation's `/AP` `/N` was **re-baked** from the new
    /// words, so the page paints what `/Contents` now says.
    ///
    /// # True for exactly one subtype, and false is not a failure
    ///
    /// A `/FreeText`'s `/Contents` *is* the input its appearance is drawn
    /// from, so an edit that did not reach the appearance would leave the
    /// page painting the old text — the defect `Pass 258.1` closed. For a
    /// sticky note and a stamp the note is **not** painted (a popup shows
    /// one; the other is a comment about the stamp), so there is nothing
    /// stale and `false` here is the correct, complete outcome.
    ///
    /// It is also `false` when the `/FreeText`'s existing appearance is one
    /// pdfcer would **not** have drawn — a hand-authored or Acrobat-authored
    /// stream with a shadow, a gradient or an image in it. Such an
    /// appearance is deliberately left alone rather than replaced by
    /// pdfcer's plainer rendering of the same words, and this field is how a
    /// shell knows to say so: the note changed, the picture did not.
    ///
    /// Rule 4 — the operator is told off-canvas which half moved, rather
    /// than discovering it by reading the page.
    pub appearance_rebaked: bool,
    /// The **rich-text** keys this edit had to drop: `RC`, and on a
    /// `/FreeText` also `DS` (`Pass 273.0`). Empty is the ordinary case.
    ///
    /// # Why dropping them is better than keeping them
    ///
    /// PDF stores a comment twice over. `/Contents` is the plain string;
    /// **`/RC` is a rich-text version of the same comment** (§12.7.3.4, the
    /// same grammar as a form field's `/RV`), and §12.5.6.2 pairs them
    /// explicitly in its group-attribute list — *"`Contents` **or** (`RC` and
    /// `DS`)"*.
    ///
    /// pdfcer writes `/Contents` and cannot author rich text. So before this
    /// Pass, editing a note left the two **disagreeing**: `/Contents` held the
    /// new words and `/RC` still held the old ones.
    ///
    /// That is worse than losing content — it is **wrong** content, stated
    /// confidently, and which one an operator sees depends on their reader:
    ///
    /// - On any markup annotation, Table 170 says `/RC` is the text *"displayed
    ///   in the pop-up window when the annotation is opened"* — so the pop-up
    ///   showed the old comment.
    /// - On a `/FreeText`, Table 174 says `/RC` is *"used to generate the
    ///   appearance"* — so **the page itself** could show the old words.
    ///
    /// Measured on both subtypes before the fix: `/Contents` updated, `/RC`
    /// stale, and the report said nothing.
    ///
    /// # Why removed rather than regenerated
    ///
    /// Synthesising `/RC` from the plain text would invent formatting the
    /// operator never chose. An absent key is the unambiguous way to say
    /// *"this annotation has no rich version"*, and §12.7.3.4 gives no
    /// meaning to an empty one — the same reasoning the forms side already
    /// uses when a plain `/V` replaces a rich `/RV`.
    ///
    /// `/DS` goes with `/RC` **only on `/FreeText`**, because §12.7.3.4
    /// NOTE 1 is explicit that other markup subtypes *"do not use a default
    /// style string"* — Table 170 has no `/DS` row at all. Writing or
    /// removing one elsewhere would assert a key the standard does not define
    /// for that subtype.
    pub rich_text_dropped: Vec<String>,
}

/// What `EditSession::add_text_annotation_reporting` authored, and what it
/// DECIDED (`Pass 291.0`).
///
/// Every field but [`Self::annot_id`] is a disclosure: something the
/// appearance generator worked out that the caller did not state. A shell
/// that shows none of them is not wrong about the annotation — it is silent
/// about the parts of it nobody asked for, which is what project rule 4 is
/// about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextAnnotOutcome {
    /// The new annotation object (the note itself, never its `/Popup`).
    pub annot_id: ObjId,
    /// The `/Rect` actually written — which is **not** always the rectangle
    /// the caller passed: [`crate::annot_author::StampFit::GrowToText`]
    /// widens it to hold the label.
    pub rect: page_tree::Rect,
    /// What the stamp fit policy did to the label, for a `/Stamp`; `None`
    /// for every other subtype.
    ///
    /// Read [`StampLabelFit::is_inference`] rather
    /// than the presence of the option: a `Some(AsRequested { .. })` means
    /// the label fitted at the size that was asked for, and disclosing THAT
    /// would be reporting the operator's own instruction back at them.
    pub stamp_label_fit: Option<StampLabelFit>,
    /// `Some(size)` when variable-text auto-size (VT1) chose the size — a
    /// `/FreeText` whose `/DA` asked for `0 Tf`.
    ///
    /// ⚠ Always `None` for a `/Stamp`, and that is not a bug to fix here: a
    /// stamp's fitted size is written as an explicit size, so the auto-size
    /// machinery never engages. `stamp_label_fit` is the stamp's answer.
    pub applied_autosize: Option<f64>,
    /// How many characters had no `WinAnsi` code and were substituted with
    /// `?` — the named Base-14-Latin limit, disclosed rather than silently
    /// mangling the label.
    pub unencodable_chars: usize,
}

/// What `EditSession::add_reply` authored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyAdded {
    /// The reply annotation.
    pub reply_id: ObjId,
    /// The annotation it replies to — its `/IRT`.
    pub parent_id: ObjId,
    /// The page it was placed on, 0-based.
    pub page_index: usize,
    /// Whether the PARENT already had a `/Popup` before this call.
    ///
    /// # Asked for by name, and the reason is worth keeping
    ///
    /// §12.5.6.14 makes a pop-up structural, and `pdfcer-gui` now **draws**
    /// them. Their words: *"a reply that quietly acquired a second window at
    /// a second location is something we would rather be told about than
    /// discover on a screenshot."* This pair of booleans is that telling.
    pub parent_had_popup: bool,
    /// Whether the REPLY was given a `/Popup` of its own.
    pub reply_has_popup: bool,
}
