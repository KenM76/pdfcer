//! Read-only form-field queries and the field-copy half of copy/paste
//! (ISO 32000-1 §12.7.3, §12.7.4).

use std::collections::BTreeSet;

use pdfcer_annot::annot::page_annotations;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree;
use pdfcer_session::clip::{ClipError, Closure};
use pdfcer_session::session::SessionCore;

use super::author_outcome::FieldDefaults;
use super::{FormEditError, PasteRefusal};
use crate::fdf::FormData;
use crate::formclip::{FieldClip, FieldClipSet, MAX_CLIP_SET_FIELDS, build_field_clip};
use crate::forms::{self, ButtonKind, FieldType};

/// Refuse a field a clip cannot carry: one with no widget, or a signed
/// signature field.
///
/// # Errors
///
/// [`FormEditError::FieldHasNoWidget`] and
/// [`FormEditError::SignedFieldNotCopyable`].
pub fn copyable_field(field: &forms::Field, fqn: &str) -> Result<(), FormEditError> {
    if field.widgets.is_empty() {
        return Err(FormEditError::FieldHasNoWidget {
            name: fqn.to_owned(),
        });
    }
    if field.field_type == Some(FieldType::Signature) && field.value.is_present() {
        return Err(FormEditError::SignedFieldNotCopyable {
            name: fqn.to_owned(),
        });
    }
    Ok(())
}

/// The copyable properties of the field `source`.
///
/// # Errors
///
/// [`FormEditError::FieldNotFound`] when there is no form or no such field.
pub fn field_defaults(core: &SessionCore, source: &str) -> Result<FieldDefaults, FormEditError> {
    let not_found = || FormEditError::FieldNotFound {
        name: source.to_owned(),
    };
    let form = forms::parse_acroform(core).ok_or_else(not_found)?;
    let field = form
        .fields
        .iter()
        .find(|f| f.fully_qualified_name == source)
        .ok_or_else(not_found)?;
    let mut on_state = None;
    let mut on_state_ambiguous = false;
    if matches!(field.button_kind, Some(ButtonKind::Check)) {
        let mut states = field.widgets.iter().filter_map(|w| w.on_states.first());
        on_state = states.next().cloned();
        on_state_ambiguous = states.any(|s| Some(s) != on_state.as_ref());
    }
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

/// Every field's value in the shape FDF/XFDF/CSV export reads; `None` with
/// no `/AcroForm`.
#[must_use]
pub fn export_form_data(core: &SessionCore) -> Option<FormData> {
    forms::parse_acroform(core).map(|form| FormData::from_acroform(&form))
}

/// Each widget on `page_index` with its normalised rectangle; empty when the
/// page does not exist.
#[must_use]
pub fn widget_rects(core: &SessionCore, page_index: usize) -> Vec<(ObjId, [f64; 4])> {
    let Ok(slots) = page_tree::page_slots(core) else {
        return Vec::new();
    };
    let Some(page_id) = slots.get(page_index).map(|s| s.id) else {
        return Vec::new();
    };
    page_annotations(core, page_id)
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

fn clip_refusal(e: ClipError) -> FormEditError {
    PasteRefusal::Clip(e).into()
}

/// Copy the field `fqn` with the objects it needs.
///
/// # Errors
///
/// No form, no such field, a field with no widget, a signed signature, or a
/// clip refusal.
pub fn copy_field(core: &SessionCore, fqn: &str) -> Result<FieldClip, FormEditError> {
    let form = forms::parse_acroform(core).ok_or(FormEditError::NoInteractiveForm)?;
    let field = form
        .field_by_name(fqn)
        .ok_or_else(|| FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        })?;
    copyable_field(field, fqn)?;
    let view = core.view();
    let mut closure = Closure::new(&view);
    let mut clip = build_field_clip(&mut closure, &view, &form, field).map_err(clip_refusal)?;
    clip.objects = closure.objects;
    Ok(clip)
}

/// Copy several fields into one clip set sharing one object closure.
///
/// # Errors
///
/// As [`copy_field`], plus [`ClipError::ClipTooLarge`] past
/// [`MAX_CLIP_SET_FIELDS`].
pub fn copy_fields(core: &SessionCore, fqns: &[&str]) -> Result<FieldClipSet, FormEditError> {
    let mut seen = BTreeSet::new();
    let wanted: Vec<&str> = fqns.iter().copied().filter(|f| seen.insert(*f)).collect();
    if wanted.len() > MAX_CLIP_SET_FIELDS {
        return Err(clip_refusal(ClipError::ClipTooLarge {
            found: wanted.len(),
            limit: MAX_CLIP_SET_FIELDS,
        }));
    }
    let form = forms::parse_acroform(core).ok_or(FormEditError::NoInteractiveForm)?;
    let view = core.view();
    let mut closure = Closure::new(&view);
    let mut fields = Vec::with_capacity(wanted.len());
    for fqn in wanted {
        let field = form
            .field_by_name(fqn)
            .ok_or_else(|| FormEditError::FieldNotFound {
                name: fqn.to_owned(),
            })?;
        copyable_field(field, fqn)?;
        fields.push(build_field_clip(&mut closure, &view, &form, field).map_err(clip_refusal)?);
    }
    Ok(FieldClipSet::new(fields, closure.objects))
}
