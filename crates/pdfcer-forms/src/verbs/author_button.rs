//! `add_radio_button` and `add_push_button` (ISO 32000-2 §12.7.4.2).

use super::author_finish::*;
use super::author_kernel::*;
use super::author_spec::*;
use super::fill::set_button_state;
use super::{FieldRefusal, FormEditError, FormHost};
use crate::forms_author::{FieldPath, FieldShape};
use crate::{annot_author, forms};
use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;
use pdfcer_session::{checkpoint, fold};

/// Authors one radio-button widget of a group (ISO 32000-1 12.7.4.2.4).
pub fn add_radio_button<H: FormHost + ?Sized>(
    host: &mut H,
    spec: &NewRadioButton,
) -> Result<FieldAuthorOutcome, FormEditError> {
    // §12.7.4.2.3 reserves `Off`; a member exporting it could never be
    // told apart from the group being empty.
    if spec.export_value.trim().is_empty() || spec.export_value == "Off" {
        return Err(FormEditError::Authoring(
            FieldRefusal::CheckBoxOnStateInvalid {
                name: spec.export_value.clone(),
            },
        ));
    }
    let (page_id, slots, path, mut disclosures) = field_authoring_preflight(
        host.core_mut(),
        &spec.name,
        spec.rect,
        spec.page_index,
        forms::FieldType::Button,
        Some(forms::ButtonKind::Radio),
        &spec.tooltip,
    )?;
    // `Pass 308.1`: the same chrome the `/MK` below is written from.
    let chrome = spec.chrome.clone().with_border(spec.border);
    let (off_write, on_write) = radio_artwork(host.core_mut(), spec, &chrome)?;
    let (off_id, on_id) = (off_write.id, on_write.id);

    let mut d = radio_widget(spec, page_id, &chrome, (off_id, on_id));
    let objects = vec![off_write, on_write];
    let at = Landing {
        page_id,
        slots: &slots,
    };

    // ---- THE MERGE BRANCH: joining an existing group ----
    if let FieldPath::Terminal { id, shape, .. } = path {
        radio_merge_checks(host.core(), spec, id, &mut disclosures)?;
        merge_radio_widget(host, spec, objects, (id, shape), d, &at)?;
        return Ok(FieldAuthorOutcome {
            field_id: id,
            merged: true,
            disclosures,
        });
    }

    let state = if spec.selected {
        Name::from(spec.export_value.as_bytes())
    } else {
        Name::from(b"Off")
    };
    d.insert(Name::from(b"V"), Object::Name(state.clone()));
    d.insert(Name::from(b"AS"), Object::Name(state));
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

/// Draws both radio state streams and stages them under fresh ids.
fn radio_artwork(
    core: &mut SessionCore,
    spec: &NewRadioButton,
    chrome: &annot_author::WidgetChrome,
) -> Result<(ObjectWrite, ObjectWrite), FormEditError> {
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    let (off, on) = annot_author::build_radio_button_appearances(w, h, spec.style, chrome.clone());
    let off_id = alloc_id(core)?;
    let on_id = alloc_id(core)?;
    let off_stream = stage_stream(core, off.ap_dict, &off.content);
    let on_stream = stage_stream(core, on.ap_dict, &on.content);
    Ok((new_write(off_id, off_stream), new_write(on_id, on_stream)))
}

/// The radio widget dictionary: base keys, `/AP` and `/MK`.
fn radio_widget(
    spec: &NewRadioButton,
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
        insert_mk_chrome(&mut mk, chrome);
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

    d
}

/// Refuses a member that cannot join the existing group `id` and records a flag disagreement.
fn radio_merge_checks(
    core: &SessionCore,
    spec: &NewRadioButton,
    id: ObjId,
    disclosures: &mut FieldAuthorDisclosures,
) -> Result<(), FormEditError> {
    let existing = radio_group_state(core, id, &spec.name)?;

    // Decision 020 §8.3: a positional-`/Opt` group cannot be extended,
    // because pdfcer does not write `/Opt` and cannot compute what
    // index a new member would occupy.
    if existing.positional_opt {
        return Err(FormEditError::Authoring(
            FieldRefusal::RadioGroupUsesPositionalOpt {
                fqn: spec.name.clone(),
            },
        ));
    }
    // Members are told apart by export value alone, unless the group
    // was deliberately created to select in unison.
    if !existing.in_unison
        && existing
            .on_states
            .iter()
            .any(|s| s == spec.export_value.as_bytes())
    {
        return Err(FormEditError::Authoring(
            FieldRefusal::RadioExportValueTaken {
                fqn: spec.name.clone(),
                state: spec.export_value.clone(),
            },
        ));
    }
    // The group's flags stand; a disagreement is reported, not applied
    // — see `FieldAuthorDisclosures::group_flags_ignored`.
    if spec.no_toggle_to_off != existing.no_toggle_to_off
        || spec.radios_in_unison != existing.in_unison
    {
        disclosures.group_flags_ignored = true;
    }

    Ok(())
}

/// Writes the member as a new widget of the group and commits; a selecting member
/// then re-points the group, as one command.
fn merge_radio_widget<H: FormHost + ?Sized>(
    host: &mut H,
    spec: &NewRadioButton,
    mut objects: Vec<ObjectWrite>,
    (id, shape): (ObjId, FieldShape),
    d: Dict,
    at: &Landing<'_>,
) -> Result<(), FormEditError> {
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
        merge_widget_into_field(host.core_mut(), id, shape, widget, at.page_id, at.slots)?;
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
    let before = checkpoint::checkpoint(host.core());
    commit_add_field(host, objects);
    if spec.selected {
        if let Err(e) = set_button_state(host, &spec.name, &spec.export_value) {
            checkpoint::abandon(host, before);
            return Err(e);
        }
        fold::coalesce(host, 2, CommandKind::AddFormField);
    }
    Ok(())
}

/// Authors a push-button field (ISO 32000-1 12.7.4.2.2).
pub fn add_push_button<H: FormHost + ?Sized>(
    host: &mut H,
    spec: &NewPushButton,
) -> Result<FieldAuthorOutcome, FormEditError> {
    let (page_id, slots, path, disclosures) = field_authoring_preflight(
        host.core_mut(),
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

    let (da, ap_write) = push_button_artwork(host.core_mut(), spec)?;
    let d = push_button_widget(spec, page_id, da, ap_write.id);
    let objects = vec![ap_write];
    let at = Landing {
        page_id,
        slots: &slots,
    };

    // THE MERGE BRANCH. Nothing is stripped from the incoming widget —
    // see the doc comment. `/Ff` stays on the field, so a second add's
    // `--read-only` does not silently re-flag the existing button; that
    // is the same rule the radio group's flags follow.
    if let FieldPath::Terminal { id, shape, .. } = path {
        commit_merged(host, objects, (id, shape), d, &at)?;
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

/// Draws the push-button plate and stages it; returns the `/DA` and the stream write.
fn push_button_artwork(
    core: &mut SessionCore,
    spec: &NewPushButton,
) -> Result<(Vec<u8>, ObjectWrite), FormEditError> {
    let (w, h) = (spec.rect.urx - spec.rect.llx, spec.rect.ury - spec.rect.lly);
    // Auto-size (`0 Tf`), so the caption fits whatever plate the operator
    // drew rather than the operator having to size the plate around a
    // fixed caption. The chosen size is reported by the builder and is a
    // disclosed default (VT1), never a silent computed value.
    let da = pdfcer_fonts::vartext::default_appearance_string(
        b"Helv",
        0.0,
        pdfcer_fonts::vartext::TextColor::Gray(0.0),
    );
    let resources = [pdfcer_fonts::vartext::FontResource {
        name: b"Helv".to_vec(),
        font: pdfcer_fonts::fontdata::Std14::Helvetica,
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

    let ap_id = alloc_id(core)?;
    let ap_stream = stage_stream(core, appearance.ap_dict, &appearance.content);
    Ok((da, new_write(ap_id, ap_stream)))
}

/// The push-button widget-and-field dictionary: base keys, `/DA`, `/MK` and `/AP`.
fn push_button_widget(spec: &NewPushButton, page_id: ObjId, da: Vec<u8>, ap_id: ObjId) -> Dict {
    let mut d = widget_base_dict(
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

    d
}
