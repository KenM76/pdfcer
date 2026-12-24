//! Export a rectangle of one page as a one-page PDF that looks the way the
//! viewer showed it: annotation visibility and per-layer visibility applied,
//! everything outside the rectangle gone.
//!
//! # Pipeline
//!
//! 1. [`assemble()`] copies the page out of the view (session edits included),
//!    dropping the outline.
//! 2. Optional content is resolved to the requested visibility: every layer
//!    the default configuration registers is deleted, hidden ones with their
//!    content (`EditSession::delete_layer`).
//! 3. With annotations on, fields then annotations are flattened into page
//!    content; anything that cannot be flattened is removed and named.
//! 4. Form XObjects wholly outside the rectangle are dropped; ones crossing
//!    its edge are inlined (§8.10.1 Do procedure: `q`, `/Matrix cm`,
//!    `/BBox` clip, content, `Q`) so step 6 can cut inside them.
//! 5. The page is framed: `/MediaBox` = `/CropBox` = the rectangle, the other
//!    §14.11.2 boxes clamped to it, `/Annots`, `/Thumb`, `/B` and `/AA`
//!    removed.
//! 6. The four bands around the rectangle are redacted (§12.5.6.23, no
//!    `/IC`, so nothing is painted) out to everything the page draws, which
//!    destroys the outside content rather than hiding it.
//! 7. The result is copied once more so unreachable objects are not written.
//!
//! # What happens at the edge
//!
//! Redaction semantics, as `pdfcer redact` applies them: a glyph whose box
//! crosses the edge is removed whole, its advance kept so the rest of the
//! line does not move; a stroked path is cut back about one stroke width
//! inside the edge; a fill is cut exactly at the edge; image samples outside
//! are destroyed. Content wholly inside keeps its exact position; its streams
//! are re-serialized, annotations are burned into content, and a clipping
//! path that crosses the edge is kept whole ([`RegionReport::clips_kept`]).

pub use pdfcer_region::{RegionError, RegionExport, RegionHost, RegionReport};

use crate::document::Document;
use crate::edit::{EditError, EditSession, LayerContentPolicy};
use crate::layers::{Layer, LayerScan, read_layers_with};
use crate::object::{ObjId, Object};
use crate::page_tree::Rect;
use crate::pageops::PageOpError;
use crate::view::DocumentView;
use crate::writer::{SaveOptions, WriteError};

impl RegionHost for EditSession {
    fn open(doc: Document) -> Self {
        EditSession::new(doc)
    }

    fn to_identity_bytes(&self) -> Result<Vec<u8>, WriteError> {
        Ok(self.to_full_bytes(&SaveOptions::identity())?.0)
    }

    fn catalog_layers(&self) -> Vec<Layer> {
        read_layers_with(&self.graph(), LayerScan::CatalogOnly).layers
    }

    fn delete_layer(
        &mut self,
        id: ObjId,
        policy: LayerContentPolicy,
    ) -> Result<crate::edit::LayerDeleteOutcome, EditError> {
        EditSession::delete_layer(self, id, policy)
    }

    fn flatten_form_fields(&mut self) -> Result<crate::edit::FlattenOutcome, EditError> {
        self.forms_mut().flatten_fields(None)
    }

    fn flatten_first_page_annotations(
        &mut self,
    ) -> Result<crate::edit::AnnotFlattenOutcome, EditError> {
        self.annotations_mut().flatten_annotations(0, None)
    }

    /// The ce dimensions on the copied page, by the annotation classifier:
    /// every dimension subtype and the angle form, not only `/Line`.
    fn first_page_ce_dimensions(&self) -> Result<Vec<ObjId>, PageOpError> {
        let graph = self.graph();
        let slots = self.page_slots().map_err(PageOpError::from)?;
        let Some(slot) = slots.first() else {
            return Ok(Vec::new());
        };
        let ids = crate::annot::page_annotations(&graph, slot.id)
            .into_iter()
            .filter_map(|a| a.id)
            .filter(|id| {
                crate::graph::ObjectGraph::value(&graph, *id)
                    .and_then(Object::as_dict)
                    .is_some_and(|d| {
                        crate::xcut::classify_annot(&graph, d)
                            == crate::xcut::ObjectKind::CeDimension
                    })
            })
            .collect();
        Ok(ids)
    }

    fn add_first_page_redaction(
        &mut self,
        spec: &crate::annot_author::RedactSpec,
    ) -> Result<(), EditError> {
        self.redaction_mut().add_redaction(0, spec).map(drop)
    }
}

/// Export `rect` of page `page` (0-based) as a one-page PDF showing what the
/// viewer showed under `state`.
///
/// `view` is read, never changed; pass `EditSession::view` to export with
/// unsaved edits. The output is a full rewrite with `/MediaBox` =
/// `/CropBox` = `rect` (default user space, before `/Rotate`), and no other
/// page box extending past it. Content outside `rect` is removed, not
/// clipped, so it cannot be recovered from the file. See the module docs for
/// what happens to content crossing the edge.
///
/// `export_svg_view` / `export_emf_view` on the result draw the same page.
///
/// # Errors
///
/// [`RegionError::InvalidRect`]; [`RegionError::PageOp`] for a bad page
/// index; [`RegionError::Edit`] when flattening or layer removal is refused
/// (a certified or encrypted document); [`RegionError::ImageNotCut`] when
/// image samples outside could not be destroyed; the remaining variants when
/// an intermediate revision could not be written or parsed.
///
/// # Examples
///
/// ```no_run
/// use pdfcer_core::document::Document;
/// use pdfcer_core::page_tree::Rect;
/// use pdfcer_core::pageops::region::{RegionExport, extract_region};
/// # fn run() -> Result<(), Box<dyn std::error::Error>> {
/// let doc = Document::load(std::path::Path::new("drawing.pdf"))?;
/// let rect = Rect::from_corners(100.0, 100.0, 300.0, 250.0);
/// let state = RegionExport::new().with_annotations(false);
/// let (bytes, report) = extract_region(&doc.view(), 0, rect, &state)?;
/// std::fs::write("detail.pdf", bytes)?;
/// println!("{} glyphs removed at the edge or outside", report.glyphs_removed);
/// # Ok(()) }
/// ```
pub fn extract_region(
    view: &DocumentView<'_>,
    page: usize,
    rect: Rect,
    state: &RegionExport,
) -> Result<(Vec<u8>, RegionReport), RegionError> {
    pdfcer_region::extract_region::<EditSession>(view, page, rect, state)
}
