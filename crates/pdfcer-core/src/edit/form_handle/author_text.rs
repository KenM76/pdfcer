//! Adding text fields and check boxes on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// **Author a new text form field** onto a page — the field dictionary,
    /// its widget annotation, its baked `/AP`, the page's `/Annots` entry and
    /// the `/AcroForm` `/Fields` registration, as ONE undoable command.
    ///
    /// Returns the created field/widget object id.
    ///
    /// # A field is three things, and all three must land together
    ///
    /// §12.7.2 requires the field in `/AcroForm` `/Fields`; §12.5.6.19
    /// requires a widget annotation in the page's `/Annots` for it to appear
    /// on a page at all. A field registered but not annotated is invisible; a
    /// widget annotated but not registered is not a form field. Both halves
    /// plus the appearance go in one `Command`, so an undo cannot leave the
    /// document in either broken state.
    ///
    /// # MERGED field+widget (§12.5.6.19), not two objects
    ///
    /// *"when a field has only a single associated widget annotation, the
    /// contents of the field dictionary and the annotation dictionary may be
    /// merged into a single dictionary."* A field created here has exactly
    /// one widget, so the merged form is the correct and simpler shape — and
    /// it is the shape `forms.rs` already calls Shape A and reports as
    /// `Widget::merged`.
    ///
    /// # It authors an `/AP`, and does NOT set `/NeedAppearances`
    ///
    /// This is forced by pdfcer's own standing rules rather than chosen.
    /// **R43**: a widget with `/MK` but no `/AP` is the canonical
    /// named-not-painted case, and pdfcer does not build the dynamic
    /// appearance at display time. **R51**: `/NeedAppearances` is *reported,
    /// not auto-generated*. So a field created without an `/AP` would be
    /// invisible in pdfcer's own renderer — and setting `/NeedAppearances`
    /// would be asking every other viewer to do work pdfcer has told itself
    /// not to do.
    ///
    /// The appearance is built by [`crate::vartext::build_variable_text`] —
    /// the SAME path a fill uses (R92's one-regenerator discipline), so a
    /// created field and a filled one cannot disagree about how a value is
    /// drawn.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldNameEmpty`] for a nameless field;
    /// [`EditError::FieldRectDegenerate`] for a zero-area rectangle;
    /// [`EditError::FieldAuthoringRefusedXfa`] on a hybrid XFA document
    /// (decision 020 — see that variant for why a one-sided add is worse
    /// than none); [`crate::forms_author::FormAuthorError::FieldTypeCollision`] when the name is
    /// already used by a field of a different type; plus the encryption,
    /// **strict** certification and `/Size`-suppression guards.
    ///
    /// # Why the STRICT certification gate, not the fill gate
    ///
    /// [`EditSession::fill_refusal`] uses the `/P`-aware gate, which permits filling
    /// a certified document at `/P >= 2` — because filling is what such a
    /// document is often certified TO allow. Creating a field is a
    /// **structural** change to the form itself, which is precisely what a
    /// certification signature exists to freeze. So this takes
    /// `check_certification`, the same gate `add_markup` and `flatten_fields`
    /// take.
    pub fn add_text_field(&mut self, spec: &NewTextField) -> Result<FieldAuthorOutcome, EditError> {
        add_text_field(self.session, spec)
    }

    /// Create a **check box** on a page (§12.7.4.2), returning the new
    /// field's object id.
    ///
    /// The box is a merged field+widget dictionary (§12.5.6.19) with
    /// `/FT /Btn` and neither `Radio` nor `Pushbutton` set — which is what
    /// makes a `/Btn` field a check box (§12.7.4.2.1). Both appearance
    /// states are written at creation, so the box is immediately usable by
    /// [`EditSession::set_button_state`] and immediately correct in a viewer;
    /// there is no `/NeedAppearances` fallback involved (R51).
    ///
    /// # Everything here is one undoable command
    ///
    /// The two appearance streams, the field dictionary, the page's
    /// `/Annots`, and the `/AcroForm` `/Fields` registration all go into a
    /// single [`Command`]. A half-created field — registered in the form but
    /// absent from the page, or on the page and unregistered — is a document
    /// that no undo can repair, so the operation is atomic by construction.
    ///
    /// # Errors
    ///
    /// [`EditError::CheckBoxOnStateInvalid`] when the on state is empty or
    /// `Off`, plus every refusal from
    /// [`EditSession::field_authoring_preflight`].
    pub fn add_check_box(&mut self, spec: &NewCheckBox) -> Result<FieldAuthorOutcome, EditError> {
        add_check_box(self.session, spec)
    }
}

fn add_text_field(
    this: &mut EditSession,
    spec: &NewTextField,
) -> Result<FieldAuthorOutcome, EditError> {
    // Checked BEFORE the preflight, so a refusal costs nothing and
    // nothing partial is staged.
    // (The later `place_new_field_deferred` refusal has already staged an
    // unreferenced appearance, which never reaches `state` or the file.)
    if let Some(reason) = spec.comb_conflict() {
        return Err(EditError::CombPreconditionUnmet {
            name: spec.name.clone(),
            reason,
        });
    }
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    let (page_id, slots, path, disclosures) = this.field_authoring_preflight(
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Text,
        None,
        &spec.tooltip,
    )?;

    // `None` is Acrobat's floor: Helvetica, size 0 (auto), black.
    if spec.appearance.is_some() && matches!(path, FieldPath::Terminal { .. }) {
        return Err(EditError::FieldAppearanceOnMerge {
            name: spec.name.clone(),
        });
    }
    let style = this.creation_da(spec.appearance.as_ref())?;
    let (da, resources) = (style.da, style.resources);
    // THE SAME builder a fill uses (R92: one regenerator, never two).
    // A created field and a filled one therefore cannot disagree about
    // how a value is drawn — which they could if this hand-assembled its
    // own appearance dict.
    // A password field shows asterisks and keeps no `/V`, exactly as a
    // fill does (`fill_text_field`, §12.7.4.3 Table 228 bit 14).
    let masked = "*".repeat(spec.value.chars().count());
    let shown = if spec.password { &masked } else { &spec.value };
    let appearance = annot_author::build_field_text_appearance(
        w,
        h,
        shown,
        &da,
        crate::vartext::Quadding::Left,
        spec.multiline,
        spec.max_len
            .filter(|_| spec.comb)
            .and_then(|n| usize::try_from(n).ok()),
        &resources,
        // `Pass 308.1`: the SAME chrome the `/MK` dictionary below is
        // written from, so the two cannot disagree. Defaults to stating
        // neither colour, which keeps a created text field's appearance
        // byte-identical — see `creation_chrome`.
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

    // THE MERGE BRANCH. An existing same-type terminal gets ANOTHER
    // WIDGET, not another field: §12.7.3.2 makes two widgets sharing a
    // name two views of ONE field, sharing one `/V`. This is how a
    // reference number repeats in a header and how a check box appears on
    // every page — and it is a capability, not a tolerated degeneracy.
    if let FieldPath::Terminal { id, shape, .. } = path {
        let mut w = EditSession::widget_base_dict(
            &spec.name,
            spec.rect,
            page_id,
            &spec.tooltip,
            spec.border,
            spec.chrome.border_dash.as_ref(),
            spec.visibility,
        );
        // The widget carries the LOOK; the field keeps the name and the
        // value. `widget_base_dict` writes a `/T` because a merged
        // (Shape A) field needs one — a widget kid must not have one
        // (R101), and `merge_widget_into_field` strips it.
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        w.insert(Name::from(b"AP"), Object::Dict(ap));
        let mut mk = Dict::new();
        insert_mk_chrome(&mut mk, &spec.chrome);
        if !mk.is_empty() {
            w.insert(Name::from(b"MK"), Object::Dict(mk));
        }
        w.insert(
            Name::from(b"BS"),
            Object::Dict(border_dict(spec.border, spec.chrome.border_dash.as_ref())),
        );
        w.insert(Name::from(b"F"), Object::Integer(spec.visibility.flags()));

        let mut objects = vec![ObjectWrite {
            id: ap_id,
            before: None,
            after: Some(ap_stream),
        }];
        let (merge_writes, _widget_id) =
            this.merge_widget_into_field(id, shape, w, page_id, &slots)?;
        objects.extend(merge_writes);
        this.commit(Command {
            kind: CommandKind::AddFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures,
        });
    }

    // THE CREATE BRANCH. Any intermediate grouping nodes a dotted path
    // needs are created first, so the terminal can hang from the right
    // parent and carry only its OWN partial name.
    let FieldPath::Vacant { deepest, remaining } = path else {
        // Unreachable: the preflight refuses `Grouping` and a mismatched
        // `Terminal`, and the matching `Terminal` returned above. Stated
        // as a refusal rather than a panic — this crate is panic-free.
        return Err(FormAuthorError::NameIsGroupingNode {
            fqn: spec.name.clone(),
        }
        .into());
    };
    let field_id = ObjId::new(this.alloc_number()?, 0);
    let (parent_writes, parent, partial) =
        this.place_new_field_needing(deepest, &remaining, field_id, style.needs)?;

    // The MERGED field + widget dictionary (§12.5.6.19).
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    d.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Widget")));
    d.insert(Name::from(b"FT"), Object::Name(Name::from(b"Tx")));
    // The terminal's OWN partial name — the last path segment, never
    // the dotted string. §12.7.3.2 composes the FQN from the ancestors'
    // `/T`s, so writing `Personal.Address.Zip` as a `/T` under `Address`
    // would yield the FQN `Personal.Address.Personal.Address.Zip`.
    d.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(&partial)),
    );
    if let Some(p) = parent {
        d.insert(Name::from(b"Parent"), Object::Reference(p));
    }
    d.insert(
        Name::from(b"Rect"),
        Object::Array(vec![
            Object::Real(spec.rect.llx),
            Object::Real(spec.rect.lly),
            Object::Real(spec.rect.urx),
            Object::Real(spec.rect.ury),
        ]),
    );
    d.insert(Name::from(b"P"), Object::Reference(page_id));
    d.insert(Name::from(b"DA"), Object::String(da.clone()));
    d.insert(Name::from(b"Ff"), Object::Integer(spec.field_flags()));
    // §12.5.3 Table 165 bit 3 (Print). Without it the field is on screen
    // and absent from paper, which is not what an operator placing a form
    // field means — and is a difference they would not see until printing.
    d.insert(Name::from(b"F"), Object::Integer(4));
    if !spec.password {
        d.insert(
            Name::from(b"V"),
            Object::String(encode_text_string(&spec.value)),
        );
    }
    if let Some(max) = spec.max_len {
        d.insert(Name::from(b"MaxLen"), Object::Integer(max));
    }
    // See `widget_base_dict`: declined writes nothing, and is disclosed.
    if let Some(tu) = spec.tooltip.text() {
        d.insert(Name::from(b"TU"), Object::String(encode_text_string(tu)));
    }
    // `/MK` from the chrome the appearance above was PAINTED with — one
    // value, both consumers, so the dictionary cannot claim a colour the
    // stream does not use. An operator who states neither gets no `/MK`
    // at all rather than the phantom `/BC [0 0 0]` this used to write;
    // `creation_chrome` carries that reasoning in full.
    let mut mk = Dict::new();
    insert_mk_chrome(&mut mk, &spec.chrome);
    if !mk.is_empty() {
        d.insert(Name::from(b"MK"), Object::Dict(mk));
    }
    // `/BS` — §12.5.4 Table 166. Written unconditionally, including for
    // the default: an explicit solid one-point border and an absent
    // `/BS` render identically, but only the explicit one survives an
    // operator later reading the file to see what was chosen.
    d.insert(
        Name::from(b"BS"),
        Object::Dict(border_dict(spec.border, spec.chrome.border_dash.as_ref())),
    );
    // Overwrites `widget_base_dict`'s Print default.
    d.insert(Name::from(b"F"), Object::Integer(spec.visibility.flags()));
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    d.insert(Name::from(b"AP"), Object::Dict(ap));

    let mut objects = vec![
        ObjectWrite {
            id: ap_id,
            before: None,
            after: Some(ap_stream),
        },
        ObjectWrite {
            id: field_id,
            before: None,
            after: Some(Object::Dict(d)),
        },
    ];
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
        disclosures,
    })
}

fn add_check_box(
    this: &mut EditSession,
    spec: &NewCheckBox,
) -> Result<FieldAuthorOutcome, EditError> {
    // §12.7.4.2.3: `Off` names the off state, so it cannot also name the
    // on state — a box whose states share a name cannot express "ticked".
    if spec.on_state.trim().is_empty() || spec.on_state == "Off" {
        return Err(EditError::CheckBoxOnStateInvalid {
            name: spec.on_state.clone(),
        });
    }
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    // A check box is `/Btn` with neither `Radio` nor `Pushbutton`
    // (§12.7.4.2.1), and the KIND is part of merge compatibility: a radio
    // group is also `/FT /Btn`, and merging a check box into one would
    // give a single field widgets that disagree about whether they toggle
    // independently or exclusively.
    let (page_id, slots, path, disclosures) = this.field_authoring_preflight(
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Button,
        Some(forms::ButtonKind::Check),
        &spec.tooltip,
    )?;

    // VECTOR artwork, not a ZapfDingbats glyph — see
    // `build_check_box_appearances` for why the shared text generator
    // cannot draw a check mark.
    // The same chrome `/MK` below is written from; see `creation_chrome`.
    let chrome = spec.chrome.clone().with_border(spec.border);
    let (off, on) = annot_author::build_check_box_appearances(w, h, spec.style, chrome.clone());
    let off_id = ObjId::new(this.alloc_number()?, 0);
    let on_id = ObjId::new(this.alloc_number()?, 0);

    let mut stream_of = |state: annot_author::CheckBoxStateAppearance| {
        let span = this.stage_bytes(&state.content);
        let mut dict = state.ap_dict;
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(state.content.len()).unwrap_or(i64::MAX)),
        );
        Object::Stream(Stream {
            dict,
            data_span: span,
        })
    };
    let off_stream = stream_of(off);
    let on_stream = stream_of(on);

    let mut d = EditSession::widget_base_dict(
        &spec.name,
        spec.rect,
        page_id,
        &spec.tooltip,
        spec.border,
        spec.chrome.border_dash.as_ref(),
        spec.visibility,
    );

    // `/V` and `/AS` are NAMES here, not strings — the single most
    // common way a hand-written check box comes out unrecognisable.
    let state = if spec.checked {
        Name::from(spec.on_state.as_bytes())
    } else {
        Name::from(b"Off")
    };
    d.insert(Name::from(b"V"), Object::Name(state.clone()));
    // `/AS` (§12.5.5) is what actually selects the painted stream. It is
    // written even though it equals `/V`, because they are answering
    // different questions — `/V` is the field's value, `/AS` is the
    // annotation's current appearance — and a viewer paints from `/AS`.
    d.insert(Name::from(b"AS"), Object::Name(state));

    // `/AP` `/N` is a SUB-DICTIONARY keyed by state name, not a stream.
    let mut n = Dict::new();
    n.insert(
        Name::from(spec.on_state.as_bytes()),
        Object::Reference(on_id),
    );
    n.insert(Name::from(b"Off"), Object::Reference(off_id));
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Dict(n));
    d.insert(Name::from(b"AP"), Object::Dict(ap));

    // `/MK` `/CA` — record WHICH glyph the operator picked, as the single
    // ZapfDingbats character Acrobat stores (Table 189/192). pdfcer's own
    // artwork does not need it: the shape is already drawn as paths in
    // the `/AP` above, which is what makes it render without resolving a
    // font (see `CheckStyle`).
    //
    // It is written for INTEROPERABILITY and for pdfcer's own resize.
    // Without it the operator's choice would be invisible to every other
    // editor's style picker, and `build_button_states` — which recovers
    // the style from exactly this key — would redraw a tick the first
    // time the field was resized.
    //
    // PRESERVE-AND-PATCH, because `/MK` carries more than one thing —
    // the glyph choice here and the chrome colours beside it.
    {
        let mut mk = this.deref_dict(d.get(b"MK")).unwrap_or_default();
        mk.insert(
            Name::from(b"CA"),
            Object::String(vec![spec.style.mk_caption_char()]),
        );
        // The artwork's colours; no key when the operator named none.
        insert_mk_chrome(&mut mk, &chrome);
        d.insert(Name::from(b"MK"), Object::Dict(mk));
    }

    let mut objects = vec![
        ObjectWrite {
            id: off_id,
            before: None,
            after: Some(off_stream),
        },
        ObjectWrite {
            id: on_id,
            before: None,
            after: Some(on_stream),
        },
    ];

    // THE MERGE BRANCH — the same box on a second page, sharing one
    // `/V`, which is what makes ticking it tick both.
    //
    // `/V` and `/AS` are removed from the incoming widget dict: the VALUE
    // belongs to the field (it is shared), and the merged field already
    // has one. `/AS` is re-derived per widget by `set_button_state`, and
    // seeding it here from this call's `--checked` would let a second add
    // silently change the state the first one set.
    if let FieldPath::Terminal { id, shape, .. } = path {
        let mut w = d;
        w.remove(b"V");
        w.remove(b"AS");
        let existing_state = this
            .value(id)
            .and_then(Object::as_dict)
            .and_then(|fd| fd.get(b"V"))
            .and_then(Object::as_name)
            .map_or_else(|| Name::from(b"Off"), |n| Name::from(n.as_bytes()));
        w.insert(Name::from(b"AS"), Object::Name(existing_state));
        let (merge_writes, _widget) =
            this.merge_widget_into_field(id, shape, w, page_id, &slots)?;
        objects.extend(merge_writes);
        this.commit(Command {
            kind: CommandKind::AddFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures,
        });
    }

    let FieldPath::Vacant { deepest, remaining } = path else {
        return Err(FormAuthorError::NameIsGroupingNode {
            fqn: spec.name.clone(),
        }
        .into());
    };
    let field_id = ObjId::new(this.alloc_number()?, 0);
    let (parent_writes, parent, partial) = this.place_new_field(deepest, &remaining, field_id)?;

    d.insert(Name::from(b"FT"), Object::Name(Name::from(b"Btn")));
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
        disclosures,
    })
}
