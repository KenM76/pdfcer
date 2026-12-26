//! Export a rectangle of one page as a one-page PDF that looks the way the
//! viewer showed it: annotation visibility and per-layer visibility applied,
//! everything outside the rectangle gone.
//!
//! # Pipeline
//!
//! 1. `assemble()` copies the page out of the view (session edits included),
//!    dropping the outline.
//! 2. Optional content is resolved to the requested visibility: every layer
//!    the default configuration registers is deleted, hidden ones with their
//!    content (the host's `delete_layer`).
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
//! Content whose position overflows `f64` (a composed `cm` too large to
//! compute) cannot be shown to lie inside, so it is removed
//! ([`RegionReport::unplaced_removed`]).
//!
//! # What is not cut
//!
//! A soft-mask group (`/ExtGState /SMask /G`) crossing the edge is cut in a
//! copy ([`RegionReport::soft_masks_cut`]). A text show whose `/Font`
//! resource is missing cannot be measured; it is removed unless its origin
//! lies inside by more than one em per byte of its string
//! ([`RegionReport::unmeasured_text_removed`]).
//!
//! A soft-mask group pdfcer cannot read, tiling-pattern cells and Type 3
//! glyph procedures are kept whole. When one of them shows text or an
//! image anywhere outside the rectangle the report says so
//! ([`RegionReport::soft_masks_kept`], [`RegionReport::pattern_cells_kept`],
//! [`RegionReport::type3_procs_kept`]) and [`RegionReport::has_residuals`]
//! is true.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

mod frame;

pub use pdfcer_vector::verbs::region::report::{RegionExport, RegionReport};

use pdfcer_annot::annot::page_annotations;
use pdfcer_edit_error::EditError;
use pdfcer_forms::annot_author::RedactSpec;
use pdfcer_forms::verbs::FlattenOutcome;
use pdfcer_layers::layer_edit::{LayerContentPolicy, LayerDeleteOutcome};
use pdfcer_layers::{Layer, LayerScan, read_layers_with};
use pdfcer_model::content::ContentError;
use pdfcer_model::document::{DocError, Document};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_model::view::DocumentView;
use pdfcer_model::writer::{SaveOptions, WriteError};
use pdfcer_pageops::{AssembleOptions, OutlinePolicy, PageOpError, assemble};
use pdfcer_redact::{
    RedactError, RedactOptions, RedactionReport, ResidualScope, apply_redactions_with, outside,
};
use pdfcer_vector::annot_outcome::AnnotFlattenOutcome;
use pdfcer_vector::verbs::region::frame::{frame as frame_page, strip_annots};
use pdfcer_vector::verbs::region::inline::inline_forms;
use pdfcer_vector::verbs::region::{InlineTally, StepError};
use pdfcer_xcut::{ObjectKind, classify_annot};

/// The session operations a region export runs on a scratch copy of the
/// page, so the export never touches the operator's own session.
pub trait RegionHost: Sized {
    /// A session over `doc`.
    fn open(doc: Document) -> Self;

    /// The session's document as a full-rewrite save with identity options.
    ///
    /// # Errors
    ///
    /// A failed write.
    fn to_identity_bytes(&self) -> Result<Vec<u8>, WriteError>;

    /// The layers the document's catalog registers.
    fn catalog_layers(&self) -> Vec<Layer>;

    /// Delete layer `id` under `policy`.
    ///
    /// # Errors
    ///
    /// Any refusal of the layer deletion.
    fn delete_layer(
        &mut self,
        id: ObjId,
        policy: LayerContentPolicy,
    ) -> Result<LayerDeleteOutcome, EditError>;

    /// Flatten every form field into page content.
    ///
    /// # Errors
    ///
    /// [`EditError::NoInteractiveForm`] when the document has no form.
    fn flatten_form_fields(&mut self) -> Result<FlattenOutcome, EditError>;

    /// Flatten every annotation of the first page into page content.
    ///
    /// # Errors
    ///
    /// Any refusal of the flatten.
    fn flatten_first_page_annotations(&mut self) -> Result<AnnotFlattenOutcome, EditError>;

    /// The object graph classification reads through.
    type Graph<'a>: ObjectGraph
    where
        Self: 'a;

    /// The session's current object graph.
    fn graph(&self) -> Self::Graph<'_>;

    /// The id of the session's first page, `None` for a document with none.
    ///
    /// # Errors
    ///
    /// A page-tree error.
    fn first_page_id(&self) -> Result<Option<ObjId>, PageOpError>;

    /// Add a `/Redact` mark to the first page.
    ///
    /// # Errors
    ///
    /// Any refusal of authoring the mark.
    fn add_first_page_redaction(&mut self, spec: &RedactSpec) -> Result<(), EditError>;
}

/// Why a region export was refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RegionError {
    /// The rectangle is not finite or has no area.
    #[error("the region must be a finite rectangle with positive width and height")]
    InvalidRect,
    /// The page could not be copied out of the document.
    #[error(transparent)]
    PageOp(#[from] PageOpError),
    /// Layer resolution or flattening was refused.
    #[error(transparent)]
    Edit(#[from] EditError),
    /// A content stream on the page could not be parsed.
    #[error(transparent)]
    Content(#[from] ContentError),
    /// Removing the content outside the region was refused.
    #[error(transparent)]
    Redact(#[from] RedactError),
    /// An intermediate or final revision could not be written.
    #[error(transparent)]
    Write(#[from] WriteError),
    /// Every object number is in use, so rewritten page content has nowhere
    /// to go.
    #[error("the document has no free object number for the rewritten page content")]
    NoObjectNumber,
    /// An intermediate revision pdfcer wrote could not be read back.
    #[error("an intermediate revision could not be re-read: {0}")]
    Reload(#[from] DocError),
    /// Raster samples outside the region could not be destroyed, which
    /// leaves every mark covering them unapplied; exporting would keep
    /// content the region excludes.
    #[error(
        "{marks} band(s) around the region cover image samples pdfcer cannot destroy; \
         the export was refused rather than keep content outside the region"
    )]
    ImageNotCut {
        /// How many of the four bands were left unapplied.
        marks: u64,
    },
}

impl From<StepError> for RegionError {
    fn from(e: StepError) -> Self {
        match e {
            StepError::PageTree(e) => Self::PageOp(PageOpError::from(e)),
            StepError::NoPages => Self::PageOp(PageOpError::NoPages),
            StepError::Content(e) => Self::Content(e),
            StepError::Write(e) => Self::Write(e),
            StepError::Reload(e) => Self::Reload(e),
            StepError::NoObjectNumber => Self::NoObjectNumber,
        }
    }
}

fn checked(rect: Rect) -> Result<Rect, RegionError> {
    let finite = [rect.llx, rect.lly, rect.urx, rect.ury]
        .iter()
        .all(|v| v.is_finite());
    let rect = Rect::from_corners(rect.llx, rect.lly, rect.urx, rect.ury);
    if !finite || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return Err(RegionError::InvalidRect);
    }
    Ok(rect)
}

fn copy_options() -> AssembleOptions {
    let mut options = AssembleOptions::default();
    options.outline = OutlinePolicy::Drop;
    options
}

/// Steps 2 and 3: layers, then fields and annotations, in a session over the
/// copied page.
fn prepare<H: RegionHost>(
    doc: Document,
    source: &DocumentView<'_>,
    state: &RegionExport,
    report: &mut RegionReport,
) -> Result<Vec<u8>, RegionError> {
    let mut session = H::open(doc);
    resolve_layers(&mut session, source, state, report)?;
    if state.annotations {
        flatten(&mut session, report)?;
    }
    Ok(session.to_identity_bytes()?)
}

fn resolve_layers<H: RegionHost>(
    session: &mut H,
    source: &DocumentView<'_>,
    state: &RegionExport,
    report: &mut RegionReport,
) -> Result<(), RegionError> {
    let copy = session.catalog_layers();
    let plan = layer_plan(&copy, source, state, report);
    for (id, hide) in plan {
        let policy = if hide {
            LayerContentPolicy::RemoveContent
        } else {
            LayerContentPolicy::KeepUnlayered
        };
        let done = session.delete_layer(id, policy)?;
        if hide {
            report.layers_hidden = report.layers_hidden.saturating_add(1);
            report.layer_content_removed = report
                .layer_content_removed
                .saturating_add(done.sections)
                .saturating_add(done.xobject_calls)
                .saturating_add(done.annotations);
        } else {
            report.layers_kept = report.layers_kept.saturating_add(1);
        }
    }
    Ok(())
}

/// `(copied layer id, hide?)` for each layer the default configuration
/// registers. An override names source ids; copied layers are matched to
/// them by position and name, since the copy deep-copies `/OCProperties` in
/// order.
fn layer_plan(
    copied: &[Layer],
    source: &DocumentView<'_>,
    state: &RegionExport,
    report: &mut RegionReport,
) -> Vec<(ObjId, bool)> {
    let Some(hidden) = &state.hidden_layers else {
        return copied
            .iter()
            .filter(|l| l.in_default_config)
            .map(|l| (l.id, !l.visible_by_default))
            .collect();
    };
    let original = read_layers_with(source.graph(), LayerScan::CatalogOnly).layers;
    let paired = original.len() == copied.len()
        && original.iter().zip(copied).all(|(a, b)| a.name == b.name);
    if !paired {
        report.notes.push(
            "the layer override could not be matched to the copied page's layers; \
             the default configuration's visibility was used"
                .to_string(),
        );
    }
    let unknown = hidden
        .iter()
        .filter(|id| !original.iter().any(|l| l.id == **id))
        .count();
    if unknown > 0 {
        report.notes.push(format!(
            "{unknown} hidden-layer id(s) name no layer in the document and were ignored"
        ));
    }
    copied
        .iter()
        .zip(&original)
        .filter(|(c, _)| c.in_default_config)
        .map(|(c, o)| {
            let hide = if paired {
                hidden.contains(&o.id)
            } else {
                !c.visible_by_default
            };
            (c.id, hide)
        })
        .collect()
}

/// The ce dimensions on the copied page, by the annotation classifier: every
/// dimension subtype and the angle form, not only `/Line`.
fn first_page_ce_dimensions<H: RegionHost>(session: &H) -> Result<Vec<ObjId>, RegionError> {
    let Some(page) = session.first_page_id().map_err(RegionError::PageOp)? else {
        return Ok(Vec::new());
    };
    let graph = session.graph();
    Ok(page_annotations(&graph, page)
        .into_iter()
        .filter_map(|a| a.id)
        .filter(|id| {
            graph
                .value(*id)
                .and_then(Object::as_dict)
                .is_some_and(|d| classify_annot(&graph, d) == ObjectKind::CeDimension)
        })
        .collect())
}

/// Step 3: fields first (their widgets are annotations too), then every
/// other annotation on the page.
fn flatten<H: RegionHost>(session: &mut H, report: &mut RegionReport) -> Result<(), RegionError> {
    match session.flatten_form_fields() {
        Ok(done) => {
            report.fields_flattened = done.fields_flattened;
            report.widgets_flattened = done.widgets_burned;
        }
        Err(EditError::NoInteractiveForm) => {}
        Err(err) => return Err(err.into()),
    }
    let dimensions = first_page_ce_dimensions(session)?;
    let done = session.flatten_first_page_annotations()?;
    report.annotations_flattened = done.flattened;
    report.ce_dimensions_flattened = dimensions
        .iter()
        .filter(|id| !done.skipped.iter().any(|s| s.id == Some(**id)))
        .count();
    for skipped in &done.skipped {
        report.notes.push(format!(
            "a /{} annotation could not be flattened ({}) and was removed",
            String::from_utf8_lossy(&skipped.subtype),
            skipped.reason
        ));
    }
    Ok(())
}

/// Step 6's report, folded into the region's.
fn absorb(report: &mut RegionReport, r: &RedactionReport) -> Result<(), RegionError> {
    if r.marks_retained > 0 {
        return Err(RegionError::ImageNotCut {
            marks: r.marks_retained,
        });
    }
    report.glyphs_removed = r.glyphs_removed;
    report.paths_cut = r.vector_paths_cut;
    report.paths_dropped = r.vector_paths_dropped;
    report.paths_uncut = r.vector_paths_intersecting;
    report.clips_kept = r.vector_clips_kept;
    report.images_cleared = r.images_cleared;
    report.images_removed = r.images_removed;
    report.shadings_cut = r.shadings_cut;
    report.shadings_uncut = r.shadings_intersecting;
    report.unplaced_removed = r.unplaced_removed;
    report.soft_masks_cut = r.soft_masks_redacted;
    report.unmeasured_text_removed = r.unmeasured_text_removed;
    if r.unmeasured_text_removed > 0 {
        report.notes.push(format!(
            "{} text show(s) whose font resource is missing were removed: their extent \
             cannot be measured, so they could not be shown to lie wholly inside the region",
            r.unmeasured_text_removed
        ));
    }
    // The bands lie outside the new MediaBox, so their unmarked interior is
    // by design; the redactor's "no visible mark" warning would mislead.
    let straddling = report.forms_kept_straddling > 0;
    report.notes.extend(
        r.notes
            .iter()
            .filter(|n| straddling || !n.contains("form XObject overlaps"))
            .filter(|n| !n.contains("left TRANSPARENT"))
            // The region census below reports soft masks against the region,
            // and the note above words missing-font removal for it.
            .filter(|n| !n.contains("/SMask /G) over"))
            .filter(|n| !n.contains("font resource is missing"))
            .cloned(),
    );
    Ok(())
}

/// Count what the cut page keeps whole that shows text or images outside
/// `rect`, each a residual with a note.
fn census_outside(
    report: &mut RegionReport,
    doc: &Document,
    rect: Rect,
) -> Result<(), RegionError> {
    let pages = page_tree::pages(doc).map_err(PageOpError::from)?;
    let page = pages.first().ok_or(PageOpError::NoPages)?;
    let c = outside::census(doc, page, rect);
    report.soft_masks_kept = c.soft_masks;
    report.pattern_cells_kept = c.pattern_cells;
    report.type3_procs_kept = c.type3_procs;
    if c.soft_masks > 0 {
        report.notes.push(format!(
            "{} soft mask(s) (/ExtGState /SMask /G) show text or images outside the region \
             and could not be read, so that content is still in the file",
            c.soft_masks
        ));
    }
    if c.pattern_cells > 0 {
        report.notes.push(format!(
            "{} tiling pattern(s) kept on the page have a cell that shows text or images; \
             pdfcer does not cut inside a pattern cell, so that content is still in the file",
            c.pattern_cells
        ));
    }
    if c.type3_procs > 0 {
        report.notes.push(format!(
            "{} Type 3 font(s) kept on the page have a glyph procedure that shows text or \
             images; pdfcer does not cut inside a glyph procedure, so that content is still in \
             the file",
            c.type3_procs
        ));
    }
    Ok(())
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
/// `Ok` does not by itself mean nothing outside `rect` survives: callers
/// must check [`RegionReport::has_residuals`] and show
/// [`RegionReport::notes`] when it is true (content crossing the edge that
/// could not be cut, and the uncut containers listed in the module docs).
///
/// # Errors
///
/// [`RegionError::InvalidRect`]; [`RegionError::PageOp`] for a bad page
/// index; [`RegionError::Edit`] when flattening or layer removal is refused
/// (a certified or encrypted document); [`RegionError::ImageNotCut`] when
/// image samples outside could not be destroyed; the remaining variants when
/// an intermediate revision could not be written or parsed.
pub fn extract_region<H: RegionHost>(
    view: &DocumentView<'_>,
    page: usize,
    rect: Rect,
    state: &RegionExport,
) -> Result<(Vec<u8>, RegionReport), RegionError> {
    let rect = checked(rect)?;
    let mut report = RegionReport::new(rect);
    let (copied, _) = assemble(std::slice::from_ref(view), &[(0, page)], &copy_options())?;
    let prepared = prepare::<H>(Document::from_bytes(copied)?, view, state, &mut report)?;
    let mut inline = InlineTally::default();
    let inlined = inline_forms(Document::from_bytes(prepared)?, rect, &mut inline)?;
    report.forms_dropped = report.forms_dropped.saturating_add(inline.forms_dropped);
    report.forms_inlined = report.forms_inlined.saturating_add(inline.forms_inlined);
    report.forms_kept_straddling = inline.forms_kept_straddling;
    report.notes.extend(inline.notes);
    let (framed, framing) = frame_page(&Document::from_bytes(inlined)?, rect)?;
    report.annotations_removed = report
        .annotations_removed
        .saturating_add(framing.annotations_removed);
    report.boxes_clamped = report.boxes_clamped.saturating_add(framing.boxes_clamped);
    let marked = frame::mark_bands::<H>(Document::from_bytes(framed)?, rect)?;
    let options = RedactOptions::with_residual_scope(ResidualScope::MarkedOnly);
    let (cut, redaction) = apply_redactions_with(
        &Document::from_bytes(marked)?,
        &SaveOptions::identity(),
        &options,
    )?;
    absorb(&mut report, &redaction)?;
    let cut = Document::from_bytes(cut)?;
    census_outside(&mut report, &cut, rect)?;
    let finished = strip_annots(cut)?;
    let doc = Document::from_bytes(finished)?;
    let (bytes, _) = assemble(&[doc.view()], &[(0, 0)], &copy_options())?;
    Ok((bytes, report))
}
