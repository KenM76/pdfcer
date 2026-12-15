//! Scaling pages with everything on them.

use std::collections::{BTreeMap, HashMap, HashSet};

use pdfcer_forms::annot_author::rect_array;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Page, PageSlot};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::boxes::normalize_media_box;
use super::{PageEditError, check_certification, distinct_sorted};
use crate::{scale, scale_patterns};

/// `PageOpsMut::scale_pages`. `ce_annots` names the annotations of the
/// host's ce dimensions, which refuse a scale; it is asked only once there
/// is a page to scale.
pub fn scale_pages<H: SessionHost + ?Sized>(
    host: &mut H,
    indices: &[usize],
    request: &scale::ScaleRequest,
    ce_annots: impl Fn(&H) -> HashSet<ObjId>,
) -> Result<scale::ScaleReport, PageEditError> {
    let core = host.core();
    check_certification(core)?;
    normalize_media_box(page_tree::Rect {
        llx: 0.0,
        lly: 0.0,
        urx: request.width,
        ury: request.height,
    })?;
    let targets = distinct_sorted(indices);
    if targets.is_empty() {
        return Ok(scale::ScaleReport::default());
    }

    let pages = page_tree::pages_in(core)?;
    let slots = page_tree::page_slots(core)?;
    let ce_annots = ce_annots(host);

    let mut work = ScaleWork::new(*request, ce_annots);
    for &index in &targets {
        if let Some(page) = pages.get(index) {
            work.refuse_unmovable_redactions(host.core(), index, page)?;
        }
    }
    for &index in &targets {
        let (page, slot) =
            pages
                .get(index)
                .zip(slots.get(index))
                .ok_or(PageEditError::PageOutOfRange {
                    index,
                    count: pages.len(),
                })?;
        work.scale_page(host.core(), index, page, slot)?;
    }
    work.retarget_destinations(host.core());

    let objects = work.writes(host.core_mut())?;
    apply::commit(
        host,
        Command {
            kind: CommandKind::ScalePages {
                count: work.report.pages.len(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(work.report)
}

/// A scale in progress: nothing reaches the session until
/// [`ScaleWork::writes`].
struct ScaleWork {
    request: scale::ScaleRequest,
    ce_annots: HashSet<ObjId>,
    /// Existing objects rewritten, keyed so a shared object is written once
    /// and later reads see the earlier rewrite.
    pending: BTreeMap<ObjId, Object>,
    /// Shared objects already visited.
    seen: HashSet<ObjId>,
    placements: HashMap<ObjId, scale::PagePlacement>,
    /// Per page with contents: its id, the prefix stream, its `/Contents`.
    contents: Vec<(ObjId, Vec<u8>, Vec<Object>)>,
    patterns: Vec<(ObjId, scale::PagePlacement, scale_patterns::PagePatterns)>,
    report: scale::ScaleReport,
}

/// `o` with one reference followed, seeing this scale's rewrites first.
fn read(core: &SessionCore, pending: &BTreeMap<ObjId, Object>, o: &Object) -> Object {
    match o {
        Object::Reference(r) => pending
            .get(r)
            .or_else(|| core.value(*r))
            .cloned()
            .unwrap_or(Object::Null),
        other => other.clone(),
    }
}

impl ScaleWork {
    fn new(request: scale::ScaleRequest, ce_annots: HashSet<ObjId>) -> Self {
        Self {
            request,
            ce_annots,
            pending: BTreeMap::new(),
            seen: HashSet::new(),
            placements: HashMap::new(),
            contents: Vec::new(),
            patterns: Vec::new(),
            report: scale::ScaleReport::default(),
        }
    }

    /// Plan one page's rewrite.
    fn scale_page(
        &mut self,
        core: &SessionCore,
        index: usize,
        page: &Page,
        slot: &PageSlot,
    ) -> Result<(), PageEditError> {
        let id = page.id;
        let Object::Dict(mut dict) = read(core, &self.pending, &Object::Reference(id)) else {
            return Err(PageEditError::NotADictionary { id, key: "Scale" });
        };
        let annots: Vec<Object> = dict
            .get(b"Annots")
            .map(|a| read(core, &self.pending, a))
            .and_then(|a| a.as_array().map(<[Object]>::to_vec))
            .unwrap_or_default();
        self.refuse_ce_dimensions(index, &annots)?;
        let (source, placement) = self.placement(core, &dict, page)?;
        scale_boxes(&mut dict, slot, placement.target);

        let (annotations, mut measures) =
            self.scale_annotations(core, &mut dict, annots, &placement);
        for (key, is_viewport) in [(&b"VP"[..], true), (b"B", false)] {
            measures += self.scale_regions(core, &mut dict, key, is_viewport, &placement);
        }
        let existing = self.content_items(core, &dict);
        if !existing.is_empty() {
            self.contents
                .push((id, scale::content_prefix(source, &placement), existing));
        }
        let patterns = self.plan_patterns(core, id, &dict, slot, placement);

        self.pending.insert(id, Object::Dict(dict));
        self.placements.insert(id, placement);
        self.report.pages.push(scale::PageScaled::new(
            index,
            source,
            placement,
            self.request.mode,
            annotations,
            measures,
            patterns,
        ));
        Ok(())
    }

    fn refuse_ce_dimensions(&self, index: usize, annots: &[Object]) -> Result<(), PageEditError> {
        let count = annots
            .iter()
            .filter_map(Object::as_reference)
            .filter(|r| self.ce_annots.contains(r))
            .count();
        if count > 0 {
            return Err(PageEditError::ScaleRefusedCeDimensions {
                page_index: index,
                count,
            });
        }
        Ok(())
    }

    /// Refuse a page whose `/Redact` mark could not follow the content
    /// (ISO 32000-2 §12.5.6.23), before any page is rewritten.
    fn refuse_unmovable_redactions(
        &self,
        core: &SessionCore,
        index: usize,
        page: &Page,
    ) -> Result<(), PageEditError> {
        let Object::Dict(dict) = read(core, &self.pending, &Object::Reference(page.id)) else {
            return Ok(());
        };
        let Ok((_, placement)) = self.placement(core, &dict, page) else {
            return Ok(());
        };
        let resolve = |o: &Object| read(core, &self.pending, o);
        let annots = dict.get(b"Annots").map(resolve);
        for entry in annots.as_ref().and_then(Object::as_array).unwrap_or(&[]) {
            let entry = resolve(entry);
            let Some(annot) = entry.as_dict() else {
                continue;
            };
            if scale::is_redact(&resolve, annot)
                && !scale::redaction_moves_in_full(&resolve, annot, &placement)
            {
                return Err(PageEditError::ScaleRefused(
                    crate::ScaleRefusal::Redaction { page_index: index },
                ));
            }
        }
        Ok(())
    }

    /// The page's visible region and where it lands, in its own
    /// `/UserUnit`.
    fn placement(
        &self,
        core: &SessionCore,
        dict: &Dict,
        page: &Page,
    ) -> Result<(page_tree::Rect, scale::PagePlacement), PageEditError> {
        let source = scale::visible_region(page.media_box, page.crop_box).ok_or(
            PageEditError::MediaBoxDegenerate {
                w: page.crop_box.width(),
                h: page.crop_box.height(),
            },
        )?;
        let user_unit = dict
            .get(b"UserUnit")
            .and_then(|o| read(core, &self.pending, o).as_number())
            .filter(|u| u.is_finite() && *u > 0.0)
            .unwrap_or(1.0);
        let request = scale::ScaleRequest {
            width: self.request.width / user_unit,
            height: self.request.height / user_unit,
            ..self.request
        };
        let placement = scale::plan_placement(source, page.rotate, &request).ok_or(
            PageEditError::MediaBoxDegenerate {
                w: self.request.width,
                h: self.request.height,
            },
        )?;
        Ok((source, placement))
    }

    /// Rescale a `/Measure` held in `holder`: an indirect one goes to
    /// `pending` once, a direct one is replaced in place. Returns whether
    /// one was rescaled.
    fn rescale_measure(&mut self, core: &SessionCore, holder: &mut Dict, factor: f64) -> bool {
        let Some(m) = holder.get(b"Measure").cloned() else {
            return false;
        };
        if let Some(mid) = m.as_reference()
            && !self.seen.insert(mid)
        {
            return false;
        }
        let resolved = read(core, &self.pending, &m);
        let Some(md) = resolved.as_dict() else {
            return false;
        };
        let outcome = scale::scale_measure(&|o| read(core, &self.pending, o), md, factor);
        match outcome {
            Err(()) => {
                self.report.geo_measures_unchanged += 1;
                false
            }
            Ok(None) => false,
            Ok(Some(new)) => {
                match m.as_reference() {
                    Some(mid) => {
                        self.pending.insert(mid, Object::Dict(new));
                    }
                    None => holder.insert(Name::from(b"Measure"), Object::Dict(new)),
                }
                true
            }
        }
    }

    /// Move the page's annotations; how many moved and how many measures
    /// were rescaled.
    fn scale_annotations(
        &mut self,
        core: &SessionCore,
        dict: &mut Dict,
        mut annots: Vec<Object>,
        placement: &scale::PagePlacement,
    ) -> (usize, usize) {
        let (mut moved_count, mut measures) = (0, 0);
        let mut direct_changed = false;
        for entry in &mut annots {
            let aid = entry.as_reference();
            if aid.is_some_and(|aid| !self.seen.insert(aid)) {
                continue;
            }
            let resolved = read(core, &self.pending, entry);
            let Some(ad) = resolved.as_dict() else {
                continue;
            };
            let out = scale::transform_annotation(&|o| read(core, &self.pending, o), ad, placement);
            let moved = out.is_some();
            let mut holder = out.unwrap_or_else(|| ad.clone());
            if self.rescale_measure(core, &mut holder, placement.scale) {
                measures += 1;
            }
            if !moved && &holder == ad {
                continue;
            }
            if moved {
                moved_count += 1;
            }
            match aid {
                Some(aid) => {
                    self.pending.insert(aid, Object::Dict(holder));
                }
                None => {
                    *entry = Object::Dict(holder);
                    direct_changed = true;
                }
            }
        }
        if direct_changed {
            self.put_array(dict, b"Annots", annots);
        }
        (moved_count, measures)
    }

    /// Move the page's viewports (`/VP`, Table 265) or article beads (`/B`,
    /// Table 162); how many measures were rescaled.
    fn scale_regions(
        &mut self,
        core: &SessionCore,
        dict: &mut Dict,
        key: &[u8],
        is_viewport: bool,
        placement: &scale::PagePlacement,
    ) -> usize {
        let mut measures = 0;
        let Some(held) = dict.get(key) else {
            return measures;
        };
        let Object::Array(mut items) = read(core, &self.pending, held) else {
            return measures;
        };
        let mut direct = false;
        for item in &mut items {
            let iid = item.as_reference();
            if iid.is_some_and(|i| !self.seen.insert(i)) {
                continue;
            }
            let resolved = read(core, &self.pending, item);
            let Some(d) = resolved.as_dict() else {
                continue;
            };
            let r = |o: &Object| read(core, &self.pending, o);
            let moved = if is_viewport {
                scale::transform_viewport(&r, d, placement)
            } else {
                scale::transform_bead(&r, d, placement)
            };
            let Some(mut moved) = moved else {
                continue;
            };
            if is_viewport && self.rescale_measure(core, &mut moved, placement.scale) {
                measures += 1;
            }
            match iid {
                Some(i) => {
                    self.pending.insert(i, Object::Dict(moved));
                }
                None => {
                    *item = Object::Dict(moved);
                    direct = true;
                }
            }
        }
        if direct {
            self.put_array(dict, key, items);
        }
        measures
    }

    /// Put `items` back where `dict`'s `key` holds its array.
    fn put_array(&mut self, dict: &mut Dict, key: &[u8], items: Vec<Object>) {
        match dict.get(key).and_then(Object::as_reference) {
            Some(id) => {
                self.pending.insert(id, Object::Array(items));
            }
            None => dict.insert(Name::from(key), Object::Array(items)),
        }
    }

    /// The content streams to wrap: a stream, an array, or a reference to
    /// an array (Table 30).
    fn content_items(&self, core: &SessionCore, dict: &Dict) -> Vec<Object> {
        match dict.get(b"Contents") {
            None => Vec::new(),
            Some(c @ Object::Reference(_)) => match read(core, &self.pending, c) {
                Object::Array(items) => items,
                _ => vec![c.clone()],
            },
            Some(Object::Array(items)) => items.clone(),
            Some(other) => vec![other.clone()],
        }
    }

    /// Plan the page-level patterns (§8.7.3.1), own or inherited; how many
    /// are copied.
    fn plan_patterns(
        &mut self,
        core: &SessionCore,
        id: ObjId,
        dict: &Dict,
        slot: &PageSlot,
        placement: scale::PagePlacement,
    ) -> usize {
        let resources = dict.get(b"Resources").or(slot.inherited.resources.as_ref());
        let planned = resources.and_then(|r| {
            scale_patterns::plan(&|o: &Object| read(core, &self.pending, o), r, &placement)
        });
        let Some(planned) = planned else {
            return 0;
        };
        let copies = planned.copies.len();
        self.report.patterns_unchanged += planned.unreadable;
        self.patterns.push((id, placement, planned));
        copies
    }

    /// Rewrite destinations naming a scaled page, in any live object. The
    /// pages' own rewrites are scanned in their rewritten form.
    fn retarget_destinations(&mut self, core: &SessionCore) {
        for oid in core.live_object_ids() {
            let Some(current) = self.pending.get(&oid).or_else(|| core.value(oid)) else {
                continue;
            };
            if matches!(current, Object::Stream(_)) {
                continue;
            }
            if let Some((rewritten, n)) = scale::rewrite_destinations(current, &self.placements) {
                self.report.destinations += n;
                self.pending.insert(oid, rewritten);
            }
        }
    }

    /// Create the wrapping streams and pattern copies, and list every write.
    fn writes(&mut self, core: &mut SessionCore) -> Result<Vec<ObjectWrite>, PageEditError> {
        let mut objects: Vec<ObjectWrite> = Vec::new();
        for (page_id, prefix, existing) in std::mem::take(&mut self.contents) {
            let mut stream = |bytes: &[u8]| {
                core.new_stream(Dict::new(), bytes, &mut objects)
                    .ok_or(PageEditError::ObjectNumbersExhausted)
            };
            let pre = stream(&prefix)?;
            let post = stream(scale::CONTENT_SUFFIX)?;
            let mut array = Vec::with_capacity(existing.len() + 2);
            array.push(Object::Reference(pre));
            array.extend(existing);
            array.push(Object::Reference(post));
            if let Some(Object::Dict(d)) = self.pending.get_mut(&page_id) {
                d.insert(Name::from(b"Contents"), Object::Array(array));
            }
        }
        self.place_patterns(core, &mut objects)?;
        for (id, after) in std::mem::take(&mut self.pending) {
            if core.value(id) != Some(&after) {
                objects.push(core.object_write(id, after));
            }
        }
        Ok(objects)
    }

    /// Give each scaled page its own resources holding the moved patterns,
    /// sharing one copy between pages that moved alike.
    fn place_patterns(
        &mut self,
        core: &mut SessionCore,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(), PageEditError> {
        let mut made: HashMap<(ObjId, [u64; 3]), ObjId> = HashMap::new();
        for (page, p, mut planned) in std::mem::take(&mut self.patterns) {
            let key = [p.scale, p.offset_x, p.offset_y].map(f64::to_bits);
            for (name, from, copy) in planned.copies {
                let held = match from {
                    None => copy,
                    Some(orig) => {
                        let new = match made.get(&(orig, key)) {
                            Some(new) => *new,
                            None => {
                                let number = core
                                    .alloc_number()
                                    .ok_or(PageEditError::ObjectNumbersExhausted)?;
                                let new = ObjId::new(number, 0);
                                objects.push(ObjectWrite {
                                    id: new,
                                    before: None,
                                    after: Some(copy),
                                });
                                made.insert((orig, key), new);
                                new
                            }
                        };
                        Object::Reference(new)
                    }
                };
                planned.patterns.insert(name, held);
            }
            planned
                .resources
                .insert(Name::from(b"Pattern"), Object::Dict(planned.patterns));
            if let Some(Object::Dict(d)) = self.pending.get_mut(&page) {
                d.insert(Name::from(b"Resources"), Object::Dict(planned.resources));
            }
        }
        Ok(())
    }
}

/// Every box the page has becomes the new sheet.
fn scale_boxes(dict: &mut Dict, slot: &PageSlot, target: page_tree::Rect) {
    let target = rect_array(target);
    dict.insert(Name::from(b"MediaBox"), target.clone());
    if dict.get(b"CropBox").is_some() || slot.inherited.crop_box.is_some() {
        dict.insert(Name::from(b"CropBox"), target.clone());
    }
    for key in [&b"BleedBox"[..], b"TrimBox", b"ArtBox"] {
        if dict.get(key).is_some() {
            dict.insert(Name::from(key), target.clone());
        }
    }
}
