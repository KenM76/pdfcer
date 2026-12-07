//! Restyling markup and note annotations.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// Restyle an existing **text-bearing** annotation — a sticky note's
    /// icon and colour, a stamp's or free text's colour — keeping its object
    /// identity.
    ///
    /// # Why a separate verb
    ///
    /// [`Self::set_markup_style`] cannot reach a `/Text`: it reads through
    /// [`annot_author::spec_from_dict`], which has no `b"Text"` arm. Without
    /// this verb the only route to a new icon is delete-and-replace, losing
    /// `/M`, the object id and any reply thread.
    ///
    /// # It regenerates the appearance, and must
    ///
    /// R43: pdfcer paints from `/AP` or not at all. Writing `/Name` alone
    /// would leave the note drawing its old icon while the dictionary
    /// claimed otherwise — a file whose two halves disagree, which is the
    /// same defect `Pass 258.1` closed for a `/FreeText`'s words. The
    /// appearance is re-baked from the amended spec through the same
    /// [`annot_author::build_text_annotation`] that authored it.
    ///
    /// # Errors
    ///
    /// - [`EditError::StylePropertyNotApplicable`] — an `icon` on anything
    ///   but a `/Text`.
    /// - [`EditError::FreeTextAppearanceForeign`] /
    ///   [`EditError::FreeTextIsRichText`] — a `/FreeText` pdfcer cannot
    ///   redraw faithfully, unless [`TextAnnotStyle::redraw_as_plain`]; the
    ///   annotation is left unchanged.
    /// - [`EditError::MarkupSpec`] — the subtype is not text-bearing, or its
    ///   spec cannot be read back (`text_spec_from_dict`'s refusals).
    /// - [`EditError::VariableText`] — the amended spec cannot be laid out.
    /// - [`EditError::DocumentEncrypted`], the certification gate,
    ///   [`EditError::NotADictionary`], [`EditError::AppearanceHasStates`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::AnnotationLocked`] — as for [`Self::set_markup_style`].
    pub fn set_text_annot_style(
        &mut self,
        annot_id: ObjId,
        style: &TextAnnotStyle,
    ) -> Result<TextAnnotStyleChange, EditError> {
        set_text_annot_style(self.session, annot_id, style)
    }

    /// Restyle an **existing** markup annotation in place, keeping its
    /// object identity.
    ///
    /// The verb `pdfcer-gui`'s contextual Format tab is built on: an
    /// operator selects a placed markup and changes its colour, interior,
    /// width, opacity or arrowheads. Before this existed the annotation
    /// surface was add and delete with nothing between them.
    ///
    /// # Why this is not delete-and-re-add
    ///
    /// Re-adding produces a *new object*, and an annotation's object
    /// identity is load-bearing in four separate ways that a "change the
    /// colour" button must not quietly break: its `/NM` (§12.5.2 — the
    /// name uniquely identifying it among the page's annotations), its
    /// index in the page's `/Annots` array (which is **paint order**, so
    /// re-adding sends it to the top), its `/M` modification semantics,
    /// and — the one that would actually cost an operator something — any
    /// reply thread hung off it as an `/IRT` target. A button that
    /// silently detaches a reviewer's replies is worse than no button.
    ///
    /// So this rewrites the annotation dictionary the file already has,
    /// and returns the same [`ObjId`] it was given.
    ///
    /// # Why it regenerates the appearance rather than just setting `/C`
    ///
    /// R43: pdfcer paints from `/AP` or not at all. Setting `/C` alone
    /// would leave the appearance stream drawing the old colour, so the
    /// operator's change would be **invisible** while the dictionary
    /// claimed otherwise — a file whose two halves disagree, and a
    /// control that appears to do nothing. Regeneration is also what
    /// Acrobat does, and what §12.5.2's *"annotation handlers may …
    /// provide their own appearances"* anticipates.
    ///
    /// The geometry is **read back out of the annotation's own
    /// dictionary** ([`annot_author::spec_from_dict`]) — `/Vertices`,
    /// `/L`, `/InkList`, `/QuadPoints`, `/Rect`, exactly where §12.5.6
    /// puts it. Nothing is inferred; if the geometry is not there, the
    /// verb refuses rather than invents.
    ///
    /// # What it writes, and how little
    ///
    /// One object in the best case. The regenerated appearance goes back
    /// into the **existing** `/AP` `/N` stream object, so no object is
    /// created, `/Size` does not move, the page's `/Annots` array is not
    /// touched, and (R47) the page content stream is byte-untouched. The
    /// annotation dictionary keeps every key this verb did not set:
    /// `/NM`, `/M`, `/T`, `/Contents`, `/RC`, `/IRT`, `/RT`, `/Popup`,
    /// `/CreationDate`, `/Subj`, `/F`, `/P`, `/StructParent`, `/OC`.
    ///
    /// Two cases write more, both reported in
    /// [`MarkupStyleChange::appearance`]: an annotation with **no** `/AP`
    /// gets one created (it now paints, where R43 meant it did not), and
    /// an `/AP` **shared** with another annotation (§12.5.2 permits
    /// sharing subsidiary objects) is copied rather than rewritten, so
    /// the other annotation keeps what it had.
    ///
    /// # What it discloses (project rule 4)
    ///
    /// Regeneration draws the shape pdfcer models. Anything the file
    /// expressed outside that model — a `/BE` cloudy border, a dashed
    /// `/BS`, an `/RD` inset, an exotic `/LE`, or simply an elaborate
    /// hand-authored appearance — is **gone from the new stream** even
    /// though its dictionary key survives. Each is named in
    /// [`MarkupStyleChange::dropped`]. This is a report, not a gate:
    /// there is no confirmation step in front of it, the edit has
    /// happened, and undo is the escape hatch.
    ///
    /// [`DroppedProperty::ForeignAppearance`] is reported for every
    /// regeneration over an appearance pdfcer did not author, without
    /// trying to judge whether that appearance was elaborate. pdfcer
    /// cannot tell a faithful stroke from a gradient without interpreting
    /// the stream, and reporting "nothing was lost" without checking
    /// would be a claim it has not earned.
    ///
    /// # Errors
    ///
    /// - [`EditError::AnnotationNotFound`] — no page's `/Annots` lists it.
    /// - [`EditError::AnnotationIsCeDimension`] — use
    ///   [`crate::edit::DimensionsMut::set_dimension_style`]; see that variant.
    /// - [`EditError::MarkupSpec`] — an unmodelled subtype (`FreeText`,
    ///   `Stamp`, `Widget`, `Link`, …) or geometry pdfcer will not guess.
    /// - [`EditError::AppearanceHasStates`] — an `/AS`-selected `/AP`.
    /// - [`EditError::AnnotationLocked`] — §12.5.3 Table 165 bit 8.
    /// - [`EditError::DocumentEncrypted`],
    ///   [`EditError::CertificationForbidsChange`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`] (only on
    ///   the two paths that create an object),
    ///   [`EditError::ObjectNumbersExhausted`],
    ///   [`EditError::NotADictionary`], [`EditError::PageTree`].
    pub fn set_markup_style(
        &mut self,
        annot_id: ObjId,
        style: &MarkupStyle,
    ) -> Result<MarkupStyleChange, EditError> {
        set_markup_style(self.session, annot_id, style)
    }
}

fn set_text_annot_style(
    this: &mut EditSession,
    annot_id: ObjId,
    style: &TextAnnotStyle,
) -> Result<TextAnnotStyleChange, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification_for_annotation()?;

    let (target, _all) = this.locate_annotation(annot_id)?;
    let subtype = target.subtype_label();
    // §12.5.3 Table 165 bit 8, as `set_markup_style` honours it.
    if target.flags.locked() {
        return Err(EditError::AnnotationLocked {
            id: annot_id,
            subtype: subtype.clone(),
        });
    }

    refuse_inapplicable_text_style(annot_id, &target.subtype, &subtype, style)?;

    let Some(Object::Dict(current)) = this.value(annot_id) else {
        return Err(EditError::NotADictionary {
            id: annot_id,
            key: "Subtype",
        });
    };
    let current = current.clone();

    let mut original = annot_author::text_spec_from_dict(&this.graph(), &current)?;

    // A stamp's face words come from its appearance, not `/Contents`
    // (the spec reads `label: None`, which rebuilds the name's default
    // label). `None` here is artwork pdfcer cannot describe, reported as
    // foreign because the re-bake replaces it.
    let stamp_recovered = if target.subtype == b"Stamp" {
        this.recover_stamp_parameters(&current)
    } else {
        None
    };
    if let Some((label, size)) = &stamp_recovered {
        apply_stamp_parameters(&mut original, label, *size);
    }
    let stamp_appearance_was_foreign =
        target.subtype == b"Stamp" && stamp_recovered.is_none() && current.contains_key(b"AP");

    // `multiline` has no key (§12.5.6.6), so it is measured against the
    // appearance on disk; `None` means neither layout reproduces it (a
    // foreign appearance), reported rather than treated as `false`.
    let measured_multiline = this.measure_free_text_multiline(&current, &original);
    let is_free_text = matches!(original, annot_author::TextAnnotSpec::FreeText { .. });
    let foreign_appearance =
        is_free_text && measured_multiline.is_none() && current.contains_key(b"AP");
    let rich_text = is_free_text && current.contains_key(b"RC");
    if rich_text && !style.redraw_as_plain {
        return Err(EditError::FreeTextIsRichText { id: annot_id });
    }
    if foreign_appearance && !style.redraw_as_plain {
        return Err(EditError::FreeTextAppearanceForeign { id: annot_id });
    }
    // Unmeasurable wrapping (foreign or absent `/AP`) redraws wrapped:
    // a box that fitted on one line is unchanged by it, and one that did
    // not stays inside its rectangle.
    let multiline = measured_multiline.or(is_free_text.then_some(true));

    let amended = apply_text_annot_style(original, style, multiline);
    let authored = annot_author::build_text_annotation(&amended)?;
    let stamp_label_fit = authored.stamp_label_fit;
    let rect_after = authored.rect;

    let mut regen = this.regenerate_markup_appearance(
        annot_id,
        &current,
        annot_author::AuthoredAppearance {
            annot: authored.annot,
            ap_dict: authored.ap_dict,
            ap_content: authored.ap_content,
            rect: authored.rect,
        },
    )?;
    let kept = if is_free_text {
        this.keep_free_text_source_keys(&current, &mut regen.updated, style)
    } else {
        free_text_rebake::FreeTextKeysKept::default()
    };
    let mut rich_text_dropped = Vec::new();
    if rich_text {
        for key in [&b"RC"[..], b"DS"] {
            if regen.updated.remove(key).is_some() {
                rich_text_dropped.push(String::from_utf8_lossy(key).into_owned());
            }
        }
    }
    // `/CA` composites the whole appearance onto the page, so it is a
    // dictionary key, not part of the re-bake (as in `set_markup_style`).
    match style.opacity {
        Some(StyleEdit::Set(alpha)) => {
            regen.updated.insert(Name::from(b"CA"), Object::Real(alpha));
        }
        Some(StyleEdit::Clear) => {
            regen.updated.remove(b"CA");
        }
        None => {}
    }
    let appearance = regen.appearance;
    this.commit_regenerated_markup(annot_id, regen, CommandKind::SetTextAnnotStyle);

    Ok(TextAnnotStyleChange {
        annot_id,
        subtype,
        icon_written: style.icon.is_some(),
        color_written: style.color.is_some(),
        font_size_written: style.font_size.is_some(),
        rect_after,
        stamp_label_fit,
        appearance,
        appearance_was_foreign: foreign_appearance || stamp_appearance_was_foreign,
        rich_text_dropped,
        opacity_written: style.opacity.is_some(),
        frame_written: style.fill.is_some() || style.border_width.is_some() || style.dash.is_some(),
        text_style_written: style.text_color.is_some() || style.font.is_some(),
        label_written: style.label.is_some(),
        border_style_added: kept.border_style_added,
        keys_not_drawn: kept.keys_not_drawn,
    })
}

fn set_markup_style(
    this: &mut EditSession,
    annot_id: ObjId,
    style: &MarkupStyle,
) -> Result<MarkupStyleChange, EditError> {
    // Guards, in the order `add_markup` applies its equivalents: the
    // ones that are about the DOCUMENT before the ones about this
    // annotation, so an operator working on an encrypted file is told
    // about the encryption rather than about a subtype.
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::Annotate]) {
        return Err(EditError::DocumentEncrypted);
    }
    // §12.8.2.2 Table 254 `P = 3`: "annotation creation, deletion, and
    // **modification**". Modification is named there explicitly, so
    // this takes the annotation-aware gate, not the strict one.
    this.check_certification_for_annotation()?;

    let (target, _all) = this.locate_annotation(annot_id)?;
    // §12.5.3 Table 165 bit 8 — the same clause `delete_annotation`
    // honours, and for the same reason: a Locked annotation's
    // properties may not be changed by the user interface.
    if target.flags.locked() {
        return Err(EditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }
    // Clamping cannot repair NaN; it would be written as `/CA NaN`.
    if let Some(StyleEdit::Set(alpha)) = style.opacity
        && !alpha.is_finite()
    {
        return Err(EditError::MarkupOpacityOutOfRange { value: alpha });
    }

    let Some(Object::Dict(current)) = this.value(annot_id) else {
        return Err(EditError::NotADictionary {
            id: annot_id,
            key: "Subtype",
        });
    };
    let current = current.clone();

    // A ce dimension is a /Line and would sail through every test
    // below, regenerating as a bare line with its label and witness
    // lines gone. Checked BEFORE the spec read so the message names
    // the real problem rather than a downstream symptom.
    if this.is_ce_dimension(annot_id, &current) {
        return Err(EditError::AnnotationIsCeDimension { id: annot_id });
    }

    // Refuse a property this subtype does not have before anything is
    // regenerated (see `EditError::StylePropertyNotApplicable`).
    let subtype_name = {
        let graph = this.graph();
        match current.get(b"Subtype").map(|o| graph.resolve(o)) {
            Some(Object::Name(n)) => n.as_bytes().to_vec(),
            _ => Vec::new(),
        }
    };
    let support = MarkupStyleSupport::for_subtype(&subtype_name);
    let named = || String::from_utf8_lossy(&subtype_name).into_owned();
    if !support.takes_border {
        if style.width.is_some() {
            return Err(EditError::StylePropertyNotApplicable {
                id: annot_id,
                subtype: named(),
                property: "border width",
            });
        }
        if style.dash.is_some() {
            return Err(EditError::StylePropertyNotApplicable {
                id: annot_id,
                subtype: named(),
                property: "border dash",
            });
        }
    }
    if style.endings.is_some() && !support.takes_endings {
        return Err(EditError::StylePropertyNotApplicable {
            id: annot_id,
            subtype: named(),
            property: "line endings",
        });
    }
    if style.border_effect.is_some() && !support.takes_border_effect {
        return Err(EditError::StylePropertyNotApplicable {
            id: annot_id,
            subtype: named(),
            property: "border effect",
        });
    }
    if let Some(StyleEdit::Set(i)) = style.border_effect
        && (!i.is_finite() || !(0.0..=2.0).contains(&i))
    {
        return Err(EditError::BorderEffectIntensityOutOfRange { given: i });
    }

    // Read the current geometry + style back out.
    let original = annot_author::spec_from_dict(&this.graph(), &current)?;

    // The dash lives BESIDE the spec, not in it (see
    // `annot_author::AppearanceOptions`), so it is read separately and
    // travels through both bakes below. Reading it here — from the
    // dictionary, before anything is regenerated — is what makes a
    // dash pdfcer did not author survive a restyle that does not
    // mention it.
    let dash_before = annot_author::read_border_dash(&this.graph(), &current);
    let dash_after = match &style.dash {
        None => dash_before.clone(),
        Some(StyleEdit::Clear) => None,
        Some(StyleEdit::Set(d)) => Some(d.clone()),
    };

    // Was the appearance on disk one pdfcer would have drawn from these
    // same properties? Answered by rebuilding from the UNMODIFIED spec
    // and comparing bytes, BEFORE the overrides are applied — the
    // order is the whole trick, and applying them first would compare
    // the new look against the old bytes and always disagree.
    //
    // The comparison bake uses `dash_before` for the same reason it
    // uses the unmodified spec: a dashed annotation pdfcer authored
    // must compare EQUAL to itself, and it would not if this bake were
    // solid.
    let appearance_was_pdfces = this.appearance_matches(
        &current,
        &annot_author::build_appearance_opts(
            &original,
            &annot_author::AppearanceOptions {
                quad_order: this.quad_point_order,
                dash: dash_before.clone(),
                highlighter: annot_author::is_highlighter(&current),
            },
        )
        .ap_content,
    );

    let spec = apply_markup_style(original, style);
    let authored = annot_author::build_appearance_opts(
        &spec,
        &annot_author::AppearanceOptions {
            quad_order: this.quad_point_order,
            dash: dash_after.clone(),
            highlighter: annot_author::is_highlighter(&current),
        },
    );
    let mut regen = this.regenerate_markup_appearance(annot_id, &current, authored)?;
    // Only the properties this restyle names are written; a key the
    // source lacked stays absent (a Highlight's `/BM`, a `/Border`-only
    // width), see `markup_rebake_keys`.
    let rewrites = markup_rebake_keys::Rewrites {
        stroke: style.stroke.is_some(),
        interior: style.interior.is_some(),
        endings: style.endings.is_some(),
        border_effect: style.border_effect.is_some(),
        dash: (style.dash.is_some() && dash_after != dash_before).then(|| dash_after.clone()),
    };
    this.keep_markup_source_keys(&current, &mut regen.updated, &rewrites);

    // /CA is pdfcer's to set here and is NOT part of `build_appearance`
    // (it composites the annotation onto the page rather than
    // affecting what the appearance draws), so it is applied to the
    // dictionary directly.
    match style.opacity {
        Some(StyleEdit::Set(alpha)) => {
            regen
                .updated
                .insert(Name::from(b"CA"), Object::Real(alpha.clamp(0.0, 1.0)));
        }
        Some(StyleEdit::Clear) => {
            regen.updated.remove(b"CA");
        }
        None => {}
    }

    // `/LE` on the same footing. `build_appearance` writes the array
    // unconditionally for a `/Line`, so REMOVING the key has to happen
    // here, after the bake — the appearance already draws no endings
    // because `apply_markup_style` set both to `None`; this is the
    // dictionary catching up with it. Table 176's default is
    // `[/None /None]`, so the file loses nothing by the key's absence
    // and gains back the shape it had before an operator experimented.
    if matches!(style.endings, Some(StyleEdit::Clear)) {
        regen.updated.remove(b"LE");
    }

    // `/BE` is not on the regeneration's removal list (a `/BE` pdfcer
    // cannot bake survives a restyle), so a cleared cloud leaves here.
    // A cloudy `/Square`'s `/RD` is the bulge the cloud wrote, and goes
    // with it; a straight square's `/RD` is someone else's inset.
    if matches!(style.border_effect, Some(StyleEdit::Clear)) {
        if subtype_name == b"Square"
            && annot_author::read_border_effect(&this.graph(), &current).is_some()
        {
            regen.updated.remove(b"RD");
        }
        regen.updated.remove(b"BE");
    }

    let change = MarkupStyleChange {
        annot_id,
        rect_before: target.rect,
        rect_after: regen.rect_after,
        appearance: regen.appearance,
        dropped: dropped_properties(
            &this.graph(),
            &current,
            appearance_was_pdfces,
            dash_after.is_some(),
        ),
    };

    this.commit_regenerated_markup(annot_id, regen, CommandKind::SetMarkupStyle);
    Ok(change)
}
