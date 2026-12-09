//! Replace a recognised block's whole text and re-wrap it: the verb behind
//! `EditSession::edit_block_text`
//! and its preview.
//!
//! The block is the one [`ReflowEngine`](super::ReflowEngine) numbers (the
//! cell-aware model under [`reflow_recognition_options`](super::reflow_recognition_options)).
//! Every character of the new text keeps the look (font, size, text state,
//! colours) of the old character it survives from, by a diff of the old and
//! new texts; an inserted character takes the look of the character before
//! it, or after it at the start. Each font's characters are encoded exactly
//! as an `edit_text` of that font's first run would encode them (code
//! allocation, subset extension, same-face sibling). When the looks cannot
//! all take the text, the whole text falls back to the first run's look and
//! the report says why. The text is measured with each look's widths and
//! packed with the shared greedy breaker
//! ([`pdfcer_fonts::linebreak::greedy_pack`]). The block's `BT … ET` region is
//! replaced by one new text object: one `Tm` per line (§9.4.2), one `Tj`/`TJ`
//! per line (§9.4.3), justify slack as negative `TJ` numbers after each word
//! gap, and the R88 restore before `ET`. A preview and a commit run the same
//! `plan_block_text`, so their breaks and origins are identical by
//! construction.

mod emit;
mod encode;
mod layout;
mod looks;

use crate::cause::UnsupportedCause;
use pdfcer_model::page_tree::{Page, Rect};
use pdfcer_model::view::DocumentView;

use layout::block_looks;
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
pub use layout::plan_block_text;

use super::edit::{EditError, EditOptions, TextEditPreview};
use super::reflow::{BlockAlignment, PageOverflow};
use super::reflow_apply::ReflowApplyError;

/// How `edit_block_text` lays the
/// new text out.
///
/// # Examples
///
/// ```
/// use pdfcer_text_edit::BlockEditOptions;
///
/// let opts = BlockEditOptions::new().with_wrap_width(240.0);
/// assert_eq!(opts.wrap_width, Some(240.0));
/// assert_eq!(BlockEditOptions::default().wrap_width, None);
/// ```
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct BlockEditOptions {
    /// Wrap width in points; `None` wraps at the block's current width (a
    /// table cell's inner width for a cell block).
    pub wrap_width: Option<f64>,
    /// The encoding options an `edit_text` of the first run would take:
    /// embedded glyphs, subset augmentation, same-face siblings.
    pub edit: EditOptions,
}

impl BlockEditOptions {
    /// Every default: the block's own width, default [`EditOptions`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Wrap at `width` points.
    #[must_use]
    pub const fn with_wrap_width(mut self, width: f64) -> Self {
        self.wrap_width = Some(width);
        self
    }

    /// Wrap at `width` when `Some`, else at the block's own width.
    #[must_use]
    pub const fn with_wrap_width_opt(mut self, width: Option<f64>) -> Self {
        self.wrap_width = width;
        self
    }

    /// Encode under `edit` (see [`EditOptions`]).
    #[must_use]
    pub const fn with_edit_options(mut self, edit: EditOptions) -> Self {
        self.edit = edit;
        self
    }
}

/// One laid-out line of the new text, in page user space (points, y up).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BlockEditLine {
    /// The line's characters, words joined by single spaces; empty for a
    /// blank paragraph.
    pub text: String,
    /// The x of the line's first glyph origin.
    pub origin_x: f64,
    /// The line's baseline y.
    pub baseline_y: f64,
    /// The line's natural width (before any justify slack), points.
    pub width: f64,
}

/// What an `edit_block_text` did and inferred. Every field is disclosure
/// (rule 4); [`Self::disclosures`] carries the operator-facing sentences.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BlockEditReport {
    /// The block replaced.
    pub block_index: usize,
    /// Lines the block had.
    pub lines_before: usize,
    /// Lines the new text occupies.
    pub lines_after: usize,
    /// The width the text was wrapped at, points.
    pub wrap_width: f64,
    /// The block's alignment (detected; the new lines use it).
    pub alignment: BlockAlignment,
    /// Distinct looks among the block's runs: font, size, fill, stroke and
    /// every text-state parameter except leading. `1` is a uniform block.
    /// Above `1` each surviving character keeps its own look, unless a
    /// disclosure says the text fell back to the first run's.
    pub looks: usize,
    /// New non-space characters with no counterpart in the old text, set in
    /// the look of the character before them (after, at the start). `0` when
    /// the text fell back to the first run's look.
    pub inherited_characters: usize,
    /// New block height minus old, points (positive = taller).
    pub height_delta: f64,
    /// How far the last new baseline falls below the block's original last
    /// baseline, points; `None` when the text fits the original height.
    pub overflow_pt: Option<f64>,
    /// The new block past the page cropbox, when it is. Content is written
    /// at its true position regardless.
    pub page_overflow: Option<PageOverflow>,
    /// `/BaseFont` of the font the first look's text is set in (subset tag
    /// included); [`BlockEditPreview::runs`] names every look's.
    pub base_font: String,
    /// `/BaseFont` of the first run's own font when a same-face sibling
    /// carries its text instead ([`EditOptions::with_sibling_fonts`]).
    pub font_substituted_from: Option<String>,
    /// Characters any of the block's fonts gained a glyph, code or
    /// `/ToUnicode` entry for.
    pub glyphs_added: Vec<char>,
    /// The `/MCID` of the sequence enclosing the block, if tagged.
    pub tagged_mcid: Option<i64>,
    /// Marked-content sequences (`BDC`/`BMC` … `EMC`) that sat between the
    /// block's text objects and were removed with them.
    pub marked_content_removed: usize,
    /// The content-stream object rewritten.
    pub content_object: u32,
    /// Extra `/Contents` streams folded into the first and emptied.
    pub extra_objects_emptied: u64,
    /// Every operator-facing disclosure, verbatim.
    pub disclosures: Vec<String>,
}

/// The layout an `edit_block_text` with the same arguments would commit.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BlockEditPreview {
    /// The new lines, top to bottom.
    pub lines: Vec<BlockEditLine>,
    /// The baseline-to-baseline distance used, points.
    pub leading: f64,
    /// The block's box before the edit.
    pub old_bbox: Rect,
    /// The box the new lines occupy: the wrap width wide, top-anchored.
    pub new_bbox: Rect,
    /// Every glyph, positioned, for drawing (`pdfcer_render::edit_preview`):
    /// one preview per look the new text uses, each with its font, colours,
    /// render mode and one matrix per code. A uniform block has one.
    pub runs: Vec<TextEditPreview>,
    /// What the commit would report (`content_object` and
    /// `extra_objects_emptied` as planned, before any decoupling).
    pub report: BlockEditReport,
}

/// Why a block's text could not be replaced. The session is unchanged.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BlockEditError {
    /// The block cannot be located, rewritten or re-wrapped: a bad page or
    /// block index, a rotated, shared or non-contiguous block, a form
    /// XObject, an encrypted document, …
    #[error(transparent)]
    Block(#[from] ReflowApplyError),
    /// The first run's font cannot take the new text (the per-look encoding
    /// having failed first, or the block having one look): every character
    /// it refuses is named, as `edit_text` names them.
    #[error(transparent)]
    Text(#[from] EditError),
    /// The new text has no non-whitespace character. Deleting a block is a
    /// different operation.
    #[error("the new block text is empty")]
    EmptyText,
}

impl BlockEditError {
    /// A block refusal by cause, without spelling out the wrapping.
    #[doc(hidden)] // workspace-internal: pdfcer-core's edit session, not API
    pub fn unsupported(cause: UnsupportedCause) -> Self {
        Self::Block(ReflowApplyError::Unsupported(cause))
    }
}

/// The block under a page point, and its text.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BlockHit {
    /// The index `edit_block_text` and `reflow_block` take.
    pub block_index: usize,
    /// The block's text spelled for `edit_block_text`: a line that wrapped
    /// joins the next with a space, a line ended by a typed break with `\n`
    /// ([`EditableTextModel::block_text_with_breaks`](super::EditableTextModel::block_text_with_breaks)).
    /// [`Self::line_ends`] carries the ends per line.
    pub text: String,
    /// How each of the block's lines ends, top to bottom
    /// ([`EditableTextModel::line_ends`](super::EditableTextModel::line_ends)).
    pub line_ends: Vec<super::LineEnd>,
    /// Whether [`Self::line_ends`] were read from the marks `edit_block_text`
    /// writes (exact) or inferred from the layout, which a shell discloses
    /// as inferred.
    pub line_end_source: super::LineEndSource,
    /// The marked break count at each line end but the last; `None` when
    /// inferred ([`EditableTextModel::line_gaps`](super::EditableTextModel::line_gaps)).
    /// A count above 1 is a break followed by blank lines.
    pub line_gaps: Option<Vec<usize>>,
    /// The block's box.
    pub bbox: Rect,
    /// [`BlockEditReport::looks`] for this block; `None` when
    /// `edit_block_text` would refuse the block (its runs cannot be located).
    pub looks: Option<usize>,
}

impl BlockHit {
    /// The hit for block `block_index` of `model`, read from `page`.
    /// Workspace-internal: `pdfcer-core`'s `block_at` builds these.
    #[doc(hidden)]
    #[must_use]
    pub fn new(
        view: &DocumentView<'_>,
        page: &Page,
        model: &super::EditableTextModel<'_>,
        block_index: usize,
        block: &super::Block,
    ) -> Self {
        Self {
            block_index,
            text: model.block_text_with_breaks(block),
            line_ends: model.line_ends(block),
            line_end_source: model.line_end_source(block),
            line_gaps: model.line_gaps(block),
            bbox: block.bbox,
            looks: block_looks(view, page, model, block),
        }
    }
}
