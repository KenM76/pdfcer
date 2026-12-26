//! Content the surgery cannot place, and soft-mask groups it does not cut.
//!
//! A device box that is not finite (a composed `cm` overflowing `f64`, where
//! `0 × ∞` gives NaN) cannot be shown to lie outside any region. On a page
//! with a region it therefore counts as inside: the glyph, image or path is
//! removed and counted in [`RedactionReport::unplaced_removed`].
//!
//! A soft-mask group (ISO 32000-1 §11.6.5.2, Table 144 `/G`) under a region
//! is cut in a copy ([`crate::smask`]); one the walk cannot reach is counted
//! here and disclosed through the `soft_masks` carrier as
//! `DisclosedNotScrubbed`.
//!
//! A text show whose `/Font` cannot be resolved cannot be measured, yet a
//! viewer may still paint it with a substitute font. On a page with a
//! region it is removed whole unless its origin is finite and farther from
//! every region than the bound in [`crate::unmeasured`]; counted in
//! [`RedactionReport::unmeasured_text_removed`].

use super::form::{self, FormTally};
use super::{CarrierAction, ObjId, RedactionReport, RegionBox, Surgeon, SurgeryResult};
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
    /// `gs` operations whose soft-mask group meets a region but cannot be
    /// walked (too deep, painted inside itself, unreadable, direct).
    pub soft_masks: u64,
    /// `gs` operations whose soft-mask group was redacted in a copy.
    pub soft_masks_redacted: u64,
    /// Of those, the ones whose group showed text or images over a region
    /// (what the region-export census reports; a cut path is not one).
    pub soft_masks_showing: u64,
    /// Text shows with no resolvable font removed near or over a region.
    pub unmeasured: u64,
    /// The union of the page-space areas of every soft-mask group walked.
    pub mask_reach: Option<BoxF>,
}

impl Gaps {
    /// Adds a nested surgeon's counts into this one.
    pub(super) fn absorb(&mut self, other: Self) {
        self.unplaced += other.unplaced;
        self.soft_masks += other.soft_masks;
        self.soft_masks_redacted += other.soft_masks_redacted;
        self.soft_masks_showing += other.soft_masks_showing;
        self.unmeasured += other.unmeasured;
        if let Some(b) = other.mask_reach {
            self.reach(b);
        }
    }

    /// Grows [`Gaps::mask_reach`] to cover `b`.
    pub(super) fn reach(&mut self, b: BoxF) {
        self.mask_reach = Some(match self.mask_reach {
            None => b,
            Some(a) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
        });
    }
}

/// Whether every edge of `b` is a finite number.
pub(super) fn finite((x0, y0, x1, y1): BoxF) -> bool {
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
    report.soft_masks_redacted += result.gaps.soft_masks_redacted;
    report.unmeasured_text_removed += result.gaps.unmeasured;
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
    if report.unmeasured_text_removed > 0 {
        report.note(format!(
            "redaction: {} text show(s) whose font resource is missing were removed whole: \
             their extent cannot be measured, and a viewer may still paint them with a \
             substitute font, so any that could reach a redaction region were treated as \
             covered",
            report.unmeasured_text_removed
        ));
    }
    let (masks, cut) = (report.soft_masks_unredacted, report.soft_masks_redacted);
    if cut > 0 {
        report.note(format!(
            "redaction: {cut} soft mask(s) (/ExtGState /SMask /G) over a redaction region were \
             redacted in a copy of the mask group"
        ));
    }
    if masks > 0 {
        report.note(format!(
            "redaction: {masks} soft mask(s) (/ExtGState /SMask /G) over a redaction region \
             could not be read (nested too deep, painted inside themselves, undecodable or \
             not an indirect stream), so their content was NOT removed. Verify the region by \
             eye or remove the soft mask first"
        ));
    }
    let action = if masks > 0 {
        CarrierAction::DisclosedNotScrubbed
    } else if cut > 0 {
        CarrierAction::Scrubbed
    } else {
        CarrierAction::Absent
    };
    report.add_carrier("soft_masks", masks + cut > 0, action);
}
