//! ce dimension queries.

use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_model::page_tree::page_slots;
use pdfcer_session::session::SessionCore;

use super::DimensionEditError as E;
use super::model::{group_of, page_user_unit, read_model, style_of, user_unit};
use crate::{
    DimensionId, DimensionKind, DimensionPreview, DimensionStyle, GroupId, MeasurementDisplay,
    annot_form, author_dimension, author_dimension_with_label, resolve_style,
};

/// What a ce dimension would draw with geometry `moved`.
///
/// # Errors
///
/// An unknown ce dimension, or one whose group is missing.
pub fn dimension_preview(
    core: &SessionCore,
    id: DimensionId,
    moved: &DimensionKind,
) -> Result<DimensionPreview, E> {
    let model = read_model(core);
    let record = model.dimension(id).ok_or(E::no_dimension(id))?;
    let style = style_of(core, group_of(&model, record)?, record);
    let label = record.label_override.as_deref();
    Ok(DimensionPreview::new(author_dimension_with_label(
        moved, style, label,
    )))
}

/// What a new ce dimension in `group` would draw on a page of user unit 1.
///
/// # Errors
///
/// An unknown group.
pub fn new_dimension_preview(
    core: &SessionCore,
    group: GroupId,
    kind: &DimensionKind,
) -> Result<DimensionPreview, E> {
    preview_at(core, group, kind, |style| style)
}

/// What a new ce dimension in `group` would draw on a page.
///
/// # Errors
///
/// A page out of range, or an unknown group.
pub fn new_dimension_preview_on(
    core: &SessionCore,
    page_index: usize,
    group: GroupId,
    kind: &DimensionKind,
) -> Result<DimensionPreview, E> {
    let slots = page_slots(core)?;
    let page = slots
        .get(page_index)
        .ok_or(E::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    preview_at(core, group, kind, |style| {
        style.on_user_unit(page_user_unit(core, page))
    })
}

fn preview_at(
    core: &SessionCore,
    group: GroupId,
    kind: &DimensionKind,
    adjust: impl FnOnce(DimensionStyle) -> DimensionStyle,
) -> Result<DimensionPreview, E> {
    let model = read_model(core);
    let group = model.group(group).ok_or(E::no_group(group))?;
    let style = adjust(DimensionStyle::from(group));
    Ok(DimensionPreview::new(author_dimension(kind, style)))
}

/// The value a ce dimension displays.
#[must_use]
pub fn dimension_display(core: &SessionCore, id: DimensionId) -> Option<MeasurementDisplay> {
    let model = read_model(core);
    let record = model.dimension(id)?;
    let style = resolve_style(model.group(record.group)?, &record.style);
    Some(
        record
            .kind
            .display_on(user_unit(core, record), style.scale, style.format),
    )
}

/// The ce dimension an annotation belongs to.
#[must_use]
pub fn dimension_for_annotation(core: &SessionCore, annot: ObjId) -> Option<DimensionId> {
    read_model(core)
        .dimensions()
        .iter()
        .find(|r| r.annot == Some(annot))
        .map(|r| r.id)
}

/// Each ce dimension on a page with its annotation's normalized `/Rect`.
#[must_use]
pub fn dimension_rects(core: &SessionCore, page_index: usize) -> Vec<(DimensionId, [f64; 4])> {
    let Some(page_id) = page_at(core, page_index) else {
        return Vec::new();
    };
    read_model(core)
        .dimensions()
        .iter()
        .filter_map(|record| {
            let dict = annot_on(core, record.annot?, page_id)?;
            let rect = dict.get(b"Rect")?.as_array()?;
            let v: Vec<f64> = rect.iter().filter_map(Object::as_number).collect();
            let &[llx, lly, urx, ury] = v.as_slice() else {
                return None;
            };
            Some((
                record.id,
                [llx.min(urx), lly.min(ury), llx.max(urx), lly.max(ury)],
            ))
        })
        .collect()
}

/// The groups with a ce dimension on a page, in model order.
#[must_use]
pub fn dimension_groups_on_page(core: &SessionCore, page_index: usize) -> Vec<GroupId> {
    let Some(page_id) = page_at(core, page_index) else {
        return Vec::new();
    };
    let model = read_model(core);
    let on_page = |id: GroupId| {
        model.members(id).any(|record| {
            record
                .annot
                .is_some_and(|annot| annot_on(core, annot, page_id).is_some())
        })
    };
    model
        .groups()
        .iter()
        .map(|g| g.id)
        .filter(|id| on_page(*id))
        .collect()
}

/// Whether `annot` carries a ce dimension's own form, sidecar or not.
#[must_use]
pub fn is_measure_kind_form(core: &SessionCore, annot: &Dict) -> bool {
    annot_form::is_measure_kind_form(annot, |o| match o {
        Object::Reference(r) => core.value(*r).cloned().unwrap_or(Object::Null),
        other => other.clone(),
    })
}

/// The object id of a page.
fn page_at(core: &SessionCore, page_index: usize) -> Option<ObjId> {
    Some(page_slots(core).ok()?.get(page_index)?.id)
}

/// `annot`'s dictionary, when it says it is on `page`.
fn annot_on(core: &SessionCore, annot: ObjId, page: ObjId) -> Option<&Dict> {
    core.value(annot)?
        .as_dict()
        .filter(|d| d.get(b"P").and_then(Object::as_reference) == Some(page))
}
