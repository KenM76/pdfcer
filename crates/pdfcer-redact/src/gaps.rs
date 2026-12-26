//! Content the surgery cannot place, and soft-mask groups it does not cut.
//!
//! A device box that is not finite (a composed `cm` overflowing `f64`, where
//! `0 × ∞` gives NaN) cannot be shown to lie outside any region. On a page
//! with a region it therefore counts as inside: the glyph, image or path is
//! removed and counted in [`RedactionReport::unplaced_removed`].
//!
//! A soft-mask group (ISO 32000-1 §11.6.5.2, Table 144 `/G`) is walked, not
//! cut. Text or images it shows under a region are disclosed through the
//! `soft_masks` carrier as `DisclosedNotScrubbed`.

use super::form::{self, FormTally, MAX_FORM_DEPTH};
use super::{
    CarrierAction, ContentTokenKind, ObjId, Object, RedactionReport, RegionBox, Stream, Surgeon,
    SurgeryResult,
};
use crate::content::{ContentStream, Operation};
use crate::vector::{Cut, PathRecord, Seg};
use std::collections::BTreeMap;

/// The region index an unplaced glyph's text is filed under in
/// `removed_by_region`; it names no mark.
pub(super) const UNPLACED: usize = usize::MAX;

type BoxF = (f64, f64, f64, f64);

/// What this module found on one page or form.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Gaps {
    /// Glyphs, images and paths removed because they could not be placed.
    pub unplaced: u64,
    /// `gs` operations whose soft-mask group shows text or images under a
    /// region.
    pub soft_masks: u64,
}

impl Gaps {
    /// Adds a nested surgeon's counts into this one.
    pub(super) fn absorb(&mut self, other: Self) {
        self.unplaced += other.unplaced;
        self.soft_masks += other.soft_masks;
    }
}

fn finite((x0, y0, x1, y1): BoxF) -> bool {
    [x0, y0, x1, y1].iter().all(|v| v.is_finite())
}

/// The first region `b` meets, or [`UNPLACED`] when `b` is not finite and
/// any region exists.
pub(super) fn hit(regions: &[RegionBox], b: BoxF) -> Option<usize> {
    if regions.is_empty() {
        None
    } else if finite(b) {
        regions.iter().position(|r| meets(*r, b))
    } else {
        Some(UNPLACED)
    }
}

/// Whether `b` meets `r` (a touch counts); a box that is not finite meets
/// every region.
pub(super) fn meets(r: RegionBox, b: BoxF) -> bool {
    !finite(b) || r.intersects(b.0, b.1, b.2, b.3)
}

/// Whether the image unit square under `ctm` maps to finite page points.
pub(crate) fn placed(ctm: crate::geom::Mat) -> bool {
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    corners.iter().all(|&(x, y)| {
        let (px, py) = ctm.apply(x, y);
        px.is_finite() && py.is_finite()
    })
}

/// Whether an image placed by `ctm` is removed whole: it lies inside the
/// regions, or its position cannot be computed while a region exists.
pub(crate) fn covers_whole(ctm: crate::geom::Mat, regions: &[RegionBox]) -> bool {
    !regions.is_empty() && (!placed(ctm) || crate::image::wholly_covered(ctm, regions))
}

/// How many of a marked page's image placements cannot be placed; each is
/// removed whole by [`covers_whole`].
pub(crate) fn unplaced_images<'a>(
    hits: impl Iterator<Item = &'a crate::image::ImageHit>,
    regions: &[RegionBox],
) -> u64 {
    if regions.is_empty() {
        return 0;
    }
    hits.filter(|h| !placed(h.ctm)).count() as u64
}

/// Whether any point of `record` maps to a page point that is not finite.
pub(crate) fn path_unplaced(record: &PathRecord) -> bool {
    let bad = |p: &crate::vector::P| {
        let (x, y) = record.ctm.apply(p.x, p.y);
        !(x.is_finite() && y.is_finite())
    };
    record.subpaths.iter().any(|sp| {
        sp.start.as_ref().is_some_and(bad)
            || sp.segs.iter().any(|s| match s {
                Seg::Line(p) => bad(p),
                Seg::Cubic(a, b, c) => bad(a) || bad(b) || bad(c),
            })
    })
}

/// The path dropped whole: nothing painted, the original construction kept
/// as a clip when it was one (`original` is the trimmed construction).
pub(crate) fn drop_whole(record: &PathRecord, original: &[u8], unplaced: bool) -> Cut {
    let mut cut = Cut {
        dropped_whole: true,
        unplaced,
        ..Cut::default()
    };
    if let Some(clip) = record.clip {
        cut.bytes.extend_from_slice(original);
        cut.bytes.extend_from_slice(b" ");
        cut.bytes.extend_from_slice(clip);
        cut.bytes.extend_from_slice(b" n\n");
        cut.clip_kept = true;
    }
    cut
}

impl Surgeon<'_> {
    /// One glyph removed under `region`.
    pub(super) fn count_removed(&mut self, region: usize) {
        self.glyphs_removed += 1;
        if region == UNPLACED {
            self.gaps.unplaced += 1;
        }
    }

    /// `gs`: count the operation when its ExtGState's soft-mask group shows
    /// text or images under a region. The group is walked by a scratch
    /// surgeon placed at `/G`'s `/Matrix` × the CTM in force (§11.6.5.2), and
    /// every edit it makes is discarded. A group the walk cannot reach (too
    /// deep, painted inside itself, unreadable) is counted too.
    pub(super) fn soft_mask_op(&mut self, op: &Operation<'_>) {
        if self.regions.is_empty() {
            return;
        }
        let Some((id, group)) = self.mask_group(op) else {
            return;
        };
        let placement = form::form_matrix(self.doc, &group.dict).mul(self.ctm);
        let extent = form::page_extent(self.doc, &group.dict, placement);
        let Some(area) = form::visible(self.clip_bbox, extent) else {
            return;
        };
        if !form::meets_any(self.regions, area) {
            return;
        }
        let reachable = self.forms.depth < MAX_FORM_DEPTH && !self.forms.active.contains(&id.num);
        let stream = ContentStream::from_form(&self.doc.view(), id).ok();
        let Some(stream) = stream.filter(|_| reachable) else {
            self.gaps.soft_masks += 1;
            return;
        };
        let resources = self
            .doc
            .resolve(group.dict.get(b"Resources").unwrap_or(&Object::Null))
            .as_dict()
            .filter(|d| !d.is_empty())
            .cloned()
            .unwrap_or_else(|| self.page_resources.clone());
        let mut child = Surgeon::new(self.doc, &resources, self.regions);
        child.inherit(self, placement, area, id);
        for op in stream.operations() {
            child.operation(&op, &stream.buf);
        }
        if child.glyphs_removed > 0
            || !child.image_hits.is_empty()
            || !child.forms.images.is_empty()
            || child.gaps.soft_masks > 0
        {
            self.gaps.soft_masks += 1;
        }
    }

    /// The soft-mask group named by `gs`'s operand: `/ExtGState /<name>
    /// /SMask /G` (Table 58, Table 144). `None` for `/SMask /None` or any
    /// unresolvable step.
    fn mask_group(&self, op: &Operation<'_>) -> Option<(ObjId, &Stream)> {
        let name = op.operands.first().and_then(|t| match &t.kind {
            ContentTokenKind::Operand(o) => o.as_name(),
            _ => None,
        })?;
        let states = self.doc.resolve(self.resources.get(b"ExtGState")?);
        let state = self.doc.resolve(states.as_dict()?.get(name.as_bytes())?);
        let mask = self
            .doc
            .resolve(state.as_dict()?.get(b"SMask")?)
            .as_dict()?;
        let g = mask.get(b"G")?;
        match self.doc.resolve(g) {
            Object::Stream(s) => Some((g.as_reference()?, s)),
            _ => None,
        }
    }
}

/// Fold one page's surgery counts and removed text into `report`.
/// `box_marks` maps region index to the `/Redact` mark that contributed it.
pub(super) fn fold(report: &mut RedactionReport, result: &mut SurgeryResult, box_marks: &[ObjId]) {
    report.vector_paths_intersecting += result.vector_paths_intersecting;
    report.vector_paths_cut += result.vector_paths_cut;
    report.vector_paths_dropped += result.vector_paths_dropped;
    report.vector_clips_kept += result.vector_clips_kept;
    report.shadings_intersecting += result.shadings_intersecting;
    report.shadings_cut += result.shadings_cut;
    report.glyphs_removed += result.glyphs_removed;
    report.unplaced_removed += result.gaps.unplaced;
    report.soft_masks_unredacted += result.gaps.soft_masks;
    // The text a MARK covered, not the text one show operator carried, so
    // several quads of one mark fold into one string.
    //
    // Three consumers read `redacted_text`: the consuming shell's absence
    // proof greps the output for each entry, and `carrier_info` and
    // `residual_sweep` derive matching evidence from it. Joining makes each
    // of them strictly better (longer strings match more precisely and clear
    // the 4-character floor); a change that SPLIT entries would not be.
    // Unplaced text belongs to no mark and is its own entry.
    let mut per_mark: BTreeMap<Option<ObjId>, String> = BTreeMap::new();
    for (region, text) in std::mem::take(&mut result.removed_by_region) {
        let mark = match box_marks.get(region) {
            Some(mark) => Some(*mark),
            None if region == UNPLACED => None,
            None => continue,
        };
        per_mark.entry(mark).or_default().push_str(&text);
    }
    for (_, t) in per_mark {
        if !t.is_empty() && !report.redacted_text.contains(&t) {
            report.redacted_text.push(t);
        }
    }
}

/// The form-placement disclosure, then this module's.
pub(super) fn disclose(tally: FormTally, report: &mut RedactionReport) {
    form::disclose(tally, report);
    if report.unplaced_removed > 0 {
        report.note(format!(
            "redaction: {} glyph(s), image(s) or path(s) could not be placed (their position \
             overflowed to a non-finite value) and were removed: a position that cannot be \
             computed cannot be shown to lie outside a redaction region",
            report.unplaced_removed
        ));
    }
    let masks = report.soft_masks_unredacted;
    if masks > 0 {
        report.note(format!(
            "redaction: {masks} soft mask(s) (/ExtGState /SMask /G) show text or images under a \
             redaction region; pdfcer does not cut inside a soft-mask group, so that content was \
             NOT removed. Verify the region by eye or remove the soft mask first"
        ));
    }
    let action = if masks > 0 {
        CarrierAction::DisclosedNotScrubbed
    } else {
        CarrierAction::Absent
    };
    report.add_carrier("soft_masks", masks > 0, action);
}
