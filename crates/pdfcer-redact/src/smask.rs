//! Soft-mask group surgery for redaction (ISO 32000-1 §11.6.5.2, Table 144).
//!
//! A `gs` whose ExtGState sets `/SMask` to a dictionary with a group `/G`
//! establishes that group as the current soft mask. Its coordinate system is
//! the group's `/Matrix` concatenated with the CTM at the moment of the `gs`
//! (§11.6.5.2), and it is painted in the graphics state in force there, less
//! the three parameters §11.6.6 resets on entering a group (blend mode,
//! alpha constants, soft mask), none of which moves content. When the
//! group's clipped extent meets a region the surgeon runs over the group's
//! content exactly as over a form XObject's ([`crate::form`]).
//!
//! Policy for a shared group follows the form path's copy-on-write: a hit
//! is written to a COPY (a fresh group stream, a soft-mask dictionary naming
//! it and an ExtGState naming that), bound under a fresh `/ExtGState` name
//! in the enclosing resources, and the `gs` operand is renamed. Every other
//! `gs` naming the original keeps it; `form::retire_originals` then empties
//! an original group whose every counted use (`uses`) was copied, because
//! the full rewrite keeps unreferenced objects.
//!
//! A group the walk cannot reach (nested deeper than
//! [`MAX_FORM_DEPTH`], painted inside itself, an undecodable stream or a
//! `/G` with no object number) is not cut; it is counted in
//! `Gaps::soft_masks` and disclosed.

use super::form::{self, FormRewrite, ImagePass, MAX_FORM_DEPTH};
use super::gaps::finite;
use super::{ContentTokenKind, Dict, Document, Edit, Name, ObjId, Object, Surgeon};
use crate::content::{ContentStream, Operation};
use crate::image::{self, Allocator, ImageHit};
use crate::writer::DirtySet;
use std::collections::BTreeMap;

/// A redacted soft-mask placement: the ExtGState copy to bind under `name`.
pub(super) struct MaskRewrite {
    name: Vec<u8>,
    /// The original ExtGState and soft-mask dictionaries.
    state: Dict,
    mask: Dict,
    /// The group's copy.
    group: FormRewrite,
}

/// The ExtGState a `gs` names, resolved down to its soft-mask group.
struct Found<'d> {
    state: &'d Dict,
    mask: &'d Dict,
    id: Option<ObjId>,
    group: &'d crate::object::Stream,
}

impl<'a> Surgeon<'a> {
    /// `gs`: when its ExtGState's soft-mask group meets a region, redact the
    /// group in a copy and rename the operand to it.
    pub(super) fn soft_mask_op(&mut self, op: &Operation<'_>) {
        if self.regions.is_empty() {
            return;
        }
        let Some(name) = op.operands.first().and_then(|t| match &t.kind {
            ContentTokenKind::Operand(o) => o.as_name().map(|n| n.as_bytes().to_vec()),
            _ => None,
        }) else {
            return;
        };
        let Some(found) = self.mask_group(&name) else {
            return;
        };
        let placement = form::form_matrix(self.doc, &found.group.dict).mul(self.ctm);
        let extent = form::page_extent(self.doc, &found.group.dict, placement);
        let Some(area) = form::visible(self.clip_bbox, extent) else {
            return;
        };
        if let Some(b) = area.filter(|b| finite(*b)) {
            self.gaps.reach(b);
        }
        if !form::meets_any(self.regions, area) {
            return;
        }
        let reachable =
            |id: &ObjId| self.forms.depth < MAX_FORM_DEPTH && !self.forms.active.contains(&id.num);
        let Some(id) = found.id.filter(reachable) else {
            self.gaps.soft_masks += 1;
            return;
        };
        let Ok(stream) = ContentStream::from_form(&self.doc.view(), id) else {
            self.gaps.soft_masks += 1;
            return;
        };
        let (state, mask) = (found.state.clone(), found.mask.clone());
        let resources = self.form_resources(&found.group.dict);
        let mut child = Surgeon::new(self.doc, &resources, self.regions);
        child.inherit(self, placement, area, id);
        for op in stream.operations() {
            child.operation(&op, &stream.buf);
        }
        child.marked_close_all();
        let showing = child.shows_over_region();
        let view = self.doc.view();
        let image_hits: Vec<ImageHit> = child
            .image_hits
            .iter()
            .filter(|h| image::placement_covers_cells(&view, h, self.regions))
            .cloned()
            .collect();
        let (edits, children, masks) = self.absorb_child(child, &resources, &stream.buf);
        if edits.is_empty() && children.is_empty() && image_hits.is_empty() && masks.is_empty() {
            return;
        }
        let fresh = self.fresh_state_name(id);
        let mut bytes = Vec::with_capacity(fresh.len() + 4);
        bytes.push(b'/');
        bytes.extend_from_slice(&fresh);
        bytes.extend_from_slice(b" gs");
        let (start, end) = op.byte_range();
        self.edits.push(Edit { start, end, bytes });
        self.gaps.soft_masks_redacted += 1;
        self.gaps.soft_masks_showing += u64::from(showing);
        self.forms.masks.push(MaskRewrite {
            name: fresh.clone(),
            state,
            mask,
            group: FormRewrite {
                name: fresh,
                source: id,
                buf: stream.buf,
                edits,
                image_hits,
                resources,
                children,
                masks,
            },
        });
    }

    /// The soft-mask group named by `gs`'s operand: `/ExtGState /<name>
    /// /SMask /G` (Table 58, Table 144). `None` for `/SMask /None` or any
    /// unresolvable step.
    fn mask_group(&self, name: &[u8]) -> Option<Found<'a>> {
        let states = self.doc.resolve(self.resources.get(b"ExtGState")?);
        let state = self.doc.resolve(states.as_dict()?.get(name)?).as_dict()?;
        let mask = self.doc.resolve(state.get(b"SMask")?).as_dict()?;
        let g = mask.get(b"G")?;
        match self.doc.resolve(g) {
            Object::Stream(group) => Some(Found {
                state,
                mask,
                id: g.as_reference(),
                group,
            }),
            _ => None,
        }
    }

    /// Whether this (group) surgeon met a region with text or images, or
    /// with a soft mask it could not walk.
    fn shows_over_region(&self) -> bool {
        self.glyphs_removed > 0
            || self.gaps.unmeasured > 0
            || !self.image_hits.is_empty()
            || !self.forms.images.is_empty()
            || self.gaps.soft_masks + self.gaps.soft_masks_showing > 0
    }

    /// An `/ExtGState` name unused by this content's resources and by the
    /// copies already bound beside it.
    fn fresh_state_name(&self, id: ObjId) -> Vec<u8> {
        let taken = self
            .resources
            .get(b"ExtGState")
            .map(|o| self.doc.resolve(o))
            .and_then(Object::as_dict);
        let mut k = self.forms.masks.len();
        loop {
            k += 1;
            let name = format!("pdfceRdM{}_{k}", id.num).into_bytes();
            let clash = taken.is_some_and(|d| d.get(&name).is_some())
                || self.forms.masks.iter().any(|m| m.name == name);
            if !clash {
                return name;
            }
        }
    }
}

/// Create the copies for `masks` (each group's own nested copies first) and
/// return the `/ExtGState` name → ExtGState bindings for the enclosing
/// resources. `made` counts group copies per original, for
/// `form::retire_originals`.
pub(super) fn materialise(
    doc: &Document,
    masks: Vec<MaskRewrite>,
    alloc_: &mut Allocator<'_>,
    dirty: &mut DirtySet,
    made: &mut BTreeMap<ObjId, usize>,
    img: &mut ImagePass<'_, '_>,
) -> Dict {
    let mut bindings = Dict::new();
    for m in masks {
        let made_group = form::materialise(doc, vec![m.group], alloc_, dirty, made, img);
        let Some((_, group)) = made_group.iter().next() else {
            continue;
        };
        let mut mask = m.mask;
        mask.insert(Name::from(b"G"), group.clone());
        let mut state = m.state;
        state.insert(Name::from(b"SMask"), Object::Dict(mask));
        bindings.insert(Name::from(m.name.as_slice()), Object::Dict(state));
    }
    bindings
}

/// Merge `states` into `resources`' `/ExtGState` dictionary, written direct.
pub(super) fn bind(doc: &Document, resources: &mut Dict, states: &Dict) {
    if states.is_empty() {
        return;
    }
    let mut merged = resources
        .get(b"ExtGState")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    for (n, v) in states.iter() {
        merged.insert(n.clone(), v.clone());
    }
    resources.insert(Name::from(b"ExtGState"), Object::Dict(merged));
}

/// Bind `states` on a rewritten page dictionary. The page's own
/// `/Resources` is copied direct, or the effective (inherited) set when it
/// has none, as `rewrite_page_dict` does for image clones (§7.7.3.4).
pub(super) fn bind_page(doc: &Document, page: &mut Dict, states: &Dict, effective: &Dict) {
    if states.is_empty() {
        return;
    }
    let mut resources = page
        .get(b"Resources")
        .map(|o| doc.resolve(o))
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_else(|| effective.clone());
    bind(doc, &mut resources, states);
    page.insert(Name::from(b"Resources"), Object::Dict(resources));
}
