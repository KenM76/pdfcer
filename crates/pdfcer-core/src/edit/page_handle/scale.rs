//! Scaling pages and their content.

use super::PageOpsMut;
use crate::edit::*;

impl PageOpsMut<'_> {
    /// Scale pages' content uniformly onto a new sheet size, as **one**
    /// undoable command (`Pass 364.0`).
    ///
    /// Each page's visible region (its crop box clipped to its media box)
    /// is mapped into the target by one uniform scale and a centring
    /// offset; [`ScaleMode`](crate::pageops::ScaleMode) picks fit (pad) or
    /// fill (crop), [`OrientationPolicy`](crate::pageops::OrientationPolicy)
    /// whether the target turns to match each page. A `/Rotate` page is
    /// sized as displayed. The target is in points; a page with
    /// `/UserUnit` (§14.10.2 Table 30) gets it divided through.
    ///
    /// **Minimal diff (§5 of the architecture):** the page's own content
    /// streams are not touched. `/Contents` gains a new first stream,
    /// `q <scale> 0 0 <scale> <tx> <ty> cm <old region> re W n`, and a new
    /// last stream, `Q`. The clip keeps whatever the old crop box hid still
    /// hidden. `/MediaBox` becomes the target, as does every page box the
    /// page carries or inherits (`/CropBox`) or carries itself
    /// (`/BleedBox`, `/TrimBox`, `/ArtBox`).
    ///
    /// **What moves with the content:** annotation geometry (`/Rect`,
    /// `/QuadPoints`, `/InkList`, `/Vertices`, `/L`, `/CL`, `/Path`, `/RD`,
    /// leader lengths — a NoZoom annotation keeps its size and moves by its
    /// upper-left corner); appearance streams follow their `/Rect` by
    /// §12.5.5 unchanged; `/Measure` conversion factors (annotation and
    /// viewport) are rescaled so a measurement still reads the same value;
    /// viewports and article beads; every explicit destination naming a
    /// scaled page (`/XYZ`, `/FitH`, `/FitV`, `/FitR` and the `B` forms),
    /// wherever it sits. Each is written only if it changed.
    ///
    /// The report gives, per page, the scale factor, offset and mode (rule
    /// 4) plus counts of what moved, and names geospatial measures left
    /// unchanged.
    ///
    /// `indices` is sorted and de-duplicated. An empty selection is a
    /// no-op.
    ///
    /// # Errors
    ///
    /// All raised before anything is written:
    ///
    /// - [`EditError::MediaBoxDegenerate`] — a zero-area or non-finite
    ///   target, or a page whose crop box misses its media box.
    /// - [`EditError::ScaleRefusedCeDimensions`] — a selected page carries
    ///   ce dimensions.
    /// - [`EditError::CertificationForbidsChange`], as
    ///   [`EditSession::rotate_pages`].
    /// - [`EditError::PageOutOfRange`], [`EditError::PageTree`],
    ///   [`EditError::NotADictionary`].
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::document::Document;
    /// use pdfcer_core::edit::EditSession;
    /// use pdfcer_core::pageops::ScaleRequest;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let bytes: Vec<u8> =
    ///     include_bytes!("../../../../../fixtures/synthetic/hello.pdf").to_vec();
    /// let mut session = EditSession::new(Document::from_bytes(bytes)?);
    /// let was = session.pages()?[0].media_box;
    ///
    /// let half = ScaleRequest::new(was.width() / 2.0, was.height() / 2.0);
    /// let report = session.page_ops_mut().scale_pages(&[0], &half)?;
    ///
    /// assert_eq!(report.pages[0].placement.scale, 0.5);
    /// assert_eq!(session.pages()?[0].media_box.width(), was.width() / 2.0);
    /// session.undo();
    /// assert!(!session.is_modified());
    /// # Ok(())
    /// # }
    /// ```
    pub fn scale_pages(
        &mut self,
        indices: &[usize],
        request: &crate::pageops::ScaleRequest,
    ) -> Result<crate::pageops::ScaleReport, EditError> {
        scale_pages(self.session, indices, request)
    }
}

fn scale_pages(
    this: &mut EditSession,
    indices: &[usize],
    request: &crate::pageops::ScaleRequest,
) -> Result<crate::pageops::ScaleReport, EditError> {
    use crate::pageops::{scale, scale_patterns};

    this.check_certification()?;
    normalize_media_box(page_tree::Rect {
        llx: 0.0,
        lly: 0.0,
        urx: request.width,
        ury: request.height,
    })?;
    let mut targets: Vec<usize> = indices.to_vec();
    targets.sort_unstable();
    targets.dedup();
    let mut report = scale::ScaleReport::default();
    if targets.is_empty() {
        return Ok(report);
    }

    let pages = this.pages()?;
    let slots = this.page_slots()?;
    let dim_annots: HashSet<ObjId> = this
        .read_dimension_model()
        .dimensions()
        .iter()
        .filter_map(|d| d.annot)
        .collect();

    // Existing objects rewritten, keyed so a shared object is written
    // once and later reads see the earlier rewrite.
    let mut pending: BTreeMap<ObjId, Object> = BTreeMap::new();
    let mut placements: HashMap<ObjId, scale::PagePlacement> = HashMap::new();
    let mut contents: Vec<(ObjId, Vec<u8>, Vec<Object>)> = Vec::new();
    let mut seen: HashSet<ObjId> = HashSet::new();
    let mut page_patterns: Vec<(ObjId, scale::PagePlacement, scale_patterns::PagePatterns)> =
        Vec::new();

    for &index in &targets {
        let count = pages.len();
        let (page, slot) = pages
            .get(index)
            .zip(slots.get(index))
            .ok_or(EditError::PageOutOfRange { index, count })?;
        let id = page.id;
        let read = |pending: &BTreeMap<ObjId, Object>, o: &Object| -> Object {
            match o {
                Object::Reference(r) => pending
                    .get(r)
                    .cloned()
                    .or_else(|| this.value(*r).cloned())
                    .unwrap_or(Object::Null),
                other => other.clone(),
            }
        };
        let Object::Dict(mut dict) = read(&pending, &Object::Reference(id)) else {
            return Err(EditError::NotADictionary { id, key: "Scale" });
        };

        let annot_refs: Vec<Object> = dict
            .get(b"Annots")
            .map(|a| read(&pending, a))
            .and_then(|a| a.as_array().map(<[Object]>::to_vec))
            .unwrap_or_default();
        let dims = annot_refs
            .iter()
            .filter_map(Object::as_reference)
            .filter(|r| dim_annots.contains(r))
            .count();
        if dims > 0 {
            return Err(EditError::ScaleRefusedCeDimensions {
                page_index: index,
                count: dims,
            });
        }

        let degenerate = EditError::MediaBoxDegenerate {
            w: page.crop_box.width(),
            h: page.crop_box.height(),
        };
        let source = scale::visible_region(page.media_box, page.crop_box).ok_or(degenerate)?;
        let user_unit = dict
            .get(b"UserUnit")
            .and_then(|o| read(&pending, o).as_number())
            .filter(|u| u.is_finite() && *u > 0.0)
            .unwrap_or(1.0);
        let unit_request = scale::ScaleRequest {
            width: request.width / user_unit,
            height: request.height / user_unit,
            ..*request
        };
        let placement = scale::plan_placement(source, page.rotate, &unit_request).ok_or(
            EditError::MediaBoxDegenerate {
                w: request.width,
                h: request.height,
            },
        )?;
        let target = rect_array(placement.target);

        // Page boxes.
        dict.insert(Name::from(b"MediaBox"), target.clone());
        if dict.get(b"CropBox").is_some() || slot.inherited.crop_box.is_some() {
            dict.insert(Name::from(b"CropBox"), target.clone());
        }
        for key in [&b"BleedBox"[..], b"TrimBox", b"ArtBox"] {
            if dict.get(key).is_some() {
                dict.insert(Name::from(key), target.clone());
            }
        }

        let mut measures = 0;
        // Rescale a `/Measure` held in `holder`: indirect ones go to
        // `pending` once, direct ones are replaced in place. Returns
        // whether one was rescaled.
        let rescale = |pending: &mut BTreeMap<ObjId, Object>,
                       seen: &mut HashSet<ObjId>,
                       report: &mut scale::ScaleReport,
                       holder: &mut Dict|
         -> bool {
            let Some(m) = holder.get(b"Measure").cloned() else {
                return false;
            };
            if let Some(mid) = m.as_reference()
                && !seen.insert(mid)
            {
                return false;
            }
            let resolved = read(pending, &m);
            let Some(md) = resolved.as_dict() else {
                return false;
            };
            let outcome = {
                let view: &BTreeMap<ObjId, Object> = pending;
                scale::scale_measure(&|o| read(view, o), md, placement.scale)
            };
            match outcome {
                Err(()) => {
                    report.geo_measures_unchanged += 1;
                    false
                }
                Ok(None) => false,
                Ok(Some(new)) => {
                    match m.as_reference() {
                        Some(mid) => {
                            pending.insert(mid, Object::Dict(new));
                        }
                        None => holder.insert(Name::from(b"Measure"), Object::Dict(new)),
                    }
                    true
                }
            }
        };

        // Annotations.
        let mut annotations = 0;
        let mut direct_changed = false;
        let mut new_annots = annot_refs.clone();
        for slot_obj in &mut new_annots {
            let (aid, resolved) = match slot_obj.as_reference() {
                Some(aid) => {
                    if !seen.insert(aid) {
                        continue;
                    }
                    (Some(aid), read(&pending, slot_obj))
                }
                None => (None, slot_obj.clone()),
            };
            let Some(ad) = resolved.as_dict() else {
                continue;
            };
            let mut out = scale::transform_annotation(&|o| read(&pending, o), ad, &placement);
            let moved = out.is_some();
            let mut holder = out.take().unwrap_or_else(|| ad.clone());
            if rescale(&mut pending, &mut seen, &mut report, &mut holder) {
                measures += 1;
            }
            if !moved && &holder == ad {
                continue;
            }
            if moved {
                annotations += 1;
            }
            match aid {
                Some(aid) => {
                    pending.insert(aid, Object::Dict(holder));
                }
                None => {
                    *slot_obj = Object::Dict(holder);
                    direct_changed = true;
                }
            }
        }
        if direct_changed {
            match dict.get(b"Annots").and_then(Object::as_reference) {
                Some(arr_id) => {
                    pending.insert(arr_id, Object::Array(new_annots));
                }
                None => dict.insert(Name::from(b"Annots"), Object::Array(new_annots)),
            }
        }

        // Viewports (Table 265) and article beads (Table 162).
        for (key, is_viewport) in [(&b"VP"[..], true), (b"B", false)] {
            let Some(held) = dict.get(key).cloned() else {
                continue;
            };
            let Some(items) = read(&pending, &held).as_array().map(<[Object]>::to_vec) else {
                continue;
            };
            let mut items_out = items.clone();
            let mut direct = false;
            for item in &mut items_out {
                let iid = item.as_reference();
                if iid.is_some_and(|i| !seen.insert(i)) {
                    continue;
                }
                let resolved = read(&pending, item);
                let Some(d) = resolved.as_dict() else {
                    continue;
                };
                let r = |o: &Object| read(&pending, o);
                let moved = if is_viewport {
                    scale::transform_viewport(&r, d, &placement)
                } else {
                    scale::transform_bead(&r, d, &placement)
                };
                let Some(mut moved) = moved else {
                    continue;
                };
                if is_viewport && rescale(&mut pending, &mut seen, &mut report, &mut moved) {
                    measures += 1;
                }
                match iid {
                    Some(i) => {
                        pending.insert(i, Object::Dict(moved));
                    }
                    None => {
                        *item = Object::Dict(moved);
                        direct = true;
                    }
                }
            }
            if direct {
                match held.as_reference() {
                    Some(arr_id) => {
                        pending.insert(arr_id, Object::Array(items_out));
                    }
                    None => dict.insert(Name::from(key), Object::Array(items_out)),
                }
            }
        }

        // The content streams to wrap: a stream, an array, or a
        // reference to an array (Table 30).
        let existing: Vec<Object> = match dict.get(b"Contents") {
            None => Vec::new(),
            Some(c @ Object::Reference(_)) => match read(&pending, c) {
                Object::Array(items) => items,
                _ => vec![c.clone()],
            },
            Some(Object::Array(items)) => items.clone(),
            Some(other) => vec![other.clone()],
        };
        if !existing.is_empty() {
            contents.push((id, scale::content_prefix(source, &placement), existing));
        }

        // Page-level patterns (§8.7.3.1), own or inherited.
        let resources = dict
            .get(b"Resources")
            .cloned()
            .or_else(|| slot.inherited.resources.clone());
        let planned = resources
            .and_then(|r| scale_patterns::plan(&|o: &Object| read(&pending, o), &r, &placement));
        let patterns = planned.as_ref().map_or(0, |p| p.copies.len());
        if let Some(planned) = planned {
            report.patterns_unchanged += planned.unreadable;
            page_patterns.push((id, placement, planned));
        }

        pending.insert(id, Object::Dict(dict));
        placements.insert(id, placement);
        report.pages.push(scale::PageScaled {
            page_index: index,
            source,
            placement,
            mode: request.mode,
            annotations,
            measures,
            patterns,
        });
    }

    // Destinations naming a scaled page, in any live object. The
    // pages' own rewrites are scanned in their rewritten form.
    for oid in this.live_object_ids() {
        let current = pending.get(&oid).or_else(|| this.value(oid));
        let Some(current) = current else {
            continue;
        };
        if matches!(current, Object::Stream(_)) {
            continue;
        }
        if let Some((rewritten, n)) = scale::rewrite_destinations(current, &placements) {
            report.destinations += n;
            pending.insert(oid, rewritten);
        }
    }

    // The wrapping streams; only now may the session be borrowed
    // mutably.
    let mut objects: Vec<ObjectWrite> = Vec::new();
    for (page_id, prefix, existing) in contents {
        let pre = this.new_stream(Dict::new(), &prefix, &mut objects)?;
        let post = this.new_stream(Dict::new(), scale::CONTENT_SUFFIX, &mut objects)?;
        let mut array = Vec::with_capacity(existing.len() + 2);
        array.push(Object::Reference(pre));
        array.extend(existing);
        array.push(Object::Reference(post));
        if let Some(Object::Dict(d)) = pending.get_mut(&page_id) {
            d.insert(Name::from(b"Contents"), Object::Array(array));
        }
    }
    this.place_scaled_patterns(page_patterns, &mut pending, &mut objects)?;
    for (id, after) in pending {
        if this.value(id) == Some(&after) {
            continue;
        }
        objects.push(ObjectWrite {
            id,
            before: this.core.state.get(&id).cloned(),
            after: Some(after),
        });
    }
    this.commit(Command {
        kind: CommandKind::ScalePages {
            count: report.pages.len(),
        },
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(report)
}
