//! Resizing an annotation (ISO 32000-1 §12.5.2 `/Rect`, §12.5.5 appearance
//! `/Matrix`): scaling its geometry about an anchor and rebuilding the
//! appearance only where pdfcer drew it.
//!
//! What the body cannot own is passed in through [`ResizeHooks`]: whether an
//! annotation is a ce dimension and the 3D-poster rebuild live above this
//! crate, and the quad-point order is session state.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation, locate_annotation};
use pdfcer_fonts::vartext::VarTextError;
use pdfcer_forms::annot_author::{self, SpecReadError};
use pdfcer_forms::verbs::markup_ap::{self, AppearanceSlot, apply_stamp_parameters, scale_flat};
use pdfcer_forms::verbs::markup_rebake_keys::keep_markup_source_keys;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use crate::annot_review::{AnnotationResize, ResizeOptions, ResizedAppearance};

/// A 3D-poster appearance rebuilt for a new box: its dictionary and content.
pub type ThreeDPoster<H> =
    dyn Fn(&H, &Dict, page_tree::Rect, page_tree::Rect) -> Option<(Dict, Vec<u8>)>;

/// What `resize_annotation` needs from above this crate.
pub struct ResizeHooks<'a, H: ?Sized> {
    /// Whether the annotation is a ce dimension, which has its own verb.
    pub is_dimension: &'a dyn Fn(&H, ObjId, &Annotation) -> bool,
    /// The redrawn 3D-poster appearance for a new box, or `None` when the
    /// existing appearance is not one pdfcer drew.
    pub three_d_poster: &'a ThreeDPoster<H>,
    /// The session's quad-point corner order.
    pub quad_point_order: QuadPointOrder,
}

/// A refusal from `resize_annotation`; core maps each variant onto the
/// `EditError` variant of the same name.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum ResizeError {
    Annot(AnnotEditError),
    MarkupSpec(SpecReadError),
    VariableText(VarTextError),
    FixedSizeMarker {
        subtype: String,
        why: &'static str,
    },
    AppearanceNotRebuildable {
        subtype: String,
        uniform: bool,
        why: &'static str,
    },
}

impl From<AnnotEditError> for ResizeError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<SpecReadError> for ResizeError {
    fn from(e: SpecReadError) -> Self {
        Self::MarkupSpec(e)
    }
}

impl From<VarTextError> for ResizeError {
    fn from(e: VarTextError) -> Self {
        Self::VariableText(e)
    }
}

fn resize_guards<H: SessionHost + ?Sized>(
    host: &H,
    hooks: &ResizeHooks<'_, H>,
    annot_id: ObjId,
    target: &Annotation,
    sx: f64,
    sy: f64,
) -> Result<(), ResizeError> {
    // Encryption first: a document-level refusal outranks the subtype
    // routing below, which would name a verb that fails the same way.
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        }
        .into());
    }

    // Same routing as `move_annotation`, and refusals for the same reason:
    // both destinations do strictly more than this verb would.
    if (hooks.is_dimension)(host, annot_id, target) {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "ce dimension".to_owned(),
            use_instead: "move_dimension_vertex",
            why: "a ce dimension's extent IS its measurement, so changing it must re-measure rather than scale a rectangle",
        }.into());
    }
    if target.subtype == b"Widget" {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "edit_widget(fqn, index, &WidgetEdit::new().with_rect(..))",
            why: "a widget belongs to a field, and that verb rebuilds its appearance into the new box as part of the same command",
        }.into());
    }

    // A fixed-size marker has no size to scale: §12.5.6.4 makes `/Text`
    // behave as NoZoom, and §12.5.3 NoZoom anchors `/Rect` at its upper-left
    // corner, so the subtype and the flag are one rule, tested together.
    if target.subtype == b"Text" || target.flags.no_zoom() {
        return Err(ResizeError::FixedSizeMarker {
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
            why: if target.subtype == b"Text" {
                "ISO 32000-1 12.5.6.4 -- a /Text annotation always behaves as if NoZoom and \
                 NoRotate were set, so a conforming reader draws its icon unscaled and takes \
                 its position from the UPPER-LEFT corner of /Rect (12.5.3)"
            } else {
                "its /F sets NoZoom (12.5.3 Table 165 bit 4), so a conforming reader draws \
                 its appearance unscaled and takes its position from the UPPER-LEFT corner \
                 of /Rect"
            },
        });
    }

    // Factors, before anything is read. A zero factor collapses the box to
    // a degenerate `/Rect`, which §12.5.5 treats as a negative result
    // (`WF4`) — refused by name rather than written and left invisible.
    for (name, f) in [("sx", sx), ("sy", sy)] {
        if !f.is_finite() || f == 0.0 {
            return Err(AnnotEditError::ResizeFactorInvalid {
                axis: name,
                value: f,
            }
            .into());
        }
    }
    Ok(())
}

/// Scale one annotation about `anchor` by `(sx, sy)`, carrying every geometry key
/// it owns and rebuilding or distorting its appearance per `opts`, as one undo
/// step. `hooks` supplies the three things only the shell crate knows (see
/// [`ResizeHooks`]); errors map one-for-one onto `EditError` in core.
pub fn resize_annotation<H: SessionHost + ?Sized>(
    host: &mut H,
    hooks: &ResizeHooks<'_, H>,
    annot_id: ObjId,
    anchor: (f64, f64),
    sx: f64,
    sy: f64,
    opts: &ResizeOptions,
) -> Result<AnnotationResize, ResizeError> {
    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    let subtype = target.subtype_label();
    resize_guards(host, hooks, annot_id, &target, sx, sy)?;

    check_certification_for_annotation(host.core())?;

    let Some(rect) = target.rect else {
        return Err(AnnotEditError::AnnotationRectMissing { subtype }.into());
    };
    let Some(Object::Dict(dict)) = host.core().value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "Rect",
        }
        .into());
    };
    let mut updated = dict.clone();

    // Magnitudes, not signed values: a mirror (`sx = -1, sy = 1`) is an
    // isometry and must not read as non-uniform.
    let uniform = (sx.abs() - sy.abs()).abs() < f64::EPSILON;

    // ---- the appearance decision, made BEFORE anything is written so a
    // refusal leaves the session byte-identical.
    //
    // "Can pdfcer re-author this?" is NOT `spec_from_dict(..).is_ok()`.
    // That question is "can pdfcer PARSE a spec out of this dictionary",
    // which succeeds for an Acrobat-drawn `/Square` too — its `/Rect`,
    // `/C`, `/IC` and `/BS` all read fine. Rebuilding on that answer would
    // replace another producer's artwork with pdfcer's rendering of it,
    // which is the exact thing this verb's documentation promises not to
    // do. The honest test is the one `set_markup_style` already ships:
    // rebuild from the UNMODIFIED spec and compare BYTES. Only an
    // appearance pdfcer would have drawn, from these same properties, is
    // pdfcer's to redraw.
    //
    // The order is the whole trick. This is computed against `dict` (the
    // original), never `updated` — comparing a rebuild of the SCALED spec
    // against the OLD bytes would disagree every time and refuse every
    // resize.
    let has_ap = updated.contains_key(b"AP");
    // The dash travels beside the spec (`AppearanceOptions`), so it is
    // read from the ORIGINAL dictionary and used by both bakes below —
    // otherwise a resize would silently solidify a dashed border, which
    // is the defect `Pass 258.0` closed in `set_markup_style` and which
    // would simply have moved here.
    let resize_dash = annot_author::read_border_dash(host.core(), dict);
    // TWO AUTHORING FAMILIES, AND THIS TEST KNEW ONE OF THEM.
    //
    // `spec_from_dict` reads the MARKUP family -- `/Square`, `/Circle`,
    // `/Line`, `/Polygon`, `/Ink`, text markup. A `/FreeText` is authored
    // by `add_text_annotation` through an entirely different builder, so
    // the comparison could not reproduce it, concluded FOREIGN, and
    // refused with *"pdfcer did not draw it"* -- about an appearance
    // pdfcer had drawn seconds earlier, in the same session.
    //
    // Reported with the control that makes it a defect rather than a
    // limitation: a `/Square` authored by the sibling verb in the same
    // session resizes fine. Two pdfcer-authored annotations differing only
    // in which verb drew them.
    //
    // `measure_free_text_multiline` is the right test and it already
    // existed -- its own documentation says so: *"A third re-baker that
    // calls this cannot repeat it; one that does not call it will fail the
    // same way."* `resize_annotation` is that third re-baker. It bakes the
    // spec BOTH ways and compares against the bytes on disk, which is what
    // makes it an authorship test rather than a guess: `/FreeText` has no
    // multiline key (§12.5.6.6 -- `/Ff` is a form-field entry and this is
    // not a field), so the layout is recovered by the match itself.
    //
    // `Some(_)` therefore means BOTH "pdfcer drew it" and "here is the
    // layout it used". `None` means genuinely foreign, and the refusal
    // stands.
    let free_text_multiline = annot_author::text_spec_from_dict(host.core(), dict)
        .ok()
        .and_then(|spec| markup_ap::measure_free_text_multiline(host.core(), dict, &spec));
    // `Pass 287.0`: THE THIRD AUTHORSHIP ARM, and its absence is why a
    // pdfcer-drawn stamp was refused as foreign.
    //
    // The test below knew two families: `/FreeText` (via
    // `text_spec_from_dict`) and markup (via `spec_from_dict`). A
    // `/Stamp` is text-bearing, so `spec_from_dict` cannot describe it and
    // the byte comparison never ran — pdfcer had drawn the appearance and
    // then failed to recognise its own work. `R245`'s shape once more: a
    // capability present on two routes of a family of three.
    //
    // The recovered label and size are fed BACK IN before the
    // comparison. Without that the rebuild uses the stamp name's default
    // label and the derived size, and a custom-labelled stamp compares
    // unequal to itself — the authorship test would be correct while the
    // spec it tested against was lossy.
    let stamp_recovered = if has_ap && subtype == "Stamp" {
        markup_ap::recover_stamp_parameters(host.core(), dict)
    } else {
        None
    };
    let stamp_rebuildable = stamp_recovered.as_ref().is_some_and(|(label, size)| {
        annot_author::text_spec_from_dict(host.core(), dict).is_ok_and(|mut original| {
            apply_stamp_parameters(&mut original, label, *size);
            annot_author::build_text_annotation(&original)
                .is_ok_and(|a| markup_ap::appearance_matches(host.core(), dict, &a.ap_content))
        })
    });

    let three_d_rebuildable = has_ap
        && (subtype == "3D" || (subtype == "Stamp" && !stamp_rebuildable))
        && (hooks.three_d_poster)(host, dict, rect, rect).is_some();

    let ap_is_pdfces = has_ap
        && (free_text_multiline.is_some()
            || stamp_rebuildable
            || three_d_rebuildable
            || annot_author::spec_from_dict(host.core(), dict).is_ok_and(|original| {
                markup_ap::appearance_matches(
                    host.core(),
                    dict,
                    &annot_author::build_appearance_opts(
                        &original,
                        &annot_author::AppearanceOptions::new(
                            hooks.quad_point_order,
                            resize_dash.clone(),
                            annot_author::is_highlighter(dict),
                        ),
                    )
                    .ap_content,
                )
            }));

    // Carrying a foreign appearance is not automatically a distortion —
    // it is a distortion only when the placement matrix would CONTRADICT
    // what the caller asked for. Three cases, and the middle one is the
    // reason this is not a two-branch `if`:
    //
    //   * uniform + `scale_stroke_width` — §12.5.5's matrix scales the
    //     drawn stroke by exactly the factor requested. That IS the
    //     requested behaviour. Refusing here would refuse a resize that
    //     comes out exactly right.
    //   * uniform without it — the matrix scales the stroke anyway, and
    //     the caller asked for it to stay put. Unsatisfiable.
    //   * non-uniform, either way — the drawn stroke is anisotropic and no
    //     scalar `/BS` `/W` describes it. Unsatisfiable in both states.
    let carrying_is_exact = uniform && opts.scale_stroke_width;
    let appearance = if !has_ap {
        ResizedAppearance::None
    } else if ap_is_pdfces {
        ResizedAppearance::Rebuilt
    } else if carrying_is_exact {
        ResizedAppearance::CarriedUniform
    } else if opts.allow_appearance_distortion {
        if uniform {
            ResizedAppearance::CarriedUniform
        } else {
            ResizedAppearance::CarriedDistorted
        }
    } else {
        return Err(ResizeError::AppearanceNotRebuildable {
            subtype,
            uniform,
            why: if uniform {
                "the placement matrix will scale the drawn stroke, but scale_stroke_width \
                 is off — set it (the resize is then exact) or accept the distortion"
            } else {
                "the scale is non-uniform, so the drawn stroke becomes anisotropic and no \
                 scalar /BS /W can describe it in either option state"
            },
        });
    };

    // ---- geometry. One affine map, applied to `/Rect` and to every
    // geometry key, so a key cannot be scaled about a different anchor
    // than the box it belongs to.
    let map = |x: f64, y: f64| {
        (
            anchor.0 + (x - anchor.0) * sx,
            anchor.1 + (y - anchor.1) * sy,
        )
    };
    let (llx, lly) = map(rect.llx, rect.lly);
    let (urx, ury) = map(rect.urx, rect.ury);
    // `from_corners` NORMALISES, which is what makes a negative factor a
    // mirror rather than an inverted rectangle §12.5.2 forbids.
    let scaled = page_tree::Rect::from_corners(llx, lly, urx, ury);
    updated.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(scaled.llx),
            Object::Real(scaled.lly),
            Object::Real(scaled.urx),
            Object::Real(scaled.ury),
        ]),
    );

    let mut geometry_keys_scaled: Vec<String> = Vec::new();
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
            updated.insert(
                Name::from(key),
                Object::Array(scale_flat(&items, anchor, sx, sy)),
            );
            geometry_keys_scaled.push(String::from_utf8_lossy(key).into_owned());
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
            .map(|stroke| match host.core().resolve(stroke) {
                Object::Array(pts) => Object::Array(scale_flat(pts, anchor, sx, sy)),
                other => other.clone(),
            })
            .collect();
        updated.insert(Name::from(b"InkList"), Object::Array(out));
        geometry_keys_scaled.push("InkList".to_owned());
    }

    // ---- `/RD`. Table 175 orders it [left, top, right, bottom], so
    // indices 0 and 2 are horizontal and 1 and 3 vertical — the same
    // alternation the flat coordinate arrays use, for a different reason.
    // These are DISTANCES, not points, so they scale by the factor alone
    // and are NOT mapped about the anchor.
    let rd = updated.get(b"RD").map(|o| host.core().resolve(o).clone());
    let rect_differences_scaled = match rd {
        Some(Object::Array(items)) if !items.is_empty() => {
            if opts.keep_rect_differences {
                Some(false)
            } else {
                let out: Vec<Object> = items
                    .iter()
                    .enumerate()
                    .map(|(i, o)| match o.as_number() {
                        Some(v) => Object::Real(v * if i % 2 == 0 { sx.abs() } else { sy.abs() }),
                        None => o.clone(),
                    })
                    .collect();
                updated.insert(Name::from(b"RD"), Object::Array(out));
                Some(true)
            }
        }
        _ => None,
    };

    // ---- `/BS` `/W`. A single scalar, so a non-uniform scale has no
    // exact answer; the geometric mean is the area-preserving one and is
    // DISCLOSED rather than picked silently.
    let mut stroke_width = None;
    if opts.scale_stroke_width {
        let factor = if uniform {
            sx.abs()
        } else {
            (sx.abs() * sy.abs()).sqrt()
        };
        // `read_border_width` also honours `/Border`, the older producers' shape.
        let before = annot_author::read_border_width(host.core(), &updated);
        let after = before * factor;
        // The write always goes to `/BS` `/W`, even when the value was
        // read from `/Border`: Table 164 says `/Border` is "ignored if a
        // BS entry is present", so writing the modern key is what makes
        // the change take effect, and the stale `/Border` is left alone
        // rather than rewritten (rule 3 — pdfcer does not normalise a
        // structure as a side effect of an unrelated edit).
        let mut bs = match updated.get(b"BS").map(|o| host.core().resolve(o).clone()) {
            Some(Object::Dict(d)) => d,
            _ => Dict::new(),
        };
        bs.insert(Name::from(b"W"), Object::Real(after));
        updated.insert(Name::from(b"BS"), Object::Dict(bs));
        stroke_width = Some((before, after));
    }

    // ---- rebuild the appearance where pdfcer can author it, so the stroke
    // is DRAWN at the width the options selected rather than at whatever
    // the placement matrix happens to produce.
    let mut objects = Vec::new();
    if matches!(appearance, ResizedAppearance::Rebuilt) {
        // Re-author through the SAME family that drew it. `updated`
        // already carries the scaled `/Rect`, so both builders lay the
        // content out at the new size rather than scaling a picture.
        //
        // `free_text_multiline` is `Some` exactly when the byte comparison
        // above identified this as a pdfcer-drawn `/FreeText`, and it
        // carries the layout that comparison recovered -- so the box is
        // re-wrapped the way it was wrapped, instead of silently
        // un-wrapping, which is the defect that helper was written for.
        // The two builders return different types carrying the same four
        // parts, so the parts are taken here rather than a conversion
        // being invented for one use.
        let (authored_annot, authored_ap_dict, authored_ap_content) = match free_text_multiline {
            Some(multiline) => {
                let mut spec = annot_author::text_spec_from_dict(host.core(), &updated)?;
                if let annot_author::TextAnnotSpec::FreeText { multiline: m, .. } = &mut spec {
                    *m = multiline;
                }
                let a = annot_author::build_text_annotation(&spec)?;
                (a.annot, a.ap_dict, a.ap_content)
            }
            // A pdfcer-drawn `/Stamp` re-bakes at the size it was
            // AUTHORED with, in the box it now has.
            //
            // `updated` carries the new `/Rect` and the ORIGINAL `/DA`,
            // which a resize does not touch — so `text_spec_from_dict`
            // recovers the authored label size and the builder lays it out
            // at that size in the larger box. The text stays put and the
            // frame follows the box, which is the operator's whole ask:
            // *"if I stretch the box out the text stretches with it."*
            //
            // The fit policy is `GrowToText` by default, so a box widened
            // past the label simply holds it, and a box narrowed below it
            // grows back rather than clipping.
            // A pdfcer-drawn 3D poster is redrawn for the new box: the
            // placeholder at the new size, an image re-fitted inside it.
            None if three_d_rebuildable => {
                let (ap_dict, content) = (hooks.three_d_poster)(host, dict, rect, scaled).ok_or(
                    AnnotEditError::NotADictionary {
                        id: annot_id,
                        key: "AP",
                    },
                )?;
                let frame = if subtype == "Stamp" {
                    annot_author::image_stamp_frame(scaled)
                } else {
                    annot_author::three_d_placeholder(scaled, annot_author::Color::Gray(0.0))
                };
                (frame.annot, ap_dict, content)
            }
            None if stamp_rebuildable => {
                let mut spec = annot_author::text_spec_from_dict(host.core(), &updated)?;
                if let Some((label, size)) = &stamp_recovered {
                    apply_stamp_parameters(&mut spec, label, *size);
                }
                let a = annot_author::build_text_annotation(&spec)?;
                (a.annot, a.ap_dict, a.ap_content)
            }
            None => {
                let spec = annot_author::spec_from_dict(host.core(), &updated)?;
                let a = annot_author::build_appearance_opts(
                    &spec,
                    &annot_author::AppearanceOptions::new(
                        hooks.quad_point_order,
                        resize_dash.clone(),
                        annot_author::is_highlighter(&updated),
                    ),
                );
                (a.annot, a.ap_dict, a.ap_content)
            }
        };
        // `appearance_slot` refuses a stream another annotation shares, which
        // a resize would otherwise rescale twice.
        let ap_slot = markup_ap::appearance_slot(host.core(), annot_id, &updated)?;
        let ap_id = match ap_slot {
            AppearanceSlot::Reuse(id) => id,
            AppearanceSlot::Allocate => {
                // Only this path creates an object, so only this path pays
                // the /Size guard `set_info_field` established.
                let suppressed = host.core().base.suppressed_object_count();
                if suppressed > 0 {
                    return Err(AnnotEditError::ObjectCreationWouldExposeHiddenObjects {
                        count: suppressed,
                    }
                    .into());
                }
                ObjId::new(
                    host.core_mut()
                        .alloc_number()
                        .ok_or(AnnotEditError::ObjectNumbersExhausted)?,
                    0,
                )
            }
        };
        // UNPROVEN BY TEST, AND SAID SO ON PURPOSE. This is the
        // `ResizedAppearance::Rebuilt` branch — reached only when the
        // appearance on disk is one pdfcer itself drew. The only subtype
        // whose authored dictionary carries `/BM` is `/Highlight`, and a
        // highlight pdfcer drew necessarily already carries pdfcer's own
        // `/BM /Multiply`, so the collision this line prevents cannot be
        // constructed through pdfcer's API: an ablation that made this
        // branch DELETE `/BM` outright left every test green.
        //
        // It is kept because the branch is reachable by a file pdfcer did
        // not write end to end (another editor changing `/BM` on an
        // appearance pdfcer had drawn), and one key is cheaper than the
        // argument. It is labelled because a guard that no test can fail
        // is indistinguishable from a guard that does nothing, and the
        // next reader deserves to know which this is without re-running
        // the ablation.
        let blend_before = updated.get(b"BM").cloned();
        let markup_rebuilt =
            free_text_multiline.is_none() && !three_d_rebuildable && !stamp_rebuildable;
        let pre_bake = markup_rebuilt.then(|| updated.clone());
        for (key, value) in authored_annot.0.iter() {
            updated.insert(key.clone(), value.clone());
        }
        if let Some(bm) = blend_before {
            updated.insert(Name::from(b"BM"), bm);
        }
        // The markup bake writes `/C`, `/LE`, a Highlight's `/BM` and a
        // fresh `/BS` whether or not the dictionary had them; only the
        // scaled width above is this verb's to write.
        if let Some(pre) = pre_bake {
            keep_markup_source_keys(host.core(), &pre, &mut updated, &Default::default());
        }
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        updated.insert(Name::from(b"AP"), Object::Dict(ap));

        let mut ap_dict = authored_ap_dict;
        ap_dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(authored_ap_content.len()).unwrap_or(i64::MAX)),
        );
        let ap_span = host.core_mut().stage_bytes(&authored_ap_content);
        objects.push(ObjectWrite {
            id: ap_id,
            before: host.core().state.get(&ap_id).cloned(),
            after: Some(Object::Stream(Stream {
                dict: ap_dict,
                data_span: ap_span,
            })),
        });
    }

    objects.push(ObjectWrite {
        id: annot_id,
        before: host.core().state.get(&annot_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    apply::commit(
        host,
        Command {
            kind: CommandKind::ResizeAnnotation,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );

    Ok(AnnotationResize {
        subtype: target.subtype_label(),
        from: rect,
        to: scaled,
        geometry_keys_scaled,
        appearance,
        stroke_width,
        rect_differences_scaled,
    })
}
