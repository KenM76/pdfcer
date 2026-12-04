//! Renaming, pasting, adopting and flattening fields on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// The guards and lookup both deletion entry points share.
    ///
    /// Shared so the two cannot drift about which documents refuse deletion —
    /// a certification gate honoured by one verb and not the other is worse
    /// than neither having it, because it reads as protection.
    /// Rename a field, changing its partial name `/T` (decision 020's F6).
    ///
    /// # One write, a subtree of consequence
    ///
    /// §12.7.3.2 constructs the fully-qualified name by walking DOWN from the
    /// `/AcroForm /Fields` roots and appending each node's `/T`. A rename
    /// therefore writes **exactly one dictionary** — the target's — and every
    /// descendant's FQN re-derives from the new prefix with no object of
    /// theirs touched.
    ///
    /// This is why [`FieldRename::descendants_renamed`] is returned rather
    /// than discarded: a one-field request can rename six fields, and an
    /// operator not told so has silently broken every FDF and JavaScript
    /// reference that named them (rule 4). **Button actions naming them are
    /// repaired here** — [`FieldRename::action_targets_retargeted`] — which
    /// is why this sentence no longer says "submit mapping".
    ///
    /// `new_partial` is a **partial** name, not an FQN — the one path segment
    /// this node contributes. Renaming `Address.City` to `Town` yields
    /// `Address.Town`; the field does not move in the tree, and this verb
    /// deliberately cannot re-parent it.
    ///
    /// # Errors
    ///
    /// [`crate::forms_author::FormAuthorError::DottedPartialName`] when
    /// `new_partial` contains a period — §12.7.3.2 reserves it as the path
    /// separator, so a `/T` holding one has no unambiguous FQN, and there is
    /// no escape;
    /// [`crate::forms_author::FormAuthorError::EmptyName`] for an empty one;
    /// [`crate::forms_author::FormAuthorError::RenameCollision`] when
    /// something already bears the destination name — refused, never merged,
    /// for the reason on that variant;
    /// [`EditError::FieldNotFound`] when nothing bears `fqn`; plus the
    /// encryption and **strict** certification guards, because a rename is a
    /// structural change to the form and that is precisely what a
    /// certification signature freezes.
    pub fn rename_field(&mut self, fqn: &str, new_partial: &str) -> Result<FieldRename, EditError> {
        rename_field(self.session, fqn, new_partial)
    }

    /// Flatten form fields: burn each field's appearance into its page's
    /// content and remove the fields from `/AcroForm` and `/Annots`
    /// (Pass 7.1, R48). **Destructive** — the fields stop being interactive.
    ///
    /// `names = Some(&[…])` flattens exactly the named fields; `None`
    /// flattens every field. This is the project's **first modification of a
    /// page's rendered content**: for each flattened widget, its existing
    /// `/AP` `/N` appearance (an existing form XObject) is added to the
    /// page's `/Resources` `/XObject` and invoked by a `q <cm> /Name Do Q`
    /// overlay authored **as a new content stream appended to the page's
    /// `/Contents` array** (§7.8.2). The page's *original* content streams
    /// stay **byte-verbatim** — only a new stream is added and the page dict
    /// re-pointed — so the R46 content-identity gate is unperturbed (no
    /// existing stream is re-emitted; this is a deliberately more
    /// minimal-diff design than an in-place stream rewrite). The §12.5.5
    /// placement `cm` maps the appearance's `/BBox` (via its `/Matrix`) onto
    /// the widget's `/Rect`.
    ///
    /// The flattened field and widget dictionaries are **deleted** (§7.5.4):
    /// under a **full rewrite** they are omitted entirely (the field data is
    /// physically gone); under the default **incremental** save the prior
    /// revision still holds them, so the pre-flatten value is recoverable in
    /// the earlier revision — the R35 sibling. This is the R48
    /// destructive-disclosure the caller must surface: incremental flatten is
    /// reversible-by-revision until a full rewrite removes it.
    ///
    /// Flatten is **structural** (it removes fields), so it uses the strict
    /// certification gate ([`EditSession::check_certification`]): a certified
    /// document refuses flatten by name, unlike the `/P >= 2` fill gate.
    ///
    /// # Errors
    ///
    /// - [`EditError::NoInteractiveForm`] — the document has no `/AcroForm`.
    /// - [`EditError::FieldNotFound`] — a named field is absent.
    /// - [`EditError::CertificationForbidsChange`] — a certified document.
    /// - [`EditError::DocumentEncrypted`],
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`],
    ///   [`EditError::ObjectNumbersExhausted`], [`EditError::PageTree`].
    pub fn flatten_fields(&mut self, names: Option<&[&str]>) -> Result<FlattenOutcome, EditError> {
        flatten_fields(self.session, names)
    }

    /// Register an **existing** widget annotation as a form field in
    /// `/AcroForm` (§12.7.3), creating `/AcroForm` if the document has none.
    /// One undo entry.
    ///
    /// The repair for a widget `insert_pages` reports through
    /// [`InsertOutcome::orphaned_widgets`] (its field was split across pages,
    /// or was never listed in the source's `/AcroForm`): the widget is already
    /// on the page, already the right size, already carrying its own appearance
    /// stream — everything except an owner. This gives it one **without
    /// re-authoring any geometry**, which is the whole point.
    /// `add_text_field` and its siblings all *author* a new widget and
    /// cannot be used for this.
    ///
    /// # Why this works at all: the merged field-widget
    ///
    /// §12.7.3.1 permits a field and its single widget to be **one
    /// dictionary** rather than a field with a `/Kids` array, and producers
    /// overwhelmingly take that option — measured at 11 of 13 widgets in
    /// `examples/orphan_probe.rs`'s real AcroForm. Such a widget already
    /// carries `/FT`, `/T`, `/V` and `/DA`; the only thing missing is an
    /// entry in `/AcroForm` `/Fields`. So adoption is genuinely lossless for
    /// it, and this verb writes **no new geometry, appearance or value** —
    /// only the registration, and `/T` when you rename.
    ///
    /// # The other kind of orphan cannot be adopted, and is refused
    ///
    /// A widget that is a **kid** of a field — how a radio group is
    /// represented, one field with several widgets — carries *no* field
    /// keys. Its only link to its name, type and value is `/Parent`, and
    /// `insert_pages` copies that only for a field it carries (see
    /// `import_dict`). An orphaned kid arrives with nothing to adopt, and this verb returns
    /// [`EditError::WidgetHasNoFieldIdentity`] rather than inventing a name.
    ///
    /// That refusal is the point rather than a limitation. Guessing here
    /// would mean choosing a name the source did not use, and for a radio
    /// group it would additionally mean turning one mutually-exclusive field
    /// into several independent ones — a form that looks right and behaves
    /// wrong. Use [`InsertOutcome::orphaned_widgets_unrecoverable`] to warn
    /// about these **before** the operator starts adopting the others.
    ///
    /// # Naming
    ///
    /// `name: None` keeps the widget's own `/T`. `Some(n)` sets it, which is
    /// how you resolve a collision.
    ///
    /// A collision is **refused, not silently merged**, and that is the
    /// non-obvious hazard this verb guards. §12.7.3.1 makes the *fully
    /// qualified name* the field's identity: two top-level fields both named
    /// `Address` are not two fields, they are **one field with two widgets**,
    /// so typing in either fills both. A viewer shows no error; the operator
    /// discovers it by typing. `pageops::assemble` meets the same problem on
    /// merge and answers it by renaming, counted in `form_fields_renamed` —
    /// here the caller renames instead, because a shell adopting one widget
    /// at a time can ask, and an auto-generated `Address_2` is a name nobody
    /// chose.
    ///
    /// # Errors
    ///
    /// - [`EditError::WidgetHasNoFieldIdentity`] — no `/T` to adopt, and no
    ///   `name` supplied to give it one.
    /// - [`EditError::NotAWidget`] — `widget` is not a `/Subtype /Widget`
    ///   annotation, or is not in this document.
    /// - [`EditError::WidgetAlreadyOwned`] — it is already reachable from
    ///   `/AcroForm` `/Fields`, so adopting it again would list it twice.
    /// - [`EditError::FieldNameTaken`] — the resulting name already names a
    ///   field in this document.
    /// - [`EditError::FieldNameEmpty`] — an empty `name`.
    /// - The encryption and certification guards.
    pub fn adopt_widget(
        &mut self,
        widget: ObjId,
        name: Option<&str>,
    ) -> Result<AdoptOutcome, EditError> {
        let dr_fonts = self.session.dr_font_objects(&[])?;
        let (outcome, objects) = self.session.adopt_plan(widget, name, &dr_fonts)?;
        self.session.commit(Command {
            kind: CommandKind::AdoptWidget,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(outcome)
    }

    /// **Paste a copied form field onto a page** (`Pass 167.0`).
    ///
    /// `rect` is where the operator drew. `policy` is which of the two chords
    /// they pressed — see [`FieldPastePolicy`](crate::formclip::FieldPastePolicy)
    /// for why the two never fall back to each other.
    ///
    /// ONE undoable command, however many objects arrive: the field, its
    /// widgets, their appearance streams, the page's `/Annots` patch, the
    /// `/AcroForm` registration, any `/DR` font the clip carried, the `/CO`
    /// calculation-order entry and the `/SigFlags` bit all undo together.
    ///
    /// # What the disclosures cover, and why they are strings
    ///
    /// Field *creation* returns a fixed struct of booleans because the set of
    /// things it can surprise you with is closed. A paste's is not: what a
    /// clip carries depends on the document it came from. So this returns
    /// sentences, the same shape
    /// [`PasteOutcome::disclosures`](crate::edit::PasteOutcome) uses, and it
    /// says out loud every one of: a dropped value, dropped actions, a
    /// carried calculation, a renamed font resource, an ignored rectangle
    /// size, a tab-order position, a dropped structure-tree link, a reused
    /// accessibility name, and a signature value that could not travel.
    ///
    /// This is rule 4 in its narrowed 2026-08-13 form: the pasted field
    /// renders exactly as a saved-and-reopened one will, with no provisional
    /// marking anywhere on the page — and the disclosure lives off-canvas,
    /// here, where a shell can put it in a status line.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldClipUntyped`] for a clip whose source field had no
    /// resolvable `/FT`; [`EditError::FieldNameTaken`] for a `NewField` paste
    /// onto a name in use; [`EditError::FieldNotFound`] for an
    /// `AdditionalWidget` paste naming a field this document does not have;
    /// [`EditError::RadioExportValueTaken`] when a radio widget pasted into a
    /// group with `/Opt` would duplicate a member's on-state (without `/Opt`
    /// the new member takes a fresh one, reported in
    /// [`FieldPasteOutcome::radio_on_state`](crate::formclip::FieldPasteOutcome::radio_on_state));
    /// plus everything
    /// `field_authoring_preflight` refuses — an undecided accessibility name,
    /// a degenerate rectangle, encryption, certification, XFA, a page out of
    /// range, and a cross-type name collision.
    pub fn paste_field(
        &mut self,
        clip: &crate::formclip::FieldClip,
        page_index: usize,
        rect: page_tree::Rect,
        policy: &crate::formclip::FieldPastePolicy,
    ) -> Result<crate::formclip::FieldPasteOutcome, EditError> {
        self.session
            .paste_field_with(clip, page_index, rect, policy, &mut BTreeMap::new(), None)
    }
}

fn rename_field(
    this: &mut EditSession,
    fqn: &str,
    new_partial: &str,
) -> Result<FieldRename, EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;

    // A partial name is ONE segment. Routing it through the same splitter
    // the authoring paths use means the period rule, the empty rule and
    // the depth rule cannot drift between create and rename — and a
    // caller who passes a dotted name here gets the period refusal rather
    // than a silently re-parented field.
    // `single_segment` is the one reading of "exactly one segment", shared
    // with `validate_partial_name`.
    let only_segment = forms_author::single_segment(new_partial)?;

    // What does the OLD name denote? A grouping node is renameable too —
    // it is the case that moves a whole subtree — so this accepts both,
    // and only `Vacant` is a failure.
    let target = match forms_author::resolve_field_path(&this.graph(), fqn)? {
        FieldPath::Terminal { id, .. } | FieldPath::Grouping { id } => id,
        FieldPath::Vacant { .. } => {
            return Err(EditError::FieldNotFound {
                name: fqn.to_owned(),
            });
        }
    };

    // The destination FQN: the same path with its LAST segment replaced.
    let mut path = forms_author::split_field_path(fqn)?;
    path.pop();
    path.push(only_segment.clone());
    let new_fqn = path.join(".");

    if new_fqn == fqn {
        // A no-op rename reaches neither the undo stack nor the file.
        return Ok(FieldRename {
            from: fqn.to_owned(),
            to: new_fqn,
            descendants_renamed: 0,
            // A no-op rename repairs nothing because it breaks nothing.
            action_targets_retargeted: 0,
        });
    }

    // Refused, not merged. See `RenameCollision`.
    if !matches!(
        forms_author::resolve_field_path(&this.graph(), &new_fqn)?,
        FieldPath::Vacant { .. }
    ) {
        return Err(FormAuthorError::RenameCollision {
            from: fqn.to_owned(),
            to: new_fqn,
        }
        .into());
    }

    // The blast radius, counted BEFORE the write, off the reader's
    // projection. `descendants_of` owns the definition — including the
    // separator in the prefix, which is what makes `Address` rename
    // `Address.City` and leave `Addressed` alone. Shared rather than
    // inlined so a shell needing the same notion (to re-key per-field
    // state it holds under the old names) cannot re-derive it slightly
    // differently.
    let descendants_renamed = forms::parse_acroform(&this.graph())
        .map(|form| form.descendants_of(fqn).count())
        .unwrap_or(0);

    // REPAIR the actions that name this field, in the SAME command as
    // the rename itself. Two properties depend on it being one command:
    // undo restores the name and the buttons together, and a save can
    // never contain one without the other.
    //
    // The prefix carries the dot, which is what makes renaming `Address`
    // rewrite `Address.City` and leave `Addressed` alone -- the same
    // distinction `descendants_of` draws, and the same one that makes
    // `descendants_renamed` a real number rather than a guess.
    let old_prefix = format!("{fqn}.");
    let new_prefix = format!("{new_fqn}.");
    let matches = |name: &str| name == fqn || name.starts_with(&old_prefix);
    let replace = |name: &str| {
        if name == fqn {
            new_fqn.clone()
        } else {
            format!("{}{}", new_prefix, &name[old_prefix.len()..])
        }
    };
    let (action_targets_retargeted, mut action_writes) =
        this.sweep_action_targets(&matches, Some(&replace));

    let Some(Object::Dict(dict)) = this.value(target) else {
        return Err(EditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    let mut dict = dict.clone();
    // A partial name is a text string (§7.9.2.2): outside PDFDocEncoding it is
    // UTF-16BE behind a BOM, never raw UTF-8.
    dict.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(&only_segment)),
    );

    // The field's own `/T` first, then the repairs. If the sweep already
    // staged a write for this object -- an action parked inside the field
    // dictionary itself is unusual but legal -- the `/T` edit wins and the
    // sweep's copy is dropped, because the sweep read the object BEFORE
    // this dictionary was rebuilt and would otherwise write the old name
    // back over it.
    action_writes.retain(|w| w.id != target);
    let mut objects = vec![ObjectWrite {
        id: target,
        before: this.core.state.get(&target).cloned(),
        after: Some(Object::Dict(dict)),
    }];
    objects.append(&mut action_writes);
    this.commit(Command {
        kind: CommandKind::RenameFormField,
        objects,
        removals: Vec::new(),
        trailer: None,
    });

    Ok(FieldRename {
        from: fqn.to_owned(),
        to: new_fqn,
        descendants_renamed,
        action_targets_retargeted,
    })
}

fn flatten_fields(
    this: &mut EditSession,
    names: Option<&[&str]>,
) -> Result<FlattenOutcome, EditError> {
    // ONE expression, shared with `flatten_refusal` -- see that query's
    // doc comment for why a second transcription here would be a defect
    // waiting to happen rather than a duplication.
    this.flatten_guards()?;

    let form = forms::parse_acroform(&this.graph()).ok_or(EditError::NoInteractiveForm)?;
    let slots = this.page_slots()?;

    // Select the fields to flatten (all, or the named subset).
    let targets: Vec<Field> = match names {
        None => form.fields.clone(),
        Some(ns) => {
            for n in ns {
                if !form.fields.iter().any(|f| f.fully_qualified_name == *n) {
                    return Err(EditError::FieldNotFound {
                        name: (*n).to_owned(),
                    });
                }
            }
            form.fields
                .iter()
                .filter(|f| ns.iter().any(|n| f.fully_qualified_name == *n))
                .cloned()
                .collect()
        }
    };

    // Phase 1 (reads only): plan the per-page burns and the object
    // deletions, cloning everything so no borrow is held into phase 2.
    let mut per_page: BTreeMap<ObjId, PageFlatten> = BTreeMap::new();
    let mut delete_ids: Vec<ObjId> = Vec::new();
    let mut widget_removals: BTreeMap<ObjId, Vec<ObjId>> = BTreeMap::new();
    let mut widgets_burned = 0usize;

    for field in &targets {
        for widget in &field.widgets {
            let Some(page_id) = this.page_of_widget(widget, &slots) else {
                continue;
            };
            let Some((ap_id, bbox, matrix)) = this.burn_target(widget) else {
                continue;
            };
            let Some(rect) = widget.rect else {
                continue;
            };
            let cm = fit_matrix_for(bbox, matrix, rect);
            let entry = per_page.entry(page_id).or_default();
            let taken: BTreeSet<Vec<u8>> = entry.xobjects.iter().map(|(n, _)| n.clone()).collect();
            let name = this.free_page_resource_name(page_id, &slots, b"XObject", "pdfceFm", &taken);
            entry.invocations.push((name.clone(), cm));
            entry.xobjects.push((name, ap_id));
            widget_removals.entry(page_id).or_default().push(widget.id);
            widgets_burned += 1;
            // A Shape-B widget is its own object to delete; a merged
            // widget's object IS the field dict, deleted with the field.
            if !widget.merged {
                delete_ids.push(widget.id);
            }
        }
        delete_ids.push(field.id);
    }

    // Phase 2 (writes): overlay content, resource + /Contents patches,
    // /Annots removals, /Fields removal, object deletions.
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut wrap = None;
    let mut removals: Vec<Removal> = Vec::new();

    for (page_id, pf) in &per_page {
        // The overlay content stream: `q cm /Name Do Q` per widget.
        let mut cb = ContentBuilder::new();
        for (name, cm) in &pf.invocations {
            cb.save_state();
            cb.concat_matrix(cm[0], cm[1], cm[2], cm[3], cm[4], cm[5]);
            cb.invoke_xobject(name);
            cb.restore_state();
        }
        let content = cb.into_bytes();
        let overlay_id = ObjId::new(this.alloc_number()?, 0);
        let mut sdict = Dict::new();
        sdict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
        );
        let span = this.stage_bytes(&content);
        objects.push(ObjectWrite {
            id: overlay_id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict: sdict,
                data_span: span,
            })),
        });
        // ONE page-dict write carrying ALL THREE page-dict mutations.
        //
        // `/Contents`, `/Resources /XObject` and `/Annots` change together:
        // at most one `ObjectWrite` per object id per command, since a
        // second write to an id replaces the first rather than composing.
        // Guarded by the R85 preview-equals-saved oracle.
        let Some(Object::Dict(page_dict)) = this.value(*page_id) else {
            return Err(EditError::NotADictionary {
                id: *page_id,
                key: "Contents",
            });
        };
        let mut updated = page_dict.clone();
        this.append_page_content(&mut updated, overlay_id, &mut wrap, &mut objects)?;
        this.add_page_xobjects(&mut updated, *page_id, &pf.xobjects, &slots);
        // The /Annots removal composes into the SAME dict when the array
        // is inline; when `/Annots` is an indirect array shared with
        // other pages it is a different object, so it returns its own
        // write (which cannot collide with this one).
        if let Some(widget_ids) = widget_removals.get(page_id)
            && let Some(shared) = this.remove_from_annots(&mut updated, widget_ids)?
        {
            objects.push(shared);
        }
        objects.push(ObjectWrite {
            id: *page_id,
            before: this.core.state.get(page_id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }

    // Any page that had widgets to un-list but no burn of its own (no
    // appearance to burn, so `per_page` has no entry for it) still needs
    // its /Annots pruned. Handled separately because the loop above owns
    // the page-dict write for every page it touched.
    for (page_id, widget_ids) in &widget_removals {
        if per_page.contains_key(page_id) {
            continue; // already composed into that page's single write
        }
        let Some(Object::Dict(page_dict)) = this.value(*page_id) else {
            continue;
        };
        let mut updated = page_dict.clone();
        let shared = this.remove_from_annots(&mut updated, widget_ids)?;
        if let Some(shared) = shared {
            objects.push(shared);
        } else {
            objects.push(ObjectWrite {
                id: *page_id,
                before: this.core.state.get(page_id).cloned(),
                after: Some(Object::Dict(updated)),
            });
        }
    }

    // Remove flattened fields from /AcroForm /Fields (and any parent
    // /Kids). Root fields drop from /Fields; nested ones from /Parent.
    let field_ids: Vec<ObjId> = targets.iter().map(|f| f.id).collect();
    let (form_writes, emptied_parents) = this.remove_fields_from_form(&field_ids)?;
    objects.extend(form_writes);
    // A grouping node the flatten emptied is deleted with the fields it
    // held. Leaving it would leave a named node in the field tree that
    // owns nothing — see `remove_fields_from_form`'s cascade.
    let delete_ids: Vec<ObjId> = delete_ids.into_iter().chain(emptied_parents).collect();

    // `Pass 185.1`'S EXACT INPUT, AGAINST A VERB THAT NEVER GOT THE FIX
    // (`Pass 191.1`). There, an `/AcroForm` `/Fields` naming an object that
    // is ALSO a `/Page` made `delete_field` delete the page and return
    // `Ok`. `refuse_if_in_page_tree` was written for that verb and wired
    // into `delete_field`, `delete_field_group` and `delete_widget` -- and
    // not here, although `flatten_fields` reads the same `/Fields` array
    // and deletes what it names.
    //
    // The `emptied_parents` cascade widens it rather than narrowing it:
    // `remove_fields_from_form` walks `/Parent`/`/Kids` and adds any node
    // whose `/Kids` ends up with no survivor, and a `/Pages` node satisfies
    // that structurally.
    //
    // Checked over the WHOLE list, after the cascade rather than before it,
    // because the cascade is what adds the ids nobody named.
    this.refuse_if_in_page_tree("the flattened field", &delete_ids)?;

    // Delete the flattened field/widget dictionaries (§7.5.4). Their
    // /AP appearance streams survive — they are now page resources.
    for id in delete_ids {
        if this.core.base.get(id).is_some() || this.core.state.contains_key(&id) {
            removals.push(Removal {
                id,
                was_deleted: this.core.deleted.contains(&id),
                is_deleted: true,
            });
        }
    }

    if objects.is_empty() && removals.is_empty() {
        return Ok(FlattenOutcome {
            fields_flattened: 0,
            widgets_burned: 0,
            pages_touched: 0,
        });
    }
    let pages_touched = per_page.len();
    let fields_flattened = targets.len();
    this.commit(Command {
        kind: CommandKind::FlattenFields {
            count: fields_flattened,
        },
        objects,
        removals,
        trailer: None,
    });
    Ok(FlattenOutcome {
        fields_flattened,
        widgets_burned,
        pages_touched,
    })
}
