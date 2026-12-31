//! Redrawing a button field's appearance streams after a property change,
//! and replacing artwork another producer drew (ISO 32000-1 §12.7.4.2).

use pdfcer_annot::verbs::ap_opacity;
use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_fonts::vartext::FontResource;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::button_look::{
    ButtonApPlan, ButtonLook, ButtonSlot, Redraw, StagedFont, build_button_states, quarter_of,
    stored_button_icon, stream_bytes_match,
};
use super::{FormEditError, appearance, pending::PendingWidgetEdit, turn, widget_opacity};
use crate::annot_author::{self, CheckBoxStateAppearance};
use crate::forms::{self, ButtonKind};

/// **Rebuild a `/Btn` field's appearance streams at their current
/// geometry** — check box, radio button and push button (`Pass 187.0`).
///
/// Returns `true` when every widget of the field was rebuilt, `false` when
/// nothing was (so the caller's stale-appearance disclosure or refusal
/// fires). Never rebuilds *some*: see the all-or-nothing note below.
///
/// # The ownership test, and why parsing is not it
///
/// A rebuild replaces the artwork in the file with pdfcer's rendering of
/// the same field. That is correct exactly when the artwork already IS
/// pdfcer's rendering, and a catastrophe otherwise — an Acrobat check box
/// with a company-styled tick would come back as pdfcer's two-line vector
/// check, silently, as a side effect of a drag.
///
/// So the test is the one `resize_annotation` already ships and
/// `set_markup_style` before it: **rebuild from the UNMODIFIED
/// geometry and compare BYTES.** Only an appearance pdfcer would have
/// drawn, at the size it is currently drawn at, is pdfcer's to redraw.
///
/// The tempting alternative — "does this look like a check box we could
/// draw?" — succeeds for every conforming check box in existence, which is
/// precisely the set this must not touch.
///
/// **The order is the whole trick.** The comparison is against the OLD
/// size (`widget.rect`), never the new one. Comparing a rebuild at the new
/// size against the bytes drawn at the old size would disagree every time
/// and would therefore refuse every resize — which is the same trap
/// `resize_annotation` documents at its own `dict`-versus-`updated` line.
///
/// # All-or-nothing across the field's widgets
///
/// A radio group is one field with N widgets and one shared artwork
/// language. Rebuilding the two pdfcer drew and leaving the third — the one
/// somebody restyled — would produce a group whose buttons no longer match
/// each other, from a gesture that named one of them. If any widget's
/// appearance is foreign, none is rebuilt and the caller says so.
///
/// # The opt-in past the ownership test
///
/// With `pending.replace_foreign_for(widget)`, a foreign push button,
/// check box or radio widget is not a refusal: its `/AP` is replaced whole with
/// pdfcer's artwork (`foreign_button`) and the result is
/// [`Redraw::Replaced`]. Only the edited widget can carry the opt-in, so
/// a field with other foreign widgets still refuses all-or-nothing.
///
/// # Errors
///
/// [`FormEditError::NotADictionary`] for a widget whose object is not a
/// dictionary; a `VarTextError` surfaced from the push-button caption
/// layout.
pub fn regen_button_appearance(
    core: &mut SessionCore,
    field: &forms::Field,
    objects: &mut Vec<ObjectWrite>,
    pending: &PendingWidgetEdit,
    // The `/DA` this command writes, if any. `field` may already carry it
    // (`edit_field` patches its snapshot), so the STORED `/DA` the
    // ownership test needs is re-read from the graph, which this command
    // has not written yet.
    staged: Option<&StagedFont>,
) -> Result<Redraw, FormEditError> {
    let Some(kind) = field.button_kind else {
        // `/FT /Btn` with no resolvable kind. Not pdfcer's to guess at.
        return Ok(Redraw::NotRebuilt);
    };
    let (stored_da, staged_da, fonts) = button_das(core, field, staged);
    let Some(slots) = button_slots(core, field, kind, pending, (stored_da, &fonts))? else {
        return Ok(Redraw::NotRebuilt);
    };

    // ---- pass 2: redraw each at its EFFECTIVE size.
    //
    // pdfcer's own streams are rewritten IN PLACE, under their existing
    // object ids, and the widget dictionary is not touched: `edit_widget`
    // has already staged a whole-dictionary write for this widget, and a
    // second one to the same object does not compose (its `after` is
    // built from the PRE-command dictionary and would discard the first).
    let mut changed = false;
    let mut replaced = false;
    for (widget, slot) in slots {
        let fallback = match &slot {
            ButtonSlot::Own(plan) => plan.caption.clone(),
            ButtonSlot::Foreign(_) => widget
                .caption
                .as_deref()
                .map(|b| decode_text_string(b).text)
                .unwrap_or_default(),
        };
        let redrawn = redraw_button(
            core,
            widget,
            kind,
            pending,
            &fallback,
            (staged_da.clone(), &fonts),
        )?;
        match slot {
            ButtonSlot::Own(plan) => {
                changed |= rewrite_button_slots(core, &plan.slots, redrawn, objects);
            }
            ButtonSlot::Foreign(on) => {
                replace_foreign_button(core, widget.id, on.as_deref(), redrawn, objects)?;
                replaced = true;
            }
        }
        // Each stream just written is drawn at the widget's `/CA`, as any
        // regenerated widget appearance is (ISO 32000-1 Table 170).
        widget_opacity::draw_widget_opacity(
            core,
            widget.id,
            widget_opacity::Untouched::Foreign,
            objects,
            &mut Vec::new(),
        )?;
    }
    Ok(if replaced {
        Redraw::Replaced
    } else if changed {
        Redraw::Rebuilt
    } else {
        Redraw::Unchanged
    })
}

/// The field's `/DA` as stored and as this command stages it, plus the
/// `/DR` fonts with any staged standard font added.
pub fn button_das(
    core: &SessionCore,
    field: &forms::Field,
    staged: Option<&StagedFont>,
) -> (Option<Vec<u8>>, Option<Vec<u8>>, Vec<FontResource>) {
    let stored_da = forms::parse_acroform(core)
        .and_then(|f| f.fields.into_iter().find(|f| f.id == field.id))
        .and_then(|f| f.default_appearance);
    let mut fonts = appearance::resolve_dr_fonts(core);
    let staged_da = match staged {
        Some(app) => {
            if !fonts.iter().any(|r| r.name == app.key) {
                fonts.push(app.font_resource());
            }
            Some(pdfcer_fonts::vartext::default_appearance_string(
                &app.key, app.size, app.color,
            ))
        }
        None => stored_da.clone(),
    };
    (stored_da, staged_da, fonts)
}

/// Pass 1 of [`regen_button_appearance`]: what to do with EVERY
/// widget, decided before anything is written, so a field whose third
/// widget is foreign does not leave the first two rebuilt. `None` means
/// at least one widget is neither pdfcer's nor replaceable.
pub fn button_slots<'f>(
    core: &SessionCore,
    field: &'f forms::Field,
    kind: forms::ButtonKind,
    pending: &PendingWidgetEdit,
    (stored_da, fonts): (Option<Vec<u8>>, &[FontResource]),
) -> Result<Option<Vec<(&'f forms::Widget, ButtonSlot)>>, FormEditError> {
    let mut slots = Vec::with_capacity(field.widgets.len());
    for widget in &field.widgets {
        let Some(old) = widget.rect else {
            return Ok(None);
        };
        let (w, h) = turn::turned_size(core, widget).unwrap_or((old.width(), old.height()));
        let plan = button_ap_plan(core, widget, kind, w, h, (stored_da.clone(), fonts))?;
        let slot = match plan {
            Some(plan) => ButtonSlot::Own(plan),
            None if pending.replace_foreign_for(widget.id) => {
                match foreign_on_state(widget, kind) {
                    Some(on) => ButtonSlot::Foreign(Some(on)),
                    None if kind == forms::ButtonKind::Push => ButtonSlot::Foreign(None),
                    None => return Ok(None),
                }
            }
            None => return Ok(None),
        };
        slots.push((widget, slot));
    }
    Ok(Some(slots))
}

/// Draw one button widget's states with what this command stages: its
/// rect, caption, colours and rotation, each falling back to the
/// widget's own. The `field.widgets` snapshot predates this command's
/// writes, so reading only it would redraw the OLD look (`G023`).
pub fn redraw_button(
    core: &SessionCore,
    widget: &forms::Widget,
    kind: forms::ButtonKind,
    pending: &PendingWidgetEdit,
    caption_fallback: &str,
    (da, fonts): (Option<Vec<u8>>, &[FontResource]),
) -> Result<Vec<annot_author::CheckBoxStateAppearance>, FormEditError> {
    let (w, h) = turn::turned_size(core, widget).unwrap_or_else(|| {
        pending
            .rect_for(widget.id)
            .or(widget.rect)
            .map_or((0.0, 0.0), |r| (r.width(), r.height()))
    });
    let caption = pending.caption_for(widget.id).unwrap_or(caption_fallback);
    let chrome = pending
        .chrome_for(widget.id)
        .unwrap_or_else(|| appearance::widget_chrome(core, widget));
    let quarter = quarter_of(pending.rotation_for(widget.id).or(widget.rotation));
    let icon = pending
        .icon_for(widget.id)
        .unwrap_or_else(|| stored_button_icon(core, widget.id));
    let mut states = build_button_states(
        kind,
        &ButtonLook {
            w,
            h,
            caption,
            chrome,
            quarter,
            da,
            fonts,
            icon,
        },
    )?;
    apply_free_turn(core, widget, quarter, &mut states);
    Ok(states)
}

/// Overwrite pdfcer's own appearance streams `slots` with `redrawn`, in
/// place. A state the redraw reproduces exactly is not rewritten — the
/// edited property is one the artwork does not draw from. Returns
/// whether anything was written.
pub fn rewrite_button_slots(
    core: &mut SessionCore,
    slots: &[ObjId],
    redrawn: Vec<annot_author::CheckBoxStateAppearance>,
    objects: &mut Vec<ObjectWrite>,
) -> bool {
    let mut changed = false;
    for (id, content) in slots.iter().zip(redrawn) {
        let before = core.state.get(id).cloned();
        let mut dict = content.ap_dict;
        appearance::bind_dr_fonts(core, &mut dict);
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(content.content.len()).unwrap_or(i64::MAX)),
        );
        // The look under the wrapper that draws the widget's opacity is what
        // the redraw reproduces; the wrapper itself is redrawn afterwards.
        if matches!(core.value(*id), Some(Object::Stream(old))
                if ap_opacity::opaque_look(core, old).map_or(old.dict == dict, |l| l.dict == dict))
            && stream_bytes_match(core, *id, &content.content)
        {
            continue;
        }
        changed = true;
        let span = core.stage_bytes(&content.content);
        objects.push(ObjectWrite {
            id: *id,
            before,
            after: Some(Object::Stream(Stream {
                dict,
                data_span: span,
            })),
        });
    }
    changed
}

/// One widget's rebuild plan: the appearance objects to overwrite, in the
/// order [`build_button_states`] returns their replacements, plus
/// the caption the existing artwork was drawn with.
///
/// `None` means **this widget's artwork is not pdfcer's** — a foreign `/AP`,
/// a missing one, a state dictionary of an unexpected shape, or bytes that
/// do not match what pdfcer draws for these properties at this size.
pub fn button_ap_plan(
    core: &SessionCore,
    widget: &forms::Widget,
    kind: forms::ButtonKind,
    w: f64,
    h: f64,
    (da, fonts): (Option<Vec<u8>>, &[FontResource]),
) -> Result<Option<ButtonApPlan>, FormEditError> {
    // The ownership test draws with the widget's properties **as
    // stored**, never with the ones this command is staging. It is asking
    // "are these bytes pdfcer's own artwork?", and a comparison against a
    // value nobody has written yet answers "no" for every button whose
    // value is being changed — which would make that edit the one that can
    // never take. `Pass 308.0` for the colours; `Pass 308.5` adds the
    // rotation on the same reasoning, and the requester flagged the trap
    // before the code was written.
    // The widget's properties AS STORED — never the ones this command is
    // staging. See [`ButtonLook`] for what goes wrong in each direction.
    let stored = |widget: &forms::Widget, chrome, caption| ButtonLook {
        w,
        h,
        caption,
        chrome,
        quarter: quarter_of(widget.rotation),
        da: da.clone(),
        fonts,
        icon: stored_button_icon(core, widget.id),
    };
    let Some(Object::Dict(dict)) = core.value(widget.id) else {
        return Err(FormEditError::NotADictionary {
            id: widget.id,
            key: "AP",
        });
    };
    let Some(Object::Dict(ap)) = dict.get(b"AP").map(|o| core.resolve(o).clone()) else {
        return Ok(None);
    };
    let Some(n) = ap.get(b"N") else {
        return Ok(None);
    };
    let caption = widget
        .caption
        .as_deref()
        .map(|b| decode_text_string(b).text)
        .unwrap_or_default();

    match kind {
        forms::ButtonKind::Push => {
            // `/AP` `/N` is a single stream (§12.7.4.2.2 — a push button
            // has no states because it has no value).
            let Some(id) = n.as_reference() else {
                return Ok(None);
            };
            let expected = build_button_states(
                kind,
                &stored(widget, appearance::widget_chrome(core, widget), &caption),
            )?;
            let Some(first) = expected.first() else {
                return Ok(None);
            };
            if !stream_bytes_match(core, id, &first.content) {
                return Ok(None);
            }
            Ok(Some(ButtonApPlan {
                slots: vec![id],
                caption,
            }))
        }
        forms::ButtonKind::Check | forms::ButtonKind::Radio => {
            // `/AP` `/N` is a SUB-DICTIONARY keyed by state name
            // (§12.7.4.2.3). pdfcer always writes exactly two entries —
            // `Off` and one on-state — so anything else is another
            // producer's, including the legal case of an on-state with no
            // `Off` (which pdfcer deliberately never emits, so that an
            // unticked box still shows its border).
            let Some(states) = core.resolve(n).as_dict().cloned() else {
                return Ok(None);
            };
            if states.0.len() != 2 {
                return Ok(None);
            }
            let Some(off_id) = states.get(b"Off").and_then(Object::as_reference) else {
                return Ok(None);
            };
            let Some(on_id) = states
                .0
                .iter()
                .find(|(k, _)| k.0 != b"Off")
                .and_then(|(_, v)| v.as_reference())
            else {
                return Ok(None);
            };
            let expected = build_button_states(
                kind,
                &stored(widget, appearance::widget_chrome(core, widget), &caption),
            )?;
            let [off, on] = expected.as_slice() else {
                return Ok(None);
            };
            if !stream_bytes_match(core, off_id, &off.content)
                || !stream_bytes_match(core, on_id, &on.content)
            {
                return Ok(None);
            }
            Ok(Some(ButtonApPlan {
                slots: vec![off_id, on_id],
                caption,
            }))
        }
    }
}

/// Give freshly built button states a turned widget's `/Matrix`.
pub fn apply_free_turn(
    core: &SessionCore,
    widget: &forms::Widget,
    quarter: i64,
    states: &mut [CheckBoxStateAppearance],
) {
    if turn::free_turn(core, widget).is_none() {
        return;
    }
    if let Some(m) = turn::redraw_matrix(core, widget, quarter) {
        for state in states {
            state
                .ap_dict
                .insert(Name::from(b"Matrix"), turn::matrix_object(m));
        }
    }
}

/// The on-state name a foreign check box or radio widget's replacement is
/// keyed by, or `None` when it cannot be named unambiguously.
///
/// The single non-`Off` key of `/AP /N`; with none, a non-`Off` `/AS`.
/// Several on-states (a widget that can show more than one value) are not
/// pdfcer's two-state shape, so they are not replaced.
#[must_use]
pub fn foreign_on_state(widget: &forms::Widget, kind: ButtonKind) -> Option<Vec<u8>> {
    if kind == ButtonKind::Push {
        return None;
    }
    match widget.on_states.as_slice() {
        [one] => Some(one.clone()),
        [] => widget
            .appearance_state
            .clone()
            .filter(|s| !s.is_empty() && s.as_slice() != b"Off"),
        _ => None,
    }
}

/// Stage `redrawn` (`[off, on]`, or a push button's `[plate]` when `on` is
/// `None`) as new streams and point `widget_id`'s `/AP` at them, replacing
/// the whole `/AP`.
///
/// Patches the widget write this command has already staged, if any: a
/// second whole-dictionary write to the same object would discard the first
/// one's edits.
///
/// # Errors
///
/// [`FormEditError::ObjectNumbersExhausted`]; [`FormEditError::NotADictionary`]
/// for a widget whose object is not a dictionary.
pub fn replace_foreign_button(
    core: &mut SessionCore,
    widget_id: ObjId,
    on: Option<&[u8]>,
    redrawn: Vec<CheckBoxStateAppearance>,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), FormEditError> {
    let mut states = Dict::default();
    let mut single = None;
    let names: Vec<&[u8]> = on.map_or_else(Vec::new, |on| vec![b"Off".as_slice(), on]);
    for (i, content) in redrawn.into_iter().enumerate() {
        let number = core
            .alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?;
        let id = ObjId::new(number, 0);
        let mut dict = content.ap_dict;
        appearance::bind_dr_fonts(core, &mut dict);
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(content.content.len()).unwrap_or(i64::MAX)),
        );
        let span = core.stage_bytes(&content.content);
        objects.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Stream(Stream {
                dict,
                data_span: span,
            })),
        });
        match names.get(i) {
            Some(name) => states.insert(Name(name.to_vec()), Object::Reference(id)),
            None => single = Some(Object::Reference(id)),
        }
    }
    let mut ap = Dict::default();
    ap.insert(Name::from(b"N"), single.unwrap_or(Object::Dict(states)));
    if let Some(Object::Dict(existing)) = objects
        .iter_mut()
        .find(|w| w.id == widget_id)
        .and_then(|w| w.after.as_mut())
    {
        existing.insert(Name::from(b"AP"), Object::Dict(ap));
        return Ok(());
    }
    let Some(Object::Dict(dict)) = core.value(widget_id) else {
        return Err(FormEditError::NotADictionary {
            id: widget_id,
            key: "AP",
        });
    };
    let mut updated = dict.clone();
    updated.insert(Name::from(b"AP"), Object::Dict(ap));
    objects.push(ObjectWrite {
        id: widget_id,
        before: core.state.get(&widget_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    Ok(())
}
