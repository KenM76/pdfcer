//! The use census: how many times each image, form XObject and soft-mask
//! group is painted anywhere in the document. Copy-on-write versus
//! tombstone and form or group retirement read it.

use crate::content::{ContentStream, ContentTokenKind};
use crate::document::Document;
use crate::object::{Dict, ObjId, Object};
use crate::page_tree::Page;
use crate::view::DocumentView;
use std::collections::BTreeMap;

/// Form-recursion ceiling for the use census (ARCHITECTURE.md §10). Deeper
/// nesting is counted as unresolved, which biases the census toward
/// "shared" — the safe direction, since a shared image is cloned rather
/// than cleared in place.
const MAX_FORM_DEPTH: usize = 32;

/// A census of how many times each image, form XObject or soft-mask group
/// is painted anywhere in the document — page content, form XObjects and
/// soft-mask groups (recursively, a group once per `gs` that sets it) and
/// annotation appearance streams.
///
/// The count is what decides copy-on-write versus tombstone (module docs,
/// rule 5). A use the census cannot see (an undecodable form, nesting past
/// [`MAX_FORM_DEPTH`](pdfcer_model::content::MAX_FORM_DEPTH)) is recorded as an extra use of *every* image that
/// form's resources name, and every tiling pattern a page's resources name
/// is walked as if painted, so the misses bias toward "shared", which is
/// the safe direction: a needless clone costs bytes, a needless tombstone
/// blanks an unmarked placement.
pub fn image_use_census(doc: &Document, pages: &[Page]) -> BTreeMap<ObjId, usize> {
    let view = doc.view();
    let mut uses: BTreeMap<ObjId, usize> = BTreeMap::new();
    for page in pages {
        if let Ok(stream) = ContentStream::from_page(&view, page) {
            let mut active = Vec::new();
            count_uses(
                doc,
                &view,
                &stream,
                &page.resources,
                &page.resources,
                0,
                &mut active,
                &mut uses,
            );
        } else {
            count_all_named(doc, &page.resources, &mut uses);
        }
        // Tiling patterns (§8.7.3) are content streams with their own
        // resources, painted by `scn`/`SCN` rather than `Do`. Every pattern
        // the page's resources name is walked as if painted once — an
        // over-count, which is the safe direction (see the doc comment).
        if let Some(patterns) = page
            .resources
            .get(b"Pattern")
            .map(|o| doc.resolve(o))
            .and_then(Object::as_dict)
        {
            for (_n, v) in patterns.iter() {
                if let Object::Reference(id) = v {
                    *uses.entry(*id).or_insert(0) += 1;
                    let mut active = Vec::new();
                    walk_form(
                        doc,
                        &view,
                        *id,
                        &page.resources,
                        &page.resources,
                        0,
                        &mut active,
                        &mut uses,
                    );
                }
            }
        }
        count_annotations(doc, &view, page, &mut uses);
    }
    uses
}

/// Count each appearance stream of `page`'s annotations, and what it paints.
fn count_annotations(
    doc: &Document,
    view: &DocumentView<'_>,
    page: &Page,
    uses: &mut BTreeMap<ObjId, usize>,
) {
    // Annotation appearance streams are forms with their own resources.
    let Some(annots) = doc
        .get(page.id)
        .and_then(|io| io.value.as_dict())
        .and_then(|d| d.get(b"Annots"))
        .map(|o| doc.resolve(o))
        .and_then(Object::as_array)
    else {
        return;
    };
    for entry in annots {
        let Some(dict) = doc.resolve(entry).as_dict() else {
            continue;
        };
        let Some(ap) = dict
            .get(b"AP")
            .map(|o| doc.resolve(o))
            .and_then(Object::as_dict)
        else {
            continue;
        };
        let mut streams: Vec<ObjId> = Vec::new();
        for (_k, v) in ap.iter() {
            match v {
                Object::Reference(id) => streams.push(*id),
                Object::Dict(states) => {
                    for (_s, sv) in states.iter() {
                        if let Object::Reference(id) = sv {
                            streams.push(*id);
                        }
                    }
                }
                _ => {}
            }
        }
        for id in streams {
            *uses.entry(id).or_insert(0) += 1;
            let mut active = Vec::new();
            walk_form(
                doc,
                view,
                id,
                &page.resources,
                &page.resources,
                0,
                &mut active,
                uses,
            );
        }
    }
}

/// Count every image, form and soft-mask group `resources` names, once
/// each — the fallback when a content stream cannot be read.
fn count_all_named(doc: &Document, resources: &Dict, uses: &mut BTreeMap<ObjId, usize>) {
    let xobjects = resources
        .get(b"XObject")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict);
    for (_n, v) in xobjects.into_iter().flat_map(Dict::iter) {
        if let Object::Reference(id) = v {
            *uses.entry(*id).or_insert(0) += 1;
        }
    }
    let states = doc
        .resolve(resources.get(b"ExtGState").unwrap_or(&Object::Null))
        .as_dict();
    for (name, _) in states.into_iter().flat_map(Dict::iter) {
        if let Some(id) = mask_group_id(doc, resources, name.as_bytes()) {
            *uses.entry(id).or_insert(0) += 1;
        }
    }
}

/// The soft-mask group `/ExtGState /<name> /SMask /G` of `resources`
/// (ISO 32000-1 Table 58, Table 144), when it is an indirect stream.
pub(crate) fn mask_group_id(doc: &Document, resources: &Dict, name: &[u8]) -> Option<ObjId> {
    let states = doc.resolve(resources.get(b"ExtGState")?).as_dict()?;
    let state = doc.resolve(states.get(name)?).as_dict()?;
    let mask = doc.resolve(state.get(b"SMask")?).as_dict()?;
    let g = mask.get(b"G")?.as_reference()?;
    matches!(doc.resolve(mask.get(b"G")?), Object::Stream(_)).then_some(g)
}

/// Recurse into a form XObject by id.
#[allow(clippy::too_many_arguments)]
fn walk_form(
    doc: &Document,
    view: &DocumentView<'_>,
    id: ObjId,
    page_resources: &Dict,
    enclosing: &Dict,
    depth: usize,
    active: &mut Vec<u32>,
    uses: &mut BTreeMap<ObjId, usize>,
) {
    let Some(Object::Stream(form)) = view.graph().value(id) else {
        return;
    };
    let own = doc
        .resolve(form.dict.get(b"Resources").unwrap_or(&Object::Null))
        .as_dict()
        .filter(|d| !d.is_empty())
        .cloned();
    let resources = own.unwrap_or_else(|| {
        if page_resources.is_empty() {
            enclosing.clone()
        } else {
            page_resources.clone()
        }
    });
    if depth >= MAX_FORM_DEPTH || active.contains(&id.num) {
        count_all_named(doc, &resources, uses);
        return;
    }
    let inner = view
        .slice(form.data_span)
        .and_then(|raw| crate::filters::decode_stream(&form.dict, raw).ok())
        .and_then(|decoded| ContentStream::parse(decoded).ok());
    let Some(inner) = inner else {
        count_all_named(doc, &resources, uses);
        return;
    };
    active.push(id.num);
    count_uses(
        doc,
        view,
        &inner,
        page_resources,
        &resources,
        depth + 1,
        active,
        uses,
    );
    active.pop();
}

/// Count the `Do` uses in one content stream, recursing into forms.
#[allow(clippy::too_many_arguments)]
fn count_uses(
    doc: &Document,
    view: &DocumentView<'_>,
    stream: &ContentStream,
    page_resources: &Dict,
    enclosing: &Dict,
    depth: usize,
    active: &mut Vec<u32>,
    uses: &mut BTreeMap<ObjId, usize>,
) {
    for op in stream.operations() {
        let operator = op.operator_name(&stream.buf);
        if operator != Some(b"Do") && operator != Some(b"gs") {
            continue;
        }
        let Some(name) = op
            .operands
            .first()
            .and_then(|t| match &t.kind {
                ContentTokenKind::Operand(o) => o.as_name(),
                _ => None,
            })
            .map(|n| n.as_bytes().to_vec())
        else {
            continue;
        };
        // Forms and soft-mask groups are counted too: the redaction form
        // surgery empties an original only when every use was copied.
        let found = if operator == Some(b"gs") {
            mask_group_id(doc, enclosing, &name).map(|id| (id, true))
        } else {
            xobject_use(doc, view, enclosing, &name)
        };
        let Some((id, walk)) = found else {
            continue;
        };
        *uses.entry(id).or_insert(0) += 1;
        if walk {
            walk_form(
                doc,
                view,
                id,
                page_resources,
                enclosing,
                depth,
                active,
                uses,
            );
        }
    }
}

/// The image or form XObject `name` in `enclosing`, and whether it is a
/// form (whose content is walked).
fn xobject_use(
    doc: &Document,
    view: &DocumentView<'_>,
    enclosing: &Dict,
    name: &[u8],
) -> Option<(ObjId, bool)> {
    let id = doc
        .resolve(enclosing.get(b"XObject")?)
        .as_dict()?
        .get(name)?
        .as_reference()?;
    let Some(Object::Stream(xobj)) = view.graph().value(id) else {
        return None;
    };
    match doc
        .resolve(xobj.dict.get(b"Subtype")?)
        .as_name()?
        .as_bytes()
    {
        b"Image" => Some((id, false)),
        b"Form" => Some((id, true)),
        _ => None,
    }
}
