//! Editing a field's properties on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// Change an existing field's **field-scope** properties (`Pass 134.0`).
    ///
    /// Every property here lives on the field dictionary and is therefore
    /// shared by every widget the field owns; the widget half is
    /// [`Self::edit_widget`]. See [`FieldEdit`] for why the two are separate
    /// and for what is deliberately absent (there is no type change, no
    /// rename and no value).
    ///
    /// # THE GATES ARE CHECKED AGAINST THE RESULT, NOT AGAINST THE REQUEST
    ///
    /// This is the one thing an edit verb must do that a creation verb does
    /// not, and getting it wrong is silent. At creation the whole field is in
    /// front of you, so `comb && max_len.is_none()` is a complete test. On an
    /// edit, **the request and the file each hold half of the answer**:
    ///
    /// - setting `comb` on a field that already has `/MaxLen` is legal;
    /// - setting `comb` on a field that does not is not;
    /// - and **clearing `/MaxLen` on a field that is already comb** breaks
    ///   the same gate without the request mentioning comb at all.
    ///
    /// So the flags and `/MaxLen` are resolved to their post-edit values
    /// first, and Table 228's precondition (and Table 230's
    /// `Edit`-requires-`Combo`) are checked against *that*. A verb that
    /// validated the delta would accept the third case and write a file with
    /// no defined rendering — the ambiguity register records comb-without-
    /// `/MaxLen` as one of four producer gates with **no reader recovery rule
    /// at all**, so every viewer is free to do something different with it.
    ///
    /// # Type mismatch is refused by name
    ///
    /// `multiline` on a check box is not a no-op and not a silent success —
    /// it is [`EditError::FieldPropertyTypeMismatch`], naming the property
    /// and both types. The `/Ff` word is shared across field types and its
    /// bits mean **different things** in each (bit 26 is `RadiosInUnison` on
    /// `/Btn` and `RichText` on `/Tx`), so a mis-typed edit does not do
    /// nothing — it does something else.
    ///
    /// # What it discloses
    ///
    /// [`FieldEditOutcome`] carries the flag word before and after, how many
    /// widgets a field-scope change reached, and — the rule-4 half — whether
    /// the stored value no longer fits the field the edit just made. pdfcer
    /// does not repair that value and does not refuse the edit; see
    /// [`FieldEditOutcome::value_no_longer_fits`].
    ///
    /// # Errors
    ///
    /// [`EditError::FieldNotFound`] when nothing bears the name;
    /// [`EditError::FieldPropertyTypeMismatch`] for a property that does not
    /// belong to this field's type; [`EditError::CombPreconditionUnmet`] when
    /// the RESULTING field would break Table 228's comb gate;
    /// [`EditError::TooltipDecisionRequired`] for
    /// [`TooltipChoice::Undecided`]; plus the encryption and **strict**
    /// certification guards, for the same reason a rename takes them —
    /// changing a field's flags changes the form's structure, which is what a
    /// certification signature exists to freeze.
    #[allow(clippy::too_many_lines)]
    pub fn edit_field(
        &mut self,
        fqn: &str,
        edit: &FieldEdit,
    ) -> Result<FieldEditOutcome, EditError> {
        edit_field(self.session, fqn, edit)
    }
}

fn edit_field(
    this: &mut EditSession,
    fqn: &str,
    edit: &FieldEdit,
) -> Result<FieldEditOutcome, EditError> {
    let (field, ()) = this.deletion_preflight(fqn)?;

    // R105: an edit that TOUCHES the tooltip must say what it wants. Not
    // touching it is fine, which is why this tests the inner value.
    if matches!(edit.tooltip, Some(TooltipChoice::Undecided)) {
        return Err(EditError::TooltipDecisionRequired {
            name: fqn.to_owned(),
        });
    }

    // Table 222 defines exactly three justifications. Refused rather than
    // clamped: a fourth is not one pdfcer can name, and clamping 7 to 2
    // would silently right-align a field the caller meant otherwise.
    // Checked BEFORE anything is written, so a bad value changes nothing.
    if let Some(Some(q)) = edit.quadding
        && !(0..=2).contains(&q)
    {
        return Err(EditError::QuaddingInvalid { given: q });
    }

    // `/DA` — resolve the font key and VALIDATE before anything is
    // written. A `Resource` naming a key that is not in `/DR` `/Font` is
    // refused: a `/DA` that does not resolve draws in a substituted face,
    // looks entirely normal, and is wrong in a way the operator cannot
    // see. `Standard` cannot fail here -- pdfcer authors the resource
    // below -- which is why it is the variant a shell should default to.
    let da_font_key: Option<Vec<u8>> = edit
        .appearance
        .as_ref()
        .map(|app| this.field_da_key(app))
        .transpose()?;

    let ft = field.field_type;
    let is_text = ft == Some(forms::FieldType::Text);
    let is_choice = ft == Some(forms::FieldType::Choice);
    let is_radio = field.button_kind == Some(forms::ButtonKind::Radio);
    let type_name = match ft {
        Some(forms::FieldType::Text) => "text",
        Some(forms::FieldType::Choice) => "choice",
        Some(forms::FieldType::Button) => match field.button_kind {
            Some(forms::ButtonKind::Radio) => "radio button",
            Some(forms::ButtonKind::Push) => "push button",
            _ => "check box",
        },
        Some(forms::FieldType::Signature) => "signature",
        None => "untyped",
    };

    // Every type-gated property, checked before anything is written so a
    // refusal costs nothing and stages nothing.
    let mismatch = |prop: &'static str| EditError::FieldPropertyTypeMismatch {
        name: fqn.to_owned(),
        property: prop,
        field_type: type_name.to_owned(),
    };
    if !is_text {
        for (touched, prop) in [
            (edit.multiline.is_some(), "multiline"),
            (edit.password.is_some(), "password"),
            (edit.comb.is_some(), "comb"),
            (edit.max_len.is_some(), "max_len"),
        ] {
            if touched {
                return Err(mismatch(prop));
            }
        }
    }
    if !is_choice {
        for (touched, prop) in [
            (edit.combo.is_some(), "combo"),
            (edit.editable.is_some(), "editable"),
            (edit.multi_select.is_some(), "multi_select"),
            (edit.sort.is_some(), "sort"),
            (edit.options.is_some(), "options"),
            (edit.default_selections.is_some(), "default_selections"),
        ] {
            if touched {
                return Err(mismatch(prop));
            }
        }
    }
    if !is_radio {
        for (touched, prop) in [
            (edit.no_toggle_to_off.is_some(), "no_toggle_to_off"),
            (edit.radios_in_unison.is_some(), "radios_in_unison"),
        ] {
            if touched {
                return Err(mismatch(prop));
            }
        }
    }

    // ---- resolve the POST-EDIT state -----------------------------
    let before_flags = field.flags.0;
    let mut flags = field.flags;
    for (touched, bit) in [
        (edit.required, forms::FieldFlags::REQUIRED),
        (edit.no_export, forms::FieldFlags::NO_EXPORT),
        (edit.file_select, forms::FieldFlags::FILE_SELECT),
        (edit.no_spell_check, forms::FieldFlags::DO_NOT_SPELL_CHECK),
        (edit.no_scroll, forms::FieldFlags::DO_NOT_SCROLL),
        (
            edit.commit_on_sel_change,
            forms::FieldFlags::COMMIT_ON_SEL_CHANGE,
        ),
        (edit.read_only, forms::FieldFlags::READ_ONLY),
        (edit.multiline, forms::FieldFlags::MULTILINE),
        (edit.password, forms::FieldFlags::PASSWORD),
        (edit.comb, forms::FieldFlags::COMB),
        (edit.no_toggle_to_off, forms::FieldFlags::NO_TOGGLE_TO_OFF),
        (edit.radios_in_unison, forms::FieldFlags::RADIOS_IN_UNISON),
        (edit.combo, forms::FieldFlags::COMBO),
        (edit.editable, forms::FieldFlags::EDIT),
        (edit.multi_select, forms::FieldFlags::MULTI_SELECT),
        (edit.sort, forms::FieldFlags::SORT),
    ] {
        match touched {
            Some(true) => flags.0 |= bit,
            Some(false) => flags.0 &= !bit,
            None => {}
        }
    }
    // `/MaxLen` after the edit: `None` = untouched, `Some(None)` = removed.
    let max_len_after = match edit.max_len {
        Some(v) => v,
        None => field.max_len,
    };

    // Table 228 bit 25, checked on the RESULT. See the doc comment.
    if flags.has(forms::FieldFlags::COMB) {
        let reason = if max_len_after.is_none() {
            Some(
                "the field has no /MaxLen, and Table 228 permits Comb only when /MaxLen is present",
            )
        } else if flags.has(forms::FieldFlags::MULTILINE) {
            Some("the field is Multiline, and Table 228 permits Comb only when Multiline is clear")
        } else if flags.has(forms::FieldFlags::PASSWORD) {
            Some("the field is Password, and Table 228 permits Comb only when Password is clear")
        } else if flags.has(forms::FieldFlags::FILE_SELECT) {
            Some(
                "the field is FileSelect, and Table 228 permits Comb only when FileSelect is clear",
            )
        } else {
            None
        };
        if let Some(reason) = reason {
            return Err(EditError::CombPreconditionUnmet {
                name: fqn.to_owned(),
                reason,
            });
        }
    }
    // Table 230 bit 19: `Edit` "shall be used only if" `Combo` is set.
    // Same post-state reasoning: clearing `combo` on an editable combo
    // breaks this without the request naming `editable`.
    if flags.has(forms::FieldFlags::EDIT) && !flags.has(forms::FieldFlags::COMBO) {
        return Err(EditError::ChoiceEditWithoutCombo {
            name: fqn.to_owned(),
        });
    }

    // ---- the /Opt list this edit will write ------------------------
    let mut options_after = edit.options.clone();
    // SORT WHEN THE LIST AND THE CLAIM ARRIVE IN THE SAME EDIT
    // (`Pass 308.8`, request `G026`).
    //
    // `FieldEdit::sort` has always been, correctly, a provenance claim
    // that reorders nothing: Table 230 calls bit 20 *"intended for use by
    // writers, not by readers"*, and silently reordering an operator's
    // existing list because they ticked a box would be exactly the quiet
    // mutation this project refuses. That argument is about bit 20 set ON
    // ITS OWN, over a list the caller did not touch, and it is untouched.
    //
    // This is the other case. The caller has handed over a COMPLETE
    // REPLACEMENT list in the same command as the claim, so there is no
    // pre-existing order to destroy and nothing is being inferred — which
    // is the same situation `add_choice_field` is in at placement, where
    // `sorted(true)` has always sorted the array. Refusing to sort here
    // produced the one shape nobody wants: a shell sorts the list itself,
    // sends it, and pdfcer answers `sort_claim_unmet` about a list it
    // would have sorted identically.
    //
    // ⇒ *The same word now means the same thing on both builders*, which
    // is what `G026` was about; and `options_sorted` says it happened, so
    // a reorder pdfcer performed is never something the caller has to
    // notice by comparing what it sent with what came back (rule 4).
    let options_sorted = if edit.sort == Some(true)
        && let Some(list) = options_after.as_mut()
    {
        let before = list.clone();
        sort_choice_options(list);
        *list != before
    } else {
        false
    };
    // `Pass 308.7`: the same refusal `add_choice_field` has always made.
    // Checked here, on the list in hand, BEFORE anything is written -- so
    // a duplicate already sitting in the file does not make an unrelated
    // edit to the same field impossible.
    if let Some(options) = &options_after {
        EditSession::refuse_duplicate_exports(options)?;
    }
    let default_selection = match &edit.default_selections {
        Some(items) => Some(EditSession::resolve_default_selection(
            fqn,
            &field,
            flags,
            options_after.as_deref(),
            items,
        )?),
        None => None,
    };

    // ---- rule 4: does the stored value still fit? -----------------
    let value_no_longer_fits =
        EditSession::value_fit_complaint(&field, max_len_after, options_after.as_deref());

    // Table 230's Sort is a claim about the writer, and readers "shall
    // display the options in the order in which they occur". Setting it
    // over an unsorted list makes the file say something untrue; pdfcer
    // says so rather than silently reordering a list whose order the
    // standard makes significant.
    // Compared over the list that will BE there: the edit's own list
    // when it supplied one, otherwise the file's, decoded to text so the
    // comparison is on what the operator reads rather than on raw bytes.
    let existing: Vec<String> = field
        .options
        .iter()
        .map(|o| decode_text_string(&o.display).text)
        .collect();
    let effective: Vec<String> = match &options_after {
        Some(list) => list.iter().map(|o| o.display.clone()).collect(),
        None => existing,
    };
    // `is_sorted` rather than `windows(2)` + indexing: the pairwise form
    // needs two indexes clippy cannot prove are in range, and the
    // standard-library predicate says what is meant in one word.
    let sort_claim_unmet = flags.has(forms::FieldFlags::SORT) && !effective.is_sorted();

    // ---- write ----------------------------------------------------
    let Some(Object::Dict(dict)) = this.value(field.id) else {
        return Err(EditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    let mut dict = dict.clone();
    // Removing `/Ff` re-exposes an ancestor's flags (§12.7.3.1), so a
    // cleared word is only dropped when nothing above would take its place.
    if flags.0 == 0 && ancestor_entry(&this.graph(), field.id, b"Ff").is_none() {
        dict.remove(b"Ff");
    } else {
        dict.insert(Name::from(b"Ff"), Object::Integer(i64::from(flags.0)));
    }
    if edit.max_len.is_some() {
        match max_len_after {
            Some(n) => {
                dict.insert(Name::from(b"MaxLen"), Object::Integer(n));
            }
            None => {
                dict.remove(b"MaxLen");
            }
        }
    }
    let mut tooltip_removed = false;
    match &edit.tooltip {
        Some(TooltipChoice::Text(t)) => {
            dict.insert(Name::from(b"TU"), Object::String(encode_text_string(t)));
        }
        Some(TooltipChoice::Declined) => {
            tooltip_removed = dict.remove(b"TU").is_some();
        }
        Some(TooltipChoice::Undecided) | None => {}
    }
    if let Some(options) = &options_after {
        dict.insert(Name::from(b"Opt"), choice_opt_array(options));
        this.reindex_choice_selection(&field, flags, options, &mut dict);
    }
    // `/Q` (§12.7.3.3 Table 222). `Some(None)` REMOVES the key, which is
    // not the same fact as an explicit 0 -- and removing it means the
    // field INHERITS one again (§12.7.3.2), not that it becomes left. A
    // round trip must preserve which of the three it met.
    match edit.quadding {
        Some(Some(q)) => {
            dict.insert(Name::from(b"Q"), Object::Integer(q));
        }
        Some(None) => {
            dict.remove(b"Q");
        }
        None => {}
    }
    // `/DV` (Table 228). Its TYPE follows `/V`: a NAME for a button --
    // an on-state or `/Off` -- and a text string everywhere else.
    // Writing a string onto a check box would produce a default no
    // reader could match against an appearance state.
    // `/DA` (§12.7.3.3). The key was resolved and validated above, before
    // anything was written.
    if let (Some(app), Some(key)) = (&edit.appearance, &da_font_key) {
        dict.insert(
            Name::from(b"DA"),
            Object::String(crate::vartext::default_appearance_string(
                key, app.size, app.color,
            )),
        );
    }
    // `/TM` (Table 226). `Some(None)` removes it, reverting an export to
    // the field's own name.
    match &edit.mapping_name {
        Some(Some(v)) => {
            dict.insert(Name::from(b"TM"), Object::String(encode_text_string(v)));
        }
        Some(None) => {
            dict.remove(b"TM");
        }
        None => {}
    }
    let default_value = match default_selection {
        Some(Some(value)) => {
            dict.insert(Name::from(b"DV"), value);
            None
        }
        Some(None) => Some(None),
        None => edit.default_value.clone(),
    };
    match &default_value {
        Some(Some(v)) => {
            let value = if ft == Some(forms::FieldType::Button) {
                Object::Name(Name::from(v.as_bytes()))
            } else {
                Object::String(encode_text_string(v))
            };
            dict.insert(Name::from(b"DV"), value);
        }
        // Removing `/DV` would inherit an ancestor's default, so under one
        // a cleared default is written as the type's empty value instead:
        // `/Off` for a button, an empty string otherwise. A reset then
        // empties the field, which is what "no default" means.
        Some(None) if ancestor_entry(&this.graph(), field.id, b"DV").is_some() => {
            let empty = if ft == Some(forms::FieldType::Button) {
                Object::Name(Name::from(b"Off"))
            } else {
                Object::String(encode_text_string(""))
            };
            dict.insert(Name::from(b"DV"), empty);
        }
        Some(None) => {
            dict.remove(b"DV");
        }
        None => {}
    }
    let password_value_removed = edit.password == Some(true)
        && ft == Some(forms::FieldType::Text)
        && dict.remove(b"V").is_some();

    // A standard-14 `/DA` needs its resource in `/AcroForm` `/DR` `/Font`,
    // and `edit_field` does not otherwise touch the `/AcroForm` -- so
    // without this the `/DA` would name a key that resolves to nothing.
    // Returns None when the face is already there, which keeps a repeated
    // set from putting the /AcroForm in the dirty set a second time.
    let acroform_write = match &edit.appearance {
        Some(FieldAppearance {
            font: FieldFont::Standard(f),
            ..
        }) => this.acroform_ensure_font_write(*f)?,
        _ => None,
    };

    let mut objects = vec![ObjectWrite {
        id: field.id,
        before: this.core.state.get(&field.id).cloned(),
        after: Some(Object::Dict(dict)),
    }];
    if let Some(w) = acroform_write {
        objects.extend(w);
    }

    // The appearance depends on `multiline` and `comb` for a text field
    // and on `combo` for a choice field, so a change to any of them makes
    // the baked stream wrong. Rebuilt through the ONE regenerator (R49)
    // rather than a second builder, so an edited field and a filled one
    // cannot disagree about how a value is drawn.
    let layout_changed = edit.multiline.is_some()
        || edit.comb.is_some()
        || edit.combo.is_some()
        || edit.max_len.is_some()
        // `/DA` changes the FACE and the SIZE the value is drawn at, so
        // the baked stream is wrong the moment it changes. Writing the
        // key alone would leave the field claiming one appearance and
        // drawing another -- the same disagreement `/MK /R` had before
        // `Pass 177.0` made rotation write-plus-regenerate.
        || edit.appearance.is_some()
        // `/Q` (`Pass 308.4`, request `G022`). Justification is drawn
        // INTO the stream -- `vartext::align_x` places each line by its
        // AFM width -- and pdfcer paints the baked `/AP` rather than
        // re-deriving alignment at view time (R43). So a `/Q` written
        // without a rebuild is a number that changes and no pixels that
        // do, until something unrelated happens to force one.
        //
        // It had been settable since `43192792` and excluded from this
        // gate the whole time. The regenerator implements all three arms
        // and is tested on them; only the dispatch was missing, which is
        // why no test caught it: every `/Q` test drove the builder
        // directly and every `edit_field` test asserted the dictionary.
        || edit.quadding.is_some()
        // `Password` swaps the drawn value for asterisks, or back.
        || edit.password.is_some()
        || options_after.is_some();
    let mut password_removals = Vec::new();
    let mut appearance_stale = None;
    let mut layout = LayoutDisclosure::default();
    let appearance_regenerated = if layout_changed {
        // The snapshot is made TRUTHFUL rather than overridden.
        //
        // `field` was read before this command's writes, so its
        // `default_appearance` still holds the OLD /DA -- and the
        // regenerator prefers the field's own /DA over the fallback it is
        // handed. Passing the new appearance alongside a stale snapshot
        // left the redraw drawing the old face while the dictionary
        // claimed the new one: the exact disagreement this feature exists
        // to avoid, and the test caught it twice before this line.
        //
        // Updating the copy is better than teaching the regenerator a
        // second precedence rule. There is then ONE answer to "what /DA
        // does this field have", and it is the one being written.
        let mut field = field.clone();
        // The regenerator masks on `field.flags`; the snapshot's are stale.
        field.flags = flags;
        // Comb cells are `/MaxLen`; read the value being written.
        field.max_len = max_len_after;
        if edit.password == Some(true) {
            password_removals = this.superseded_session_appearances(&field);
        }
        if let (Some(app), Some(key)) = (&edit.appearance, &da_font_key) {
            field.default_appearance = Some(crate::vartext::default_appearance_string(
                key, app.size, app.color,
            ));
        }
        // THE SAME REPAIR FOR `/Q`, AND THE THIRD INSTANCE OF ONE
        // PATTERN (`Pass 308.4`). `/Rect` needed it (`Pass 187.0`), `/DA`
        // needed it above, and `regen_field_appearance` reads
        // `field.quadding` off this snapshot exactly as it reads the
        // other two -- so gating on `edit.quadding` WITHOUT this line
        // would re-bake the OLD justification while the dictionary
        // carried the new one, and report `appearance_regenerated: true`
        // while doing it. A rebuild that changes no pixels, with a green
        // flag in front of it, is worse than the gap it replaced.
        //
        // ⚠ `/Q` IS INHERITABLE (§12.7.3.2; `forms.rs` resolves
        // own -> ancestors -> `/AcroForm` -> 0), so CLEARING it does not
        // mean *left*, it means *inherit again*. Resolving it to
        // `Quadding::default()` would left-align a field sitting under a
        // parent that says centred -- reintroducing this very defect on
        // the branch that looks too simple to get wrong.
        // `/Opt` likewise: the choice label is looked up in
        // `field.options`, so a stale list bakes the old display text.
        if let Some(options) = &options_after {
            field.options = options
                .iter()
                .map(|o| forms::ChoiceOption {
                    export: encode_text_string(&o.export),
                    display: encode_text_string(&o.display),
                })
                .collect();
        }
        if let Some(q) = edit.quadding {
            field.own_quadding = q.map(crate::vartext::Quadding::from_code);
            field.quadding = match field.own_quadding {
                Some(own) => own,
                None => this.inherited_quadding(field.id),
            };
        }
        let redraw = this.regen_after_property_change(
            &field,
            flags,
            &mut objects,
            &PendingWidgetEdit::default(),
            edit.appearance.as_ref(),
            &mut layout,
        )?;
        if redraw == Redraw::Unchanged && edit.appearance.is_some() {
            appearance_stale = Some(
                "pdfcer wrote this field's /DA but did NOT redraw its appearance -- pdfcer's \
                 check-box and radio artwork is drawn as shapes, not from /DA, so the widget \
                 looks exactly as before; a processor that regenerates appearances from /DA \
                 may show the new font or colour"
                    .to_owned(),
            );
        }
        redraw == Redraw::Rebuilt
    } else {
        false
    };

    let widgets_affected = field.widgets.len();
    this.commit(Command {
        kind: CommandKind::EditFormField,
        objects,
        removals: password_removals,
        trailer: None,
    });

    Ok(FieldEditOutcome {
        name: fqn.to_owned(),
        flags_before: before_flags,
        flags_after: flags.0,
        widgets_affected,
        appearance_regenerated,
        appearance_stale,
        value_no_longer_fits,
        tooltip_removed,
        sort_claim_unmet,
        options_sorted,
        password_value_removed,
        layout,
    })
}
