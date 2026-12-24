//! Associative anchors across a clipboard paste: each pasted ce dimension's
//! anchors are re-pointed at the pasted copy of their target, or dropped
//! when the target was not in the clip.

use std::collections::BTreeMap;

use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;

use super::DimensionEditError as E;
use super::anchors::{check_anchor, dimension_page, measured_label, solve_record};
use super::model::{commit_model, read_model};
use crate::{Anchor, DimensionId, Resolved};

/// Re-point the anchors of the ce dimensions a paste placed, as ONE
/// command; the report, one entry per anchored ce dimension.
///
/// `pasted` maps a source id in the clip to the ce dimension placed for
/// it; `anchored` is each placed ce dimension with its anchors as copied
/// (targets named by source id). An anchor whose target was placed
/// follows it; one whose target is not in the clip, or which no longer
/// passes the anchor checks (a clip read from disk is untrusted), is
/// dropped, its ce dimension reported detached and a disclosure pushed.
pub fn attach_pasted_anchors<H: SessionHost + ?Sized>(
    host: &mut H,
    pasted: &BTreeMap<DimensionId, DimensionId>,
    anchored: &[(DimensionId, Vec<(usize, Anchor)>)],
    disclosures: &mut Vec<String>,
) -> Result<Vec<Resolved>, E> {
    if anchored.is_empty() {
        return Ok(Vec::new());
    }
    let mut model = read_model(host.core());
    let mut report = Vec::new();
    for (id, anchors) in anchored {
        let before_label = measured_label(host.core(), &model, *id);
        let mut kept = Vec::new();
        for &(point, anchor) in anchors {
            let Some(&target) = pasted.get(&anchor.target) else {
                continue;
            };
            let remapped = Anchor::new(target, anchor.role);
            let Some(record) = model.dimension(*id) else {
                continue;
            };
            let page = dimension_page(host.core(), record);
            if check_anchor(host.core(), &model, (*id, &record.kind, page), remapped).is_ok() {
                kept.push((point, remapped));
            }
        }
        let dropped = anchors.len().saturating_sub(kept.len());
        if let Some(record) = model.dimension_mut(*id) {
            record.anchors = kept;
        }
        solve_record(&mut model, *id);
        let after_label = measured_label(host.core(), &model, *id);
        if dropped == 0 {
            report.push(Resolved::new(*id, before_label, after_label));
            continue;
        }
        disclosures.push(format!(
            "paste: ce dimension {} was anchored to centre geometry that was not copied with it, so {dropped} of its {} anchor(s) were dropped; it keeps its pasted position and no longer follows that target.",
            id.0,
            anchors.len()
        ));
        report.push(Resolved::detached(*id, after_label));
    }
    let ids: Vec<DimensionId> = anchored.iter().map(|(id, _)| *id).collect();
    commit_model(host, &model, &ids, CommandKind::PasteObjects)?;
    Ok(report)
}
