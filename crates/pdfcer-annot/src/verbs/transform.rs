//! Moving and rotating an annotation (ISO 32000-1 §12.5.2 `/Rect`, §12.5.5
//! appearance `/Matrix`).
//!
//! Both verbs refuse a ce dimension by name. Recognising one needs the
//! dimension reader, which lives above this crate, so the caller passes it
//! in as `is_dimension`; it is consulted at the same point in the refusal
//! order as when these bodies lived in core.

use pdfcer_geom::geometry::{Matrix, Point};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use super::geometry::{
    bound_points, map_flat_collecting, transformed_box_bound, translated_geometry,
};
use super::{
    AnnotEditError, check_certification, check_certification_for_annotation,
    existing_appearance_id, locate_annotation,
};
use crate::annot::Annotation;
use crate::annot_change::{AnnotationMove, AnnotationRotate, RectDerivation};
use crate::widget_frame::{read_matrix, read_rect_array};

/// Workspace-internal body of `AnnotationsMut::move_annotation`.
///
/// # Errors
///
/// As that verb.
pub fn move_annotation<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    dx: f64,
    dy: f64,
    is_dimension: impl FnOnce(&H, ObjId, &Annotation) -> bool,
) -> Result<AnnotationMove, AnnotEditError> {
    // LOCATE first, so "that is not an annotation" is reported as such
    // rather than masked by a certification refusal the caller would then
    // chase on the wrong object — the ordering `delete_annotation`
    // established and for the same reason.
    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    let subtype = target.subtype_label();
    // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }
    // Encryption first: a document-level refusal outranks the subtype
    // routing below, which would name a verb that fails the same way.
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    // Route the two that already have richer verbs. Refused, not
    // delegated: `move_dimension` re-measures and `move_widget` reports
    // its siblings, and silently doing less under this name would be a
    // second, worse way to move them.
    if is_dimension(host, annot_id, &target) {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "ce dimension".to_owned(),
            use_instead: "move_dimension",
            why: "a ce dimension must RE-MEASURE when it moves, which this verb does not do",
        });
    }
    if target.subtype == b"Widget" {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "move_widget(fqn, index, dx, dy)",
            why: "a widget belongs to a field, and moving it by object id would leave the field's other widgets unreported",
        });
    }

    check_certification(host.core())?;

    let Some(rect) = target.rect else {
        return Err(AnnotEditError::AnnotationRectMissing { subtype });
    };
    let Some(Object::Dict(dict)) = host.core().value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "Rect",
        });
    };
    let mut updated = dict.clone();

    let moved =
        page_tree::Rect::from_corners(rect.llx + dx, rect.lly + dy, rect.urx + dx, rect.ury + dy);
    updated.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(moved.llx),
            Object::Real(moved.lly),
            Object::Real(moved.urx),
            Object::Real(moved.ury),
        ]),
    );

    let graph = host.core();
    let moved_keys = translated_geometry(&updated, &|o| graph.resolve(o).clone(), dx, dy);
    let mut geometry_keys_moved: Vec<String> = Vec::new();
    for (key, value) in moved_keys {
        updated.insert(Name::from(key), value);
        geometry_keys_moved.push(String::from_utf8_lossy(key).into_owned());
    }

    let appearance_carried = updated.contains_key(b"AP");
    let rect_differences_untouched = updated.contains_key(b"RD");
    let popup_left_behind = updated.get(b"Popup").and_then(Object::as_reference);

    let command = Command {
        kind: CommandKind::MoveAnnotation,
        objects: vec![ObjectWrite {
            id: annot_id,
            before: host.core().state.get(&annot_id).cloned(),
            after: Some(Object::Dict(updated)),
        }],
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);

    Ok(AnnotationMove {
        subtype,
        from: rect,
        to: moved,
        geometry_keys_moved,
        appearance_carried,
        rect_differences_untouched,
        popup_left_behind,
    })
}
/// Workspace-internal body of `AnnotationsMut::rotate_annotation`.
///
/// # Errors
///
/// As that verb.
pub fn rotate_annotation<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    anchor: (f64, f64),
    degrees: f64,
    is_dimension: impl FnOnce(&H, ObjId, &Annotation) -> bool,
) -> Result<AnnotationRotate, AnnotEditError> {
    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    let subtype = target.subtype_label();
    // Encryption first: a document-level refusal outranks the subtype
    // routing below, which would name a verb that fails the same way.
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }

    if is_dimension(host, annot_id, &target) {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "ce dimension".to_owned(),
            use_instead: "rotate_dimension",
            why: "a ce dimension's orientation is part of its measurement, so turning it must re-measure rather than spin a rectangle",
        });
    }
    if target.subtype == b"Widget" {
        // A widget turns by quarter-turn `/MK /R` plus a redrawn appearance
        // (`rotate_widget`), never by this free-angle transform.
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "rotate_widget",
            why: "a widget's rotation is /MK /R (ISO 32000-1 12.5.6.19 Table 189), a multiple-of-90 declaration COUNTERCLOCKWISE relative to the page, plus an appearance redrawn in the rotated frame -- not a free-angle transform of a rectangle. Use rotate_widget(fqn, index, degrees), which does both",
        });
    }

    if !degrees.is_finite() {
        return Err(AnnotEditError::ResizeFactorInvalid {
            axis: "degrees",
            value: degrees,
        });
    }

    check_certification_for_annotation(host.core())?;

    let Some(rect) = target.rect else {
        return Err(AnnotEditError::AnnotationRectMissing { subtype });
    };
    let Some(Object::Dict(dict)) = host.core().value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "Rect",
        });
    };
    let mut updated = dict.clone();

    let radians = degrees.to_radians();
    let pivot = Point {
        x: anchor.0,
        y: anchor.1,
    };
    // Rotation about a point, not about the origin. `Matrix::about`
    // exists for exactly this and is used rather than hand-composing
    // translate/rotate/translate -- one implementation of the idea.
    let rot = Matrix::rotate(radians).about(pivot);

    // ---- geometry keys. Rotating these is unconditional and exact.
    //
    // `Pass 155.1`: the points are collected as well as written, because
    // the new /Rect is derived from the ARTWORK and the rotated geometry
    // IS the artwork when there is no appearance stream. `before` gives
    // back the border allowance the old rectangle carried; `after` gives
    // the box the new one must contain.
    let mut geometry_keys_rotated = Vec::new();
    let mut geom_before: Vec<(f64, f64)> = Vec::new();
    let mut geom_after: Vec<(f64, f64)> = Vec::new();
    for key in [
        b"L".as_slice(),
        b"Vertices".as_slice(),
        b"QuadPoints".as_slice(),
        b"CL".as_slice(),
    ] {
        let resolved = updated.get(key).map(|o| host.core().resolve(o).clone());
        if let Some(Object::Array(items)) = resolved
            && !items.is_empty()
        {
            let out = map_flat_collecting(&items, rot, &mut geom_before, &mut geom_after);
            updated.insert(Name::from(key), Object::Array(out));
            geometry_keys_rotated.push(String::from_utf8_lossy(key).into_owned());
        }
    }
    let ink = updated
        .get(b"InkList")
        .map(|o| host.core().resolve(o).clone());
    if let Some(Object::Array(strokes)) = ink
        && !strokes.is_empty()
    {
        let out: Vec<Object> = strokes
            .iter()
            .map(|st| match host.core().resolve(st) {
                Object::Array(pts) => Object::Array(map_flat_collecting(
                    pts,
                    rot,
                    &mut geom_before,
                    &mut geom_after,
                )),
                other => other.clone(),
            })
            .collect();
        updated.insert(Name::from(b"InkList"), Object::Array(out));
        geometry_keys_rotated.push("InkList".to_owned());
    }

    // ---- the appearance's composed /Matrix, computed BEFORE /Rect
    // because /Rect is now derived from it (`Pass 155.1`).
    //
    // About the appearance's OWN origin, not the page anchor: §12.5.5
    // step (b) re-derives the translation from the new /Rect, so a
    // page-space pivot composed in here would be applied twice.
    let ap = existing_appearance_id(&updated).and_then(|ap_id| match host.core().value(ap_id) {
        Some(Object::Stream(stream)) => {
            let stream = stream.clone();
            let existing = read_matrix(host.core(), &stream.dict);
            let bbox = stream
                .dict
                .get(b"BBox")
                .and_then(|o| read_rect_array(host.core(), o));
            Some((ap_id, stream, existing, bbox))
        }
        _ => None,
    });
    let composed = ap
        .as_ref()
        .map(|(_, _, existing, _)| existing.post_concat(Matrix::rotate(radians)));

    // ---- /Rect, derived from the artwork rather than from the previous
    // /Rect (`Pass 155.1` — see the verb's doc comment for the defect
    // this replaces and why the three rules are ordered this way).
    let (rotated, rect_derived_from) = 'derive: {
        // (a) The artwork is an appearance stream. §12.5.5 step (a) is
        //     the only thing that says where its ink lands, so the new
        //     rectangle is that box -- times whatever anisotropic scale
        //     the OLD placement was already applying, so a producer's
        //     deliberately-stretched appearance keeps its stretch.
        //
        //     That scale is invariant under this rule (the new /Rect is
        //     the new box times it, so recovering it next turn yields the
        //     same numbers), which is what makes the verb composable.
        if let (Some((_, _, existing, Some(bbox))), Some(composed)) = (ap.as_ref(), composed)
            && let Some(old_box) = transformed_box_bound(*bbox, *existing)
            && let Some(new_box) = transformed_box_bound(*bbox, composed)
        {
            let sx = (rect.urx - rect.llx) / (old_box[2] - old_box[0]);
            let sy = (rect.ury - rect.lly) / (old_box[3] - old_box[1]);
            if sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0 {
                let (w, h) = (
                    (new_box[2] - new_box[0]) * sx,
                    (new_box[3] - new_box[1]) * sy,
                );
                // The artwork's centre is the /Rect's centre (step (c)
                // maps the transformed box onto /Rect exactly), so it
                // moves exactly where the rotation sends that point.
                let c = rot.map_point(Point {
                    x: (rect.llx + rect.urx) / 2.0,
                    y: (rect.lly + rect.ury) / 2.0,
                });
                break 'derive (
                    page_tree::Rect::from_corners(
                        c.x - w / 2.0,
                        c.y - h / 2.0,
                        c.x + w / 2.0,
                        c.y + h / 2.0,
                    ),
                    RectDerivation::Artwork,
                );
            }
        }
        // (b) No usable appearance, but geometry keys turned exactly.
        //     Bound them and re-apply the allowance the old rectangle
        //     kept beyond the old geometry -- a single scalar, because
        //     four per-side insets do not survive a rotation that is not
        //     a quarter turn (the same reason /RD is left alone). The
        //     allowance is invariant under this rule, so it composes.
        if let (Some(b), Some(a)) = (bound_points(&geom_before), bound_points(&geom_after)) {
            let pad = [
                b[0] - rect.llx,
                b[1] - rect.lly,
                rect.urx - b[2],
                rect.ury - b[3],
            ]
            .into_iter()
            .fold(0.0f64, f64::max);
            break 'derive (
                page_tree::Rect::from_corners(a[0] - pad, a[1] - pad, a[2] + pad, a[3] + pad),
                RectDerivation::Geometry,
            );
        }
        // (c) Neither. The artwork is the rectangle itself -- a /Square
        //     or /Circle with no /AP -- and there is nowhere to record an
        //     orientation, so the upright bound of the rotated rectangle
        //     is the only answer available. It is NOT composable and the
        //     outcome says so.
        let mapped: Vec<(f64, f64)> = [
            (rect.llx, rect.lly),
            (rect.urx, rect.lly),
            (rect.urx, rect.ury),
            (rect.llx, rect.ury),
        ]
        .into_iter()
        .map(|(x, y)| {
            let p = rot.map_point(Point { x, y });
            (p.x, p.y)
        })
        .collect();
        let b = bound_points(&mapped).unwrap_or([rect.llx, rect.lly, rect.urx, rect.ury]);
        (
            page_tree::Rect::from_corners(b[0], b[1], b[2], b[3]),
            RectDerivation::PreviousRect,
        )
    };
    updated.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(rotated.llx),
            Object::Real(rotated.lly),
            Object::Real(rotated.urx),
            Object::Real(rotated.ury),
        ]),
    );

    let rd = updated.get(b"RD").map(|o| host.core().resolve(o).clone());
    let rect_differences_untouched = matches!(rd, Some(Object::Array(ref a)) if !a.is_empty());

    // ---- the appearance: write back the /Matrix composed above.
    let mut objects = Vec::new();
    let mut appearance_matrix_updated = false;
    if let (Some((ap_id, stream, _, _)), Some(composed)) = (ap, composed) {
        let mut stream = stream;
        stream.dict.insert(
            Name::from(b"Matrix"),
            Object::Array(
                [
                    composed.a, composed.b, composed.c, composed.d, composed.e, composed.f,
                ]
                .iter()
                .map(|v| Object::Real(*v))
                .collect(),
            ),
        );
        objects.push(ObjectWrite {
            id: ap_id,
            before: host.core().state.get(&ap_id).cloned(),
            after: Some(Object::Stream(stream)),
        });
        appearance_matrix_updated = true;
    }

    objects.push(ObjectWrite {
        id: annot_id,
        before: host.core().state.get(&annot_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    let command = Command {
        kind: CommandKind::RotateAnnotation,
        objects,
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);

    Ok(AnnotationRotate {
        subtype: target.subtype_label(),
        degrees,
        from: rect,
        to: rotated,
        geometry_keys_rotated,
        appearance_matrix_updated,
        rect_differences_untouched,
        rect_derived_from,
    })
}

/// Workspace-internal body of `AnnotationsMut::set_annotation_rotation`.
///
/// # Errors
///
/// As that verb.
pub fn set_annotation_rotation<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    anchor: (f64, f64),
    degrees: f64,
    is_dimension: impl FnOnce(&H, ObjId, &Annotation) -> bool,
) -> Result<AnnotationRotate, AnnotEditError> {
    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    let subtype = target.subtype_label();
    // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }

    // Encryption first: a document-level refusal outranks the subtype
    // routing below, which would name a verb that fails the same way.
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }

    if !degrees.is_finite() {
        return Err(AnnotEditError::ResizeFactorInvalid {
            axis: "degrees",
            value: degrees,
        });
    }

    // The current angle, from the file rather than from the caller. The
    // two refusals are separated because they tell the operator
    // different things to do about it.
    let Some(ap_id) = host
        .core()
        .value(annot_id)
        .and_then(|o| match o {
            Object::Dict(d) => Some(d.clone()),
            _ => None,
        })
        .as_ref()
        .and_then(existing_appearance_id)
    else {
        return Err(AnnotEditError::AnnotationRotationUnreadable {
            subtype,
            why: "it has no appearance stream, and ISO 32000-1 12.5.2 requires /Rect to be upright -- so there is nowhere in this annotation an orientation could be recorded",
        });
    };
    let Some(Object::Stream(stream)) = host.core().value(ap_id) else {
        return Err(AnnotEditError::AnnotationRotationUnreadable {
            subtype,
            why: "its /AP /N does not resolve to a stream, so there is no appearance /Matrix to read an angle from",
        });
    };
    let m = read_matrix(host.core(), &stream.dict);
    let Some(current) = crate::annot::rotation_degrees([m.a, m.b, m.c, m.d, m.e, m.f]) else {
        return Err(AnnotEditError::AnnotationRotationUnreadable {
            subtype,
            why: "its appearance /Matrix is not a rotation with a uniform scale -- a shear or a mirror is not an angle, and reporting the nearest one would seed a properties field with an invention",
        });
    };

    rotate_annotation(host, annot_id, anchor, degrees - current, is_dimension)
}
