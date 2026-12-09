//! What the page edits report: page-size, crop and delete outcomes.

use pdfcer_model::page_tree::Rect;
use pdfcer_session::signature_status::SignatureImpact;

use crate::references::DanglingReport;
use crate::separation::SeparationImpact;

/// How a page's own `/MediaBox` entry ended up expressed in the file
/// after `PageOpsMut::set_media_box`.
///
/// Structured rather than a message, per decision 002 R4: a front end
/// maps this to its own text. It is worth surfacing at all because the
/// three cases have visibly different consequences for a later edit —
/// only [`Self::ExplicitWritten`] leaves the page's size independent of
/// its ancestors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MediaBoxEntry {
    /// The page keeps the **base file's own** `/MediaBox` bytes, because
    /// they already denote the requested rectangle. Nothing was written;
    /// a save is byte-identical for this object.
    ///
    /// This is the branch that makes resize-and-resize-back a no-op, and
    /// the branch that preserves a legal-but-unusual spelling (reversed
    /// corners, §7.9.5) instead of normalizing it.
    BaseSpellingKept,
    /// The page's own `/MediaBox` entry was **removed**, because an
    /// ancestor `Pages` node already supplies exactly the requested
    /// rectangle (§7.7.3.4). The page now inherits its size.
    ///
    /// A front end that offers "make this page independent of the
    /// document default" is looking at this case.
    InheritedSoOwnEntryRemoved,
    /// An explicit `/MediaBox [llx lly urx ury]` was written **on the
    /// page object**, overriding whatever it inherited. Siblings are
    /// untouched.
    ExplicitWritten,
}

/// Annex C.2's recommended page-size range, when a rectangle falls
/// outside it.
///
/// ISO 32000-1 Annex C.2 says the minimum page size **"should"** be
/// 3 × 3 default user space units and the maximum **"should"** be
/// 14 400 × 14 400. `should`, in both directions, under a governing
/// sentence that is itself `should` — there is no `shall` anywhere in
/// ISO 32000 constraining page dimensions. So pdfcer **writes the size and
/// discloses the advisory** rather than refusing. (At the default 1/72
/// inch unit that is roughly 0.04″ to 200″; PDF 1.6's per-page
/// `/UserUnit` can rescale the physical result, which is why the advisory
/// is stated in units and not in inches.)
///
/// ⚠️ **ISO 32000-2 deleted this range outright** — `3 by 3`,
/// `200 by 200` and `14 400` all score zero across its 1023 pages, and
/// its Annex C is informative *"Advice on maximising portability"*. So
/// under PDF 2.0 this check has **no normative basis at all**. It is kept
/// because the ecosystem was built against the 1.7 numbers and a reader
/// that chokes on a 40 000-unit page is a real thing an operator would
/// rather hear about first — but it is **advice**, and a front end should
/// word it as advice, never as "this file is invalid".
///
/// Both flags can be set at once by a long thin sheet — e.g. 2 × 20 000
/// — which is why this is a pair of facts rather than one enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSizeAdvisory {
    /// Width or height is below Annex C.2's recommended 3-unit minimum.
    pub below_minimum: bool,
    /// Width or height is above Annex C.2's recommended 14 400-unit
    /// maximum.
    pub above_maximum: bool,
}

impl PageSizeAdvisory {
    /// Annex C.2's recommended minimum page dimension, in default user
    /// space units.
    pub const RECOMMENDED_MIN: f64 = 3.0;
    /// Annex C.2's recommended maximum page dimension, in default user
    /// space units.
    pub const RECOMMENDED_MAX: f64 = 14_400.0;

    /// The advisory for `rect`, or `None` when it is inside the
    /// recommended range and there is nothing to say.
    ///
    /// Returning `Option` rather than an always-present pair of `false`s
    /// keeps "nothing to disclose" from having to be spelled out by every
    /// caller — a report field that is always populated stops being read.
    #[must_use]
    pub fn for_rect(rect: Rect) -> Option<Self> {
        let (w, h) = (rect.width(), rect.height());
        let advisory = Self {
            below_minimum: w < Self::RECOMMENDED_MIN || h < Self::RECOMMENDED_MIN,
            above_maximum: w > Self::RECOMMENDED_MAX || h > Self::RECOMMENDED_MAX,
        };
        (advisory.below_minimum || advisory.above_maximum).then_some(advisory)
    }
}

/// How `PageOpsMut::set_crop_boxes` changes each page's `/CropBox`
/// (ISO 32000-2 §14.11.2, Table 30).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum CropBoxEdit {
    /// Show exactly this rectangle, in default user space. Corners are
    /// normalized (§7.9.5). A rectangle overhanging the media box is
    /// written as asked and reported: readers intersect it (§14.11.2.1).
    Set(Rect),
    /// Show the whole media box — the "reset crop" verb. The page's own
    /// entry is removed; if an ancestor `Pages` node supplies a crop box
    /// that would then show instead, the media box is written explicitly
    /// on the page. An ancestor is never edited: siblings share it.
    Reset,
}

/// How a page's own `/CropBox` entry ended up expressed after
/// `PageOpsMut::set_crop_boxes`. Mirrors [`MediaBoxEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CropBoxEntry {
    /// The base file's own `/CropBox` bytes already denote the result and
    /// were kept, spelling included.
    BaseSpellingKept,
    /// The own entry was removed because an ancestor supplies exactly the
    /// result (`/CropBox` is inheritable, §7.7.3.4).
    InheritedSoOwnEntryRemoved,
    /// An explicit `/CropBox` was written on the page object.
    ExplicitWritten,
    /// The page has no `/CropBox`, own or inherited, so it shows its media
    /// box (Table 30's default).
    Absent,
}

/// What `PageOpsMut::set_crop_boxes` did to one page. Returned for
/// every requested page, including those that needed no write.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct CropBoxChange {
    /// The 0-based page index.
    pub page_index: usize,
    /// The **effective** crop box before the call: the written (own or
    /// inherited) `/CropBox` ∩ the media box, or the media box.
    pub before: Rect,
    /// The effective crop box after the call — what every conforming
    /// reader now shows (§14.11.2.1).
    pub after: Rect,
    /// How the page's own entry ended up expressed.
    pub entry: CropBoxEntry,
    /// The requested rectangle overhangs the media box, so
    /// [`Self::after`] is its intersection with the sheet. Written as
    /// asked (the spec does not make this invalid); disclose it.
    pub overhangs_media_box: bool,
}

/// Whether `PageOpsMut::resize_pages` moves a page's `/CropBox` with
/// its new `/MediaBox`.
///
/// Only pages that **carry** a crop box (own or inherited) are affected:
/// a page without one already shows its whole sheet (Table 30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum CropFollow {
    /// Leave `/CropBox` alone — `PageOpsMut::set_media_boxes`'s
    /// behaviour. Growing a sheet then shows nothing new.
    Keep,
    /// Set the crop box to the new sheet when it showed the whole old
    /// sheet (effective crop box == old media box): the Word/Acrobat/CAD
    /// shape where the operator never distinguished the two. A page
    /// cropped to a smaller region keeps its crop.
    #[default]
    WhenItMatched,
    /// Set every carried crop box to the new sheet.
    Always,
}

/// What `PageOpsMut::resize_pages` did to one page.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PageResize {
    /// The media-box change. Its [`MediaBoxChange::crop_box_outside`]
    /// describes the crop box **after** any follow.
    pub media: MediaBoxChange,
    /// The crop-box change, when [`CropFollow`] moved it; `None` when the
    /// crop box was kept or the page carries none.
    pub crop: Option<CropBoxChange>,
}

/// What `PageOpsMut::set_media_box` did, and what the operator should
/// know about the result.
///
/// Returned on success **including the no-op case** (a page asked for the
/// size it already has): the caller's question is "what is the page's size
/// now, and is anything wrong with it", and that has the same answer
/// either way.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MediaBoxChange {
    /// The 0-based page index that was resized.
    pub page_index: usize,
    /// The page's resolved media box **before** the call — own entry if
    /// it had one, else the inherited value.
    ///
    /// `None` only for a structurally damaged page that resolved neither,
    /// which §7.7.3.4 forbids but real files contain. Such a page is one
    /// this verb *repairs*, so it is not an error here.
    pub before: Option<Rect>,
    /// The page's resolved media box **after** the call, §7.9.5-normalized.
    pub after: Rect,
    /// What the page would resolve to with no entry of its own — i.e.
    /// what its ancestor `Pages` chain supplies (§7.7.3.4), or `None` if
    /// no ancestor sets one.
    pub inherited: Option<Rect>,
    /// How the page's own entry ended up expressed.
    pub entry: MediaBoxEntry,
    /// The page's resolved `/CropBox`, **when the new media box does not
    /// contain it**; `None` when it is contained or absent (Table 30
    /// defaults an absent crop box to the media box, so it follows).
    ///
    /// Disclosed, not repaired — and §14.11.2.1 is why repairing it would
    /// be pure cost: a conforming processor *"**shall** treat the box as
    /// its intersection with the media box"*, so clamping changes no
    /// reader's output while rewriting an entry the operator did not name
    /// (§5). See `PageOpsMut::set_media_box` for the full argument.
    ///
    /// A front end that surfaces this is telling the operator *"your
    /// visible region is now the smaller of the two"*, which is a real
    /// and invisible consequence of the resize — not that the file is
    /// malformed. It is not: the containment sentence is hedged
    /// (*"shall not **ordinarily**"* in 32000-1, plain *"should"* in
    /// 32000-2) and no clause makes an overhanging crop box invalid.
    pub crop_box_outside: Option<Rect>,
    /// The page's own `/BleedBox`, when the new media box does not contain
    /// it; `None` when contained or absent. Not inheritable, and absent it
    /// defaults to the crop box (Table 30), already covered by
    /// [`Self::crop_box_outside`]. Disclosed, not repaired, for the same
    /// §14.11.2.1 reason: readers intersect it with the media box.
    pub bleed_box_outside: Option<Rect>,
    /// As [`Self::bleed_box_outside`], for `/TrimBox`.
    pub trim_box_outside: Option<Rect>,
    /// As [`Self::bleed_box_outside`], for `/ArtBox`.
    pub art_box_outside: Option<Rect>,
    /// The sheet **lost area**: the previous media box is not contained
    /// in the new one, so anything drawn in the difference is now
    /// off-sheet. pdfcer deletes nothing — but §14.11.2.1 licenses *other*
    /// tools to discard content outside the media box *"without affecting
    /// the meaning of the PDF file"*, so the loss becomes permanent on
    /// the first round trip through one of them. Reversible in pdfcer, not
    /// in the ecosystem.
    ///
    /// ⚠️ This reports that the *sheet* shrank, not that any *content* was
    /// in the region it lost. pdfcer cannot yet compute a page's content
    /// bounding box; see `PageOpsMut::set_media_box`'s named residual
    /// for why no cheaper proxy is reported in its place.
    pub lost_area: bool,
    /// Annex C.2's recommended-range advisory, or `None` when the size is
    /// inside it.
    pub size_advisory: Option<PageSizeAdvisory>,
}

/// What a delete actually did.
///
/// Everything here is something the operator cannot see by looking at the
/// result, which is the test for whether a counter earns its place.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DeleteOutcome {
    /// Pages removed.
    pub pages_removed: usize,
    /// Objects that left the document graph entirely and will be written
    /// as §7.5.4 free entries — the removed pages, any page-tree node
    /// left empty by their removal, and everything the removed pages
    /// owned exclusively (their content streams, their annotations).
    pub objects_freed: usize,
    /// What the removal broke elsewhere in the document.
    ///
    /// pdfcer **exceeds** Acrobat here on purpose.
    /// `core_ops__delete_pages.md` records that Acrobat *"does not
    /// auto-delete, auto-repoint, or warn by default"* and recommends
    /// pdfcer *"surface (don't silently leave) dangling
    /// bookmarks/links/destinations as a reviewable post-delete
    /// report … rather than silently leaving them broken the way Acrobat
    /// does. … Acrobat's native behavior here is a low bar, not a target
    /// to literally copy."*
    ///
    /// pdfcer reports and does **not** repair. Repointing a bookmark at
    /// "whatever page now occupies that index" would be pdfcer deciding
    /// what the author meant — the fuzzy-never-sneaky rule cuts against
    /// silent repair exactly as hard as it cuts against silent breakage.
    pub dangling: DanglingReport,
    /// What the removal did to preseparated page sets (§14.11.4), and the
    /// one thing on this type that pdfcer **does** repair.
    ///
    /// That is not a reversal of the no-repair posture stated on
    /// [`DeleteOutcome::dangling`] — it is the same principle reaching the
    /// opposite answer on a different kind of reference, and the
    /// difference is whether pdfcer has to guess.
    ///
    /// A bookmark whose target page left poses a **semantic** question:
    /// which page did the author mean instead? Nothing in the file
    /// answers it, so repointing would be pdfcer inventing an intention.
    /// A separation dictionary's `/Pages` array poses a **structural**
    /// one: Table 364 says the array lists the members of this set, and
    /// after the removal pdfcer knows exactly which members there are.
    /// There is no authorial intent to guess at — leaving the array
    /// naming a freed object is not "preserving the author's choice", it
    /// is emitting a reference to nothing.
    ///
    /// So: bookmarks are reported and left, separations are repaired and
    /// reported. Both follow from fuzzy-never-sneaky; only one of them
    /// involves a fuzzy value.
    pub separations: SeparationImpact,
    /// What saving this edit will do to the document's signatures.
    pub signature: SignatureImpact,
    /// Ranges in the `/PageLabels` tree (§12.4.2) the delete rewrote; `0`
    /// when the document has none.
    pub page_label_ranges: usize,
}
