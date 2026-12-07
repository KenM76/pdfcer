//! Resizing annotations.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// Scale an annotation about `anchor` by `(sx, sy)` (`Pass 151.0`) — the
    /// resize half of [`Self::move_annotation`].
    ///
    /// `anchor` is in **default user space** and the factors are already
    /// computed by the caller, matching `transform_objects`. That split is
    /// deliberate and was asked for: the anchor is a decision the *shell* makes
    /// from which grip was grabbed, and a verb taking a grip name would encode
    /// one shell's affordance in this crate.
    ///
    /// # What scales, and the discriminator behind the defaults
    ///
    /// `/Rect` and every geometry key always. `/RD` by default; `/BS` `/W` not
    /// by default. Both are flags on [`ResizeOptions`] — see that type for the
    /// operator ruling behind offering them at all, and for the test that
    /// explains why the two defaults differ: **is the property a length in the
    /// space being transformed?** An inset is; a line weight is a drafting
    /// convention.
    ///
    /// # The appearance, which is where a resize stops resembling a move
    ///
    /// [`Self::move_annotation`] carries the `/AP` untouched, and that is
    /// exactly right: §12.5.5 makes the placement matrix a pure translation and
    /// the artwork travels 1:1.
    ///
    /// **Under a resize that same mechanism works against you.** The matrix
    /// becomes a scale applied *after* stroking, so the drawn stroke scales
    /// with it **whatever `/BS` `/W` says** — and under a non-uniform scale it
    /// is anisotropic, which no scalar stroke width can express. PDF has one
    /// `w`, not one per axis. Inkscape hit the identical thing in SVG
    /// (Launchpad #1335376, closed **Invalid**) and silently ships the
    /// distorted stroke (ux#339).
    ///
    /// So pdfcer **re-authors the appearance** wherever it drew that appearance
    /// itself — established by rebuilding from the unmodified spec and
    /// comparing BYTES, not by asking whether the dictionary parses — which
    /// makes both stroke-width options exactly satisfiable.
    ///
    /// For a **foreign** `/AP` it does not redraw somebody else's artwork.
    /// Instead it asks whether carrying the appearance would CONTRADICT the
    /// options: a uniform scale with `scale_stroke_width` on is satisfied
    /// exactly by the matrix and proceeds; anything else is **refused by
    /// name** unless [`ResizeOptions::allow_appearance_distortion`] takes the
    /// distortion knowingly. The outcome names which branch ran either way.
    ///
    /// # Errors
    ///
    /// [`EditError::DocumentEncrypted`], the certification gate, a non-existent
    /// or non-annotation target, an annotation with no `/Rect`, a widget or ce
    /// dimension (both refused by name — they have verbs that do more), a
    /// non-finite or zero factor, and the un-rebuildable appearance above.
    ///
    /// Also [`EditError::ResizeFixedSizeMarker`], for a `/Text` sticky note or
    /// any annotation whose `/F` sets `NoZoom`: a conforming reader draws
    /// those unscaled and reads `/Rect` as an anchor rather than as a size, so
    /// there is nothing for a factor to scale. That one has **no override** —
    /// see the variant for why `allow_appearance_distortion` would be the
    /// wrong consent to take.
    pub fn resize_annotation(
        &mut self,
        annot_id: ObjId,
        anchor: (f64, f64),
        sx: f64,
        sy: f64,
        opts: &ResizeOptions,
    ) -> Result<AnnotationResize, EditError> {
        resize_annotation(self.session, annot_id, anchor, sx, sy, opts)
    }
}

fn resize_annotation(
    this: &mut EditSession,
    annot_id: ObjId,
    anchor: (f64, f64),
    sx: f64,
    sy: f64,
    opts: &ResizeOptions,
) -> Result<AnnotationResize, EditError> {
    let (target, _all) = this.locate_annotation(annot_id)?;
    let subtype = target.subtype_label();
    // Encryption first: a document-level refusal outranks the subtype
    // routing below, which would name a verb that fails the same way.
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    // §12.5.3 Table 165 bit 8 (Locked) covers position and size.
    if target.flags.locked() {
        return Err(EditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }

    // Same routing as `move_annotation`, and refusals for the same reason:
    // both destinations do strictly more than this verb would.
    if matches!(
        this.delegated_route_for(annot_id, &target),
        Some(AnnotationDeletionRoute::Dimension)
    ) {
        return Err(EditError::AnnotationMoveWrongVerb {
            subtype: "ce dimension".to_owned(),
            use_instead: "move_dimension_vertex",
            why: "a ce dimension's extent IS its measurement, so changing it must re-measure rather than scale a rectangle",
        });
    }
    if target.subtype == b"Widget" {
        return Err(EditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "edit_widget(fqn, index, &WidgetEdit::new().with_rect(..))",
            why: "a widget belongs to a field, and that verb rebuilds its appearance into the new box as part of the same command",
        });
    }

    // A fixed-size marker has no size to scale: §12.5.6.4 makes `/Text`
    // behave as NoZoom, and §12.5.3 NoZoom anchors `/Rect` at its upper-left
    // corner, so the subtype and the flag are one rule, tested together.
    if target.subtype == b"Text" || target.flags.no_zoom() {
        return Err(EditError::ResizeFixedSizeMarker {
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
            return Err(EditError::ResizeFactorInvalid {
                axis: name,
                value: f,
            });
        }
    }

    this.check_certification_for_annotation()?;

    let Some(rect) = target.rect else {
        return Err(EditError::AnnotationRectMissing { subtype });
    };
    let Some(Object::Dict(dict)) = this.value(annot_id) else {
        return Err(EditError::NotADictionary {
            id: annot_id,
            key: "Rect",
        });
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
    let resize_dash = annot_author::read_border_dash(&this.graph(), dict);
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
    let free_text_multiline = annot_author::text_spec_from_dict(&this.graph(), dict)
        .ok()
        .and_then(|spec| this.measure_free_text_multiline(dict, &spec));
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
        this.recover_stamp_parameters(dict)
    } else {
        None
    };
    let stamp_rebuildable = stamp_recovered.as_ref().is_some_and(|(label, size)| {
        annot_author::text_spec_from_dict(&this.graph(), dict).is_ok_and(|mut original| {
            apply_stamp_parameters(&mut original, label, *size);
            annot_author::build_text_annotation(&original)
                .is_ok_and(|a| this.appearance_matches(dict, &a.ap_content))
        })
    });

    let three_d_rebuildable = has_ap
        && (subtype == "3D" || (subtype == "Stamp" && !stamp_rebuildable))
        && this.three_d_poster_rebuild(dict, rect, rect).is_some();

    let ap_is_pdfces = has_ap
        && (free_text_multiline.is_some()
            || stamp_rebuildable
            || three_d_rebuildable
            || annot_author::spec_from_dict(&this.graph(), dict).is_ok_and(|original| {
                this.appearance_matches(
                    dict,
                    &annot_author::build_appearance_opts(
                        &original,
                        &annot_author::AppearanceOptions {
                            quad_order: this.quad_point_order,
                            dash: resize_dash.clone(),
                            highlighter: annot_author::is_highlighter(dict),
                        },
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
        return Err(EditError::ResizeAppearanceNotRebuildable {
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
        let resolved = updated.get(key).map(|o| this.graph().resolve(o).clone());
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
        .map(|o| this.graph().resolve(o).clone());
    if let Some(Object::Array(strokes)) = ink
        && !strokes.is_empty()
    {
        let out: Vec<Object> = strokes
            .iter()
            .map(|stroke| match this.graph().resolve(stroke) {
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
    let rd = updated.get(b"RD").map(|o| this.graph().resolve(o).clone());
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
        let before = annot_author::read_border_width(&this.graph(), &updated);
        let after = before * factor;
        // The write always goes to `/BS` `/W`, even when the value was
        // read from `/Border`: Table 164 says `/Border` is "ignored if a
        // BS entry is present", so writing the modern key is what makes
        // the change take effect, and the stale `/Border` is left alone
        // rather than rewritten (rule 3 — pdfcer does not normalise a
        // structure as a side effect of an unrelated edit).
        let mut bs = match updated.get(b"BS").map(|o| this.graph().resolve(o).clone()) {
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
                let mut spec = annot_author::text_spec_from_dict(&this.graph(), &updated)?;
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
                let (ap_dict, content) = this.three_d_poster_rebuild(dict, rect, scaled).ok_or(
                    EditError::NotADictionary {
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
                let mut spec = annot_author::text_spec_from_dict(&this.graph(), &updated)?;
                if let Some((label, size)) = &stamp_recovered {
                    apply_stamp_parameters(&mut spec, label, *size);
                }
                let a = annot_author::build_text_annotation(&spec)?;
                (a.annot, a.ap_dict, a.ap_content)
            }
            None => {
                let spec = annot_author::spec_from_dict(&this.graph(), &updated)?;
                let a = annot_author::build_appearance_opts(
                    &spec,
                    &annot_author::AppearanceOptions {
                        quad_order: this.quad_point_order,
                        dash: resize_dash.clone(),
                        highlighter: annot_author::is_highlighter(&updated),
                    },
                );
                (a.annot, a.ap_dict, a.ap_content)
            }
        };
        // `appearance_slot` refuses a stream another annotation shares, which
        // a resize would otherwise rescale twice.
        let ap_slot = this.appearance_slot(annot_id, &updated)?;
        let ap_id = match ap_slot {
            AppearanceSlot::Reuse(id) => id,
            AppearanceSlot::Allocate => {
                // Only this path creates an object, so only this path pays
                // the /Size guard `set_info_field` established.
                let suppressed = this.core.base.suppressed_object_count();
                if suppressed > 0 {
                    return Err(EditError::ObjectCreationWouldExposeHiddenObjects {
                        count: suppressed,
                    });
                }
                ObjId::new(this.alloc_number()?, 0)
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
            this.keep_markup_source_keys(&pre, &mut updated, &Default::default());
        }
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        updated.insert(Name::from(b"AP"), Object::Dict(ap));

        let mut ap_dict = authored_ap_dict;
        ap_dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(authored_ap_content.len()).unwrap_or(i64::MAX)),
        );
        let ap_span = this.stage_bytes(&authored_ap_content);
        objects.push(ObjectWrite {
            id: ap_id,
            before: this.core.state.get(&ap_id).cloned(),
            after: Some(Object::Stream(Stream {
                dict: ap_dict,
                data_span: ap_span,
            })),
        });
    }

    objects.push(ObjectWrite {
        id: annot_id,
        before: this.core.state.get(&annot_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    this.commit(Command {
        kind: CommandKind::ResizeAnnotation,
        objects,
        removals: Vec::new(),
        trailer: None,
    });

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
