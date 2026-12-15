//! Colour, line width, dash and opacity for paths inside a form XObject.

use pdfcer_forms::annot_author::Color;
use pdfcer_model::content::ContentStream;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

use super::ObjectEditError;
use super::host::ObjectHost;
use super::resources::{bind_resource, free_name_in};
use super::surgery::{form_surgery_extras, leaf_siblings, page_objects};
use crate::outcome::{
    FormExtras, FormPaintOutcome, FormSurgeryOutcome, PaintOutcome, PaintRefusal,
};
use crate::style_wrap::style::{page_scales, takes_style, wrap_styled};
use crate::verbs::paint::{not_a_path, paint_refusal};
use crate::{PlannedEdit, StrokeStyle, VectorEditError, VectorObject, plan_recolour};

const SHARED_FORM_GS_NOTE: &str = "stroke style: the /ExtGState entry was added to a /Resources \
     dictionary the form shares with other forms or pages; it is unreferenced there and changes \
     nothing about how they render";

/// Validate the whole selection (range, one invocation), then split it into
/// leaves to change and leaves `refuse` turns away.
fn sort_leaves<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
    refuse: impl Fn(&VectorObject, usize) -> Option<PaintRefusal>,
) -> Result<(Vec<usize>, Vec<PaintRefusal>), ObjectEditError> {
    leaf_siblings::<H, ObjectEditError>(host, page_index, leaf_indices)?;
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    let mut accepted = Vec::new();
    let mut refused = Vec::new();
    for &i in leaf_indices {
        let count = model.leaves.len();
        let leaf = model
            .leaves
            .get(i)
            .ok_or(ObjectEditError::FormLeafOutOfRange { index: i, count })?;
        match refuse(&leaf.object, i) {
            Some(r) => refused.push(r),
            None => accepted.push(i),
        }
    }
    Ok((accepted, refused))
}

/// The form XObject the (already validated) leaves live in.
fn leaf_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaves: &[usize],
) -> Result<ObjId, ObjectEditError> {
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    let count = model.leaves.len();
    let first = leaves.first().copied().unwrap_or_default();
    model
        .leaves
        .get(first)
        .and_then(|l| l.containment.last().copied())
        .ok_or(ObjectEditError::FormLeafOutOfRange {
            index: first,
            count,
        })
}

/// Allocate the style's `/ExtGState` and bind it in the form's own
/// `/Resources` under a free name, as extras for the form edit. Returns the
/// extras and the name.
fn bind_form_ext_gstate<H: ObjectHost + ?Sized>(
    host: &mut H,
    form: ObjId,
    style: &StrokeStyle,
) -> Result<(FormExtras, Vec<u8>), ObjectEditError> {
    let Some(Object::Stream(stream)) = host.core().value(form) else {
        return Err(ObjectEditError::NotADictionary {
            id: form,
            key: "Subtype",
        });
    };
    let form_dict = stream.dict.clone();
    let resources = match form_dict.get(b"Resources") {
        Some(r) => host
            .core()
            .resolve(r)
            .as_dict()
            .cloned()
            .unwrap_or_default(),
        None => return Err(ObjectEditError::FormInheritsResources { form }),
    };
    let name = free_name_in(host.core(), &resources, b"ExtGState", "pdfcerGS");
    let gs_id = ObjId::new(
        host.core_mut()
            .alloc_number()
            .ok_or(ObjectEditError::ObjectNumbersExhausted)?,
        0,
    );
    let (writes, shared) = bind_resource(
        host.core(),
        form,
        false,
        b"ExtGState",
        &name,
        Object::Reference(gs_id),
    );
    let mut extras = FormExtras {
        writes: vec![ObjectWrite {
            id: gs_id,
            before: None,
            after: Some(Object::Dict(style.ext_gstate())),
        }],
        ..FormExtras::default()
    };
    for (id, value) in writes {
        match value {
            Object::Dict(d) if id == form => {
                extras.form_dict = Some(merge_form_dict(&form_dict, d));
            }
            value => extras.writes.push(ObjectWrite {
                id,
                before: host.core().state.get(&id).cloned(),
                after: Some(value),
            }),
        }
    }
    if shared {
        extras.disclosures.push(SHARED_FORM_GS_NOTE.to_owned());
    }
    Ok((extras, name))
}

/// Only the `/Resources` the binding changed is taken from `bound`; the form's
/// other keys are kept as they stand.
fn merge_form_dict(current: &Dict, bound: Dict) -> Dict {
    let mut out = current.clone();
    if let Some(r) = bound.get(b"Resources") {
        out.insert(Name::from(b"Resources"), r.clone());
    }
    out
}

/// Rewrite the content of the form the `leaves` sit in, committing `extras`
/// with it; `plan` sees the leaves' in-form objects.
///
/// # Errors
///
/// A refused guard, a stale or cross-form leaf, or the planner's refusal.
pub fn wrap_leaves<H, E>(
    host: &mut H,
    kind: CommandKind,
    page_index: usize,
    leaves: &[usize],
    extras: FormExtras,
    plan: impl FnOnce(&ContentStream, &[&VectorObject]) -> Result<PlannedEdit, VectorEditError>,
) -> Result<FormSurgeryOutcome, E>
where
    H: ObjectHost + ?Sized,
    E: From<ObjectEditError>,
{
    let siblings = leaf_siblings::<H, E>(host, page_index, leaves)?;
    let first = leaves.first().copied().unwrap_or_default();
    form_surgery_extras(host, kind, page_index, first, extras, |stream, model, _| {
        let count = model.objects.len();
        let objs = siblings
            .iter()
            .map(|&i| {
                model
                    .objects
                    .get(i)
                    .ok_or(VectorEditError::ObjectOutOfRange { index: i, count })
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(ObjectEditError::from)?;
        plan(stream, &objs).map_err(|e| E::from(ObjectEditError::from(e)))
    })
}

fn no_change(refused: Vec<PaintRefusal>) -> FormPaintOutcome {
    FormPaintOutcome {
        paint: PaintOutcome::from_parts(Vec::new(), refused, Vec::new()),
        reach: None,
    }
}

fn changed(
    changed: Vec<usize>,
    refused: Vec<PaintRefusal>,
    reach: FormSurgeryOutcome,
) -> FormPaintOutcome {
    FormPaintOutcome {
        paint: PaintOutcome::from_parts(changed, refused, Vec::new()),
        reach: Some(reach),
    }
}

/// Set the fill and/or stroke of the in-form paths named by `leaf_indices`.
///
/// # Errors
///
/// A refused guard, a stale or cross-form leaf, or the planner's refusal.
pub fn set_object_paint_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
    fill: Option<Color>,
    stroke: Option<Color>,
) -> Result<FormPaintOutcome, ObjectEditError> {
    let (accepted, refused) = sort_leaves(host, page_index, leaf_indices, |obj, i| {
        paint_refusal(obj, i, fill.is_some(), stroke.is_some())
    })?;
    if accepted.is_empty() || (fill.is_none() && stroke.is_none()) {
        return Ok(no_change(refused));
    }
    let reach = wrap_leaves::<H, ObjectEditError>(
        host,
        CommandKind::SetObjectPaint,
        page_index,
        &accepted,
        FormExtras::default(),
        |stream, objs| plan_recolour(stream, objs, fill, stroke),
    )?;
    Ok(changed(accepted, refused, reach))
}

/// Set the line width, dash and opacity of the in-form paths named by
/// `leaf_indices`; opacity binds an `/ExtGState` in the form's own resources.
///
/// # Errors
///
/// An invalid style, a form that inherits its resources, or as
/// [`set_object_paint_in_form`].
pub fn set_object_stroke_style_in_form<H: ObjectHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    leaf_indices: &[usize],
    style: &StrokeStyle,
) -> Result<FormPaintOutcome, ObjectEditError> {
    style.validate()?;
    let (accepted, refused) = sort_leaves(host, page_index, leaf_indices, |obj, i| {
        (!takes_style(obj, style)).then(|| not_a_path(i))
    })?;
    if accepted.is_empty() || style.is_empty() {
        return Ok(no_change(refused));
    }
    let (mut extras, gs_name) = if style.sets_alpha() {
        let form = leaf_form(host, page_index, &accepted)?;
        let (extras, name) = bind_form_ext_gstate(host, form, style)?;
        (extras, Some(name))
    } else {
        (FormExtras::default(), None)
    };
    let model = page_objects::<H, ObjectEditError>(host, page_index)?;
    let page_objs: Vec<&VectorObject> = accepted
        .iter()
        .filter_map(|&i| model.leaves.get(i).map(|l| &l.object))
        .collect();
    let scales = page_scales(&page_objs, style, &mut extras.disclosures);
    let reach = wrap_leaves::<H, ObjectEditError>(
        host,
        CommandKind::SetObjectStrokeStyle,
        page_index,
        &accepted,
        extras,
        |stream, objs| wrap_styled(stream, objs, style, gs_name.as_deref(), &scales),
    )?;
    Ok(changed(accepted, refused, reach))
}
