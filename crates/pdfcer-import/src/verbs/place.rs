//! What every placing verb shares: the host it runs on, the refusals it can
//! raise, and the two ways a Form XObject reaches a page (drawn by a new
//! content stream, or as a `/Stamp` annotation's appearance).

use std::collections::BTreeMap;

use pdfcer_annot::verbs::ap_opacity;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{PageSlot, Rect};
use pdfcer_model::view::DocumentView;
use pdfcer_model::writer::content::ContentBuilder;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::{AnnotKind, CommandKind};

use crate::image_import::ImportedImage;

/// Annotation flag Print, bit 3 (ISO 32000-1 Table 165).
const FLAG_PRINT: i64 = 1 << 2;

/// A refusal the placing verbs raise themselves; the host's error type
/// converts it.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaceFault {
    /// The target rectangle has no area.
    RectDegenerate {
        /// Its width.
        w: f64,
        /// Its height.
        h: f64,
    },
    /// `index` is not a page of the document, which has `count`.
    PageOutOfRange {
        /// The index asked for.
        index: usize,
        /// The page count.
        count: usize,
    },
    /// `index` is not a page of the source, which has `count`.
    SourcePageOutOfRange {
        /// The index asked for.
        index: usize,
        /// The page count.
        count: usize,
    },
    /// The source page's content streams will not decode.
    SourceContent(pdfcer_model::content::ContentError),
    /// An object that must be a dictionary is not.
    NotADictionary {
        /// The object.
        id: ObjId,
        /// The key the edit wanted to write.
        key: &'static str,
    },
    /// No object number is left.
    ObjectNumbersExhausted,
}

/// Which gate a placing verb passes before it writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceGate {
    /// Page content: modify-contents permission, the strict certification
    /// gate, and no suppressed objects whose numbers a new object could take.
    Content,
    /// A stamp annotation: annotate permission, the annotation
    /// certification gate, and no suppressed objects.
    Stamp,
    /// An artwork stamp: modify-contents permission and the annotation
    /// certification gate.
    ArtworkStamp,
}

/// The session a placing verb runs on: [`SessionHost`] plus the session
/// facts and sibling-feature verbs only the wrapping session can reach.
pub trait PlaceHost: SessionHost + Sized {
    /// The host's error; the verbs' own refusals convert into it.
    type Error: From<PlaceFault> + From<pdfcer_model::page_tree::PageTreeError>;

    /// Run \`add\`, then put what it added to page \`page_index\` on \`layer\`
    /// when there is one.
    ///
    /// # Errors
    ///
    /// \`add\`'s, and the host's refusal of an unknown layer.
    fn on_layer_if<T>(
        &mut self,
        page_index: usize,
        layer: Option<ObjId>,
        add: impl FnOnce(&mut Self) -> Result<T, Self::Error>,
    ) -> Result<T, Self::Error>;

    /// Refuse when `gate` forbids a write.
    fn check_gate(&self, gate: PlaceGate) -> Result<(), Self::Error>;
    /// The document's page slots in order.
    fn page_slots(&self) -> Result<Vec<PageSlot>, Self::Error>;
    /// A `/XObject` resource name free on `page_id`.
    fn free_xobject_name(&self, page_id: ObjId, slots: &[PageSlot]) -> Vec<u8>;
    /// The writes that add `new_ids` to `page_id`'s `/Annots`.
    fn annots_append(
        &mut self,
        page_id: ObjId,
        new_ids: &[ObjId],
        slots: &[PageSlot],
    ) -> Result<Vec<ObjectWrite>, Self::Error>;
    /// Stage `img` as an image XObject, preceded by its soft mask when it has
    /// one; returns the image's id and the mask's.
    fn stage_image_xobject(
        &mut self,
        img: &ImportedImage,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(ObjId, Option<ObjId>), Self::Error>;
    /// Deep-copy `value` from `source` into the document, extending
    /// `mapping` and holding the copies in `scratch`.
    fn import_value(
        &mut self,
        source: &DocumentView<'_>,
        value: &Object,
        mapping: &mut BTreeMap<ObjId, ObjId>,
        scratch: &mut BTreeMap<ObjId, Object>,
    ) -> Result<Object, Self::Error>;
    /// How many annotations page `page` of `source` has, and how many of
    /// them are form-field widgets.
    fn source_annotations(source: &DocumentView<'_>, page: ObjId) -> (usize, usize);
}

/// `rect` normalised, or [`PlaceFault::RectDegenerate`].
pub fn normalised(rect: Rect) -> Result<Rect, PlaceFault> {
    let rect = Rect::from_corners(rect.llx, rect.lly, rect.urx, rect.ury);
    let (w, h) = (rect.width(), rect.height());
    if w <= 0.0 || h <= 0.0 || w.is_nan() || h.is_nan() {
        return Err(PlaceFault::RectDegenerate { w, h });
    }
    Ok(rect)
}

/// The id of page `index` of `slots`.
pub fn page_at(slots: &[PageSlot], index: usize) -> Result<ObjId, PlaceFault> {
    slots
        .get(index)
        .map(|s| s.id)
        .ok_or(PlaceFault::PageOutOfRange {
            index,
            count: slots.len(),
        })
}

/// The next object number as an id.
pub fn alloc<H: SessionHost + ?Sized>(host: &mut H) -> Result<ObjId, PlaceFault> {
    host.core_mut()
        .alloc_number()
        .map(|n| ObjId::new(n, 0))
        .ok_or(PlaceFault::ObjectNumbersExhausted)
}

/// A count or length as a PDF integer, saturating instead of wrapping.
pub fn int(n: usize) -> Object {
    Object::Integer(i64::try_from(n).unwrap_or(i64::MAX))
}

/// `values` as a PDF array of reals.
pub fn reals(values: &[f64]) -> Object {
    Object::Array(values.iter().map(|&x| Object::Real(x)).collect())
}

/// A `/Length` dictionary for a stream of `n` bytes.
pub fn length_dict(n: usize) -> Dict {
    let mut d = Dict::new();
    d.insert(Name::from(b"Length"), int(n));
    d
}

/// Stage a new object's write.
pub fn created(id: ObjId, value: Object) -> ObjectWrite {
    ObjectWrite {
        id,
        before: None,
        after: Some(value),
    }
}

/// Draw the Form XObject `form_id` on a page with the matrix
/// `[a 0 0 d e f]`, through a new content stream appended to the page, and
/// commit `objects` (the staged form and its closure) with it as `kind`.
/// Returns the new content stream's id.
pub fn commit_drawn_form<H: PlaceHost>(
    host: &mut H,
    kind: CommandKind,
    page: (ObjId, &[PageSlot]),
    form_id: ObjId,
    matrix: [f64; 4],
    mut objects: Vec<ObjectWrite>,
) -> Result<ObjId, H::Error> {
    let (page_id, slots) = page;
    let name = host.free_xobject_name(page_id, slots);
    let mut cb = ContentBuilder::new();
    cb.save_state();
    let [a, d, e, f] = matrix;
    cb.concat_matrix(a, 0.0, 0.0, d, e, f);
    cb.invoke_xobject(&name);
    cb.restore_state();
    let content = cb.into_bytes();
    let content_id = alloc(host)?;
    let span = host.core_mut().stage_bytes(&content);
    objects.push(created(
        content_id,
        Object::Stream(Stream {
            dict: length_dict(content.len()),
            data_span: span,
        }),
    ));
    let Some(Object::Dict(page_dict)) = host.core().value(page_id) else {
        return Err(PlaceFault::NotADictionary {
            id: page_id,
            key: "Contents",
        }
        .into());
    };
    let mut updated = page_dict.clone();
    let mut wrap = None;
    pdfcer_session::page_overlay::append_page_content(
        host.core_mut(),
        &mut updated,
        content_id,
        &mut wrap,
        &mut objects,
    )
    .ok_or(PlaceFault::ObjectNumbersExhausted)?;
    pdfcer_session::page_overlay::add_page_xobjects(
        host.core(),
        &mut updated,
        page_id,
        &[(name, form_id)],
        slots,
    );
    objects.push(ObjectWrite {
        id: page_id,
        before: host.core().state.get(&page_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    apply::commit(
        host,
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(content_id)
}

/// Redraw the staged form `form_id` at `annot`'s `/CA` when that is below 1:
/// a reader does not apply `/CA` over an appearance stream (ISO 32000-1
/// Table 170), so the stamp's own content has to carry it.
fn draw_opacity<H: PlaceHost>(
    host: &mut H,
    form_id: ObjId,
    annot: &Dict,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), PlaceFault> {
    let core = host.core_mut();
    let Some(alpha) = ap_opacity::translucent_alpha(core, annot) else {
        return Ok(());
    };
    let Some(at) = objects.iter().position(|w| w.id == form_id) else {
        return Ok(());
    };
    let Some(Object::Stream(form)) = objects.get(at).and_then(|w| w.after.clone()) else {
        return Ok(());
    };
    objects.remove(at);
    ap_opacity::stage_stream_at_opacity(core, form_id, form, alpha, objects)
        .map_err(|_| PlaceFault::ObjectNumbersExhausted)
}

/// Place the Form XObject `form_id` as a `/Stamp` annotation over `rect`
/// (ISO 32000-1 §12.5.6.12) whose `/AP /N` is the form, and commit `objects`
/// with it as one command. `finish` adds the caller's markup entries to the
/// annotation dictionary; a `/CA` below 1 among them is drawn into the
/// appearance. Returns the annotation's id.
pub fn commit_stamp<H: PlaceHost>(
    host: &mut H,
    page: (ObjId, &[PageSlot]),
    form_id: ObjId,
    rect: Rect,
    mut objects: Vec<ObjectWrite>,
    finish: impl FnOnce(&mut Dict),
) -> Result<ObjId, H::Error> {
    let (page_id, slots) = page;
    let annot_id = alloc(host)?;
    let mut annot = Dict::new();
    annot.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    annot.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Stamp")));
    annot.insert(
        Name::from(b"Rect"),
        reals(&[rect.llx, rect.lly, rect.urx, rect.ury]),
    );
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(form_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    annot.insert(Name::from(b"F"), Object::Integer(FLAG_PRINT));
    finish(&mut annot);
    draw_opacity(host, form_id, &annot, &mut objects)?;
    objects.push(created(annot_id, Object::Dict(annot)));
    let mut annots = host.annots_append(page_id, &[annot_id], slots)?;
    objects.append(&mut annots);
    apply::commit(
        host,
        Command {
            kind: CommandKind::AddAnnotation {
                kind: AnnotKind::Stamp,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(annot_id)
}
