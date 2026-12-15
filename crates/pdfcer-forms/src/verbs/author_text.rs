//! `add_text_field` and `add_check_box` (ISO 32000-2 §12.7.4.2, §12.7.4.3).

use super::author_finish::*;
use super::author_kernel::*;
use super::author_spec::*;
use super::{FieldRefusal, FormEditError, FormHost};
use crate::forms_author::FieldPath;
use crate::{annot_author, forms};
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// Authors a text field (ISO 32000-1 12.7.4.3).
pub fn add_text_field<H: FormHost + ?Sized>(
    host: &mut H,
    spec: &NewTextField,
) -> Result<FieldAuthorOutcome, FormEditError> {
    // Checked BEFORE the preflight, so a refusal costs nothing and
    // nothing partial is staged.
    // (The later `place_new_field_deferred` refusal has already staged an
    // unreferenced appearance, which never reaches `state` or the file.)
    if let Some(reason) = spec.comb_conflict() {
        return Err(FormEditError::Authoring(
            FieldRefusal::CombPreconditionUnmet {
                name: spec.name.clone(),
                reason,
            },
        ));
    }
    let (page_id, slots, path, disclosures) = field_authoring_preflight(
        host.core_mut(),
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Text,
        None,
        &spec.tooltip,
    )?;

    // `None` is Acrobat's floor: Helvetica, size 0 (auto), black.
    if spec.appearance.is_some() && matches!(path, FieldPath::Terminal { .. }) {
        return Err(FormEditError::Authoring(
            FieldRefusal::FieldAppearanceOnMerge {
                name: spec.name.clone(),
            },
        ));
    }
    let style = creation_da(host.core(), spec.appearance.as_ref())?;
    let ap_write = stage_text_appearance(
        host.core_mut(),
        &style,
        spec.rect,
        &text_look(spec),
        spec.chrome.clone().with_border(spec.border),
    )?;
    let ap_id = ap_write.id;
    let at = Landing {
        page_id,
        slots: &slots,
    };

    // THE MERGE BRANCH. An existing same-type terminal gets ANOTHER
    // WIDGET, not another field: §12.7.3.2 makes two widgets sharing a
    // name two views of ONE field, sharing one `/V`. This is how a
    // reference number repeats in a header and how a check box appears on
    // every page — and it is a capability, not a tolerated degeneracy.
    if let FieldPath::Terminal { id, shape, .. } = path {
        let w = text_merge_widget(spec, page_id, ap_id);
        commit_merged(host, vec![ap_write], (id, shape), w, &at)?;
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures,
        });
    }

    // THE CREATE BRANCH. Any intermediate grouping nodes a dotted path
    // needs are created first, so the terminal can hang from the right
    // parent and carry only its OWN partial name.
    let (deepest, remaining) = vacant_path(path, &spec.name)?;
    let field_id = alloc_id(host.core_mut())?;
    let (parent_writes, parent, partial) =
        place_new_field_needing(host.core_mut(), deepest, &remaining, field_id, style.needs)?;
    let d = text_field_dict(spec, (page_id, ap_id), &style.da, &partial, parent);
    let objects = vec![ap_write, new_write(field_id, Object::Dict(d))];
    commit_placed(host, objects, parent_writes, field_id, &at)?;
    Ok(FieldAuthorOutcome {
        field_id,
        merged: false,
        disclosures,
    })
}

/// What a text field's appearance shows. A password field shows asterisks and keeps
/// no `/V`, exactly as a fill does (`fill_text_field`, §12.7.4.3 Table 228 bit 14).
fn text_look(spec: &NewTextField) -> TextLook {
    TextLook {
        shown: if spec.password {
            "*".repeat(spec.value.chars().count())
        } else {
            spec.value.clone()
        },
        multiline: spec.multiline,
        comb_len: spec
            .max_len
            .filter(|_| spec.comb)
            .and_then(|n| usize::try_from(n).ok()),
    }
}

/// The widget a second same-name text field adds to the existing field.
fn text_merge_widget(spec: &NewTextField, page_id: ObjId, ap_id: ObjId) -> Dict {
    let mut w = widget_base_dict(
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
    w
}

/// The MERGED field + widget dictionary of a new text field (§12.5.6.19).
fn text_field_dict(
    spec: &NewTextField,
    (page_id, ap_id): (ObjId, ObjId),
    da: &[u8],
    partial: &str,
    parent: Option<ObjId>,
) -> Dict {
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
        Object::String(encode_text_string(partial)),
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
    d.insert(Name::from(b"DA"), Object::String(da.to_vec()));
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
    d
}

/// Authors a check-box field (ISO 32000-1 12.7.4.2.3).
pub fn add_check_box<H: FormHost + ?Sized>(
    host: &mut H,
    spec: &NewCheckBox,
) -> Result<FieldAuthorOutcome, FormEditError> {
    // §12.7.4.2.3: `Off` names the off state, so it cannot also name the
    // on state — a box whose states share a name cannot express "ticked".
    if spec.on_state.trim().is_empty() || spec.on_state == "Off" {
        return Err(FormEditError::Authoring(
            FieldRefusal::CheckBoxOnStateInvalid {
                name: spec.on_state.clone(),
            },
        ));
    }
    // A check box is `/Btn` with neither `Radio` nor `Pushbutton`
    // (§12.7.4.2.1), and the KIND is part of merge compatibility: a radio
    // group is also `/FT /Btn`, and merging a check box into one would
    // give a single field widgets that disagree about whether they toggle
    // independently or exclusively.
    let (page_id, slots, path, disclosures) = field_authoring_preflight(
        host.core_mut(),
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
    let (off_write, on_write) = check_box_artwork(host.core_mut(), spec, &chrome)?;
    let (off_id, on_id) = (off_write.id, on_write.id);

    let d = check_box_widget(host.core(), spec, page_id, &chrome, (off_id, on_id));

    let objects = vec![off_write, on_write];
    let at = Landing {
        page_id,
        slots: &slots,
    };

    // THE MERGE BRANCH — the same box on a second page, sharing one
    // `/V`, which is what makes ticking it tick both.
    //
    // `/V` and `/AS` are removed from the incoming widget dict: the VALUE
    // belongs to the field (it is shared), and the merged field already
    // has one. `/AS` is re-derived per widget by `set_button_state`, and
    // seeding it here from this call's `--checked` would let a second add
    // silently change the state the first one set.
    if let FieldPath::Terminal { id, shape, .. } = path {
        let widget = merged_check_widget(host.core(), d, id);
        commit_merged(host, objects, (id, shape), widget, &at)?;
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures,
        });
    }

    let keys = FieldKeys {
        name: &spec.name,
        ft: b"Btn",
        flags: spec.field_flags(),
        needs: None,
    };
    let field_id = commit_new_field(host, &keys, path, (d, objects), &at)?;
    Ok(FieldAuthorOutcome {
        field_id,
        merged: false,
        disclosures,
    })
}

/// The check box widget-and-field dictionary: base keys, `/V`, `/AS`, `/AP` and `/MK`.
fn check_box_widget(
    core: &SessionCore,
    spec: &NewCheckBox,
    page_id: ObjId,
    chrome: &annot_author::WidgetChrome,
    (off_id, on_id): (ObjId, ObjId),
) -> Dict {
    let mut d = widget_base_dict(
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
        let mut mk = core.deref_dict(d.get(b"MK")).unwrap_or_default();
        mk.insert(
            Name::from(b"CA"),
            Object::String(vec![spec.style.mk_caption_char()]),
        );
        // The artwork's colours; no key when the operator named none.
        insert_mk_chrome(&mut mk, chrome);
        d.insert(Name::from(b"MK"), Object::Dict(mk));
    }
    d
}

/// Draws both state streams of a check box and stages them under fresh ids.
fn check_box_artwork(
    core: &mut SessionCore,
    spec: &NewCheckBox,
    chrome: &annot_author::WidgetChrome,
) -> Result<(ObjectWrite, ObjectWrite), FormEditError> {
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    let (off, on) = annot_author::build_check_box_appearances(w, h, spec.style, chrome.clone());
    let off_id = alloc_id(core)?;
    let on_id = alloc_id(core)?;
    let off_stream = stage_stream(core, off.ap_dict, &off.content);
    let on_stream = stage_stream(core, on.ap_dict, &on.content);
    Ok((new_write(off_id, off_stream), new_write(on_id, on_stream)))
}

/// The widget of a check box joining the existing field `id`.
fn merged_check_widget(core: &SessionCore, d: Dict, id: ObjId) -> Dict {
    let mut w = d;
    w.remove(b"V");
    w.remove(b"AS");
    let existing_state = core
        .value(id)
        .and_then(Object::as_dict)
        .and_then(|fd| fd.get(b"V"))
        .and_then(Object::as_name)
        .map_or_else(|| Name::from(b"Off"), |n| Name::from(n.as_bytes()));
    w.insert(Name::from(b"AS"), Object::Name(existing_state));
    w
}
