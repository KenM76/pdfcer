//! Field format, validation and calculation scripts: `/AA` `/F` + `/K`,
//! `/V`, `/C` and the AcroForm `/CO` order (ISO 32000-1 §12.6.3, §12.7.3).

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{FormEditError, acroform_write, check_certification, refuse_if_encrypted};
use crate::field_action::{CalcOrderChange, FieldScriptChange};
use crate::form_script::{
    AdvisoryHelper, CalcHelper, FormatHelper, ScriptClass, Trigger, classify, emit,
};

/// Workspace-internal body of `FormsMut::set_field_format`.
///
/// # Errors
///
/// As that verb.
pub fn set_field_format<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    helper: Option<FormatHelper>,
) -> Result<FieldScriptChange, FormEditError> {
    refuse_if_encrypted(host.core())?;
    set_field_script(host, fqn, Trigger::Format, helper.map(ScriptClass::Format))
}

/// Workspace-internal body of `FormsMut::set_field_validation`.
///
/// # Errors
///
/// As that verb.
pub fn set_field_validation<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    helper: Option<AdvisoryHelper>,
) -> Result<FieldScriptChange, FormEditError> {
    refuse_if_encrypted(host.core())?;
    set_field_script(
        host,
        fqn,
        Trigger::Validate,
        helper.map(ScriptClass::Advisory),
    )
}

/// Workspace-internal body of `FormsMut::set_field_calculation`.
///
/// # Errors
///
/// As that verb.
pub fn set_field_calculation<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    helper: Option<CalcHelper>,
) -> Result<FieldScriptChange, FormEditError> {
    refuse_if_encrypted(host.core())?;
    set_field_script(
        host,
        fqn,
        Trigger::Calculate,
        helper.map(ScriptClass::Calculate),
    )
}

/// The one implementation behind the three `set_field_*` verbs.
///
/// One function rather than three, on R92's reasoning: the preflight, the
/// `/AA` patch, the displaced-script disclosure and the commit are
/// identical for all three triggers, and three copies would be three
/// chances for one of them to stop refusing something the others refuse.
/// What differs — the keystroke pair, the `/CO` entry — is switched on the
/// trigger in one place each, where the difference is visible.
fn set_field_script<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    trigger: Trigger,
    class: Option<ScriptClass>,
) -> Result<FieldScriptChange, FormEditError> {
    let core = host.core();

    refuse_if_encrypted(core)?;
    check_certification(core)?;

    // Emitted BEFORE anything is resolved, so an unwritable helper costs
    // nothing. The only reachable case is a `Keystroke` handed to the
    // validate verb -- see `form_script::emit`.
    let js = match &class {
        Some(c) => Some(
            emit::emit(c).map_err(|why| FormEditError::FieldScriptNotEmittable {
                name: fqn.to_owned(),
                why: why.describe(),
            })?,
        ),
        None => None,
    };

    let Some(form) = crate::forms::parse_acroform(core) else {
        return Err(FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    let Some(field) = form
        .fields
        .iter()
        .find(|f| f.fully_qualified_name == fqn)
        .cloned()
    else {
        return Err(FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };

    // The KIND gate. pdfcer is authoring this rule rather than restating
    // one -- ISO 32000-1 gives every field type an `/AA` and says nothing
    // about which helper may sit on which kind. The constraint is
    // Acrobat's, sourced to
    // `Acrobat_Features/forms__format_validate_calculate_tab_availability.md`.
    //
    // A LIST BOX is the one worth reading twice: it is a `/Ch` exactly as
    // a combo box is, and it carries NONE of the three.
    if let Some((article, kind)) = script_tab_refusal(&field) {
        return Err(FormEditError::FieldScriptWrongFieldType {
            name: fqn.to_owned(),
            article,
            kind,
            trigger: trigger.token(),
        });
    }

    // Every operand must name a terminal field. Checked before any write,
    // so a bad calculation changes nothing.
    check_operands(&form, fqn, class.as_ref())?;

    // `/AA` lives on the FIELD dictionary (§12.7.4 Table 228), not on the
    // widget -- which is where `set_button_action`'s `/A` goes, and the
    // difference is real for a Shape-B field whose widgets are separate
    // objects. `form_script::inventory` reads it off the field, so this
    // writes where that reads.
    let Some(Object::Dict(dict)) = core.value(field.id) else {
        return Err(FormEditError::NotADictionary {
            id: field.id,
            key: "AA",
        });
    };
    let mut updated = dict.clone();
    let mut aa = updated
        .get(b"AA")
        .map(|o| core.resolve(o).clone())
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();

    // What is being displaced, classified rather than merely noted: a
    // shell asking "replace this?" needs to know whether it is about to
    // delete somebody's unreadable code or pdfcer's own last answer.
    let replaced = classify_aa_entry(core, &aa, trigger);

    match &js {
        Some(text) => {
            aa.insert(
                Name::from(trigger.key()),
                Object::Dict(javascript_action(text)),
            );
        }
        None => {
            aa.remove(trigger.key());
        }
    }

    // The keystroke pair, written and removed with the format it belongs
    // to. See `set_field_format`.
    let keystroke_paired = trigger == Trigger::Format;
    if keystroke_paired {
        match &class {
            Some(ScriptClass::Format(f)) => {
                aa.insert(
                    Name::from(Trigger::Keystroke.key()),
                    Object::Dict(javascript_action(&emit::keystroke_twin(f))),
                );
            }
            _ => {
                aa.remove(Trigger::Keystroke.key());
            }
        }
    }

    // An `/AA` with nothing left in it goes with the last entry -- a field
    // that never had one should not keep an empty dictionary it gained and
    // lost (R33, and the same rule `/MK` follows since `Pass 308.1`).
    if aa.is_empty() {
        updated.remove(b"AA");
    } else {
        updated.insert(Name::from(b"AA"), Object::Dict(aa));
    }

    let mut objects = vec![ObjectWrite {
        id: field.id,
        before: core.state.get(&field.id).cloned(),
        after: Some(Object::Dict(updated)),
    }];

    let calculation_order = if trigger == Trigger::Calculate {
        Some(patch_calculation_order(
            core,
            field.id,
            class.is_some(),
            &mut objects,
        )?)
    } else {
        None
    };

    apply::commit(
        host,
        Command {
            kind: CommandKind::SetFieldScript {
                trigger: trigger.token(),
                removed: class.is_none(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );

    Ok(FieldScriptChange {
        name: fqn.to_owned(),
        trigger: trigger.token(),
        replaced,
        applied: class,
        keystroke_paired,
        calculation_order,
    })
}

/// A `/S /JavaScript` action dictionary carrying `js` (§12.6.4.16).
///
/// The `/JS` value is a **literal string of raw bytes**, which is the form
/// `form_script::inventory` reads back as
/// `ScriptSource::LiteralString`. Deliberately NOT through
/// `encode_text_string`: a UTF-16BE BOM is not valid script text, and the
/// classifier would see a `Custom` script where pdfcer had just written a
/// helper it knows.
fn javascript_action(js: &[u8]) -> Dict {
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), Object::Name(Name::from(b"Action")));
    d.insert(Name::from(b"S"), Object::Name(Name::from(b"JavaScript")));
    d.insert(Name::from(b"JS"), Object::String(js.to_vec()));
    d
}

/// Classify whatever `/AA` entry `trigger` already holds, for the
/// displaced-script disclosure.
///
/// `None` for an absent entry and for one that is not a `/S /JavaScript`
/// action at all — a `/SubmitForm` on `/K` is a real and common thing, and
/// reporting it as a displaced *script* would be wrong about what it is.
fn classify_aa_entry(core: &SessionCore, aa: &Dict, trigger: Trigger) -> Option<ScriptClass> {
    let graph = core;
    let action = aa.get(trigger.key()).map(|o| graph.resolve(o))?.as_dict()?;
    if action.get(b"S").and_then(Object::as_name)?.as_bytes() != b"JavaScript" {
        return None;
    }
    // The literal-string form only. A `/JS` stream is legal (§12.6.4.16)
    // and is read elsewhere; here an unreadable prior entry is reported as
    // `Custom`, which is the honest answer for "something was there and
    // pdfcer will not claim to know what".
    let js = match action.get(b"JS").map(|o| graph.resolve(o)) {
        Some(Object::String(bytes)) => bytes.clone(),
        Some(_) => return Some(ScriptClass::Custom),
        None => return None,
    };
    Some(classify(&js, trigger))
}

/// Append to or prune from the AcroForm `/CO` array, returning what
/// happened.
///
/// Mirrors the two existing sites — the paste path's append and the delete
/// path's prune — through `acroform_write`, so there is one whole-dict
/// write to the AcroForm per command. Two would not compose: the second's
/// `before` is built from the pre-command dictionary, so it would discard
/// the first.
fn patch_calculation_order(
    core: &SessionCore,
    field_id: ObjId,
    setting: bool,
    objects: &mut Vec<ObjectWrite>,
) -> Result<CalcOrderChange, FormEditError> {
    let mut out = CalcOrderChange {
        position: None,
        entries: 0,
        array_created: false,
        array_removed: false,
        appended_at_end: false,
    };
    let writes = acroform_write(core, &mut |af| {
        let existing: Option<Vec<Object>> = match af.get(b"CO") {
            Some(Object::Array(a)) => Some(a.clone()),
            _ => None,
        };
        let had = existing.is_some();
        let mut co = existing.unwrap_or_default();
        // Idempotent in both directions: a field already in `/CO` is not
        // added twice, and one that is not in it is not "removed".
        let at = co.iter().position(|o| o.as_reference() == Some(field_id));
        if setting {
            if at.is_none() {
                co.push(Object::Reference(field_id));
                out.appended_at_end = true;
                out.array_created = !had;
            }
        } else if let Some(i) = at {
            co.remove(i);
        }
        out.position = co.iter().position(|o| o.as_reference() == Some(field_id));
        out.entries = co.len();
        if co.is_empty() {
            out.array_removed = had;
            af.remove(b"CO");
        } else {
            af.insert(Name::from(b"CO"), Object::Array(co));
        }
    })?;
    objects.extend(writes);
    Ok(out)
}

/// Whether this field's KIND bars it from carrying a format, validate or
/// calculate script — and the words to say so with.
///
/// `None` means it may. Text fields and **combo** choice fields carry all
/// three; everything else carries none. Sourced to
/// `Acrobat_Features/forms__format_validate_calculate_tab_availability.md`.
///
/// ⚠ **Two capabilities Acrobat exposes under other names are refused
/// here, knowingly.** A signature field's Format slot survives as its
/// *Signed* script — *"run this when signed"*, a different verb wearing the
/// same dictionary key — and a barcode's Calculate slot survives as its
/// Value script. pdfcer models neither, so refusing is honest today; if
/// either is asked for it is a new verb, not a widened gate.
fn script_tab_refusal(field: &crate::forms::Field) -> Option<(&'static str, &'static str)> {
    match field.field_type {
        Some(crate::forms::FieldType::Text) => None,
        Some(crate::forms::FieldType::Choice) => {
            if field.flags.has(crate::forms::FieldFlags::COMBO) {
                None
            } else {
                // Not a guess, and the guess everyone makes is the
                // opposite: a list box is a `/Ch` exactly as a combo box
                // is, and Acrobat offers it none of the three.
                Some(("a", "list box"))
            }
        }
        Some(crate::forms::FieldType::Button) => Some(match field.button_kind {
            Some(crate::forms::ButtonKind::Check) => ("a", "check box"),
            Some(crate::forms::ButtonKind::Radio) => ("a", "radio button"),
            _ => ("a", "push button"),
        }),
        Some(crate::forms::FieldType::Signature) => Some(("a", "signature field")),
        None => Some(("a", "grouping node, not a terminal field")),
    }
}

/// Refuse a simple calculation naming an operand that is not a terminal
/// field of `form`: such an operand contributes zero, and a total missing an
/// operand is wrong rather than approximate.
fn check_operands(
    form: &crate::forms::AcroForm,
    fqn: &str,
    class: Option<&ScriptClass>,
) -> Result<(), FormEditError> {
    let Some(ScriptClass::Calculate(CalcHelper::Simple { operands, .. })) = class else {
        return Ok(());
    };
    for operand in operands {
        let why = match form
            .fields
            .iter()
            .find(|f| f.fully_qualified_name.as_bytes() == operand.as_slice())
        {
            None => "is not a field in this document",
            Some(f) if f.field_type.is_none() => "is a grouping node, not a terminal field",
            Some(_) => continue,
        };
        return Err(FormEditError::FieldScriptOperandUnusable {
            name: fqn.to_owned(),
            operand: String::from_utf8_lossy(operand).into_owned(),
            why,
        });
    }
    Ok(())
}
