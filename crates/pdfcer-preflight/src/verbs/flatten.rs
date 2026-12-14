//! The write side of transparency flattening that touches only the session
//! base: switching a resource tree's transparency off copy-on-write, the
//! raster-patch image and the report rows (ISO 32000-2 §11).

use std::collections::{BTreeMap, BTreeSet};

use super::{Claims, ObjectNumbersExhausted};
use crate::transparency::{
    self, FlattenMode, FlattenTransparencyReport, FlattenedPage, PageFlattenReport, RasterPatch,
    TransparencyUse,
};
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;

/// Each original object's opaque replacement (`None`: it needed none), and
/// the objects being replaced right now, so a cycle stops.
#[derive(Default, Debug)]
pub struct Neutral {
    done: BTreeMap<ObjId, Option<ObjId>>,
    open: BTreeSet<ObjId>,
}

impl<H: SessionHost + ?Sized> Claims<'_, H> {
    /// A new stream holding `data` Flate-compressed (§7.4.4), or as is
    /// when compression fails.
    pub fn flate_stream(
        &mut self,
        mut dict: Dict,
        data: &[u8],
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, ObjectNumbersExhausted> {
        match pdfcer_session::save::flate_encode_for_save(data) {
            Some(packed) => {
                dict.insert(
                    Name::from(b"Filter"),
                    Object::Name(Name::from(b"FlateDecode")),
                );
                self.new_stream(dict, &packed, objects)
            }
            None => self.new_stream(dict, data, objects),
        }
    }

    /// An 8-bit `DeviceRGB` image XObject for `patch` (§8.9.5).
    pub fn write_patch(
        &mut self,
        patch: &RasterPatch,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, ObjectNumbersExhausted> {
        let mut dict = Dict::new();
        let name = |n: &[u8]| Object::Name(Name::from(n));
        dict.insert(Name::from(b"Type"), name(b"XObject"));
        dict.insert(Name::from(b"Subtype"), name(b"Image"));
        dict.insert(Name::from(b"Width"), Object::Integer(patch.width.into()));
        dict.insert(Name::from(b"Height"), Object::Integer(patch.height.into()));
        dict.insert(Name::from(b"ColorSpace"), name(b"DeviceRGB"));
        dict.insert(Name::from(b"BitsPerComponent"), Object::Integer(8));
        self.flate_stream(dict, &patch.rgb, objects)
    }

    /// `res` with its transparency switched off, or `None` when it has
    /// none. Changed `ExtGState`s become direct opaque copies; changed
    /// XObjects, patterns and Type 3 fonts become new objects.
    pub fn neutral_resources(
        &mut self,
        res: &Dict,
        memo: &mut Neutral,
        depth: usize,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<Option<Dict>, ObjectNumbersExhausted> {
        if depth > transparency::MAX_DEPTH {
            return Ok(None);
        }
        let mut out = res.clone();
        let mut changed = false;
        if let Some(gs) = self.resolved_sub(res, b"ExtGState") {
            let mut next = gs.clone();
            for (name, value) in gs.iter() {
                if let Some(opaque) = self.opaque_gstate(value) {
                    next.insert(name.clone(), Object::Dict(opaque));
                    changed = true;
                }
            }
            out.insert(Name::from(b"ExtGState"), Object::Dict(next));
        }
        for key in [&b"XObject"[..], b"Pattern", b"Font"] {
            let Some(sub) = self.resolved_sub(res, key) else {
                continue;
            };
            let mut next = sub.clone();
            for (name, value) in sub.iter() {
                let Some(id) = value.as_reference() else {
                    continue;
                };
                if let Some(new) =
                    self.neutral_object(id, memo, depth.saturating_add(1), objects)?
                {
                    next.insert(name.clone(), Object::Reference(new));
                    changed = true;
                }
            }
            out.insert(Name(key.to_vec()), Object::Dict(next));
        }
        Ok(changed.then_some(out))
    }

    /// The sub-dictionary `key` of `res`, resolved and cloned.
    fn resolved_sub(&self, res: &Dict, key: &[u8]) -> Option<Dict> {
        let graph = self.core();
        res.get(key)
            .map(|o| graph.resolve(o))
            .and_then(Object::as_dict)
            .cloned()
    }

    /// An opaque copy of the `ExtGState` `value`, or `None` when it sets
    /// no transparency (§11.6.4.4, §11.3.5, §11.6.5.2).
    fn opaque_gstate(&self, value: &Object) -> Option<Dict> {
        let graph = self.core();
        let gs = graph.resolve(value).as_dict()?;
        if transparency::gstate_kinds(graph, gs).is_empty() {
            return None;
        }
        let mut out = gs.clone();
        out.insert(Name::from(b"CA"), Object::Integer(1));
        out.insert(Name::from(b"ca"), Object::Integer(1));
        out.insert(Name::from(b"BM"), Object::Name(Name::from(b"Normal")));
        out.insert(Name::from(b"SMask"), Object::Name(Name::from(b"None")));
        Some(out)
    }

    /// A copy of XObject, pattern or font `id` with its transparency
    /// switched off, or `None` when it needed none (or is being replaced
    /// already, a cycle).
    fn neutral_object(
        &mut self,
        id: ObjId,
        memo: &mut Neutral,
        depth: usize,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<Option<ObjId>, ObjectNumbersExhausted> {
        if let Some(done) = memo.done.get(&id) {
            return Ok(*done);
        }
        if depth > transparency::MAX_DEPTH || !memo.open.insert(id) {
            return Ok(None);
        }
        let value = self.core().resolved(id).clone();
        let (mut dict, span) = match value {
            Object::Stream(s) => (s.dict, Some(s.data_span)),
            Object::Dict(d) => (d, None),
            _ => (Dict::new(), None),
        };
        let mut changed = self.strip_own_transparency(&mut dict);
        if let Some(res) = self.resolved_sub(&dict, b"Resources")
            && let Some(next) = self.neutral_resources(&res, memo, depth, objects)?
        {
            dict.insert(Name::from(b"Resources"), Object::Dict(next));
            changed = true;
        }
        memo.open.remove(&id);
        let replaced = if changed {
            let new = ObjId::new(self.alloc_number()?, 0);
            let after = match span {
                Some(data_span) => Object::Stream(Stream { dict, data_span }),
                None => Object::Dict(dict),
            };
            objects.push(ObjectWrite {
                id: new,
                before: None,
                after: Some(after),
            });
            Some(new)
        } else {
            None
        };
        memo.done.insert(id, replaced);
        Ok(replaced)
    }

    /// Remove what makes this object itself transparent: an image's
    /// `/SMask` and `/SMaskInData` (§11.6.5.3), a form's transparency
    /// `/Group` (§11.6.6), a shading pattern's transparent `/ExtGState`.
    /// True when anything changed.
    fn strip_own_transparency(&self, dict: &mut Dict) -> bool {
        let graph = self.core();
        let subtype = dict.get(b"Subtype").and_then(Object::as_name).cloned();
        let mut changed = false;
        if subtype.as_ref().is_some_and(|n| n.as_bytes() == b"Image") {
            changed |= dict.remove(b"SMask").is_some();
            changed |= dict.remove(b"SMaskInData").is_some();
        }
        if transparency::is_transparency_group(graph, dict.get(b"Group")) {
            dict.remove(b"Group");
            changed = true;
        }
        if let Some(opaque) = dict.get(b"ExtGState").and_then(|g| self.opaque_gstate(g)) {
            dict.insert(Name::from(b"ExtGState"), Object::Dict(opaque));
            changed = true;
        }
        changed
    }
}

/// The report row for a flattened page.
#[must_use]
pub fn page_report(page: usize, found: TransparencyUse, flat: FlattenedPage) -> PageFlattenReport {
    let mut row = PageFlattenReport::untouched(page, found);
    row.mode = Some(flat.mode);
    row.vector_regions = flat.vector_regions;
    row.rasterised = flat.rasterised;
    row.text_runs_outlined = flat.text_runs_outlined;
    row.strokes_outlined = flat.strokes_outlined;
    row.spot_inks = flat.spot_inks;
    row.notes = flat.notes;
    row
}

/// The operator-facing sentences for `report`.
#[must_use]
pub fn disclosures(report: &FlattenTransparencyReport, ppi: f64) -> Vec<String> {
    let mut out = Vec::new();
    for p in &report.pages {
        let n = p.page.saturating_add(1);
        match p.mode {
            None => out.push(format!(
                "page {n}: its content uses no transparency; left untouched"
            )),
            Some(mode) => {
                let how = match mode {
                    FlattenMode::Rebuilt => "redrawn in full",
                    _ => "transparent areas painted over opaquely",
                };
                out.push(format!(
                    "page {n}: {how}; {} vector region(s), {} area(s) rasterised at {ppi} ppi",
                    p.vector_regions,
                    p.rasterised.len()
                ));
            }
        }
        for r in &p.rasterised {
            let rect = r.rect;
            out.push(format!(
                "page {n}: rasterised [{:.1} {:.1} {:.1} {:.1}] ({})",
                rect.llx,
                rect.lly,
                rect.urx,
                rect.ury,
                r.reason.as_str()
            ));
        }
        if p.text_runs_outlined > 0 {
            out.push(format!(
                "page {n}: drew {} text run(s) as outlines",
                p.text_runs_outlined
            ));
        }
        if p.strokes_outlined > 0 {
            out.push(format!(
                "page {n}: drew {} stroke(s) as filled outlines",
                p.strokes_outlined
            ));
        }
        if !p.spot_inks.is_empty() {
            out.push(format!(
                "page {n}: redrew paint in spot ink(s) {} as process colour",
                p.spot_inks.join(", ")
            ));
        }
        if !p.annotations_left.is_empty() {
            out.push(format!(
                "page {n}: left {} annotation(s) that use transparency as they are",
                p.annotations_left.len()
            ));
        }
        if p.found.too_deep > 0 {
            out.push(format!(
                "page {n}: resources nested past {} levels were not checked",
                transparency::MAX_DEPTH
            ));
        }
        out.extend(p.notes.iter().map(|s| format!("page {n}: {s}")));
    }
    if report.changed {
        out.push(
            "an incremental save keeps the transparent original in the previous revision; a full rewrite removes it"
                .to_owned(),
        );
    }
    out
}
