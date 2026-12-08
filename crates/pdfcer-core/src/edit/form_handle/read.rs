//! Read-only form queries on [`Forms`].

use super::Forms;
use crate::edit::*;

impl<'a> Forms<'a> {
    /// Read the copyable properties of an existing field, to pre-fill a new
    /// field's spec (decision 020's F6 `--defaults-from`).
    ///
    /// # What copies, and why the list is this short
    ///
    /// Only **non-boolean data**, and only within a matching field type:
    /// `/MaxLen` for text, `/Opt` for choice, the on-state name for a check
    /// box. A radio field contributes **nothing**. Everything else is
    /// excluded for a stated reason, and the exclusions are the design:
    ///
    /// **Every boolean is excluded.** The CLI's flags are *presence* flags
    /// (`#[arg(long)] multiline: bool`), so absence and explicit-false are
    /// the same token. Copying them would let `--defaults-from` **add** a
    /// property but never turn one off — a single-line field could not be
    /// created from a multiline template. That is a one-way trap, it is
    /// operator-facing, and it is expensive to reverse once scripts depend
    /// on it. **If `--no-*` pairs are ever added across the creation verbs,
    /// this exclusion should be revisited** — the trap is a property of the
    /// flag shape, not of the idea.
    ///
    /// **`/TU` is excluded**, and this one is load-bearing. R105 exists so
    /// an accessibility name is never a silent default — *"'I never
    /// considered it' cannot happen silently"*. A copied tooltip would
    /// satisfy R105's mechanism while defeating its purpose, and that holds
    /// for a copied *declination* too: inheriting "no tooltip" is still a
    /// decision the operator never made.
    ///
    /// **`/V`, `checked` and `selected` are excluded** — a value is content,
    /// not a default.
    ///
    /// **`/AA` is excluded** — decision 020 §F3 rules that push-button
    /// creation authors no action under decision 009 posture A, so copying
    /// `/AA` would author actions through the back door.
    ///
    /// **The radio export value is excluded because there is nothing to
    /// copy.** On-states live per *widget* ([`forms::Widget::on_states`]),
    /// so a radio *field* has N export values, one per member, and
    /// `--defaults-from <field>` names a field. A copy would either collide
    /// with `FormAuthorError::RadioExportValueTaken` within the same group
    /// or be arbitrary across groups.
    ///
    /// # The consequence worth stating
    ///
    /// Because every shared property is a boolean and every copyable one is
    /// type-specific, **there is no common subset**: a template of a
    /// different type contributes nothing at all. That is disclosed rather
    /// than silently producing a bare field
    /// ([`FieldAuthorDisclosures::defaults_type_mismatch`]).
    ///
    /// # Errors
    ///
    /// [`EditError::FieldNotFound`] when `source` names no terminal field.
    /// A grouping node is not a field and is refused the same way.
    pub fn field_defaults(self, source: &str) -> Result<FieldDefaults, EditError> {
        let not_found = || EditError::FieldNotFound {
            name: source.to_owned(),
        };
        let form = forms::parse_acroform(&self.session.graph()).ok_or_else(not_found)?;
        let field = form
            .fields
            .iter()
            .find(|f| f.fully_qualified_name == source)
            .ok_or_else(not_found)?;

        // The on-state is read from the FIRST widget, and the disagreement is
        // reported rather than resolved. A check box's widgets normally share
        // one on-state name — that is what makes the box mean the same thing
        // on every page it appears on — so a document where they differ is
        // saying something unusual, and picking one silently would hide it.
        let mut on_state = None;
        let mut on_state_ambiguous = false;
        if matches!(field.button_kind, Some(ButtonKind::Check)) {
            let mut states = field.widgets.iter().filter_map(|w| w.on_states.first());
            on_state = states.next().cloned();
            on_state_ambiguous = states.any(|s| Some(s) != on_state.as_ref());
        }

        // The caption, for a push-button template. Read from the first widget
        // that HAS one rather than from `widgets[0]` unconditionally: an
        // absent `/MK` on the first widget is not evidence the button is
        // captionless, only that this particular view of it is.
        //
        // # Why a disagreement is not reported the way the on state's is
        //
        // The two look symmetrical and are not. An on-state name is the
        // button's EXPORTED VALUE — widgets that disagree about it export
        // different data for the same field, which is a defect worth naming.
        // A caption is a LABEL, and a button legitimately reads *Submit* on
        // page 1 and *Send* on page 12 without anything being wrong. Adding a
        // disclosure for it would train the operator to dismiss the class of
        // disclosure that the on-state one belongs to.
        let caption = if matches!(field.button_kind, Some(ButtonKind::Push)) {
            field.widgets.iter().find_map(|w| w.caption.clone())
        } else {
            None
        };

        Ok(FieldDefaults {
            field_type: field.field_type,
            button_kind: field.button_kind,
            max_len: field.max_len,
            options: field.options.clone(),
            on_state,
            on_state_ambiguous,
            caption,
        })
    }

    /// What the push button named `fqn` currently does, **as the file states
    /// it**.
    ///
    /// # Why this exists, and why the write half shipped without it
    ///
    /// `Pass 183.1` gave [`FormsMut::set_button_action`](super::FormsMut::set_button_action) a writer and no reader.
    /// `pdfcer-gui` found the gap the way these gaps are always found — by
    /// trying to draw the control. The conventional surface for this is a list
    /// of *what the button currently does*, and a control that cannot state
    /// the current value has only bad options: show "Nothing" and be wrong
    /// about somebody else's document, invent a write-only interaction no form
    /// editor has, or learn what a button does by destroying it and reading
    /// [`ButtonActionChange::replaced`].
    ///
    /// ⇒ **A capability a shell can invoke but not display is one the operator
    /// can only use blind.**
    ///
    /// # Four states, not the three that were asked for
    ///
    /// The request proposed `None` / `Known` / `Foreign`. That shape cannot
    /// stay honest as `Known` coverage grows: a `/SubmitForm` this reader
    /// cannot yet model is **not** `Foreign` — pdfcer authors those — and
    /// calling it so would tell a shell "pdfcer will not touch this" about an
    /// action pdfcer writes happily.
    ///
    /// So the fourth state is [`ButtonActionState::Unmodelled`], and the
    /// distinction it carries is the one a control actually needs:
    ///
    /// | state | what a control should offer |
    /// |---|---|
    /// | `None` | "does nothing" — offer to set one |
    /// | `Known` | show it, offer to change it |
    /// | `Unmodelled` | name the subtype, offer to REPLACE it, do not claim to show it |
    /// | `Foreign` | name the subtype, offer nothing — pdfcer will not author it |
    ///
    /// `Unmodelled` and `Foreign` differ in whether replacing is *offered*,
    /// which is exactly the decision the operator is being asked to make.
    ///
    /// # What is modelled today
    ///
    /// Every [`ButtonAction`] round-trips: what [`FormsMut::set_button_action`](super::FormsMut::set_button_action)
    /// writes, this reads back as `Known`. A `GoTo` must name a page of this
    /// document by reference in one of the [`PageView`] shapes; a
    /// `SubmitForm` must target a URL file specification with a `/Flags`
    /// word [`SubmitSpec`] reproduces exactly. Anything else of an authored
    /// subtype is `Unmodelled`.
    ///
    /// # Which widget
    ///
    /// The field's **first** widget. §12.7.3.1 lets one field own widgets on
    /// several pages and nothing requires their `/A` entries to agree, so this
    /// picks rather than reconciles — and says so, because a chosen answer
    /// presented as the answer is the failure mode this whole verb exists to
    /// avoid.
    ///
    /// # Errors
    ///
    /// - [`EditError::FieldNotFound`] — no such field.
    /// - [`EditError::ButtonActionWrongFieldType`] — not a push button. Reading
    ///   is refused on the same footing as writing, so a shell cannot discover
    ///   through this verb a field it would be refused permission to change.
    pub fn button_action(self, fqn: &str) -> Result<ButtonActionState, EditError> {
        let form = forms::parse_acroform(&self.session.graph()).ok_or_else(|| {
            EditError::FieldNotFound {
                name: fqn.to_owned(),
            }
        })?;
        let field = form
            .fields
            .iter()
            .find(|f| f.fully_qualified_name == fqn)
            .ok_or_else(|| EditError::FieldNotFound {
                name: fqn.to_owned(),
            })?;
        if field.field_type != Some(forms::FieldType::Button)
            || !field.flags.has(forms::FieldFlags::PUSHBUTTON)
        {
            return Err(EditError::ButtonActionWrongFieldType {
                name: fqn.to_owned(),
            });
        }
        let Some(widget) = field.widgets.first() else {
            return Ok(ButtonActionState::None);
        };
        let g = self.session.graph();
        let Some(Object::Dict(dict)) = self.session.value(widget.id) else {
            return Ok(ButtonActionState::None);
        };
        let Some(Object::Dict(action)) = dict.get(b"A").map(|a| g.resolve(a)) else {
            return Ok(ButtonActionState::None);
        };
        let Some(subtype) = action.get(b"S").and_then(Object::as_name) else {
            // An `/A` with no `/S` is malformed. Reported as `Unmodelled` with
            // an empty name rather than `None`: there IS something there, and
            // saying "does nothing" would be the sneaky answer.
            return Ok(ButtonActionState::Unmodelled(String::new()));
        };
        let name = String::from_utf8_lossy(subtype.as_bytes()).into_owned();
        let pages: Vec<_> = self
            .session
            .pages()?
            .into_iter()
            .map(|p| (p.id, p.crop_box))
            .collect();
        Ok(read_button_action(&g, action, &name, &pages))
    }

    /// Export the document's filled form-field data (Pass 7.1, §12.7.7).
    ///
    /// A read-only projection of the modelled `/AcroForm` into a
    /// format-independent [`FormData`](crate::fdf::FormData) the caller
    /// serializes to FDF or XFDF. `None` when the document has no form.
    #[must_use]
    pub fn export_form_data(self) -> Option<crate::fdf::FormData> {
        forms::parse_acroform(&self.session.graph())
            .map(|form| crate::fdf::FormData::from_acroform(&form))
    }

    /// Every form-field **widget** on `page_index`, with its page-space
    /// `/Rect` as `[llx, lly, urx, ury]` — the query a shell hit-tests against
    /// to let an operator click a field on the canvas.
    ///
    /// The [`dimension_rects`](crate::edit::Dimensions::dimension_rects) shape, for widgets. Both
    /// answer "what is on this page, and where", and a shell that hit-tests one
    /// wants to hit-test the other with the same code.
    ///
    /// # Why this exists rather than leaving callers to `parse_acroform`
    ///
    /// A shell CAN derive this today, and the `pdfcer-gui` session was doing
    /// exactly that (2026-08-14) — parsing the entire `/AcroForm` field tree to
    /// obtain geometry it could ask for directly. That is a whole-form parse
    /// per hit-test, and worse, it makes every consumer re-implement the two
    /// details below. Neither is obvious, and getting either wrong fails
    /// *silently*.
    ///
    /// # Two details a hand-rolled version gets wrong
    ///
    /// **Corners are NORMALISED.** §7.9.5 permits `/Rect` in either corner
    /// order, and a shell that assumed `[min, min, max, max]` would simply
    /// never hit a widget written the other way round — no error, just a field
    /// that cannot be clicked. Same argument as `dimension_rects`.
    ///
    /// **`/P` is not consulted, and that is deliberate.** Widgets are found by
    /// walking THIS page's `/Annots`, not by filtering all widgets on their
    /// `/P`. `/P` is Optional (§12.5.2 Table 164) and frequently absent on
    /// widgets, so a `/P`-based filter would silently return nothing for a
    /// large class of real forms. `dimension_rects` compares `/P` because ce
    /// dimensions are pdfcer's own and always carry it; that asymmetry is a fact
    /// about the input, not an inconsistency.
    ///
    /// # Ordering
    ///
    /// `/Annots` array order — which is **paint order**, and (absent `/Tabs`)
    /// also the tab order. It is not `/AcroForm` `/Fields` order, and the two
    /// commonly differ. If you need field order, that is a different question
    /// with a different answer.
    ///
    /// Reads the session overlay, so a widget moved or created this session is
    /// reported at its current position.
    #[must_use]
    pub fn widget_rects(self, page_index: usize) -> Vec<(ObjId, [f64; 4])> {
        let Ok(slots) = self.session.page_slots() else {
            return Vec::new();
        };
        let Some(page_id) = slots.get(page_index).map(|s| s.id) else {
            return Vec::new();
        };
        let annots = crate::annot::page_annotations(&self.session.graph(), page_id);
        annots
            .iter()
            .filter(|a| a.subtype.as_slice() == b"Widget")
            .filter_map(|a| {
                let rect = a.rect?;
                Some((
                    a.id?,
                    [
                        rect.llx.min(rect.urx),
                        rect.lly.min(rect.ury),
                        rect.llx.max(rect.urx),
                        rect.lly.max(rect.ury),
                    ],
                ))
            })
            .collect()
    }

    /// **Copy a form field onto the field clipboard** (`Pass 167.0`).
    ///
    /// Returns a `FieldClip` holding everything the field IS — its type,
    /// flags, value, default value, appearance string, quadding, options,
    /// length limit, actions, accessibility name, every widget's rectangle,
    /// `/MK` colours, border, appearance streams, and the `/AcroForm` `/DR`
    /// font its `/DA` names — minus its identity (`/T`, `/Parent`, `/Kids`).
    ///
    /// The clip owns a **closure**, not pointers: it serialises with
    /// `FieldClip::to_bytes` and can be pasted into a different document, a
    /// different session, or a different run of the program. That is not a
    /// nicety — the operator copies fields between drawings, so a clipboard
    /// that only worked in-process would not cover the gesture.
    ///
    /// # Two refusals, and why they are here rather than at paste
    ///
    /// Both are conditions of the SOURCE, so refusing at copy costs one click
    /// instead of a placement gesture the operator then has to undo:
    ///
    /// - **A field with no widgets** (legal under Table 220 — a value-only
    ///   terminal) has nothing to place at a rectangle.
    /// - **A SIGNED signature field.** §12.7.4.5 makes a signature's `/V` a
    ///   byte-range assertion about *the document it was made in*; it cannot
    ///   travel. What would travel is the widget's baked `/AP` — the visible
    ///   *"signed by"* artwork — landing in a file nobody signed. pdfcer
    ///   declines to make that object. An **empty** `/Sig` field copies
    ///   normally, which is the useful half: it is how a signature block gets
    ///   onto the next drawing.
    ///
    /// # Errors
    ///
    /// [`EditError::NoInteractiveForm`] when the document has no `/AcroForm`;
    /// [`EditError::FieldNotFound`] when nothing bears `fqn`;
    /// [`EditError::FieldHasNoWidget`] and
    /// [`EditError::SignedFieldNotCopyable`] for the two refusals above;
    /// [`EditError::Clip`] when the field's closure exceeds
    /// [`MAX_CLIP_OBJECTS`](crate::formclip::MAX_CLIP_OBJECTS).
    pub fn copy_field(self, fqn: &str) -> Result<crate::formclip::FieldClip, EditError> {
        let form =
            forms::parse_acroform(&self.session.graph()).ok_or(EditError::NoInteractiveForm)?;
        let field = form
            .field_by_name(fqn)
            .ok_or_else(|| EditError::FieldNotFound {
                name: fqn.to_owned(),
            })?;
        copyable_field(field, fqn)?;
        let view = self.session.view();
        let mut closure = pdfcer_session::clip::Closure::new(&view);
        let mut clip = crate::formclip::build_field_clip(&mut closure, &view, &form, field)?;
        clip.objects = closure.objects;
        Ok(clip)
    }
}
