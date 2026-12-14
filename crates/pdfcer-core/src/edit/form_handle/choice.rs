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
        Ok(fv::set_choice_value(self.session, fqn, selections)?)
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
