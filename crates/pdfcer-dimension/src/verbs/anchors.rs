//! Anchors: checking, attaching, following and detaching.

use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::author::add_dimension;
use super::model::{commit_model, open_model, read_model, refuse_locked, style_of};
use super::{DimensionEditError as E, VertexEdit};
use crate::{
    Anchor, AnchorOutcome, AnchorState, DimensionId, DimensionKind, DimensionModel,
    DimensionRecord, GroupId, Resolved, StyleOverrides, solve_anchors, would_cycle,
};

/// Re-solve `edited` and everything anchored to it, directly or through
/// another ce dimension. The ids whose geometry changed (`edited` first) and
/// one report entry per follower.
pub(super) fn follow_anchors(
    core: &SessionCore,
    model: &mut DimensionModel,
    edited: DimensionId,
) -> (Vec<DimensionId>, Vec<Resolved>) {
    solve_record(model, edited);
    let mut ids = vec![edited];
    let mut report = Vec::new();
    for dep in model.anchor_dependents(edited) {
        if dep == edited {
            continue;
        }
        let before = model.dimension(dep).map(|r| r.kind.clone());
        let before_label = measured_label(core, model, dep);
        solve_record(model, dep);
        if model.dimension(dep).map(|r| &r.kind) != before.as_ref() {
            ids.push(dep);
        }
        let after_label = measured_label(core, model, dep);
        report.push(Resolved::new(dep, before_label, after_label));
    }
    (ids, report)
}

/// Clear every anchor to `target`, about to be deleted; one report entry per
/// ce dimension detached.
pub fn detach_for_delete(
    core: &SessionCore,
    model: &mut DimensionModel,
    target: DimensionId,
) -> Vec<Resolved> {
    model
        .detach_anchors_to(target)
        .into_iter()
        .map(|id| Resolved::detached(id, measured_label(core, model, id)))
        .collect()
}

/// Whether the ce dimension `id`, with geometry `kind` on `page`, may be
/// anchored by `anchor`.
///
/// # Errors
///
/// A missing target, a cycle, a role the target's kind lacks, a condition
/// that needs a linear ce dimension, or a target on another page.
pub fn check_anchor(
    core: &SessionCore,
    model: &DimensionModel,
    (id, kind, page): (DimensionId, &DimensionKind, Option<ObjId>),
    anchor: Anchor,
) -> Result<(), E> {
    let target = model
        .dimension(anchor.target)
        .ok_or(E::no_dimension(anchor.target))?;
    if would_cycle(model, id, anchor.target) {
        return Err(E::AnchorCycle {
            id: id.0,
            target: anchor.target.0,
        });
    }
    if !anchor.role.fits(&target.kind) {
        return Err(E::AnchorRoleNotOnTarget {
            target: anchor.target.0,
        });
    }
    if anchor.role.needs_other_end() && !matches!(kind, DimensionKind::Linear { .. }) {
        return Err(E::AnchorConditionNeedsLinear { id: id.0 });
    }
    match (page, dimension_page(core, target)) {
        (Some(a), Some(b)) if a != b => Err(E::AnchorAcrossPages {
            id: id.0,
            target: anchor.target.0,
        }),
        _ => Ok(()),
    }
}

/// The page `record`'s annotation says it is on.
#[must_use]
pub fn dimension_page(core: &SessionCore, record: &DimensionRecord) -> Option<ObjId> {
    core.value(record.annot?)?
        .as_dict()?
        .get(b"P")
        .and_then(Object::as_reference)
}

/// The value a ce dimension measures, as its group and style write it. Empty
/// for centre geometry, which measures nothing.
#[must_use]
pub fn measured_label(core: &SessionCore, model: &DimensionModel, id: DimensionId) -> String {
    let Some(record) = model.dimension(id) else {
        return String::new();
    };
    let Some(group) = model.group(record.group) else {
        return String::new();
    };
    if record.kind.is_centre_geometry() {
        return String::new();
    }
    let style = style_of(core, group, record);
    record
        .kind
        .display_on(style.user_unit, style.scale, style.format)
        .text
}

/// Move `id`'s anchored points onto their targets; each anchor's state.
/// `None` when there is no such ce dimension.
pub fn solve_record(model: &mut DimensionModel, id: DimensionId) -> Option<Vec<AnchorState>> {
    let record = model.dimension(id)?;
    if record.anchors.is_empty() {
        return Some(Vec::new());
    }
    let (kind, states) = solve_anchors(model, record);
    if let Some(d) = model.dimension_mut(id) {
        d.kind = kind;
    }
    Some(states)
}

/// Keep `anchors` on their points through a vertex edit. A moved or removed
/// vertex drops its own anchor.
pub(super) fn reindex_anchors(anchors: &mut Vec<(usize, Anchor)>, edit: VertexEdit) {
    match edit {
        VertexEdit::Move { index, .. } => anchors.retain(|(p, _)| *p != index),
        VertexEdit::Insert { after, .. } => {
            for (p, _) in anchors.iter_mut() {
                if *p > after {
                    *p = p.saturating_add(1);
                }
            }
        }
        VertexEdit::Remove { index } => {
            anchors.retain(|(p, _)| *p != index);
            for (p, _) in anchors.iter_mut() {
                if *p > index {
                    *p = p.saturating_sub(1);
                }
            }
        }
    }
}

/// A ce dimension's anchors, each with its state now.
#[must_use]
pub fn dimension_anchors(
    core: &SessionCore,
    dimension: DimensionId,
) -> Vec<(usize, Anchor, AnchorState)> {
    let model = read_model(core);
    let Some(record) = model.dimension(dimension) else {
        return Vec::new();
    };
    let (_, states) = solve_anchors(&model, record);
    record
        .anchors
        .iter()
        .zip(states)
        .map(|(&(p, a), s)| (p, a, s))
        .collect()
}

/// Attach one of a ce dimension's points, or detach it with `None`.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::set_dimension_anchor`.
pub fn set_dimension_anchor<H: SessionHost + ?Sized>(
    host: &mut H,
    dimension: DimensionId,
    point: usize,
    anchor: Option<Anchor>,
) -> Result<AnchorOutcome, E> {
    let core = host.core();
    let mut model = open_model(core)?;
    let record = model
        .dimension(dimension)
        .ok_or(E::no_dimension(dimension))?;
    refuse_locked(core, record.annot)?;
    let page = dimension_page(core, record);
    check_point(dimension, &record.kind, point)?;
    if let Some(a) = anchor {
        check_anchor(core, &model, (dimension, &record.kind, page), a)?;
    }
    let before_label = measured_label(core, &model, dimension);
    if let Some(d) = model.dimension_mut(dimension) {
        d.anchors.retain(|(p, _)| *p != point);
        if let Some(a) = anchor {
            d.anchors.push((point, a));
            d.anchors.sort_by_key(|(p, _)| *p);
        }
    }
    let state = solve_record(&mut model, dimension).and_then(|states| {
        let r = model.dimension(dimension)?;
        r.anchors
            .iter()
            .position(|(p, _)| *p == point)
            .and_then(|i| states.get(i).copied())
    });
    let attached = anchor.is_some();
    let kind = CommandKind::SetDimensionAnchor { attached };
    commit_model(host, &model, &[dimension], kind)?;
    let after_label = measured_label(host.core(), &model, dimension);
    Ok(AnchorOutcome::new(before_label, after_label, state))
}

/// [`add_dimension`] with points attached from the start. Pushes two
/// commands when `anchors` is not empty, then `fold`s them into one.
///
/// # Errors
///
/// As `pdfcer_core::edit::DimensionsMut::add_dimension_anchored`.
pub fn add_dimension_anchored<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    group: GroupId,
    kind: DimensionKind,
    anchors: &[(usize, Anchor)],
    fold: impl FnOnce(&mut H),
) -> Result<(ObjId, DimensionId), E> {
    if anchors.is_empty() {
        return add_dimension(host, page_index, group, kind);
    }
    let core = host.core();
    let model = open_model(core)?;
    let id = model.next_dimension_id();
    let page = page_slots(core)?.get(page_index).map(|s| s.id);
    let mut bound: Vec<(usize, Anchor)> = Vec::new();
    for &(point, a) in anchors {
        check_point(id, &kind, point)?;
        check_anchor(core, &model, (id, &kind, page), a)?;
        bound.retain(|(p, _)| *p != point);
        bound.push((point, a));
    }
    bound.sort_by_key(|(p, _)| *p);
    let probe = DimensionRecord {
        id,
        group,
        kind,
        annot: None,
        ap: None,
        style: StyleOverrides::default(),
        label_override: None,
        anchors: bound.clone(),
    };
    let (solved, _) = solve_anchors(&model, &probe);

    let (annot, new_id) = add_dimension(host, page_index, group, solved)?;
    let mut model = read_model(host.core());
    if let Some(d) = model.dimension_mut(new_id) {
        d.anchors = bound;
    }
    let kind = CommandKind::SetDimensionAnchor { attached: true };
    commit_model(host, &model, &[], kind)?;
    fold(host);
    Ok((annot, new_id))
}

/// Refuse a point `kind` does not have.
fn check_point(id: DimensionId, kind: &DimensionKind, point: usize) -> Result<(), E> {
    let count = kind.anchor_point_count();
    if point >= count {
        return Err(E::AnchorPointOutOfRange {
            id: id.0,
            point,
            count,
        });
    }
    Ok(())
}
