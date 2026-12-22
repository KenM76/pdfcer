//! `adopt_widget` / `adopt_preview` planning: every guard after the
//! session-level encryption and certification gates, the resolved outcome,
//! and the writes that would land. Side-effect free, so the preview and the
//! commit share one body.

use pdfcer_fonts::textstring::{decode_text_string, encode_text_string};
use pdfcer_forms::forms;
use pdfcer_forms::forms_author;
use pdfcer_forms::verbs::author_dr::{DrFonts, acroform_register_write};
use pdfcer_forms::verbs::{FieldRefusal, FormEditError, PasteRefusal};
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use crate::annot_outcome::AdoptOutcome;

/// Plan adopting `widget` as a top-level field named `name` (or its own `/T`).
///
/// # Errors
///
/// `NotAWidget`, `WidgetAlreadyOwned`, `FieldNameEmpty`,
/// `WidgetHasNoFieldIdentity`, a dotted or malformed partial name, and
/// `FieldNameTaken`, in that order of precedence.
pub fn adopt_plan(
    core: &SessionCore,
    widget: ObjId,
    name: Option<&str>,
    dr_fonts: &DrFonts,
) -> Result<(AdoptOutcome, Vec<ObjectWrite>), FormEditError> {
    let not_a_widget = || FieldRefusal::NotAWidget { id: widget.num };
    let Some(Object::Dict(mut dict)) = core.value(widget).cloned() else {
        return Err(not_a_widget().into());
    };
    if !matches!(dict.get(b"Subtype"), Some(Object::Name(n)) if n.as_bytes() == b"Widget") {
        return Err(not_a_widget().into());
    }

    // Ownership is read from the parsed `/AcroForm`: a registered merged
    // field-widget has no `/Parent` either, so only that side can tell.
    let form = forms::parse_acroform(core);
    if let Some(form) = &form
        && form
            .fields
            .iter()
            .any(|f| f.widgets.iter().any(|w| w.id == widget))
    {
        return Err(FieldRefusal::WidgetAlreadyOwned { id: widget.num }.into());
    }

    let existing = match dict.get(b"T") {
        Some(Object::String(bytes)) => Some(decode_text_string(bytes).text),
        _ => None,
    };
    let final_name = resolve_name(form.as_ref(), widget, name, existing.as_deref())?;

    let renamed = existing.as_deref() != Some(final_name.as_str());
    let mut objects = Vec::new();
    if renamed {
        dict.insert(
            Name::from(b"T"),
            Object::String(encode_text_string(&final_name)),
        );
        objects.push(ObjectWrite {
            id: widget,
            before: core.state.get(&widget).cloned(),
            after: Some(Object::Dict(dict.clone())),
        });
    }

    // `/FT` is read after any rename; absent is reported, not refused.
    let field_type = match dict.get(b"FT") {
        Some(Object::Name(n)) => Some(String::from_utf8_lossy(n.as_bytes()).into_owned()),
        _ => None,
    };

    let had_acroform = form.is_some();
    let (af, held) = acroform_register_write(core, widget, dr_fonts)?;
    objects.push(af);
    objects.extend(held);
    Ok((
        AdoptOutcome {
            field_id: widget,
            name: final_name,
            field_type,
            renamed,
            acroform_created: !had_acroform,
        },
        objects,
    ))
}

/// The name the adopted field will carry, refused when empty, absent,
/// malformed or already taken.
fn resolve_name(
    form: Option<&forms::AcroForm>,
    widget: ObjId,
    name: Option<&str>,
    existing: Option<&str>,
) -> Result<String, FormEditError> {
    let final_name = match (name, existing) {
        (Some(""), _) => return Err(FieldRefusal::FieldNameEmpty.into()),
        (Some(n), _) => n.to_owned(),
        (None, Some(t)) if !t.is_empty() => t.to_owned(),
        (None, _) => {
            return Err(FieldRefusal::WidgetHasNoFieldIdentity { id: widget.num }.into());
        }
    };

    // The name becomes a top-level `/T` verbatim, so a period (or any other
    // malformed partial) would author a field no resolver can address; the
    // whole-FQN collision test below cannot catch that.
    forms_author::validate_partial_name(&final_name)?;

    // §12.7.3.1: the fully qualified name is the identity; a top-level
    // field's FQN is its `/T`.
    if let Some(form) = form
        && (form
            .fields
            .iter()
            .any(|f| f.fully_qualified_name == final_name)
            || form
                .groups
                .iter()
                .any(|g| g.fully_qualified_name == final_name))
    {
        return Err(PasteRefusal::FieldNameTaken { name: final_name }.into());
    }
    Ok(final_name)
}
