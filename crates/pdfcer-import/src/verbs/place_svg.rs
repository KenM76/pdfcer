//! Placing an imported SVG ([`crate::svg_import`]) as vector content: drawn
//! into page content, or as a `/Stamp` annotation's appearance.

use std::collections::HashMap;

use super::place::{
    PlaceGate, PlaceHost, alloc, commit_drawn_form, commit_stamp, created, int, normalised, page_at,
};
use crate::svg_import::{ImportedSvg, SvgImportNotes, SvgObject};
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

/// What an SVG placement wrote.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct PlacedSvg {
    /// The Form XObject holding the drawing (`/BBox [0 0 w h]` in SVG px).
    pub form_id: ObjId,
    /// The appended page content stream that invokes the form (a content
    /// placement only).
    pub content_id: Option<ObjId>,
    /// The `/Stamp` annotation (a stamp placement only).
    pub annot_id: Option<ObjId>,
    /// The rectangle the drawing fills, normalised.
    pub rect: Rect,
    /// Horizontal stretch: `rect.width / svg width`, in points per SVG px.
    pub scale_x: f64,
    /// Vertical stretch: `rect.height / svg height`.
    pub scale_y: f64,
    /// The two factors differ: the drawing is squashed or stretched.
    pub distorted: bool,
    /// New objects written, the form and page/annotation edits excluded.
    pub objects_written: usize,
    /// What the import skipped or approximated — the disclosure a shell
    /// shows.
    pub notes: SvgImportNotes,
}

/// Draw `svg` on page `page_index`, stretched to fill `rect`, as a Form
/// XObject (ISO 32000-1 §8.10) invoked from a new content stream appended to
/// the page (§7.8.2), as one [`CommandKind::AddSvg`] command.
///
/// # Errors
///
/// A degenerate `rect`, a refused gate, a page out of range or object
/// numbers exhausted, each as the host's error.
pub fn add_svg<H: PlaceHost>(
    host: &mut H,
    page_index: usize,
    rect: Rect,
    svg: &ImportedSvg,
) -> Result<PlacedSvg, H::Error> {
    let rect = normalised(rect)?;
    host.check_gate(PlaceGate::Content)?;
    let slots = host.page_slots()?;
    let page_id = page_at(&slots, page_index)?;
    let mut objects = Vec::new();
    let form_id = stage_svg_objects(host, svg, &mut objects)?;
    let objects_written = objects.len().saturating_sub(1);
    let (sx, sy) = scales(svg, rect);
    let content_id = commit_drawn_form(
        host,
        CommandKind::AddSvg,
        (page_id, &slots),
        form_id,
        [sx, sy, rect.llx, rect.lly],
        objects,
    )?;
    Ok(placed(
        form_id,
        (Some(content_id), None),
        rect,
        (sx, sy),
        objects_written,
        svg,
    ))
}

/// Place `svg` as a `/Stamp` annotation (§12.5.6.12) whose `/AP /N` is the
/// drawing's Form XObject; `finish` adds the caller's markup entries to the
/// annotation dictionary.
///
/// # Errors
///
/// As [`add_svg`], with the annotation gate.
pub fn stamp_svg<H: PlaceHost>(
    host: &mut H,
    page_index: usize,
    rect: Rect,
    svg: &ImportedSvg,
    finish: impl FnOnce(&mut Dict),
) -> Result<PlacedSvg, H::Error> {
    let rect = normalised(rect)?;
    host.check_gate(PlaceGate::Stamp)?;
    let slots = host.page_slots()?;
    let page_id = page_at(&slots, page_index)?;
    let mut objects = Vec::new();
    let form_id = stage_svg_objects(host, svg, &mut objects)?;
    let objects_written = objects.len().saturating_sub(1);
    let annot_id = commit_stamp(host, (page_id, &slots), form_id, rect, objects, finish)?;
    Ok(placed(
        form_id,
        (None, Some(annot_id)),
        rect,
        scales(svg, rect),
        objects_written,
        svg,
    ))
}

/// Number the import's objects into this document and stage them; returns
/// the root form's id.
fn stage_svg_objects<H: PlaceHost>(
    host: &mut H,
    svg: &ImportedSvg,
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, H::Error> {
    let mut ids: HashMap<ObjId, ObjId> = HashMap::with_capacity(svg.objects().len());
    let mut numbered = Vec::with_capacity(svg.objects().len());
    for (i, obj) in svg.objects().iter().enumerate() {
        let local = local_id(i);
        let id = match obj {
            SvgObject::Image(img) => host.stage_image_xobject(img, objects)?.0,
            SvgObject::Dict(_) | SvgObject::Stream { .. } => alloc(host)?,
        };
        ids.insert(local, id);
        numbered.push(id);
    }
    for (obj, id) in svg.objects().iter().zip(numbered) {
        let after = match obj {
            SvgObject::Image(_) => continue,
            SvgObject::Dict(d) => Object::Dict(remap_dict(d, &ids)),
            SvgObject::Stream { dict, data } => {
                let mut dict = remap_dict(dict, &ids);
                dict.insert(Name::from(b"Length"), int(data.len()));
                Object::Stream(Stream {
                    dict,
                    data_span: host.core_mut().stage_bytes(data),
                })
            }
        };
        objects.push(created(id, after));
    }
    // The root form goes last so `objects.len() - 1` counts the rest.
    let root = ids.get(&svg.root()).copied().unwrap_or(svg.root());
    if let Some(pos) = objects.iter().position(|w| w.id == root) {
        let w = objects.remove(pos);
        objects.push(w);
    }
    Ok(root)
}

fn local_id(index: usize) -> ObjId {
    ObjId::new(
        u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX),
        0,
    )
}

fn scales(svg: &ImportedSvg, rect: Rect) -> (f64, f64) {
    let (w, h) = svg.size_px();
    (rect.width() / w, rect.height() / h)
}

fn placed(
    form_id: ObjId,
    (content_id, annot_id): (Option<ObjId>, Option<ObjId>),
    rect: Rect,
    (scale_x, scale_y): (f64, f64),
    objects_written: usize,
    svg: &ImportedSvg,
) -> PlacedSvg {
    PlacedSvg {
        form_id,
        content_id,
        annot_id,
        rect,
        scale_x,
        scale_y,
        distorted: (scale_x - scale_y).abs() > 1e-6 * scale_x.abs().max(scale_y.abs()),
        objects_written,
        notes: svg.notes().clone(),
    }
}

fn remap_dict(d: &Dict, ids: &HashMap<ObjId, ObjId>) -> Dict {
    let mut out = Dict::new();
    for (k, v) in d.iter() {
        out.insert(k.clone(), remap(v, ids));
    }
    out
}

/// Importer objects nest only a few levels (pattern → shading → function
/// array), so this recursion is bounded by construction.
fn remap(o: &Object, ids: &HashMap<ObjId, ObjId>) -> Object {
    match o {
        Object::Reference(r) => Object::Reference(ids.get(r).copied().unwrap_or(*r)),
        Object::Array(a) => Object::Array(a.iter().map(|v| remap(v, ids)).collect()),
        Object::Dict(d) => Object::Dict(remap_dict(d, ids)),
        other => other.clone(),
    }
}
