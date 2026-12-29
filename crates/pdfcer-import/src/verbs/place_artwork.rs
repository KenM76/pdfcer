//! Placing one page of another document onto a page of this one, as a Form
//! XObject (ISO 32000-1 §8.10) carrying the source page's content and its
//! own `/Resources`: as a `/Stamp` annotation's appearance, or as page
//! content.

use std::collections::BTreeMap;

use super::place::{
    PlaceFault, PlaceGate, PlaceHost, alloc, commit_drawn_form, commit_stamp, created, int,
    normalised, page_at, reals,
};
use pdfcer_model::content::ContentStream;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, PageSlot, Rect};
use pdfcer_model::view::DocumentView;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

/// What [`place_page_content`] placed, and what it decided.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PlacedPageContent {
    /// The form XObject holding the imported page.
    pub form_id: ObjId,
    /// The content stream appended to the page's `/Contents`, holding
    /// `q a 0 0 d e f cm /Name Do Q`.
    pub content_id: ObjId,
    /// The rectangle the source page's crop box was mapped onto, normalised.
    pub rect: Rect,
    /// `rect.width / crop_box.width`.
    pub scale_x: f64,
    /// `rect.height / crop_box.height`.
    pub scale_y: f64,
    /// The two factors differ: the artwork is squashed or stretched.
    pub distorted: bool,
    /// Objects copied into this document: the artwork's resource closure.
    pub objects_imported: usize,
    /// Resource names renamed to avoid the target page's: always `0`, since
    /// the form carries its own `/Resources` (§8.10.2 Table 96).
    pub resources_renamed: usize,
    /// Annotations on the source page that were not carried.
    pub source_annotations_ignored: usize,
    /// Form-field widgets on the source page that were not carried.
    pub source_widgets_ignored: usize,
    /// The source page's transparency `/Group` travelled with the artwork.
    pub transparency_group_carried: bool,
}

/// What [`stamp_page_artwork`] placed: the facts the session's
/// `PlacedArtwork` reports.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct StampedPage {
    /// The new `/Stamp` annotation.
    pub annot_id: ObjId,
    /// The form XObject its `/AP` `/N` points at.
    pub form_id: ObjId,
    /// The `/Rect` written, normalised.
    pub rect: Rect,
    /// `rect.width / bbox.width`.
    pub scale_x: f64,
    /// `rect.height / bbox.height`.
    pub scale_y: f64,
    /// The two factors differ.
    pub distorted: bool,
    /// Objects the import copied into the document.
    pub objects_imported: usize,
    /// Annotations on the source page that were not carried.
    pub source_annotations_ignored: usize,
    /// Form-field widgets on the source page that were not carried.
    pub source_widgets_ignored: usize,
    /// The source page's transparency `/Group` travelled with the artwork.
    pub transparency_group_carried: bool,
}

/// A source page staged as a form XObject, not yet committed.
struct StagedPage {
    form_id: ObjId,
    /// The form, then its imported resource closure.
    objects: Vec<ObjectWrite>,
    bbox: Rect,
    objects_imported: usize,
    carried_group: bool,
    source_annotations_ignored: usize,
    source_widgets: usize,
}

impl StagedPage {
    /// The factors mapping the form's `/BBox` onto `rect`; `1` on a
    /// degenerate box.
    fn scales(&self, rect: Rect) -> (f64, f64) {
        if self.bbox.width() > 0.0 && self.bbox.height() > 0.0 {
            (
                rect.width() / self.bbox.width(),
                rect.height() / self.bbox.height(),
            )
        } else {
            (1.0, 1.0)
        }
    }
}

/// Place page `source_page` of `source` onto page `page_index` as a `/Stamp`
/// annotation whose appearance is that page, imported as a form XObject.
///
/// # Errors
///
/// A refused gate, a page or source page out of range, a source page tree
/// that will not walk, source content that will not decode, or object
/// numbers exhausted, each as the host's error.
pub fn stamp_page_artwork<H: PlaceHost>(
    host: &mut H,
    source: &DocumentView<'_>,
    source_page: usize,
    page_index: usize,
    rect: Rect,
) -> Result<StampedPage, H::Error> {
    host.check_gate(PlaceGate::ArtworkStamp)?;
    let (page_id, slots) = target_page(host, page_index)?;
    let staged = stage_source_page(host, source, source_page)?;
    let rect = Rect::from_corners(rect.llx, rect.lly, rect.urx, rect.ury);
    let (scale_x, scale_y) = staged.scales(rect);
    let annot_id = commit_stamp(
        host,
        (page_id, &slots),
        staged.form_id,
        rect,
        staged.objects,
        |_| {},
    )?;
    Ok(StampedPage {
        annot_id,
        form_id: staged.form_id,
        rect,
        scale_x,
        scale_y,
        distorted: (scale_x - scale_y).abs() > 1e-6,
        objects_imported: staged.objects_imported,
        source_annotations_ignored: staged.source_annotations_ignored,
        source_widgets_ignored: staged.source_widgets,
        transparency_group_carried: staged.carried_group,
    })
}

/// Place page `source_page` of `source` into page `page_index`'s content:
/// the form [`stamp_page_artwork`] builds, drawn by a new content stream
/// `q a 0 0 d e f cm /Name Do Q` appended to `/Contents` (§7.8.2), as one
/// [`CommandKind::PlacePageContent`] command.
///
/// # Errors
///
/// A degenerate `rect`, and those of [`stamp_page_artwork`].
pub fn place_page_content<H: PlaceHost>(
    host: &mut H,
    source: &DocumentView<'_>,
    source_page: usize,
    page_index: usize,
    rect: Rect,
) -> Result<PlacedPageContent, H::Error> {
    let rect = normalised(rect)?;
    host.check_gate(PlaceGate::Content)?;
    let (page_id, slots) = target_page(host, page_index)?;
    let staged = stage_source_page(host, source, source_page)?;
    let (sx, sy) = staged.scales(rect);
    let (e, f) = (
        rect.llx - staged.bbox.llx * sx,
        rect.lly - staged.bbox.lly * sy,
    );
    let content_id = commit_drawn_form(
        host,
        CommandKind::PlacePageContent,
        (page_id, &slots),
        staged.form_id,
        [sx, sy, e, f],
        staged.objects,
    )?;
    Ok(PlacedPageContent {
        form_id: staged.form_id,
        content_id,
        rect,
        scale_x: sx,
        scale_y: sy,
        distorted: (sx - sy).abs() > 1e-6,
        objects_imported: staged.objects_imported,
        resources_renamed: 0,
        source_annotations_ignored: staged.source_annotations_ignored,
        source_widgets_ignored: staged.source_widgets,
        transparency_group_carried: staged.carried_group,
    })
}

fn target_page<H: PlaceHost>(
    host: &H,
    page_index: usize,
) -> Result<(ObjId, Vec<PageSlot>), H::Error> {
    let slots = host.page_slots()?;
    let page_id = page_at(&slots, page_index)?;
    Ok((page_id, slots))
}

/// Import `source_page` as a form XObject: `/BBox` its crop box, its content
/// streams concatenated (`ContentStream::from_page`, with the §7.3.10
/// degradation for a missing stream), its `/Resources` and any `/Group`
/// deep-copied at fresh numbers. Annotations are counted first, so the
/// disclosure describes the source rather than what survived.
fn stage_source_page<H: PlaceHost>(
    host: &mut H,
    source: &DocumentView<'_>,
    source_page: usize,
) -> Result<StagedPage, H::Error> {
    let source_pages = page_tree::pages_in(source.graph())?;
    let src = source_pages
        .get(source_page)
        .ok_or(PlaceFault::SourcePageOutOfRange {
            index: source_page,
            count: source_pages.len(),
        })?
        .clone();
    let content = ContentStream::from_page(source, &src).map_err(PlaceFault::SourceContent)?;
    let artwork = content.buf.clone();
    let (source_annots, source_widgets) = H::source_annotations(source, src.id);

    let mut mapping: BTreeMap<ObjId, ObjId> = BTreeMap::new();
    let mut scratch: BTreeMap<ObjId, Object> = BTreeMap::new();
    let resources = host.import_value(
        source,
        &Object::Dict((*src.resources).clone()),
        &mut mapping,
        &mut scratch,
    )?;
    let group = source
        .graph()
        .value(src.id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Group"))
        .cloned();
    let group = match group {
        Some(g) => Some(host.import_value(source, &g, &mut mapping, &mut scratch)?),
        None => None,
    };

    let bbox = src.crop_box;
    let form_id = alloc(host)?;
    let span = host.core_mut().stage_bytes(&artwork);
    let carried_group = group.is_some();
    let form = form_dict(bbox, resources, group, artwork.len());

    let objects_imported = scratch.len();
    let mut objects = vec![created(
        form_id,
        Object::Stream(Stream {
            dict: form,
            data_span: span,
        }),
    )];
    objects.extend(scratch.into_iter().map(|(id, value)| created(id, value)));
    Ok(StagedPage {
        form_id,
        objects,
        bbox,
        objects_imported,
        carried_group,
        source_annotations_ignored: source_annots.saturating_sub(source_widgets),
        source_widgets,
    })
}

/// The form XObject dictionary for an imported page (§8.10.2 Table 95):
/// identity `/Matrix`, `/BBox` the page's crop box.
fn form_dict(bbox: Rect, resources: Object, group: Option<Object>, len: usize) -> Dict {
    let mut form = Dict::new();
    form.insert(Name::from(b"Type"), Object::Name(Name::from(b"XObject")));
    form.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Form")));
    form.insert(
        Name::from(b"BBox"),
        reals(&[bbox.llx, bbox.lly, bbox.urx, bbox.ury]),
    );
    form.insert(Name::from(b"Resources"), resources);
    if let Some(group) = group {
        form.insert(Name::from(b"Group"), group);
    }
    form.insert(Name::from(b"Length"), int(len));
    form
}
