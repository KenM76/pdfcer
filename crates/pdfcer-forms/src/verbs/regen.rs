//! Regenerating the appearance of every variable-text field that needs one,
//! and clearing `/NeedAppearances` on that output.

use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::host::FormHost;
use super::outcome::LayoutDisclosure;
use super::pending::PendingWidgetEdit;
use super::{FormEditError, acroform_id, appearance, guard};
use crate::field_display::{self, choice_display_text};
use crate::forms::{self, Field, FieldType};

/// What a `regenerate_appearances` operation did.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RegenOutcome {
    /// How many fields had a widget appearance regenerated.
    pub regenerated: usize,
    /// Whether `/NeedAppearances` was present and was cleared on output.
    pub need_appearances_cleared: bool,
    /// An applied auto-size, if any (disclosure; VT1).
    pub applied_autosize: Option<f64>,
    /// Which constraint decided [`Self::applied_autosize`] — see
    /// [`pdfcer_fonts::vartext::AutoFitBound`]. `None` for a multiline field,
    /// which still takes the older height-only route.
    pub applied_autosize_bound: Option<pdfcer_fonts::vartext::AutoFitBound>,
    /// The field's `/DA` named a colour space pdfcer does not model, so the
    /// appearance was generated in BLACK rather than the colour the file
    /// asked for.
    pub da_colour_unmodelled: bool,
    /// Characters that had no `WinAnsi` code (disclosure).
    pub unencodable_chars: usize,
    /// Fields drawn formatted, left unformatted, and list-box indices
    /// ignored (§12.6.3, §12.7.4.4).
    pub display: field_display::DisplayCounts,
}

impl RegenOutcome {
    fn new(regenerated: usize, cleared: bool, layout: LayoutDisclosure) -> Self {
        Self {
            regenerated,
            need_appearances_cleared: cleared,
            applied_autosize: layout.applied_autosize,
            applied_autosize_bound: layout.applied_autosize_bound,
            da_colour_unmodelled: layout.da_colour_unmodelled,
            unencodable_chars: layout.unencodable_chars,
            display: layout.display,
        }
    }
}

/// The text a field is drawn with and whether it is multiline; `None` for a
/// field type that has no variable-text appearance.
fn display_text(field: &Field) -> Option<(String, bool)> {
    match field.field_type {
        Some(FieldType::Text) => match &field.value {
            forms::FieldValue::Text(b) => Some((
                decode_text_string(b).text,
                field.flags.has(forms::FieldFlags::MULTILINE),
            )),
            _ => None,
        },
        // A list box draws its options even with nothing selected.
        Some(FieldType::Choice) => match choice_display_text(field) {
            Some(t) => Some((t, !field.flags.has(forms::FieldFlags::COMBO))),
            None if field_display::is_list_box(field) => Some((String::new(), true)),
            None => None,
        },
        _ => None,
    }
}

/// Shape A: fold the new `/AP /N` into the field dictionary.
fn fold_appearance(
    core: &SessionCore,
    field: &Field,
    ap_id: ObjId,
    objects: &mut Vec<ObjectWrite>,
) {
    let Some(Object::Dict(fd)) = core.value(field.id) else {
        return;
    };
    let mut updated = fd.clone();
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    updated.insert(Name::from(b"AP"), Object::Dict(ap));
    objects.push(ObjectWrite {
        id: field.id,
        before: core.state.get(&field.id).cloned(),
        after: Some(Object::Dict(updated)),
    });
}

/// Body of `EditSession::regenerate_appearances`.
///
/// # Errors
///
/// As that verb.
pub fn regenerate_appearances<H: FormHost + ?Sized>(
    host: &mut H,
) -> Result<RegenOutcome, FormEditError> {
    let precedence = host.rich_style_precedence();
    guard::fill_guards(host.core())?;
    let form = forms::parse_acroform(host.core()).ok_or(FormEditError::NoInteractiveForm)?;
    let want_all = form.need_appearances;
    let fonts = appearance::resolve_dr_fonts(host.core());
    let default_da = form
        .default_appearance
        .clone()
        .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut regenerated = 0usize;
    let mut layout = LayoutDisclosure::default();
    for field in &form.fields {
        // Only what needs it: a field with no usable /AP, or (when
        // /NeedAppearances is set) every variable-text field.
        if field.widgets.is_empty() || (!want_all && field.has_appearance()) {
            continue;
        }
        let Some((text, multiline)) = display_text(field) else {
            continue;
        };
        let merged_ap = appearance::regen_field_appearance(
            host.core_mut(),
            precedence,
            field,
            &text,
            &default_da,
            multiline,
            &fonts,
            &mut objects,
            &mut layout.applied_autosize,
            &mut layout.applied_autosize_bound,
            &mut layout.da_colour_unmodelled,
            &mut layout.unencodable_chars,
            &PendingWidgetEdit::default(),
            &mut layout.display,
        )?;
        regenerated = regenerated.saturating_add(1);
        if let Some(ap_id) = merged_ap {
            fold_appearance(host.core(), field, ap_id, &mut objects);
        }
    }

    // Clear /NeedAppearances on our own output (R51).
    let cleared = clear_need_appearances_write(host.core(), &mut objects);
    if objects.is_empty() {
        return Ok(RegenOutcome::new(0, false, layout));
    }
    apply::commit(
        host,
        Command {
            kind: CommandKind::RegenerateAppearances { count: regenerated },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(RegenOutcome::new(regenerated, cleared, layout))
}

/// Stage the removal of `/NeedAppearances` from the AcroForm dictionary,
/// whether it is its own object or inline in the catalog; whether it was
/// present.
fn clear_need_appearances_write(core: &SessionCore, objects: &mut Vec<ObjectWrite>) -> bool {
    let Some(holder_id) = acroform_id(core) else {
        return false;
    };
    let Some(Object::Dict(holder)) = core.value(holder_id) else {
        return false;
    };
    let inline = core.catalog_id() == Some(holder_id);
    let updated = if inline {
        let Some(Object::Dict(acro)) = holder.get(b"AcroForm") else {
            return false;
        };
        let Some(acro) = without_need_appearances(acro) else {
            return false;
        };
        let mut cat = holder.clone();
        cat.insert(Name::from(b"AcroForm"), Object::Dict(acro));
        cat
    } else {
        let Some(acro) = without_need_appearances(holder) else {
            return false;
        };
        acro
    };
    objects.push(ObjectWrite {
        id: holder_id,
        before: core.state.get(&holder_id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    true
}

/// `acro` without `/NeedAppearances`; `None` when it had none.
fn without_need_appearances(acro: &Dict) -> Option<Dict> {
    if !acro.contains_key(b"NeedAppearances") {
        return None;
    }
    let mut out = acro.clone();
    out.remove(b"NeedAppearances");
    Some(out)
}
