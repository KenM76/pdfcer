//! The one redraw a property edit ends with: rebuild a field's appearance
//! streams from its current state (ISO 32000-1 §12.7.3.3, §12.7.4.2).

use pdfcer_fonts::textstring::decode_text_string;
use pdfcer_fonts::vartext::default_appearance_string;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::button_look::{Redraw, StagedFont};
use super::outcome::LayoutDisclosure;
use super::pending::PendingWidgetEdit;
use super::{FormEditError, appearance, button_redraw};
use crate::field_display::choice_display_text;
use crate::forms;
use crate::richtext::draw::RichStylePrecedence;

/// Rebuild every widget appearance of `field` after a **property**
/// change, using the field's own stored value and its POST-EDIT flags.
///
/// Returns [`Redraw::Unchanged`], writing nothing, when a button's
/// redraw reproduces its existing artwork exactly: the edited property is
/// one pdfcer's artwork does not draw from, and claiming a redraw would
/// report a change nobody can see.
///
/// # Why a property change needs this at all
///
/// `multiline`, `comb`, `combo` and `/MaxLen` are not cosmetic: they
/// decide how the value is LAID OUT inside the box. A field whose
/// `multiline` was just cleared still has a two-line appearance stream
/// baked into it, and a viewer paints the stream, not the flags (R43).
/// So the file would say "one line" and look like two, indefinitely,
/// with nothing wrong that any check could see.
///
/// Routed through [`Self::regen_field_appearance`] — the single
/// §12.7.3.3 engine (R49) — rather than through a second builder, so a
/// field whose flags were edited and a field that was filled cannot
/// disagree about how the same value is drawn.
///
/// Returns whether anything was rebuilt: a signed signature field's
/// appearance belongs to the signer, and saying so is more useful than
/// silently doing nothing. An unsigned one is drawn as an empty box.
// Eight inputs: the session half, the precedence fact, the field snapshot,
// its new flags, the write list, the pending edit, the staged `/DA` and the
// disclosure sink are each independent and none groups naturally.
#[allow(clippy::too_many_arguments)]
pub fn regen_after_property_change(
    core: &mut SessionCore,
    precedence: RichStylePrecedence,
    field: &forms::Field,
    flags: forms::FieldFlags,
    objects: &mut Vec<ObjectWrite>,
    pending: &PendingWidgetEdit,
    // The `/DA` the CALLER is writing in this same command, when it is
    // writing one. The `field` snapshot was read before that write, so
    // without this the regenerator redraws from the OLD appearance and
    // the field ends up claiming one face while drawing another -- the
    // exact disagreement `/MK /R` had before rotation became
    // write-plus-regenerate. Found by the test, not by review.
    staged: Option<&StagedFont>,
    layout: &mut LayoutDisclosure,
) -> Result<Redraw, FormEditError> {
    let (display, multiline) = match field.field_type {
        Some(forms::FieldType::Text) => match &field.value {
            forms::FieldValue::Text(b) => (
                decode_text_string(b).text,
                flags.has(forms::FieldFlags::MULTILINE),
            ),
            // An unfilled text field: rebuild it EMPTY rather than skip.
            // The box's own geometry and border are what changed, and an
            // empty field still has an appearance stream that draws them.
            _ => (String::new(), flags.has(forms::FieldFlags::MULTILINE)),
        },
        Some(forms::FieldType::Choice) => (
            choice_display_text(field).unwrap_or_default(),
            !flags.has(forms::FieldFlags::COMBO),
        ),
        // A BUTTON'S ARTWORK IS NOT TEXT, and until `Pass 187.0` that
        // meant it was not rebuilt at all — `_ => return Ok(false)` swept
        // up `/Btn` alongside `/Sig`.
        //
        // The consequence was the one `pdfcer-gui` reported: *"Form shape
        // outlines of checkboxes and such scale when I drag them larger."*
        // Nothing was rewritten, so §12.5.5 stretched pdfcer's own
        // check-box artwork — a hard-coded 1.0-wide border on a `/BBox`
        // sized to the ORIGINAL box — into the new `/Rect`. Drag a 12 pt
        // box to 40 pt and its 1 pt border draws at ~3.3 pt.
        //
        // And that is the case `resize_annotation` REFUSES BY NAME for
        // a foreign appearance — *"a foreign appearance cannot be rebuilt
        // without replacing somebody else's artwork with pdfcer's rendering
        // of it"*. The widget path took the same unsatisfiable operation
        // silently, on artwork **pdfcer itself drew** and could therefore
        // rebuild exactly. Two verbs, one situation, opposite stances;
        // this is the half that was wrong.
        Some(forms::FieldType::Button) => {
            return button_redraw::regen_button_appearance(core, field, objects, pending, staged);
        }
        // An UNSIGNED signature field's appearance is chrome only — a
        // background and a border — so it is drawn as an empty text box.
        // Once `/V` holds a signature the appearance is the signer's.
        Some(forms::FieldType::Signature) if !field.value.is_present() => (String::new(), false),
        _ => return Ok(Redraw::NotRebuilt),
    };
    // The face this redraw measures and draws with. An `appearance`
    // supplied by the caller wins, because it is being written in this
    // same command; otherwise the field's own `/DA` (read by the
    // regenerator) or, failing that, the `/AcroForm` `/DA` -- the same
    // precedence fill uses (§12.7.3.3), so a property edit and a fill
    // draw one field the same way.
    let (default_da, caller_font) = match staged {
        Some(app) => (
            default_appearance_string(&app.key, app.size, app.color),
            Some(app.font_resource()),
        ),
        None => (
            forms::parse_acroform(&core.view())
                .and_then(|f| f.default_appearance)
                .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec()),
            None,
        ),
    };
    // What `/DR` `/Font` will contain after this command: the document's
    // own fonts (plus `Helv`), and the caller's face, whose `/DR` entry is
    // staged in this command and not yet visible in the graph.
    let mut fonts = appearance::resolve_dr_fonts(core);
    if let Some(extra) = caller_font
        && !fonts.iter().any(|r| r.name == extra.name)
    {
        fonts.push(extra);
    }
    let merged_ap = appearance::regen_field_appearance(
        core,
        precedence,
        field,
        &display,
        &default_da,
        multiline,
        &fonts,
        objects,
        &mut layout.applied_autosize,
        &mut layout.applied_autosize_bound,
        &mut layout.da_colour_unmodelled,
        &mut layout.unencodable_chars,
        pending,
        &mut layout.display,
    )?;
    // Shape A: the field dict IS the widget, so its `/AP` `/N` is folded
    // into the dictionary write the caller is already making — found by
    // looking for it, because a second write to the same object in one
    // command is how an undo entry comes to hold two `before` states.
    if let Some(ap_id) = merged_ap
        && let Some(write) = objects.iter_mut().find(|w| w.id == field.id)
        && let Some(Object::Dict(d)) = write.after.as_mut()
    {
        let mut ap = Dict::new();
        ap.insert(Name::from(b"N"), Object::Reference(ap_id));
        d.insert(Name::from(b"AP"), Object::Dict(ap));
    }
    Ok(Redraw::Rebuilt)
}

/// `field` narrowed to the one widget a per-widget verb edits, so the
/// redraw leaves its siblings byte-identical (what `siblings_untouched`
/// reports).
pub fn only_widget(field: &forms::Field, id: ObjId) -> forms::Field {
    let mut only = field.clone();
    only.widgets.retain(|w| w.id == id);
    only
}
