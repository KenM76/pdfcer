//! Adding radio buttons and push buttons on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// Add one member to a **radio group** (§12.7.4.2.1), creating the group
    /// if this is its first member.
    ///
    /// # The group is the merge primitive, not a radio feature
    ///
    /// This function contains no code that knows what a radio group is beyond
    /// setting `/Ff` bit 16 and drawing a round widget. Grouping comes
    /// entirely from F1's [`forms_author::resolve_field_path`]: a second call
    /// with the same `name` resolves to
    /// [`FieldPath::Terminal`](forms_author::FieldPath::Terminal) and merges,
    /// promoting the field from Shape A to Shape B exactly as a repeated
    /// check box does. Decision 020 requires this specifically — a
    /// radio-specific grouping path would be a second mechanism for what
    /// §12.7.3.2 already says a shared name means.
    ///
    /// Mutual exclusion likewise needs nothing here:
    /// [`Self::set_button_state`] already sets each widget's `/AS` to the
    /// requested state if that widget offers it and `/Off` otherwise, which
    /// **is** radio behaviour. Authoring a real group is enough to make the
    /// existing, unmodified fill path behave correctly.
    ///
    /// # What this refuses, and why each refusal exists
    ///
    /// - **A different field type under the name** — F1's collision rule,
    ///   and buttons compare KIND, so a check box cannot join a radio group
    ///   (they disagree about whether widgets toggle independently).
    /// - **A duplicate export value** without `RadiosInUnison`
    ///   ([`EditError::RadioExportValueTaken`]) — members are identified by
    ///   that string alone.
    /// - **A group whose states are positional `/Opt`**
    ///   ([`EditError::RadioGroupUsesPositionalOpt`]) — decision 020 §8.3.
    ///   Unreachable on pdfcer-authored groups, which are always named.
    ///
    /// # Errors
    ///
    /// The three above, plus everything
    /// [`EditSession::field_authoring_preflight`] raises: an empty name, an
    /// undecided `/TU` (R105), a degenerate `/Rect`, a hybrid-XFA document,
    /// and the encryption, **strict** certification and `/Size` guards.
    /// `Off` as an export value is refused through
    /// [`EditError::CheckBoxOnStateInvalid`] — the same reserved-name rule,
    /// shared rather than duplicated. A `selected` member joining an existing
    /// group also returns whatever [`Self::set_button_state`] refuses (e.g.
    /// [`EditError::FieldNotFillable`] on a read-only group).
    ///
    /// Atomic: `Err` means the session is unchanged, and `Ok` is one undo
    /// entry even when joining a group also re-points its selection.
    pub fn add_radio_button(
        &mut self,
        spec: &NewRadioButton,
    ) -> Result<FieldAuthorOutcome, EditError> {
        add_radio_button(self.session, spec)
    }

    /// Create a **push button** on a page (§12.7.4.2.2), returning the new
    /// field's object id.
    ///
    /// Completes the `/FT /Btn` family: check box, radio button and now push
    /// button are the three kinds §12.7.4.2.1 distinguishes by `/Ff` bits
    /// 16 and 17, and this is the last of them pdfcer could not author.
    ///
    /// # What makes this structurally unlike the other two buttons
    ///
    /// [`NewPushButton`] documents the value-less-ness at length; the parts
    /// that show up as CODE here are:
    ///
    /// - **No `/V`, no `/DV`, no `/AS` is written** — not "written as `Off`",
    ///   absent. §12.7.4.2.2: a push button *"shall not use the `V` and `DV`
    ///   entries"*.
    /// - **`/AP` `/N` is a reference to a stream**, not a sub-dictionary of
    ///   state names. One appearance, because there are no states.
    /// - **The merge branch strips nothing.** A check-box merge removes `/V`
    ///   and `/AS` from the incoming widget because the value belongs to the
    ///   field; there is no value here, so a second widget carries only its
    ///   own look — its own `/Rect`, its own `/MK`, its own `/AP` — and that
    ///   is the whole of it.
    ///
    /// # A merged widget gets its OWN caption, and that is deliberate
    ///
    /// `/MK` is a widget key (Table 189), so a second `add_push_button` with
    /// the same name gives the second view its own `/CA` rather than sharing
    /// the first's. That is the honest reading of where the key lives, and it
    /// is also useful: one field, one action, two plates that can read
    /// *Submit* in the header and *Send* in the footer.
    ///
    /// It is worth stating because it differs from the on-state case, where a
    /// merged check box deliberately does NOT get its own state name — there,
    /// the widgets are views of one exported value and must agree; here they
    /// are views of one action and need not.
    ///
    /// # Errors
    ///
    /// A [`VarTextError`](crate::vartext::VarTextError) from the caption
    /// generator, plus every refusal from
    /// [`EditSession::field_authoring_preflight`] — an empty name, an undecided
    /// `/TU` (R105), a degenerate `/Rect`, a hybrid-XFA document, a name held
    /// by a different field type or by a grouping node, and the encryption,
    /// strict-certification and `/Size` guards.
    ///
    /// There is deliberately **no refusal specific to this type**. The one
    /// nonsensical state — a `Required` push button — is unrepresentable
    /// rather than rejected; see [`NewPushButton`].
    pub fn add_push_button(
        &mut self,
        spec: &NewPushButton,
    ) -> Result<FieldAuthorOutcome, EditError> {
        add_push_button(self.session, spec)
    }
}

fn add_radio_button(
    this: &mut EditSession,
    spec: &NewRadioButton,
) -> Result<FieldAuthorOutcome, EditError> {
    // §12.7.4.2.3 reserves `Off`; a member exporting it could never be
    // told apart from the group being empty.
    if spec.export_value.trim().is_empty() || spec.export_value == "Off" {
        return Err(EditError::CheckBoxOnStateInvalid {
            name: spec.export_value.clone(),
        });
    }
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    let (page_id, slots, path, mut disclosures) = this.field_authoring_preflight(
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Button,
        Some(forms::ButtonKind::Radio),
        &spec.tooltip,
    )?;
    // `Pass 308.1`: the same chrome the `/MK` below is written from.
    let chrome = spec.chrome.clone().with_border(spec.border);
    let (off, on) = annot_author::build_radio_button_appearances(w, h, spec.style, chrome.clone());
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

    // `/AP /N` keyed by state name — the member's export value and `Off`.
    // NAMES, not strings: the single most common way a hand-built button
    // comes out unrecognisable to a viewer.
    let mut n = Dict::new();
    n.insert(
        Name::from(spec.export_value.as_bytes()),
        Object::Reference(on_id),
    );
    n.insert(Name::from(b"Off"), Object::Reference(off_id));
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Dict(n));
    d.insert(Name::from(b"AP"), Object::Dict(ap));
    // `/MK` with the colours the ring and dot were drawn in (none when the
    // operator named none). Before the branch: `/V` is shared, look is per
    // widget.
    {
        let mut mk = Dict::new();
        insert_mk_chrome(&mut mk, &chrome);
        if spec.style != annot_author::CheckStyle::Circle {
            mk.insert(
                Name::from(b"CA"),
                Object::String(vec![spec.style.mk_caption_char()]),
            );
        }
        if !mk.is_empty() {
            d.insert(Name::from(b"MK"), Object::Dict(mk));
        }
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

    // ---- THE MERGE BRANCH: joining an existing group ----
    if let FieldPath::Terminal { id, shape, .. } = path {
        let existing = this.radio_group_state(id, &spec.name)?;

        // Decision 020 §8.3: a positional-`/Opt` group cannot be extended,
        // because pdfcer does not write `/Opt` and cannot compute what
        // index a new member would occupy.
        if existing.positional_opt {
            return Err(EditError::RadioGroupUsesPositionalOpt {
                fqn: spec.name.clone(),
            });
        }
        // Members are told apart by export value alone, unless the group
        // was deliberately created to select in unison.
        if !existing.in_unison
            && existing
                .on_states
                .iter()
                .any(|s| s == spec.export_value.as_bytes())
        {
            return Err(EditError::RadioExportValueTaken {
                fqn: spec.name.clone(),
                state: spec.export_value.clone(),
            });
        }
        // The group's flags stand; a disagreement is reported, not applied
        // — see `FieldAuthorDisclosures::group_flags_ignored`.
        if spec.no_toggle_to_off != existing.no_toggle_to_off
            || spec.radios_in_unison != existing.in_unison
        {
            disclosures.group_flags_ignored = true;
        }

        let mut widget = d;
        // `/V` belongs to the FIELD, which already has one. `/AS` is this
        // widget's own, and it is `Off` unless this call is choosing this
        // member — a merge must not silently re-point a selection the
        // earlier calls made.
        let this_as: &[u8] = if spec.selected {
            spec.export_value.as_bytes()
        } else {
            b"Off"
        };
        widget.insert(Name::from(b"AS"), Object::Name(Name::from(this_as)));

        let (merge_writes, _new_widget) =
            this.merge_widget_into_field(id, shape, widget, page_id, &slots)?;
        objects.extend(merge_writes);

        // Choosing this member on the way in re-points the group's `/V`
        // and must clear every SIBLING's `/AS`, or two widgets paint as
        // selected at once. That is `set_button_state`'s job and it is
        // reached below, after the merge is committed, so it sees the
        // group the merge actually produced rather than a prediction of
        // it (R92: one path decides what "selected" looks like).
        //
        // The pair is ONE command, atomically: a refused selection rolls
        // the merge back, and a successful one folds into it.
        let before = this.checkpoint();
        this.commit(Command {
            kind: CommandKind::AddFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        if spec.selected {
            if let Err(e) = this
                .forms_mut()
                .set_button_state(&spec.name, &spec.export_value)
            {
                this.abandon(before);
                return Err(e);
            }
            this.coalesce_last(2, CommandKind::AddFormField);
        }
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures,
        });
    }

    // ---- CREATING THE GROUP: this is its first member ----
    let FieldPath::Vacant { deepest, remaining } = path else {
        return Err(FormAuthorError::NameIsGroupingNode {
            fqn: spec.name.clone(),
        }
        .into());
    };
    let field_id = ObjId::new(this.alloc_number()?, 0);
    let (parent_writes, parent, partial) = this.place_new_field(deepest, &remaining, field_id)?;

    let state = if spec.selected {
        Name::from(spec.export_value.as_bytes())
    } else {
        Name::from(b"Off")
    };
    d.insert(Name::from(b"V"), Object::Name(state.clone()));
    d.insert(Name::from(b"AS"), Object::Name(state));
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

fn add_push_button(
    this: &mut EditSession,
    spec: &NewPushButton,
) -> Result<FieldAuthorOutcome, EditError> {
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    let (page_id, slots, path, disclosures) = this.field_authoring_preflight(
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Button,
        Some(forms::ButtonKind::Push),
        &spec.tooltip,
    )?;
    // Every disclosure this type owes, folded in once so the create and
    // merge branches cannot drift apart on them. `push_button_inert` is
    // unconditional by design — see the field's own documentation.
    let disclosures = FieldAuthorDisclosures {
        push_button_inert: true,
        push_button_no_caption: spec.caption.is_empty(),
        ..disclosures
    };

    // Auto-size (`0 Tf`), so the caption fits whatever plate the operator
    // drew rather than the operator having to size the plate around a
    // fixed caption. The chosen size is reported by the builder and is a
    // disclosed default (VT1), never a silent computed value.
    let da = crate::vartext::default_appearance_string(
        b"Helv",
        0.0,
        crate::vartext::TextColor::Gray(0.0),
    );
    let resources = [crate::vartext::FontResource {
        name: b"Helv".to_vec(),
        font: crate::fontdata::Std14::Helvetica,
        widths: None,
        ascent: None,
        descent: None,
        codes: None,
        cid: None,
    }];
    let appearance = annot_author::build_push_button_appearance(
        w,
        h,
        &spec.caption,
        &da,
        &resources,
        // `Pass 308.1`: the SAME value the `/MK` written below carries —
        // no longer the builder's fallback happening to equal it. The
        // agreement is now by construction rather than by coincidence,
        // which is the whole of what `Pass 308.0` found wrong here.
        spec.chrome.clone().with_border(spec.border),
    )?;

    let ap_id = ObjId::new(this.alloc_number()?, 0);
    let ap_span = this.stage_bytes(&appearance.content);
    let mut ap_dict = appearance.ap_dict;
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
    d.insert(Name::from(b"DA"), Object::String(da));
    // `/MK` (Table 189): the caption plus the border and background
    // colours. R43 means pdfcer paints none of these — the plate inside
    // the `/AP` is what it renders — but they are written for viewers
    // that DO synthesise a dynamic appearance, so the button looks the
    // same there as it does here rather than losing its plate.
    //
    // `/CA` is written even when empty. An empty `/MK` `/CA` is a
    // present-and-blank caption; omitting the key would make the widget
    // say nothing about its caption at all, and a later editor would
    // have no way to tell "no label wanted" from "never considered".
    let mut mk = Dict::new();
    mk.insert(
        Name::from(b"CA"),
        Object::String(encode_text_string(&spec.caption)),
    );
    // ONE component, not three, and the change is deliberate
    // (`Pass 308.0`). These two arrays used to be written as DeviceRGB
    // triples while the artwork below painted DeviceGray -- `0.85 g` and
    // `0.85 0.85 0.85 rg` are the same colour to look at and are NOT the
    // same operator, and that went unnoticed for as long as nothing read
    // one to produce the other.
    //
    // Now the builder paints from `/MK`, so the mismatch is load-bearing:
    // the ownership test asks "would pdfcer draw exactly these bytes?",
    // and a dictionary naming a space the artwork does not use answers no
    // -- for a button pdfcer drew itself.
    //
    // ⚠ A push button created by an EARLIER build still carries the
    // triples, so its artwork is now read as foreign and `edit_widget`
    // reports `AppearanceOutcome::RecordedNotPainted` rather than
    // redrawing it. That is a disclosure, not damage, and it is the
    // honest answer: pdfcer cannot tell that stream apart from one
    // another producer wrote. Re-setting either colour rebuilds it.
    //
    // `Pass 308.1` moved the two literals into `spec.chrome`, whose
    // default is `push_button_creation_chrome` — the same constants, now
    // reached through the one value the builder was also handed, so an
    // operator's `--background` lands in both places or in neither.
    insert_mk_chrome(&mut mk, &spec.chrome);
    d.insert(Name::from(b"MK"), Object::Dict(mk));
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    d.insert(Name::from(b"AP"), Object::Dict(ap));

    let mut objects = vec![ObjectWrite {
        id: ap_id,
        before: None,
        after: Some(ap_stream),
    }];

    // THE MERGE BRANCH. Nothing is stripped from the incoming widget —
    // see the doc comment. `/Ff` stays on the field, so a second add's
    // `--read-only` does not silently re-flag the existing button; that
    // is the same rule the radio group's flags follow.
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
