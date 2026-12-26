//! The viewer state a region export reproduces ([`RegionExport`]) and what it
//! did ([`RegionReport`]).

use std::collections::BTreeSet;

use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::Rect;

/// How the exported region should look: the viewer state to reproduce.
///
/// Mirrors `pdfcer_render::RenderOptions::annotations` and
/// `RenderOptions::layers`, so a shell passes the same state it renders with.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RegionExport {
    /// Whether annotations and form fields appear. `true` flattens them into
    /// page content; `false` removes them. Default `true`.
    pub annotations: bool,
    /// The complete set of hidden layers (optional content groups, by id in
    /// the source view), replacing the default configuration's `/D` state.
    /// `None` obeys `/D`.
    pub hidden_layers: Option<BTreeSet<ObjId>>,
}

impl Default for RegionExport {
    fn default() -> Self {
        Self {
            annotations: true,
            hidden_layers: None,
        }
    }
}

impl RegionExport {
    /// Annotations shown, layers as the document's default configuration
    /// sets them.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Show (`true`) or remove (`false`) annotations and form fields.
    #[must_use]
    pub fn with_annotations(mut self, show: bool) -> Self {
        self.annotations = show;
        self
    }

    /// Hide exactly these layers and show every other one, whatever `/D`
    /// says. An empty set shows every layer.
    #[must_use]
    pub fn with_hidden_layers(mut self, hidden: impl IntoIterator<Item = ObjId>) -> Self {
        self.hidden_layers = Some(hidden.into_iter().collect());
        self
    }
}

/// What `extract_region` did. Every count is for the one exported page.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RegionReport {
    /// The region, normalized; it is the output page's `/MediaBox`.
    pub rect: Rect,
    /// Layers hidden in the output: their content was removed.
    pub layers_hidden: usize,
    /// Layers shown in the output: their content kept, no longer on a layer.
    pub layers_kept: usize,
    /// Marked-content sections, XObject calls and annotations removed
    /// because they belonged to a hidden layer.
    pub layer_content_removed: usize,
    /// Form fields flattened.
    pub fields_flattened: usize,
    /// Widget appearances burned into content by field flattening.
    pub widgets_flattened: usize,
    /// Annotations burned into content (ce dimensions included).
    pub annotations_flattened: usize,
    /// ce dimensions among [`Self::annotations_flattened`].
    pub ce_dimensions_flattened: usize,
    /// Annotations removed: all of them with annotations off, otherwise the
    /// ones that could not be flattened (each named in [`Self::notes`]).
    pub annotations_removed: usize,
    /// Form XObjects crossing the edge, inlined so they could be cut.
    pub forms_inlined: usize,
    /// Form XObjects wholly outside the region, dropped.
    pub forms_dropped: usize,
    /// Form XObjects crossing the edge that could not be inlined; their
    /// outside content survives (a residual, named in [`Self::notes`]).
    pub forms_kept_straddling: usize,
    /// Glyphs removed, including every glyph crossing the edge.
    pub glyphs_removed: u64,
    /// Paths cut at the edge.
    pub paths_cut: u64,
    /// Paths wholly outside, removed.
    pub paths_dropped: u64,
    /// Paths crossing the edge that could not be cut (a residual).
    pub paths_uncut: u64,
    /// Clipping paths crossing the edge, kept whole (a residual of geometry
    /// only: a clip paints nothing).
    pub clips_kept: u64,
    /// Images whose outside samples were blanked.
    pub images_cleared: u64,
    /// Images wholly outside, removed.
    pub images_removed: u64,
    /// Shadings cut at the edge.
    pub shadings_cut: u64,
    /// Shadings crossing the edge that could not be cut (a residual).
    pub shadings_uncut: u64,
    /// Glyphs, images and paths removed because their position overflowed
    /// (`f64` could not hold the composed `cm`); counted again in the
    /// glyph and path totals.
    pub unplaced_removed: u64,
    /// `gs` operations whose soft-mask group (`/ExtGState /SMask /G`) still
    /// shows text or images outside the region because pdfcer could not read
    /// the group (a residual).
    pub soft_masks_kept: u64,
    /// `gs` operations whose soft-mask group crossed the edge and was cut
    /// in a copy, like a form XObject.
    pub soft_masks_cut: u64,
    /// Text shows removed whole because their `/Font` resource is missing,
    /// so they could not be shown to lie wholly inside the region.
    pub unmeasured_text_removed: u64,
    /// Tiling patterns kept on the page whose cell shows text or images
    /// (a residual: a cell is never cut).
    pub pattern_cells_kept: u64,
    /// Type 3 fonts kept on the page whose glyph procedures show text or
    /// images (a residual: a procedure is never cut).
    pub type3_procs_kept: u64,
    /// `/TrimBox`, `/BleedBox` or `/ArtBox` entries clamped to the region or
    /// removed because they lay outside it.
    pub boxes_clamped: usize,
    /// Everything else worth saying, one sentence each.
    pub notes: Vec<String>,
}

impl RegionReport {
    /// An all-zero report for the one exported page `rect`.
    #[must_use]
    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            layers_hidden: 0,
            layers_kept: 0,
            layer_content_removed: 0,
            fields_flattened: 0,
            widgets_flattened: 0,
            annotations_flattened: 0,
            ce_dimensions_flattened: 0,
            annotations_removed: 0,
            forms_inlined: 0,
            forms_dropped: 0,
            forms_kept_straddling: 0,
            glyphs_removed: 0,
            paths_cut: 0,
            paths_dropped: 0,
            paths_uncut: 0,
            clips_kept: 0,
            images_cleared: 0,
            images_removed: 0,
            shadings_cut: 0,
            shadings_uncut: 0,
            unplaced_removed: 0,
            soft_masks_kept: 0,
            soft_masks_cut: 0,
            unmeasured_text_removed: 0,
            pattern_cells_kept: 0,
            type3_procs_kept: 0,
            boxes_clamped: 0,
            notes: Vec::new(),
        }
    }

    /// Whether anything outside the region may survive in the output: a
    /// path, shading or form crossing the edge that could not be cut, or a
    /// soft mask, tiling-pattern cell or Type 3 procedure that shows text
    /// or images. [`Self::notes`] names each.
    #[must_use]
    pub fn has_residuals(&self) -> bool {
        self.paths_uncut > 0
            || self.shadings_uncut > 0
            || self.forms_kept_straddling > 0
            || self.soft_masks_kept > 0
            || self.pattern_cells_kept > 0
            || self.type3_procs_kept > 0
    }
}
