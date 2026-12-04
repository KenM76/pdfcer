//! Choice fields: adding one and setting its value, on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// Create a **list box or combo box** on a page (§12.7.4.4), returning
    /// the new field's object id.
    ///
    /// The field is created with its options and **no selection** — see
    /// [`NewChoiceField`] for why that is deliberate rather than a default
    /// that happened to be convenient. Filling it is
    /// [`EditSession::set_choice_value`]'s job.
    ///
    /// Unlike a check box, a choice field's appearance IS generated, through
    /// the same §12.7.3.3 variable-text path a text field uses (R92: one
    /// regenerator, never two) — so an empty appearance is generated here for
    /// the same reason slice 1 generates one for an empty text field.
    ///
    /// # The border asymmetry with check boxes, named rather than hidden
    ///
    /// A check box created by [`Self::add_check_box`] shows a visible box in
    /// pdfcer's own renderer; a choice field created here does NOT, and
    /// neither does a text field from slice 1. Verified by rendering, not
    /// assumed.
    ///
    /// The cause is not inconsistency about what a field should look like —
    /// it is WHERE the border lives. A check box's border is vector artwork
    /// inside its `/AP` stream, because its appearance is hand-drawn anyway.
    /// A choice or text field's border is `/MK` `/BC`, which R43 makes the
    /// canonical named-not-painted case: pdfcer declines to synthesise a
    /// dynamic appearance from `/MK` at display time, so the border is in the
    /// FILE for viewers that honour it and invisible here.
    ///
    /// Closing the gap would mean putting a border into the SHARED
    /// variable-text appearance — which fill also uses, so every refilled
    /// field in every document would gain a border it never had — or writing
    /// a second generator, which R92 forbids. Neither is a slice-2 trade, and
    /// this note exists so the difference is a known limit rather than a
    /// surprise.
    ///
    /// # An empty option list is ALLOWED, and disclosed
    ///
    /// A choice field with no options saves, and the returned
    /// [`FieldAuthorDisclosures::has_no_options`] says so, because a zero-option
    /// field **cannot be filled** — [`Self::set_choice_value`] refuses any
    /// value not in `/Opt`, and pdfcer has no verb that adds options later.
    ///
    /// Allowed rather than refused because the option list is a thing the
    /// operator populates, and a form under construction legitimately passes
    /// through the empty state; the spec permits it and Acrobat does not
    /// block it. Disclosing rather than staying silent because "this field
    /// exists and nothing can fill it" is exactly the sort of thing an
    /// operator must not discover later (R4).
    ///
    /// # Errors
    ///
    /// [`EditError::ChoiceEditRequiresCombo`] for `editable` without `combo`,
    /// [`EditError::ChoiceOptionDuplicate`] for a repeated export value,
    /// a [`VarTextError`](crate::vartext::VarTextError) from the appearance
    /// generator, plus every refusal from
    /// [`EditSession::field_authoring_preflight`].
    pub fn add_choice_field(
        &mut self,
        spec: &NewChoiceField,
    ) -> Result<FieldAuthorOutcome, EditError> {
        add_choice_field(self.session, spec)
    }

    /// Set a **choice** field's selection(s) and regenerate its appearance
    /// (Pass 7.1, §12.7.4.4).
    ///
    /// Each string in `selections` is matched against the field's `/Opt`
    /// options by **export value first, then display value**; the matched
    /// **export** value is stored in `/V` (§12.7.4.4: `/V` holds the export
    /// value), and the matched **display** value drives the regenerated
    /// appearance (that is what the user sees). An editable combo box
    /// (`Combo` + `Edit`, §12.7.4.1 bits 18/19) additionally accepts a
    /// **free-text** value not present in `/Opt`.
    ///
    /// `/V` is a single string for one selection and — only when the field is
    /// `MultiSelect` (bit 22) — an **array** for several. The `/I`
    /// selected-index array (§12.7.4.4) is rewritten to the matched option
    /// indices (a free-text combo value contributes no index), or removed
    /// when nothing matched an option. Every same-FQN representation is
    /// updated together.
    ///
    /// # Errors
    ///
    /// - [`EditError::FieldNotFound`] / [`EditError::FieldNotFillable`] — no
    ///   such choice field, or it is read-only.
    /// - [`EditError::ChoiceRequiresMultiSelect`] — several values on a
    ///   single-select field.
    /// - [`EditError::ChoiceValueNotInOptions`] — an unknown value on a
    ///   non-editable choice.
    /// - The shared fill guards and [`EditError::VariableText`].
    pub fn set_choice_value(
        &mut self,
        fqn: &str,
        selections: &[&str],
    ) -> Result<FillOutcome, EditError> {
        set_choice_value(self.session, fqn, selections)
    }
}

fn add_choice_field(
    this: &mut EditSession,
    spec: &NewChoiceField,
) -> Result<FieldAuthorOutcome, EditError> {
    if spec.editable && !spec.combo {
        return Err(EditError::ChoiceEditRequiresCombo);
    }
    // A duplicate export is unselectable, because the fill verb resolves
    // to the first match. Checked before any write so the refusal is
    // total rather than partial.
    //
    // `Pass 308.7` moved the check itself to `refuse_duplicate_exports`,
    // which `edit_field` now shares: the reason above is a property of the
    // written file, so a guard on one of the two doors was never enough.
    EditSession::refuse_duplicate_exports(&spec.options)?;
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    let (page_id, slots, path, disclosures) = this.field_authoring_preflight(
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Choice,
        None,
        &spec.tooltip,
    )?;

    // SORT THE ARRAY, do not merely flag it. §12.7.4.4: a reader "shall
    // display the options in the order in which they occur in the Opt
    // array", so the flag alone changes nothing an operator can see.
    let mut options = spec.options.clone();
    if spec.sort {
        sort_choice_options(&mut options);
    }

    if spec.appearance.is_some() && matches!(path, FieldPath::Terminal { .. }) {
        return Err(EditError::FieldAppearanceOnMerge {
            name: spec.name.clone(),
        });
    }
    let style = this.creation_da(spec.appearance.as_ref())?;
    let (da, resources) = (style.da, style.resources);
    // THE SAME builder a fill and a text field use (R92).
    let appearance = annot_author::build_field_text_appearance(
        w,
        h,
        "",
        &da,
        crate::vartext::Quadding::Left,
        false,
        None,
        &resources,
        // `Pass 308.1`: the same chrome the `/MK` below is written from.
        spec.chrome.clone().with_border(spec.border),
    )?;

    let ap_id = ObjId::new(this.alloc_number()?, 0);
    let ap_span = this.stage_bytes(&appearance.content);
    let mut ap_dict = appearance.ap_dict;
    if style.bind {
        this.bind_dr_fonts(&mut ap_dict);
    }
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(appearance.content.len()).unwrap_or(i64::MAX)),
    );
    let ap_stream = Object::Stream(Stream {
        dict: ap_dict,
        data_span: ap_span,
    });

    let mut d = EditSession::widget_base_dict(
        &spec.name,
        spec.rect,
        page_id,
        &spec.tooltip,
        spec.border,
        spec.chrome.border_dash.as_ref(),
        spec.visibility,
    );
    d.insert(Name::from(b"DA"), Object::String(da.clone()));
    // §12.7.4.4: an element is `(Display)` when export and display
    // coincide, or `[(export) (display)]` when they differ. Writing the
    // short form where it applies keeps the file the shape a hand-written
    // one would be, rather than uniformly verbose.
    d.insert(Name::from(b"Opt"), choice_opt_array(&options));
    // NO `/V`: §12.7.4.4 defaults it to null (nothing selected).
    // `/MK` from the chrome the appearance above was painted with, and
    // omitted entirely when the operator stated no colour — the same
    // retirement of the phantom `/BC [0 0 0]` `add_text_field` makes.
    let mut mk = Dict::new();
    insert_mk_chrome(&mut mk, &spec.chrome);
    if !mk.is_empty() {
        d.insert(Name::from(b"MK"), Object::Dict(mk));
    }
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    d.insert(Name::from(b"AP"), Object::Dict(ap));

    let mut objects = vec![ObjectWrite {
        id: ap_id,
        before: None,
        after: Some(ap_stream),
    }];

    // THE MERGE BRANCH. The second widget carries the LOOK; `/Opt` and
    // `/Ff` stay on the field, because the option list and the combo/
    // list-box mode belong to the field, not to a view of it. A second
    // add with a DIFFERENT `--option` set therefore does not silently
    // rewrite the first one's options — it adds a place to show them.
    if let FieldPath::Terminal { id, shape, .. } = path {
        let (merge_writes, _widget) =
            this.merge_widget_into_field(id, shape, d, page_id, &slots)?;
        objects.extend(merge_writes);
        this.commit(Command {
            kind: CommandKind::AddFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        // A merge adds a WIDGET, never options — `/Opt` stays on the
        // field — so the empty-options disclosure reports the field's
        // existing state, not this call's argument list.
        let has_no_options = this
            .value(id)
            .and_then(Object::as_dict)
            .and_then(|fd| fd.get(b"Opt").map(|o| this.graph().resolve(o).clone()))
            .and_then(|o| o.as_array().map(<[Object]>::len))
            .is_none_or(|n| n == 0);
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures: FieldAuthorDisclosures {
                has_no_options,
                ..disclosures
            },
        });
    }

    let FieldPath::Vacant { deepest, remaining } = path else {
        return Err(FormAuthorError::NameIsGroupingNode {
            fqn: spec.name.clone(),
        }
        .into());
    };
    let field_id = ObjId::new(this.alloc_number()?, 0);
    let (parent_writes, parent, partial) =
        this.place_new_field_needing(deepest, &remaining, field_id, style.needs)?;

    d.insert(Name::from(b"FT"), Object::Name(Name::from(b"Ch")));
    d.insert(Name::from(b"Ff"), Object::Integer(spec.field_flags()));
    d.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(&partial)),
    );
    if let Some(p) = parent {
        d.insert(Name::from(b"Parent"), Object::Reference(p));
    }

    objects.push(ObjectWrite {
        id: field_id,
        before: None,
        after: Some(Object::Dict(d)),
    });
    objects.extend(parent_writes);
    objects.extend(this.annots_writes(page_id, field_id, &slots)?);

    this.commit(Command {
        kind: CommandKind::AddFormField,
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(FieldAuthorOutcome {
        field_id,
        merged: false,
        disclosures: FieldAuthorDisclosures {
            has_no_options: options.is_empty(),
            ..disclosures
        },
    })
}

fn set_choice_value(
    this: &mut EditSession,
    fqn: &str,
    selections: &[&str],
) -> Result<FillOutcome, EditError> {
    this.fill_guards()?;

    let form = forms::parse_acroform(&this.graph()).ok_or_else(|| EditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let targets: Vec<Field> = form
        .fields
        .iter()
        .filter(|f| f.fully_qualified_name == fqn)
        .cloned()
        .collect();
    let Some(primary) = targets.first() else {
        return Err(EditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    if primary.field_type != Some(FieldType::Choice) || primary.flags.read_only() {
        return Err(EditError::FieldNotFillable {
            name: fqn.to_owned(),
        });
    }
    let multi = primary.flags.has(forms::FieldFlags::MULTI_SELECT);
    let editable_combo =
        primary.flags.has(forms::FieldFlags::COMBO) && primary.flags.has(forms::FieldFlags::EDIT);
    let list_box = !primary.flags.has(forms::FieldFlags::COMBO);
    if selections.len() > 1 && !multi {
        return Err(EditError::ChoiceRequiresMultiSelect {
            name: fqn.to_owned(),
            count: selections.len(),
        });
    }

    // Resolve each selection to (export, display, matched-index?).
    let mut export_values: Vec<Vec<u8>> = Vec::new();
    let mut display_values: Vec<String> = Vec::new();
    let mut indices: Vec<i64> = Vec::new();
    for sel in selections {
        match match_option(&primary.options, sel) {
            Some((idx, opt)) => {
                export_values.push(opt.export.clone());
                display_values.push(String::from_utf8_lossy(&opt.display).into_owned());
                indices.push(i64::try_from(idx).unwrap_or(0));
            }
            None if editable_combo => {
                // Free-text combo value: export == display == the typed text.
                export_values.push(encode_text_string(sel));
                display_values.push((*sel).to_owned());
            }
            None => {
                let available: Vec<String> = primary
                    .options
                    .iter()
                    .map(|o| String::from_utf8_lossy(&o.display).into_owned())
                    .collect();
                return Err(EditError::ChoiceValueNotInOptions {
                    name: fqn.to_owned(),
                    value: (*sel).to_owned(),
                    available,
                });
            }
        }
    }

    // §12.7.4.4 Table 231: `/I` is "an array of integers, SORTED IN
    // ASCENDING ORDER". They are collected above in the order the caller
    // named the selections, which is the order a human types them and not
    // the order the spec asks for — `--value MX --value CA` against
    // `[CA MX AR]` produces `[1 0]`, which is a conforming reader's cue
    // that the array is not to be trusted. Sorted here rather than at the
    // point of collection so the index↔export correspondence stays intact
    // for the `/V` array, which is NOT sorted (its order is the caller's).
    //
    // Deduplicated as well: naming one option twice is not an error worth
    // refusing, but `[0 0]` is a malformed index array either way.
    indices.sort_unstable();
    indices.dedup();

    // `/TI` — the top index (Table 231): "the index in `Opt` of the first
    // visible option" for a SCROLLABLE LIST BOX. Derived so that the
    // first selected option is on screen when the form is opened.
    //
    // # Why this is set at all, given pdfcer's own renderer ignores it
    //
    // pdfcer's list-box appearance paints the SELECTED values only, not a
    // scrollable option list, so `/TI` changes nothing about what pdfcer
    // draws. It changes a great deal about Acrobat, which renders a list
    // box as a live control from `/Opt` regardless of `/AP` — fill the
    // fortieth option of a fifty-option list and, without `/TI`, the
    // operator opens the form to a window showing options one through six
    // and no visible selection at all.
    //
    // # The rule, stated so it is checkable
    //
    // Scroll only when the selection is below the fold, and put it at the
    // top of the window when scrolling: `0` while the first selection
    // fits in the first window, otherwise `min(first, count - visible)`.
    // The `min` is what guarantees the selection stays visible when it is
    // near the END of the list — scrolling to `first` there would run off
    // the bottom, and the clamp lands the window on the last full page
    // instead, which still contains `first`.
    //
    // # The two approximations, named rather than left implicit
    //
    // The window height comes from `widgets[0]`, because `/TI` is a FIELD
    // key while `/Rect` is a widget one: a list box shown in two places
    // at two sizes has one top index and there is no reading under which
    // that is not a compromise. And the font size is the resolved `/DA`
    // size, auto-sized against that same widget when the `/DA` says `0`.
    //
    // Neither is fuzzy in rule 4's sense — nothing is guessed, both are
    // derived — but the RESULT is reported in
    // [`FillOutcome::top_index`] anyway, because it is document state
    // pdfcer wrote that the operator did not ask for.
    // (Derived below, once the AcroForm-level `/DA` fallback exists.)

    // /V: single string, or an array under MultiSelect.
    let v_object = if multi {
        Object::Array(
            export_values
                .iter()
                .map(|b| Object::String(b.clone()))
                .collect(),
        )
    } else {
        Object::String(export_values.first().cloned().unwrap_or_default())
    };
    // The appearance shows the display value(s): joined by newline for a
    // (multiline) list box, a single line for a combo.
    let display_text = display_values.join("\n");

    let fonts = this.resolve_dr_fonts();
    let default_da = form
        .default_appearance
        .clone()
        .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

    // The `/TI` derivation, placed here because it needs the same
    // AcroForm-level `/DA` fallback the appearance generator uses — a
    // field with no `/DA` of its own must resolve to the form's, not to
    // "unreadable, so leave it unscrolled".
    let top_index = if list_box {
        this.derive_top_index(primary, &indices, &default_da)
    } else {
        // A combo box is not scrollable: it shows one line, collapsed.
        // Table 231 scopes `/TI` to list boxes, so this is an ABSENT key
        // rather than a zero one.
        None
    };

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut widgets_updated = 0usize;
    let mut applied_autosize = None;
    let mut applied_autosize_bound = None;
    let mut da_colour_unmodelled = false;
    let mut unencodable_chars = 0usize;

    for field in &targets {
        let before_len = objects.len();
        let merged_ap = this.regen_field_appearance(
            field,
            &display_text,
            &default_da,
            list_box,
            &fonts,
            &mut objects,
            &mut applied_autosize,
            &mut applied_autosize_bound,
            &mut da_colour_unmodelled,
            &mut unencodable_chars,
            // Not a rotation call: each widget's own `/MK /R` is read
            // inside the loop, so a rotated field stays rotated.
            &PendingWidgetEdit {
                list_selection: list_box.then(|| crate::field_display::ListSelection {
                    indices: indices.clone(),
                    top_index,
                }),
                ..PendingWidgetEdit::default()
            },
            &mut crate::field_display::DisplayCounts::default(),
        )?;
        widgets_updated += field.widgets.len().max(objects.len() - before_len);

        let Some(Object::Dict(field_dict)) = this.value(field.id) else {
            return Err(EditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        let before = this.core.state.get(&field.id).cloned();
        let mut updated = field_dict.clone();
        updated.insert(Name::from(b"V"), v_object.clone());
        // `/I` — the selected-index array (§12.7.4.4 Table 231). Written
        // ONLY for a multi-select field, and removed otherwise.
        //
        // # Why single-select loses an entry it used to get
        //
        // Table 231 opens `/I` with *"for choice fields that allow
        // multiple selection"* and closes it with a note that it "should
        // not be used for single-selection fields". A single-select
        // field's `/V` is one string and is unambiguous on its own, so
        // `/I` adds a second statement of the same fact — and Table 231
        // also says that when the two disagree, `/V` wins. A redundant
        // key whose only defined behaviour on conflict is to be ignored
        // is not a helpful key: it is a second thing for a later editor
        // to forget to update.
        //
        // The removal is unconditional rather than "remove if we wrote
        // it", so filling a single-select field that ALREADY carried a
        // stale `/I` from another producer clears it instead of leaving
        // an index array pointing at the previous selection.
        if multi && !indices.is_empty() {
            updated.insert(
                Name::from(b"I"),
                Object::Array(indices.iter().map(|i| Object::Integer(*i)).collect()),
            );
        } else {
            updated.remove(b"I");
        }
        // `/TI` — absent means 0 (Table 231's stated default), so a
        // top-of-list result writes no key rather than writing `0`.
        // Removing on the absent branch matters for the same reason `/I`
        // does: a previous fill may have scrolled this field down, and a
        // new selection at the top must not inherit that window.
        match top_index {
            Some(ti) => {
                updated.insert(Name::from(b"TI"), Object::Integer(ti));
            }
            None => {
                updated.remove(b"TI");
            }
        }
        if let Some(ap_id) = merged_ap {
            let mut ap = Dict::new();
            ap.insert(Name::from(b"N"), Object::Reference(ap_id));
            updated.insert(Name::from(b"AP"), Object::Dict(ap));
        }
        objects.push(ObjectWrite {
            id: field.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }

    let primary_id = primary.id;
    let exports = export_values
        .iter()
        .map(|v| decode_text_string(v).text)
        .collect();
    let (xfa, xfa_write) = this.plan_xfa_sync(fqn, XfaValue::Choice(exports));
    objects.extend(xfa_write);
    this.commit(Command {
        kind: CommandKind::SetChoiceValue,
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(FillOutcome {
        field_id: primary_id,
        widgets_updated,
        applied_autosize,
        applied_autosize_bound,
        da_colour_unmodelled,
        unencodable_chars,
        // Read from the form modelled at the top of this function, so it
        // reflects the session rather than the file on disk.
        xfa_may_disagree: form.xfa.is_present() && !matches!(xfa, XfaSync::Written(_)),
        xfa,
        top_index,
        password_value_withheld: false,
        exceeds_max_len: None,
    })
}
