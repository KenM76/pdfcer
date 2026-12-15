//! Capturing page objects, form leaves and annotations as an
//! [`ObjectClip`]. Read-only: nothing is staged or committed.

use std::collections::BTreeMap;

use pdfcer_model::content::ContentStream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_model::span::ByteSpan;
use pdfcer_session::session::SessionCore;

use super::ObjectEditError;
use super::clip_annot::clip_annotation;
use super::host::ObjectHost;
use super::surgery::{
    decompose_current, form_leaf_at, form_model, form_resources, leaf_siblings, resolve_objects,
};
use crate::clip::{self, ClipBinding, ClipItem};
use crate::{
    Bounds, CLIP_VERSION_PRE_ANCHORS, ClipAnnotation, ClipObject, ObjectClip, PageObjects, Point,
    VectorEditError, VectorObject,
};

/// The content half of a clip under construction.
struct ClipContent {
    objects: BTreeMap<u32, ClipObject>,
    mapping: BTreeMap<ObjId, u32>,
    next: u32,
    items: Vec<ClipItem>,
    bbox: Bounds,
}

impl Default for ClipContent {
    fn default() -> Self {
        Self {
            objects: BTreeMap::new(),
            mapping: BTreeMap::new(),
            next: 1,
            items: Vec::new(),
            bbox: Bounds::EMPTY,
        }
    }
}

/// Whether some ce dimension in `clip` is anchored.
#[must_use]
pub fn clip_carries_anchors(clip: &ObjectClip) -> bool {
    carries_anchors(&clip.annotations)
}

fn carries_anchors(annotations: &[ClipAnnotation]) -> bool {
    annotations
        .iter()
        .any(|a| matches!(a, ClipAnnotation::Dimension { anchors, .. } if !anchors.is_empty()))
}

/// Clear every ce dimension's `source` when no ce dimension in the clip is
/// anchored: the ids exist only to re-point anchors.
pub fn drop_unused_sources(annotations: &mut [ClipAnnotation]) {
    if carries_anchors(annotations) {
        return;
    }
    for a in annotations {
        if let ClipAnnotation::Dimension { source, .. } = a {
            *source = None;
        }
    }
}

/// The page, its current content and its decomposition: the same one the
/// editing verbs run, so an index means one thing.
fn decompose_for_read(
    core: &SessionCore,
    page_index: usize,
) -> Result<(Page, ContentStream, PageObjects), ObjectEditError> {
    let pages = page_tree::pages_in(core)?;
    let count = pages.len();
    let page = pages
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count,
        })?
        .clone();
    if page.contents.is_empty() {
        return Err(ObjectEditError::VectorEditNoContents { page_index });
    }
    let stream = ContentStream::from_page(&core.view(), &page)
        .map_err(ObjectEditError::VectorEditContent)?;
    let model = decompose_current(core, &stream, &page.resources);
    Ok((page, stream, model))
}

/// Copy page objects and annotations to a clip.
///
/// # Errors
///
/// A stale index, or a resource the selection uses that does not resolve.
pub fn copy_selection(
    core: &SessionCore,
    page_index: usize,
    object_indices: &[usize],
    annotation_indices: &[usize],
) -> Result<ObjectClip, ObjectEditError> {
    // The page id comes from the page tree, not a decomposition: copying
    // annotations must work on a page with no content stream.
    let slots = page_tree::page_slots(core)?;
    let page_id = slots
        .get(page_index)
        .ok_or(ObjectEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;

    let mut content = ClipContent::default();
    if !object_indices.is_empty() {
        let (page, stream, model) = decompose_for_read(core, page_index)?;
        let objs = resolve_objects(&model, object_indices)?;
        clip_content(core, &stream, &page.resources, &objs, &mut content)?;
    }
    let mut bbox = content.bbox;

    let mut annotations = Vec::with_capacity(annotation_indices.len());
    let mut replies_unthreaded = 0u64;
    if !annotation_indices.is_empty() {
        let all = pdfcer_annot::annot::page_annotations(core, page_id);
        let count = all.len();
        for &i in annotation_indices {
            let annot = all
                .get(i)
                .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })?;
            if let Some(rect) = annot.rect {
                bbox = bbox.union(Bounds {
                    min: Point::new(rect.llx, rect.lly),
                    max: Point::new(rect.urx, rect.ury),
                });
            }
            let clipped = clip_annotation(core, annot)?;
            // `/IRT` is stripped on every carried kind (it names a source
            // object); count the links that loses so the paste can say so.
            if annot.in_reply_to.is_some() && !matches!(clipped, ClipAnnotation::Unsupported { .. })
            {
                replies_unthreaded = replies_unthreaded.saturating_add(1);
            }
            annotations.push(clipped);
        }
    }
    drop_unused_sources(&mut annotations);

    // A clip carrying no ce-dimension text override is still written at
    // version 2, so it pastes into older builds (`ObjectClip::needed_version`);
    // the reply count needs version 5 only when non-zero.
    let version = ObjectClip::needed_version(&annotations).max(if replies_unthreaded > 0 {
        CLIP_VERSION_PRE_ANCHORS
    } else {
        0
    });
    Ok(ObjectClip::from_parts(
        version,
        content.items,
        content.objects,
        bbox,
        annotations,
        replies_unthreaded,
    ))
}

/// Copy leaves of one placed form XObject to a clip.
///
/// # Errors
///
/// [`ObjectEditError::FormLeafOutOfRange`] (also for an empty selection),
/// [`ObjectEditError::FormLeafSelectionSpansForms`], or an unresolved
/// resource name.
pub fn copy_objects_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
) -> Result<ObjectClip, ObjectEditError> {
    let siblings = leaf_siblings::<H, ObjectEditError>(host, page_index, leaf_indices)?;
    let Some(&first) = leaf_indices.first() else {
        return Err(ObjectEditError::FormLeafOutOfRange { index: 0, count: 0 });
    };
    let (leaf, form_id) = form_leaf_at::<H, ObjectEditError>(host, page_index, first)?;
    let core = host.core();
    let stream = ContentStream::from_form(&core.view(), form_id)
        .map_err(ObjectEditError::VectorEditContent)?;
    let Some(Object::Stream(form_stream)) = core.value(form_id) else {
        return Err(ObjectEditError::NotADictionary {
            id: form_id,
            key: "Subtype",
        });
    };
    let form_dict = form_stream.dict.clone();
    let model = form_model(core, page_index, &stream, &form_dict, &leaf);
    let objs = resolve_objects(&model, &siblings)?;
    let resources = form_resources(core, page_index, &form_dict);
    let mut content = ClipContent::default();
    clip_content(core, &stream, &resources, &objs, &mut content)?;
    Ok(ObjectClip::from_parts(
        ObjectClip::needed_version(&[]),
        content.items,
        content.objects,
        content.bbox,
        Vec::new(),
        0,
    ))
}

/// Capture `objs` (decomposed from `stream`) as clip items, importing every
/// resource their bytes or prelude name from `resources`.
fn clip_content(
    core: &SessionCore,
    stream: &ContentStream,
    resources: &Dict,
    objs: &[&VectorObject],
    out: &mut ClipContent,
) -> Result<(), ObjectEditError> {
    // Every resource category resolved ONCE, not per name per object.
    let resolved: BTreeMap<Vec<u8>, Dict> = clip::RESOURCE_CATEGORIES
        .iter()
        .filter_map(|category| {
            resources
                .get(category)
                .map(|o| core.resolve(o))
                .and_then(Object::as_dict)
                .map(|d| ((*category).to_vec(), d.clone()))
        })
        .collect();
    for &obj in objs {
        let item = capture_item(core, stream, &resolved, obj, out)?;
        out.bbox = out.bbox.union(obj.page_bbox());
        out.items.push(item);
    }
    Ok(())
}

fn capture_item(
    core: &SessionCore,
    stream: &ContentStream,
    resolved: &BTreeMap<Vec<u8>, Dict>,
    obj: &VectorObject,
    out: &mut ClipContent,
) -> Result<ClipItem, ObjectEditError> {
    let span = obj.bytes();
    let bytes = stream
        .buf
        .get(span.start..span.end())
        .unwrap_or_default()
        .to_vec();
    // The PRELUDE: state the object depends on but does not establish in its
    // own bytes. Its names bind like the item's.
    let prelude = clip::item_prelude(obj, &bytes);
    let mut sites = clip::name_sites(&bytes)?;
    sites.extend(clip::name_sites(&prelude)?);
    let mut bindings = Vec::new();
    for site in sites {
        let Some(entry) = resolved
            .get(&site.category)
            .and_then(|sub| sub.get(&site.name))
        else {
            return Err(clip::ClipError::UnresolvedResource {
                category: String::from_utf8_lossy(&site.category).into_owned(),
                name: String::from_utf8_lossy(&site.name).into_owned(),
            }
            .into());
        };
        let object = clip_import(core, entry, out);
        bindings.push(ClipBinding::new(site.category, site.name, object));
    }
    bindings.sort();
    bindings.dedup();
    Ok(ClipItem::from_parts(
        bytes,
        clip::item_ctm(obj),
        clip::item_kind(obj),
        obj.page_bbox(),
        bindings,
        prelude,
    ))
}

/// Copy one object and everything it references into the clip's owned graph
/// at clip-local numbers; the clipboard twin of an import. A resource
/// reachable twice is copied once, and the mapping entry is inserted before
/// the children are walked so a resource that refers back to its own
/// container terminates.
fn clip_import(core: &SessionCore, entry: &Object, out: &mut ClipContent) -> u32 {
    let Some(id) = entry.as_reference() else {
        // A DIRECT resource value (legal, and common for a small
        // `/ExtGState`) has no identity: it gets a clip-local one.
        let clip_id = out.next;
        out.next = out.next.saturating_add(1);
        let value = clip_value(core, entry, out);
        out.objects.insert(clip_id, ClipObject::new(value, None));
        return clip_id;
    };
    if let Some(existing) = out.mapping.get(&id) {
        return *existing;
    }
    let clip_id = out.next;
    out.next = out.next.saturating_add(1);
    out.mapping.insert(id, clip_id);

    let Some(owned) = core.value(id).cloned() else {
        // §7.3.10: a dangling reference is not an error; it is null.
        out.objects
            .insert(clip_id, ClipObject::new(Object::Null, None));
        return clip_id;
    };
    let (value, payload) = match &owned {
        Object::Stream(stream) => {
            let dict = clip_dict(core, &stream.dict, out);
            let bytes = core.view().slice(stream.data_span).unwrap_or(&[]).to_vec();
            (
                Object::Stream(Stream {
                    dict,
                    // Meaningless by construction — see `ClipObject::value`.
                    data_span: ByteSpan::new(0, bytes.len()),
                }),
                Some(bytes),
            )
        }
        other => (clip_value(core, other, out), None),
    };
    out.objects.insert(clip_id, ClipObject::new(value, payload));
    clip_id
}

/// Deep-copy a value, replacing every reference with a clip-local one.
fn clip_value(core: &SessionCore, value: &Object, out: &mut ClipContent) -> Object {
    match value {
        // Clip-local ids live in generation 0 by construction.
        Object::Reference(_) => Object::Reference(ObjId::new(clip_import(core, value, out), 0)),
        Object::Array(items) => {
            Object::Array(items.iter().map(|i| clip_value(core, i, out)).collect())
        }
        Object::Dict(dict) => Object::Dict(clip_dict(core, dict, out)),
        other => other.clone(),
    }
}

fn clip_dict(core: &SessionCore, dict: &Dict, out: &mut ClipContent) -> Dict {
    let mut copied = Dict::new();
    for (key, value) in dict.iter() {
        // `/Parent` is a back-pointer into the source page tree: it means
        // nothing here and would drag the whole document along.
        if key.as_bytes() == b"Parent" {
            continue;
        }
        copied.insert(key.clone(), clip_value(core, value, out));
    }
    copied
}
