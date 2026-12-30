//! Reshaping a markup annotation in place: one vertex of a polygon, polyline
//! or line, or one ink point or stroke (ISO 32000-1 §12.5.6.7 to §12.5.6.13).
//!
//! The plan functions are the pure half (every gate, the geometry edit, the
//! bake); the preview and the verb both run them, so a preview cannot drift
//! from the write. The session's quad-point corner order is a parameter.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation, locate_annotation};
use pdfcer_dimension::verbs::VertexEdit;
use pdfcer_forms::annot_author::spec_kind::{
    VertexGeometry, spec_vertex_count, vertex_geometry_mut,
};
use pdfcer_forms::annot_author::{self, MarkupSpec, SpecReadError};
use pdfcer_forms::verbs::markup_ap;
use pdfcer_forms::verbs::markup_rebake_keys::keep_markup_source_keys;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::{CommandKind, VertexEditKind};
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::markup_regen::{commit_regenerated_markup, regenerate_markup_appearance};
use super::markup_style::{dropped_properties, is_ce_dimension};
use crate::annot_outcome::{AnnotationReshape, InkEdit, InkForecast, InkReshape, ReshapeForecast};

/// A refusal from a reshape verb; core maps each variant onto the
/// `EditError` variant of the same name.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum ReshapeError {
    Annot(AnnotEditError),
    MarkupSpec(SpecReadError),
    AnnotationIsCeDimension {
        id: ObjId,
    },
    AnnotationLocked {
        id: ObjId,
        subtype: String,
    },
    NotADictionary {
        id: ObjId,
        key: &'static str,
    },
    AnnotationVertexIndexOutOfRange {
        id: ObjId,
        subtype: String,
        index: usize,
        count: usize,
    },
    AnnotationVertexNotPlaceable {
        id: ObjId,
        x: f64,
        y: f64,
    },
    GeometryNotReshapable {
        id: ObjId,
        subtype: String,
        edit: VertexEditKind,
        reason: &'static str,
    },
    InkPointIndexOutOfRange {
        id: ObjId,
        stroke: usize,
        index: usize,
        count: usize,
    },
    InkStrokeIndexOutOfRange {
        id: ObjId,
        index: usize,
        count: usize,
    },
    InkStrokeWouldBreachPointFloor {
        id: ObjId,
        stroke: usize,
        count: usize,
    },
    InkVerbOnNonInk {
        id: ObjId,
        subtype: String,
    },
    InkWouldBeEmpty {
        id: ObjId,
        strokes: usize,
    },
    ReshapeWouldBreachVertexFloor {
        id: ObjId,
        subtype: String,
        remaining: usize,
        minimum: usize,
    },
    TextMarkupVerbOnOther {
        id: ObjId,
        subtype: String,
    },
    EmptyGeometry,
}

impl From<AnnotEditError> for ReshapeError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<SpecReadError> for ReshapeError {
    fn from(e: SpecReadError) -> Self {
        Self::MarkupSpec(e)
    }
}

/// needs to write, computed without writing.
struct ReshapePlan {
    /// The annotation dictionary as the session currently has it.
    current: Dict,
    /// The geometry + style read back from `current`, untouched.
    original: MarkupSpec,
    /// The bake of the RESHAPED spec — dictionary keys, stream, `/Rect`.
    authored: annot_author::AuthoredAppearance,
    /// What to tell the caller.
    forecast: ReshapeForecast,
}

/// The document gates before the annotation gates, then the annotation as
/// the session has it: its located record, its subtype label and its
/// dictionary. §12.8.2.2 Table 254 `P = 3` names annotation "modification".
fn annotation_gates(
    core: &SessionCore,
    annot_id: ObjId,
) -> Result<(Annotation, String, Dict), ReshapeError> {
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    check_certification_for_annotation(core)?;

    let (target, _all) = locate_annotation(core, annot_id)?;
    let subtype = String::from_utf8_lossy(&target.subtype).into_owned();

    let Some(Object::Dict(current)) = core.value(annot_id) else {
        return Err(ReshapeError::NotADictionary {
            id: annot_id,
            key: "Subtype",
        });
    };
    Ok((target, subtype, current.clone()))
}

/// The pure half of an ink reshape. See `EditSession::ink_plan`.
struct InkPlan {
    /// The annotation dictionary as the session currently has it.
    current: Dict,
    /// The bake of the EDITED spec — dictionary keys, stream, `/Rect`.
    authored: annot_author::AuthoredAppearance,
    /// What to tell the caller.
    forecast: InkForecast,
}

/// Apply one [`InkEdit`] to a stroke list, with every geometry guard.
///
/// Split out of `EditSession::ink_plan` for the reason `reshape_spec` is
/// split out of `reshape_plan`: the guards are the interesting part, they are
/// pure, and a pure function is the one a test can drive exhaustively without
/// building a document.
///
/// The stroke index is already known to exist — `EditSession::ink_plan`
/// checks it, because it needs the before-counts anyway and a report is worth
/// more than a second bounds check.
fn apply_ink_edit(
    strokes: &mut Vec<Vec<(f64, f64)>>,
    edit: &InkEdit,
    id: ObjId,
) -> Result<(), ReshapeError> {
    /// The fewest points that still describe a path (§12.5.6.13).
    const POINT_FLOOR: usize = 2;

    let stroke_index = edit.stroke();
    let placeable = |(x, y): (f64, f64)| -> Result<(f64, f64), ReshapeError> {
        if x.is_finite() && y.is_finite() {
            Ok((x, y))
        } else {
            Err(ReshapeError::AnnotationVertexNotPlaceable { id, x, y })
        }
    };
    let out_of_range = |index: usize, count: usize| ReshapeError::InkPointIndexOutOfRange {
        id,
        stroke: stroke_index,
        index,
        count,
    };
    // THE STROKE BOUNDS CHECK LIVES HERE, not only in the caller, and
    // clippy's `indexing_slicing` is what said so. `ink_plan` checks it too
    // (it needs the before-counts anyway), and the first draft of this
    // function LEANED on that — three `strokes[stroke_index]` indexings whose
    // safety was a property of a different function twenty lines away. That is
    // exactly the shape a later refactor breaks silently: move the counts, and
    // a bad index stops being a refusal and becomes a panic.
    let stroke_count = strokes.len();
    if stroke_index >= stroke_count {
        return Err(ReshapeError::InkStrokeIndexOutOfRange {
            id,
            index: stroke_index,
            count: stroke_count,
        });
    }
    let missing = || ReshapeError::InkStrokeIndexOutOfRange {
        id,
        index: stroke_index,
        count: stroke_count,
    };

    match edit {
        InkEdit::MovePoint { point, dx, dy, .. } => {
            let stroke = strokes.get_mut(stroke_index).ok_or_else(missing)?;
            let count = stroke.len();
            let Some(p) = stroke.get_mut(*point) else {
                return Err(out_of_range(*point, count));
            };
            *p = placeable((p.0 + dx, p.1 + dy))?;
        }
        InkEdit::InsertPoint { after, at, .. } => {
            let stroke = strokes.get_mut(stroke_index).ok_or_else(missing)?;
            let count = stroke.len();
            if *after >= count {
                return Err(out_of_range(*after, count));
            }
            let at = placeable((at.x, at.y))?;
            stroke.insert(after.saturating_add(1), at);
        }
        InkEdit::RemovePoint { point, .. } => {
            let stroke = strokes.get_mut(stroke_index).ok_or_else(missing)?;
            let count = stroke.len();
            if *point >= count {
                return Err(out_of_range(*point, count));
            }
            // The floor is checked AFTER the index, deliberately: a caller who
            // named a point that does not exist has a different mistake from
            // one who named the second of two, and being told about the floor
            // would send them looking at the wrong thing.
            if count <= POINT_FLOOR {
                return Err(ReshapeError::InkStrokeWouldBreachPointFloor {
                    id,
                    stroke: stroke_index,
                    count,
                });
            }
            stroke.remove(*point);
        }
        InkEdit::ReplaceStroke { points, .. } => {
            if points.len() < POINT_FLOOR {
                // Replacing a stroke with one point (or none) is the same
                // degenerate result as removing points down to it, reported by
                // the same name so a caller does not have to learn two.
                return Err(ReshapeError::InkStrokeWouldBreachPointFloor {
                    id,
                    stroke: stroke_index,
                    count: points.len(),
                });
            }
            let mut replacement = Vec::with_capacity(points.len());
            for p in points {
                replacement.push(placeable(*p)?);
            }
            *strokes.get_mut(stroke_index).ok_or_else(missing)? = replacement;
        }
        InkEdit::MoveStroke { dx, dy, .. } => {
            let stroke = strokes.get_mut(stroke_index).ok_or_else(missing)?;
            for p in stroke.iter_mut() {
                *p = placeable((p.0 + dx, p.1 + dy))?;
            }
        }
        InkEdit::RemoveStroke { .. } => {
            // Counted on what would REMAIN, not on `strokes.len() > 1`. A
            // list holding one drawable stroke beside a malformed one-point
            // stroke would pass the naive test and leave an /Ink that draws
            // nothing — the exact state this refusal exists to prevent,
            // reachable only through a file pdfcer did not author.
            let remaining = strokes
                .iter()
                .enumerate()
                .filter(|(i, s)| *i != stroke_index && s.len() >= POINT_FLOOR)
                .count();
            if remaining == 0 {
                return Err(ReshapeError::InkWouldBeEmpty { id, strokes: 0 });
            }
            strokes.remove(stroke_index);
        }
    }
    Ok(())
}

/// Apply one vertex edit to a [`MarkupSpec`], enforcing the per-subtype
/// matrix documented on `EditSession::reshape_annotation`.
///
/// Pure: takes the spec by reference, returns a new one or a named
/// refusal. The matrix lives HERE and nowhere else — the verb, the
/// preview and the CLI all reach it through this function, which is what
/// makes "refused by name" a single answer rather than three.
///
/// Note there is no wildcard arm. `MarkupSpec` is `#[non_exhaustive]`
/// for consumers, but inside this crate the match is exhaustive on
/// purpose: a new variant must decide its row of the matrix here, at
/// compile time, rather than silently inheriting a refusal.
fn reshape_spec(
    spec: &MarkupSpec,
    edit: VertexEdit,
    id: ObjId,
    subtype: &str,
) -> Result<MarkupSpec, ReshapeError> {
    let refuse = |reason: &'static str| ReshapeError::GeometryNotReshapable {
        id,
        subtype: subtype.to_owned(),
        edit: edit.kind(),
        reason,
    };
    let out_of_range = |index: usize, count: usize| ReshapeError::AnnotationVertexIndexOutOfRange {
        id,
        subtype: subtype.to_owned(),
        index,
        count,
    };
    let placeable = |(x, y): (f64, f64)| -> Result<(f64, f64), ReshapeError> {
        if x.is_finite() && y.is_finite() {
            Ok((x, y))
        } else {
            Err(ReshapeError::AnnotationVertexNotPlaceable { id, x, y })
        }
    };

    let mut out = spec.clone();
    let (points, minimum) = match vertex_geometry_mut(&mut out) {
        VertexGeometry::Vertices(vertices, minimum) => (vertices, minimum),
        VertexGeometry::Line(start, end) => {
            return match edit {
                VertexEdit::Move { index, dx, dy } => {
                    let target = match index {
                        0 => start,
                        1 => end,
                        _ => return Err(out_of_range(index, 2)),
                    };
                    *target = placeable((target.0 + dx, target.1 + dy))?;
                    Ok(out)
                }
                VertexEdit::Insert { .. } | VertexEdit::Remove { .. } => Err(refuse(
                    "a /Line has exactly two endpoints (ISO 32000-1 12.5.6.7 /L); a three-point \
                     open path is a /PolyLine, not a Line with an extra vertex — author a \
                     PolyLine instead. Moving either endpoint is supported",
                )),
            };
        }
        VertexGeometry::Ink => {
            // THIS REFUSAL USED TO BE THE ANSWER; IT IS NOW A SIGNPOST. It
            // read: "per-point ink editing is refused by name: an /InkList
            // stroke is a recorded pen trace, and Acrobat has never offered
            // per-point ink editing at any version -- move, resize or delete
            // the whole annotation instead."
            //
            // Per-point ink editing has its own verbs: an /InkList is a list
            // OF lists and this verb carries one index, so the refusal names them.
            return Err(refuse(
                "an /InkList is a list OF strokes, so a point in it needs a (stroke, point) \
                 address and this verb carries one index — use reshape_ink, or its named \
                 wrappers move_ink_point / insert_ink_point / remove_ink_point, or \
                 replace_ink_stroke to swap a whole stroke's point list",
            ));
        }
        VertexGeometry::Rect => {
            return Err(refuse(
                "a /Square or /Circle is defined by its /Rect, not by vertices — use \
                 resize_annotation",
            ));
        }
        VertexGeometry::TextMarkup => {
            return Err(refuse(
                "/QuadPoints are text-anchored quadrilaterals that follow the text they mark, \
                 not free vertices",
            ));
        }
    };

    let count = points.len();
    match edit {
        VertexEdit::Move { index, dx, dy } => {
            let Some(p) = points.get_mut(index) else {
                return Err(out_of_range(index, count));
            };
            *p = placeable((p.0 + dx, p.1 + dy))?;
        }
        VertexEdit::Insert { after, at } => {
            if after >= count {
                return Err(out_of_range(after, count));
            }
            let at = placeable((at.x, at.y))?;
            points.insert(after.saturating_add(1), at);
        }
        VertexEdit::Remove { index } => {
            if index >= count {
                return Err(out_of_range(index, count));
            }
            if count.saturating_sub(1) < minimum {
                return Err(ReshapeError::ReshapeWouldBreachVertexFloor {
                    id,
                    subtype: subtype.to_owned(),
                    remaining: count.saturating_sub(1),
                    minimum,
                });
            }
            points.remove(index);
        }
    }
    Ok(out)
}

/// The pure half of an ink reshape: every gate, the `/InkList` edit and
/// the bake — nothing staged, nothing allocated.
///
/// Shared by `EditSession::reshape_ink` and
/// `EditSession::reshape_ink_preview` so the preview cannot drift from
/// the verb: they are the same function up to the write. Same discipline
/// as `EditSession::reshape_plan`, and the same reason — a preview that
/// is a second implementation of the guards is a preview that will one day
/// enable a control the verb refuses.
fn ink_plan(
    core: &SessionCore,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    edit: &InkEdit,
) -> Result<InkPlan, ReshapeError> {
    let (target, subtype, current) = annotation_gates(core, annot_id)?;

    // Table 165 bit 8, Locked — "position and size". LockedContents is
    // deliberately NOT consulted: it guards the comment text, not the
    // geometry. Same split `reshape_plan` documents.
    if target.flags.locked() {
        return Err(ReshapeError::AnnotationLocked {
            id: annot_id,
            subtype: subtype.clone(),
        });
    }

    let original = annot_author::spec_from_dict(core, &current)?;
    let MarkupSpec::Ink {
        strokes,
        color,
        width,
    } = &original
    else {
        return Err(ReshapeError::InkVerbOnNonInk {
            id: annot_id,
            subtype,
        });
    };

    let strokes_before = strokes.len();
    let points_before: usize = strokes.iter().map(Vec::len).sum();
    let stroke_index = edit.stroke();
    let Some(touched) = strokes.get(stroke_index) else {
        return Err(ReshapeError::InkStrokeIndexOutOfRange {
            id: annot_id,
            index: stroke_index,
            count: strokes_before,
        });
    };
    let stroke_points_before = touched.len();

    let mut next = strokes.clone();
    apply_ink_edit(&mut next, edit, annot_id)?;

    let dash = annot_author::read_border_dash(core, &current);
    // Was the appearance on disk one pdfcer would have drawn from the
    // UNMODIFIED geometry? Measured here, against `original`, because
    // comparing a rebuild of the NEW geometry with the OLD bytes would
    // disagree every time and report every stroke as foreign. The same
    // ordering trap `resize_annotation` documents at length.
    let appearance_was_pdfces = markup_ap::appearance_matches(
        core,
        &current,
        &annot_author::build_appearance_opts(
            &original,
            &annot_author::AppearanceOptions::new(
                quad_point_order,
                dash.clone(),
                annot_author::is_highlighter(&current),
            ),
        )
        .ap_content,
    );

    let reshaped = MarkupSpec::Ink {
        strokes: next.clone(),
        color: *color,
        width: *width,
    };
    let authored = annot_author::build_appearance_opts(
        &reshaped,
        &annot_author::AppearanceOptions::new(
            quad_point_order,
            dash,
            annot_author::is_highlighter(&current),
        ),
    );

    let forecast = InkForecast {
        annot_id,
        edit: edit.kind(),
        stroke: stroke_index,
        strokes_before,
        strokes_after: next.len(),
        stroke_points_before,
        // NOT `next[stroke_index].len()`. After a stroke removal that
        // index addresses the stroke that MOVED DOWN into the slot, so the
        // report would name a length belonging to a stroke the operator
        // did not touch — a plausible number about the wrong subject.
        stroke_points_after: if edit.kind().changes_stroke_count() {
            0
        } else {
            next.get(stroke_index).map_or(0, Vec::len)
        },
        points_before,
        points_after: next.iter().map(Vec::len).sum(),
        rect_before: target.rect,
        rect_after: authored.rect,
        appearance_was_pdfces,
    };
    Ok(InkPlan {
        current,
        authored,
        forecast,
    })
}

/// The pure half of a reshape: every gate, the geometry edit, and the
/// bake — nothing staged, nothing allocated.
///
/// Shared by `EditSession::reshape_annotation` and
/// `EditSession::reshape_annotation_preview` so the preview cannot
/// drift from the verb: they are the same function up to the write.
fn reshape_plan(
    core: &SessionCore,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    edit: VertexEdit,
) -> Result<ReshapePlan, ReshapeError> {
    let (target, subtype, current) = annotation_gates(core, annot_id)?;

    // A ce dimension is a /Line and would otherwise be reshaped as a
    // bare line, its label and witness lines gone and its value stale.
    // Its own verbs re-measure; this one sends the caller there.
    if is_ce_dimension(core, annot_id, &current) {
        return Err(ReshapeError::AnnotationIsCeDimension { id: annot_id });
    }

    // Gate ONE of two: Table 165 bit 8, Locked — "position and size".
    // Gate two, LockedContents, is deliberately NOT consulted: it
    // guards the comment text, not the geometry. `AnnotFlags::
    // LOCKED_CONTENTS` carries the reasoning; a test pins both.
    if target.flags.locked() {
        return Err(ReshapeError::AnnotationLocked {
            id: annot_id,
            subtype: subtype.clone(),
        });
    }

    let original = annot_author::spec_from_dict(core, &current)?;
    let reshaped = reshape_spec(&original, edit, annot_id, &subtype)?;
    // Preserve a dashed border across a vertex edit — same reasoning as
    // the resize route above.
    let authored = annot_author::build_appearance_opts(
        &reshaped,
        &annot_author::AppearanceOptions::new(
            quad_point_order,
            annot_author::read_border_dash(core, &current),
            annot_author::is_highlighter(&current),
        ),
    );

    let forecast = ReshapeForecast {
        annot_id,
        subtype,
        edit: edit.kind(),
        vertices_before: spec_vertex_count(&original),
        vertices_after: spec_vertex_count(&reshaped),
        rect_before: target.rect,
        rect_after: authored.rect,
        measure_not_recomputed: current.contains_key(b"Measure"),
    };
    Ok(ReshapePlan {
        current,
        original,
        authored,
        forecast,
    })
}

/// What [`reshape_annotation`] would do, with nothing staged.
pub fn reshape_annotation_preview(
    core: &SessionCore,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    edit: VertexEdit,
) -> Result<ReshapeForecast, ReshapeError> {
    reshape_plan(core, quad_point_order, annot_id, edit).map(|p| p.forecast)
}

/// What [`reshape_ink`] would do, with nothing staged.
pub fn reshape_ink_preview(
    core: &SessionCore,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    edit: &InkEdit,
) -> Result<InkForecast, ReshapeError> {
    ink_plan(core, quad_point_order, annot_id, edit).map(|p| p.forecast)
}

/// Move, insert or remove one vertex of a polygon, polyline or line, re-baking
/// its appearance from the new geometry; the refusal matrix is `reshape_spec`.
/// `modified` is written to `/M` verbatim when `Some`. One undoable command.
pub fn reshape_annotation<H: SessionHost + ?Sized>(
    host: &mut H,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    edit: VertexEdit,
    modified: Option<&str>,
) -> Result<AnnotationReshape, ReshapeError> {
    let plan = reshape_plan(host.core(), quad_point_order, annot_id, edit)?;
    // Was the appearance on disk one pdfcer would have drawn from the
    // UNMODIFIED geometry? Measured before the reshape is applied, as
    // `set_markup_style` does, and for the same reason.
    let reshape_dash = annot_author::read_border_dash(host.core(), &plan.current);
    let appearance_was_pdfces = markup_ap::appearance_matches(
        host.core(),
        &plan.current,
        &annot_author::build_appearance_opts(
            &plan.original,
            &annot_author::AppearanceOptions::new(
                quad_point_order,
                reshape_dash.clone(),
                annot_author::is_highlighter(&plan.current),
            ),
        )
        .ap_content,
    );
    let mut regen = regenerate_markup_appearance(host, annot_id, &plan.current, plan.authored)?;
    keep_markup_source_keys(
        host.core(),
        &plan.current,
        &mut regen.updated,
        &Default::default(),
    );
    if let Some(m) = modified {
        regen
            .updated
            .insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
    }
    let f = plan.forecast;
    let report = AnnotationReshape {
        annot_id,
        subtype: f.subtype,
        edit: f.edit,
        vertices_before: f.vertices_before,
        vertices_after: f.vertices_after,
        rect_before: f.rect_before,
        rect_after: regen.rect_after,
        appearance: regen.appearance,
        dropped: dropped_properties(
            host.core(),
            &plan.current,
            appearance_was_pdfces,
            reshape_dash.is_some(),
        ),
        measure_not_recomputed: f.measure_not_recomputed,
        mod_date_written: modified.is_some(),
    };
    commit_regenerated_markup(
        host,
        annot_id,
        regen,
        CommandKind::ReshapeAnnotation { edit: f.edit },
    )?;
    Ok(report)
}

/// Move, insert or remove one ink point or stroke, re-baking the appearance.
/// `modified` is written to `/M` verbatim when `Some`. One undoable command.
pub fn reshape_ink<H: SessionHost + ?Sized>(
    host: &mut H,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    edit: &InkEdit,
    modified: Option<&str>,
) -> Result<InkReshape, ReshapeError> {
    let plan = ink_plan(host.core(), quad_point_order, annot_id, edit)?;
    let dash = annot_author::read_border_dash(host.core(), &plan.current);
    let was_pdfces = plan.forecast.appearance_was_pdfces;
    let mut regen = regenerate_markup_appearance(host, annot_id, &plan.current, plan.authored)?;
    keep_markup_source_keys(
        host.core(),
        &plan.current,
        &mut regen.updated,
        &Default::default(),
    );
    if let Some(m) = modified {
        regen
            .updated
            .insert(Name::from(b"M"), Object::String(m.as_bytes().to_vec()));
    }
    let f = plan.forecast;
    let report = InkReshape {
        forecast: InkForecast {
            // The bake and the write agree on the rectangle; taking it
            // from the write is what `reshape_annotation` does, so that a
            // future divergence surfaces in the REPORT rather than only in
            // the file.
            rect_after: regen.rect_after,
            ..f
        },
        appearance: regen.appearance,
        dropped: dropped_properties(host.core(), &plan.current, was_pdfces, dash.is_some()),
        mod_date_written: modified.is_some(),
    };
    commit_regenerated_markup(
        host,
        annot_id,
        regen,
        CommandKind::ReshapeInk {
            edit: f.edit,
            stroke: f.stroke,
        },
    )?;
    Ok(report)
}
