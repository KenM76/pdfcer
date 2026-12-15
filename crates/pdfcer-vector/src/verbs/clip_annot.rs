//! Capturing one annotation for the clipboard.

use pdfcer_annot::annot::Annotation;
use pdfcer_model::object::{Dict, ObjId, Object};
use pdfcer_session::carry::{Strip, clone_then_patch};
use pdfcer_session::clip::Closure;
use pdfcer_session::session::SessionCore;

use super::ObjectEditError;
use super::markup_style::is_ce_dimension;
use crate::clip::RawAnnotation;
use crate::{Bounds, ClipAnnotation, Point};

type StripKeys<'a> = &'a [(&'static [u8], Strip)];

/// Keys an annotation carries that name something in the SOURCE document
/// only, and are therefore stripped when it goes on the clipboard.
///
/// `/Popup` and `/IRT` would plant a relationship the operator did not
/// select. A marked strip travels as `null` so the paste can disclose it
/// (`/StructParent`, `/Popup`, `/IRT`) or regenerate it (`/NM`); `/P` and
/// `/Parent` are always re-supplied.
const STRIPPED_KEYS: StripKeys<'static> = &[
    (b"P", Strip::Silent),
    (b"Parent", Strip::Silent),
    (b"StructParent", Strip::Marked),
    (b"NM", Strip::Marked),
    (b"Popup", Strip::Marked),
    (b"IRT", Strip::Marked),
];

/// Subtypes refused on the clipboard outright: a widget has its own
/// clipboard (it asks the naming question a raw copy would guess at), a
/// pop-up belongs to the comment that opens it (ISO 32000-1 §12.5.6.14), and
/// a redaction mark is a pending destructive operation, not artwork.
fn raw_copy_refusal(subtype: &str) -> bool {
    matches!(subtype, "Widget" | "Popup" | "Redact")
}

/// Classify and capture one annotation for the clipboard.
///
/// Every carried annotation travels as its own dictionary plus the closure
/// it reaches, so nothing it holds is lost; a ce dimension also carries its
/// model, because its measurement lives in the sidecar. The ce-dimension
/// test runs first: a ce dimension IS a `/Line`, `/Polygon` or `/PolyLine`,
/// and copied raw it would paste as a bare outline with no model record.
///
/// # Errors
///
/// The annotation's closure cannot be carried.
pub fn clip_annotation(
    core: &SessionCore,
    annot: &Annotation,
) -> Result<ClipAnnotation, ObjectEditError> {
    let subtype = String::from_utf8_lossy(&annot.subtype).into_owned();
    let unsupported = || ClipAnnotation::Unsupported {
        subtype: subtype.clone(),
    };
    let Some(id) = annot.id else {
        return Ok(unsupported());
    };
    let Some(Object::Dict(dict)) = core.value(id).cloned() else {
        return Ok(unsupported());
    };
    if is_ce_dimension(core, id, &dict) {
        // A ce dimension whose sidecar record is absent (annotation and
        // model disagree) is carried as unsupported, not raw: pasting the
        // outline without the measurement is silently wrong.
        return Ok(clip_dimension(core, annot, id, &dict)?.unwrap_or_else(unsupported));
    }
    if raw_copy_refusal(&subtype) {
        return Ok(unsupported());
    }
    clip_raw_annotation(core, annot, id, &dict, STRIPPED_KEYS)
}

/// The clipboard form of the ce dimension on annotation `id`; `None` when
/// the model has no record (or group) for it.
///
/// Everything its label is derived from travels, so the paste reads the same
/// as the copy; `source` and `anchors` let the paste re-point an anchor whose
/// target is in the same clip and disclose one whose is not. `/OC` is
/// dropped when it names the group's own layer: the destination group
/// supplies its own.
fn clip_dimension(
    core: &SessionCore,
    annot: &Annotation,
    id: ObjId,
    dict: &Dict,
) -> Result<Option<ClipAnnotation>, ObjectEditError> {
    let model = pdfcer_dimension::verbs::read_model(core);
    let Some(record) = model.dimensions().iter().find(|d| d.annot == Some(id)) else {
        return Ok(None);
    };
    let Some(group) = model.group(record.group) else {
        return Ok(None);
    };
    let group_layer = group
        .ocg
        .is_some_and(|ocg| dict.get(b"OC") == Some(&Object::Reference(ocg)));
    let mut strip = STRIPPED_KEYS.to_vec();
    if group_layer {
        strip.push((b"OC", Strip::Silent));
    }
    let ClipAnnotation::Raw(raw) = clip_raw_annotation(core, annot, id, dict, &strip)? else {
        return Ok(None);
    };
    Ok(Some(ClipAnnotation::Dimension {
        group_name: group.name.clone(),
        format: group.format,
        scale: group.scale,
        standard: group.standard,
        group_style: group.style,
        style: record.style,
        label_override: record.label_override.clone(),
        kind: Box::new(record.kind.clone()),
        source: Some(record.id),
        anchors: record.anchors.clone(),
        raw,
    }))
}

/// Carry an annotation as its own dictionary plus the closure it reaches.
fn clip_raw_annotation(
    core: &SessionCore,
    annot: &Annotation,
    id: ObjId,
    dict: &Dict,
    strip: StripKeys<'_>,
) -> Result<ClipAnnotation, ObjectEditError> {
    let subtype = String::from_utf8_lossy(&annot.subtype).into_owned();
    let view = core.view();
    let mut closure = Closure::new(&view);
    closure.pin_self(id)?;
    let carried = clone_then_patch(dict, &mut closure, strip, Vec::new())?;
    Ok(ClipAnnotation::Raw(Box::new(RawAnnotation::from_parts(
        subtype,
        carried,
        closure.objects,
        annot.rect.map(|r| Bounds {
            min: Point::new(r.llx, r.lly),
            max: Point::new(r.urx, r.ury),
        }),
    ))))
}
