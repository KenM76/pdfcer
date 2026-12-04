//! Button actions and field format, validation and calculation scripts on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// Set or clear a field's **format** script — `/AA` `/F`, plus the paired
    /// `AF*_Keystroke` filter in `/AA` `/K` (`Pass 308.6`, request `G024`).
    ///
    /// `None` clears both. The helper is one of
    /// [`FormatHelper`](crate::form_script::FormatHelper)'s six variants —
    /// **there is no `&str`-taking route into `/AA`**, and that is the
    /// property rather than a limitation: an operator cannot ask pdfcer for a
    /// script pdfcer cannot also read back and describe.
    ///
    /// # The pair is written here, not left to the caller
    ///
    /// Acrobat's Format tab emits two scripts — the display formatter into
    /// `/F` and an input filter of the same family into `/K`, carrying the
    /// same arguments. A file with one and not the other is not one Acrobat
    /// authored, and the next person to open its Format dialog sees a format
    /// with no input filter. That is a property of what a conforming producer
    /// owes, not a choice a shell should have to know about, so it lives here.
    /// [`FieldScriptChange::keystroke_paired`] says it happened.
    ///
    /// # A format NEVER touches `/V`
    ///
    /// `AFNumber_Format` makes `1234.56` read as `$1,234.56`; the stored value
    /// is still `1234.56`. [`form_script::format`](crate::form_script::format)
    /// is display-only by design and this verb is a new chance to break that,
    /// so it writes `/AA` and nothing else. A shell showing a formatted value
    /// owes the operator the stored one beside it whenever they differ — the
    /// *"inference the operator cannot see"* half of rule 4.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldScriptWrongFieldType`] for any kind but a text field
    /// or a **combo** choice field; plus the encryption and certification
    /// guards.
    pub fn set_field_format(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::FormatHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.set_field_script(
            fqn,
            crate::form_script::Trigger::Format,
            helper.map(crate::form_script::ScriptClass::Format),
        )
    }

    /// Set or clear a field's **validate** script — `/AA` `/V` (`Pass 308.6`).
    ///
    /// The only authorable validation is
    /// [`AdvisoryHelper::RangeValidate`](crate::form_script::AdvisoryHelper::RangeValidate).
    ///
    /// # pdfcer writes a constraint it will not ENFORCE, deliberately
    ///
    /// Decision 009 §6 classifies validation as advisory: pdfcer's fills are
    /// operator-reviewed, so a range is **disclosed**, never used to reject
    /// input. Writing one is therefore authoring a constraint for *other*
    /// readers — which is exactly what an operator building a form for
    /// distribution is asking for, and is not a promise pdfcer itself starts
    /// keeping.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldScriptNotEmittable`] for
    /// [`AdvisoryHelper::Keystroke`](crate::form_script::AdvisoryHelper::Keystroke):
    /// the classifier keeps such a helper's name and discards its arguments,
    /// so re-emitting it would drop the filter while reporting success. Set the
    /// format instead, which writes the matching filter as a pair. Plus
    /// [`EditError::FieldScriptWrongFieldType`] and the usual guards.
    pub fn set_field_validation(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::AdvisoryHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.set_field_script(
            fqn,
            crate::form_script::Trigger::Validate,
            helper.map(crate::form_script::ScriptClass::Advisory),
        )
    }

    /// Set or clear a field's **calculate** script — `/AA` `/C`, **and its
    /// entry in the AcroForm `/CO` calculation order** (`Pass 308.6`).
    ///
    /// # `/CO` is part of this verb, not a later one
    ///
    /// A calculate action absent from `/CO` is a calculation Acrobat will not
    /// run, or will run in the wrong order. Writing `/AA` `/C` alone would
    /// produce a field that looks calculated in every inspector and computes
    /// nothing — the same shape of defect `Pass 308.4` and `Pass 308.5` closed
    /// on `/Q` and `/MK` `/R`, and not one to ship a third time on purpose.
    /// Set appends and clear prunes; [`CalcOrderChange`] reports both, plus
    /// whether the array was created or removed.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldScriptOperandUnusable`] when an operand names no
    /// field, or names a grouping node — refused at author time because a
    /// calculation that names something else contributes zero, and a total
    /// missing an operand is wrong rather than approximate. Plus
    /// [`EditError::FieldScriptWrongFieldType`] and the usual guards.
    pub fn set_field_calculation(
        &mut self,
        fqn: &str,
        helper: Option<crate::form_script::CalcHelper>,
    ) -> Result<FieldScriptChange, EditError> {
        if crate::encryption_gate::forbids(
            &self.session.core.base,
            &[PermissionBit::ModifyContents],
        ) {
            return Err(EditError::DocumentEncrypted);
        }
        self.session.set_field_script(
            fqn,
            crate::form_script::Trigger::Calculate,
            helper.map(crate::form_script::ScriptClass::Calculate),
        )
    }

    /// **Give a push button an action, or take one away** — as one undoable
    /// command (`Pass 182.0`; the non-JavaScript action set, `Pass 183.0`).
    ///
    /// # This moves a deliberate boundary, on two operator rulings
    ///
    /// `add_push_button` has always authored a button that does nothing, and
    /// `push_button_inert` says so on every creation. That was decision 009
    /// posture A: `/A` reaches launch actions, network submits, embedded-file
    /// opens and JavaScript, and pdfcer authored **none** of them.
    ///
    /// - 2026-08-30: *"a reset button should actually reset."* →
    ///   [`ButtonAction::ResetForm`].
    /// - 2026-08-30, later the same day: *"make the submit and other options
    ///   that don't need javascript available for buttons with the safeguards
    ///   like we had planned."* → [`ButtonAction::SubmitForm`],
    ///   [`ButtonAction::GoToPage`], [`ButtonAction::Named`],
    ///   [`ButtonAction::Uri`].
    ///
    /// **"The safeguards like we had planned"** is a reference to a written
    /// plan, not a general instruction, and it resolves to specific things:
    /// the destination is disclosed in full, the payload is disclosed at all
    /// (which Acrobat never does), and every non-conforming or undecidable
    /// input is **refused by name** rather than written. All three are below.
    ///
    /// # Nothing here goes anywhere
    ///
    /// This writes a declaration into a file. `pdfcer-core` has no network
    /// code, cannot acquire any, and fires no trigger — authoring a submit and
    /// honouring one are different features, in different crates, under
    /// different rules. The whole safeguard available at *authoring* time is
    /// telling the truth about what was written, which is
    /// [`ButtonActionChange::submit`].
    ///
    /// # On an EXISTING button, deliberately
    ///
    /// `crate::annot_author::NewPushButton` is untouched: creation still
    /// authors an inert button. Giving a button behaviour is a separate,
    /// named, undoable act a shell has to go out of its way to call. A button
    /// that gained an action as a side effect of being drawn is precisely what
    /// posture A protects against, and this is not that.
    ///
    /// # `None` removes an action, including one pdfcer would not write
    ///
    /// The half a form editor needs when it opens somebody else's document
    /// and wants the button inert. [`ButtonActionChange::replaced`] names what
    /// was there — including a script — because a shell overwriting another
    /// tool's form should know it destroyed one, even though pdfcer will not
    /// write one back.
    ///
    /// # Errors
    ///
    /// Every check runs **before anything is written**, the same discipline
    /// [`Self::reset_form`] uses, so a refusal never leaves a half-authored
    /// button behind.
    ///
    /// - [`EditError::FieldNotFound`] — no such field, or a named reset or
    ///   submit target that does not exist. A button pointing at a missing
    ///   field does less than it says, and the operator finds out by clicking
    ///   it somewhere else.
    /// - [`EditError::ButtonActionWrongFieldType`] — the field is not a push
    ///   button.
    /// - [`EditError::ButtonActionDestination`] — a submit or URI destination
    ///   pdfcer cannot state unambiguously (relative, non-ASCII, empty).
    /// - [`EditError::ButtonActionSubmitFlags`] — a Table 237 gate the type
    ///   system could not close.
    /// - [`EditError::ButtonActionHideNoTargets`] /
    ///   [`EditError::ButtonActionHideTargetNotTerminal`] — a hide action with
    ///   no target, or one naming a grouping node whose meaning Table 210
    ///   leaves undefined.
    /// - [`EditError::PageOutOfRange`] — a `GoToPage` index past the end.
    /// - The encryption and certification guards.
    pub fn set_button_action(
        &mut self,
        fqn: &str,
        action: Option<ButtonAction>,
    ) -> Result<ButtonActionChange, EditError> {
        set_button_action(self.session, fqn, action)
    }
}

fn set_button_action(
    this: &mut EditSession,
    fqn: &str,
    action: Option<ButtonAction>,
) -> Result<ButtonActionChange, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;

    let form = forms::parse_acroform(&this.graph()).ok_or_else(|| EditError::FieldNotFound {
        name: fqn.to_owned(),
    })?;
    let field = form
        .fields
        .iter()
        .find(|f| f.fully_qualified_name == fqn)
        .ok_or_else(|| EditError::FieldNotFound {
            name: fqn.to_owned(),
        })?
        .clone();

    // A push button and nothing else. An action on a text field is legal
    // PDF and is not what this verb is for; refusing by name beats writing
    // something an operator cannot see and did not mean.
    if field.field_type != Some(forms::FieldType::Button)
        || !field.flags.has(forms::FieldFlags::PUSHBUTTON)
    {
        return Err(EditError::ButtonActionWrongFieldType {
            name: fqn.to_owned(),
        });
    }

    // Every named reset target must exist, checked BEFORE any write.
    if let Some(ButtonAction::ResetForm { scope }) = &action {
        let named: &[String] = match scope {
            ResetScope::All => &[],
            ResetScope::Only(v) | ResetScope::Except(v) => v,
        };
        for name in named {
            if !form.fields.iter().any(|f| &f.fully_qualified_name == name) {
                return Err(EditError::FieldNotFound { name: name.clone() });
            }
        }
    }

    // Submit: the destination, the flag gates and the named targets, all
    // before any write. Same discipline, three more ways to be wrong.
    if let Some(ButtonAction::SubmitForm(spec)) = &action {
        EditSession::check_destination(&spec.url)?;
        if let SubmitFormat::Fdf(opts) = &spec.format
            && opts.only_current_user_annotations
            && !opts.include_annotations
        {
            return Err(EditError::ButtonActionSubmitFlags {
                why: "ExclNonUserAnnots (bit 11) narrows IncludeAnnotations (bit 8) and \
                      `shall be used only when` that flag is set; set include_annotations \
                      too, or clear only_current_user_annotations",
            });
        }
        let named: &[String] = match &spec.scope {
            SubmitScope::All => &[],
            SubmitScope::Only(v) | SubmitScope::Except(v) => v,
        };
        for name in named {
            if !form.fields.iter().any(|f| &f.fully_qualified_name == name) {
                return Err(EditError::FieldNotFound { name: name.clone() });
            }
        }
    }

    // A `/URI` pdfcer cannot state the target of is refused for exactly the
    // same reason a submit destination is -- see `ButtonActionDestination`.
    if let Some(ButtonAction::Uri { uri }) = &action {
        EditSession::check_destination(uri)?;
    }

    // Hide: `/T` is Required, every name must exist, and every name must
    // be TERMINAL -- Table 210 states no descendant rule, so a grouping
    // node has no defined meaning here. All three before any write.
    if let Some(ButtonAction::SetHidden { targets, .. }) = &action {
        if targets.is_empty() {
            return Err(EditError::ButtonActionHideNoTargets);
        }
        for name in targets {
            match forms_author::resolve_field_path(&this.graph(), name)? {
                forms_author::FieldPath::Terminal { .. } => {}
                forms_author::FieldPath::Grouping { .. } => {
                    return Err(EditError::ButtonActionHideTargetNotTerminal {
                        name: name.clone(),
                    });
                }
                forms_author::FieldPath::Vacant { .. } => {
                    return Err(EditError::FieldNotFound { name: name.clone() });
                }
            }
        }
    }

    let widget = field
        .widgets
        .first()
        .ok_or_else(|| EditError::FieldNotFound {
            name: fqn.to_owned(),
        })?
        .clone();

    let Some(Object::Dict(dict)) = this.value(widget.id) else {
        return Err(EditError::NotADictionary {
            id: widget.id,
            key: "A",
        });
    };
    let mut updated = dict.clone();

    // What was there, named rather than modelled -- see
    // `ButtonActionChange::replaced`.
    let replaced = {
        let g = this.graph();
        updated
            .get(b"A")
            .map(|a| g.resolve(a))
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"S").and_then(Object::as_name))
            .map(|n| String::from_utf8_lossy(n.as_bytes()).into_owned())
    };

    match &action {
        None => {
            updated.remove(b"A");
        }
        Some(ButtonAction::ResetForm { scope }) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"ResetForm")));
            match scope {
                // `/Fields` OMITTED, not an empty array. §12.7.5.3: "If
                // this entry is omitted, the Include/Exclude flag shall be
                // ignored; all fields ... are reset." An empty array would
                // mean "reset exactly these zero fields" -- a different
                // document, and the opposite of what was asked for.
                ResetScope::All => {}
                ResetScope::Only(names) => {
                    a.insert(Name::from(b"Fields"), EditSession::fqn_array(names));
                }
                ResetScope::Except(names) => {
                    a.insert(Name::from(b"Fields"), EditSession::fqn_array(names));
                    // Table 239 bit 1 = Include/Exclude. Set = exclude.
                    a.insert(Name::from(b"Flags"), Object::Integer(1));
                }
            }
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::SubmitForm(spec)) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"SubmitForm")));
            // §13.3's minimum conformant object: the Filespec DICTIONARY
            // with `/FS /URL`, never a bare string. A bare string is a
            // FILE-SYSTEM PATH by §7.11.2 and the standard states no reader
            // rule for one here (`SF-A1`).
            let mut f = Dict::new();
            f.insert(Name::from(b"Type"), Object::Name(Name::from(b"Filespec")));
            f.insert(Name::from(b"FS"), Object::Name(Name::from(b"URL")));
            f.insert(
                Name::from(b"F"),
                Object::String(spec.url.clone().into_bytes()),
            );
            a.insert(Name::from(b"F"), Object::Dict(f));
            match &spec.scope {
                SubmitScope::All => {}
                SubmitScope::Only(names) | SubmitScope::Except(names) => {
                    a.insert(Name::from(b"Fields"), EditSession::fqn_array(names));
                }
            }
            // `/Flags` is written EXPLICITLY even when it is 0. Table 236
            // defaults it to 0, and 0 means FDF-by-POST -- a decision the
            // standard makes, not an absence of one. Writing it says which
            // payload was chosen instead of leaving a reader to infer it.
            a.insert(
                Name::from(b"Flags"),
                Object::Integer(i64::from(EditSession::submit_flag_word(spec))),
            );
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::GoToPage { page_index, view }) => {
            // Resolved here rather than earlier so the failure path is a
            // plain `?`. Nothing has been written yet -- the single
            // `commit` is below the match -- so returning from inside it
            // still leaves the document untouched.
            let pages = this.pages()?;
            let count = pages.len();
            let page = pages.get(*page_index).ok_or(EditError::PageOutOfRange {
                index: *page_index,
                count,
            })?;
            let (page_id, crop, view) = (page.id, page.crop_box, *view);
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"GoTo")));
            // Table 151: `page` is an INDIRECT REFERENCE to a page object.
            // That is what makes the destination survive a reorder without
            // anything having to rewrite it.
            let mut d = vec![Object::Reference(page_id)];
            match view {
                PageView::WholePage => d.push(Object::Name(Name::from(b"Fit"))),
                PageView::FullWidth => {
                    d.push(Object::Name(Name::from(b"FitH")));
                    d.push(Object::Real(crop.ury));
                }
                PageView::TopLeft => {
                    d.push(Object::Name(Name::from(b"XYZ")));
                    d.push(Object::Real(crop.llx));
                    d.push(Object::Real(crop.ury));
                    // `null` zoom = "retain unchanged" (Table 151). Note
                    // the 0-means-null equivalence is stated ONLY for zoom,
                    // never for left/top, so the two coordinates above are
                    // literal even when they are 0.
                    d.push(Object::Null);
                }
            }
            a.insert(Name::from(b"D"), Object::Array(d));
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::SetHidden { targets, hidden }) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"Hide")));
            // Table 210 permits a single reference, a single name string,
            // or an array of either. One target is written as a bare
            // string -- the form the clause states first and the form real
            // producers emit -- and several as an array. A one-element
            // array would be equally legal and needlessly unlike every
            // other file.
            let t = match targets.as_slice() {
                [one] => Object::String(encode_text_string(one)),
                many => EditSession::fqn_array(many),
            };
            a.insert(Name::from(b"T"), t);
            // `/H` WRITTEN IN BOTH CASES. Its default is TRUE (hide),
            // so omitting it for the `false` case -- the "absent means
            // off" reflex -- would author a button that does the OPPOSITE
            // of its caption.
            a.insert(Name::from(b"H"), Object::Boolean(*hidden));
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::Named(named)) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"Named")));
            a.insert(
                Name::from(b"N"),
                Object::Name(Name::from(named.as_pdf_name())),
            );
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
        Some(ButtonAction::Uri { uri }) => {
            let mut a = Dict::new();
            a.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
            a.insert(Name::from(b"S"), Object::Name(Name::from(b"URI")));
            // Table 206's `/URI` is a plain string, NOT a file
            // specification -- unlike a submit's `/F`, which is. Two
            // destinations, two encodings, in adjacent clauses.
            a.insert(Name::from(b"URI"), Object::String(uri.clone().into_bytes()));
            updated.insert(Name::from(b"A"), Object::Dict(a));
        }
    }

    // Computed BEFORE the commit, from the form as parsed above, so the
    // disclosure describes the same document the action was written into.
    let submit = match &action {
        Some(ButtonAction::SubmitForm(spec)) => Some(EditSession::disclose_submit(&form, spec)),
        _ => None,
    };
    let hide = match &action {
        Some(ButtonAction::SetHidden { targets, hidden }) => {
            // Counted off the same parsed form the refusals used, so the
            // disclosure describes the document the action was written
            // into rather than a re-parse of it.
            let mut widgets_affected = 0;
            let mut targets_without_widgets = Vec::new();
            for name in targets {
                let count = form
                    .fields
                    .iter()
                    .filter(|f| &f.fully_qualified_name == name)
                    .map(|f| f.widgets.len())
                    .sum::<usize>();
                if count == 0 {
                    targets_without_widgets.push(name.clone());
                }
                widgets_affected += count;
            }
            Some(HideDisclosure {
                targets: targets.clone(),
                shows: !*hidden,
                widgets_affected,
                targets_without_widgets,
            })
        }
        _ => None,
    };

    let objects = vec![ObjectWrite {
        id: widget.id,
        before: this.core.state.get(&widget.id).cloned(),
        after: Some(Object::Dict(updated)),
    }];
    this.commit(Command {
        kind: CommandKind::SetButtonAction {
            removed: action.is_none(),
        },
        objects,
        removals: Vec::new(),
        trailer: None,
    });

    Ok(ButtonActionChange {
        name: fqn.to_owned(),
        replaced,
        applied: action,
        submit,
        hide,
    })
}
