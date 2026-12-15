//! The /AcroForm /DR font plumbing a creation registers its font through.

use super::button_look::std14_resource_key;
use super::{FormEditError, acroform_write, acroform_write_parts};
use pdfcer_fonts::fontdata::Std14;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// Register `field_id` in the catalog's `/AcroForm` `/Fields`, creating
/// the `/AcroForm` dictionary (with `/DR` and `/DA`) when the document
/// has none.
///
/// # Why `/DR` matters and is not optional
///
/// §12.7.3.3: a variable-text field's `/DA` names a font (`/Helv` here)
/// that must be resolvable in the AcroForm's `/DR` `/Font`. Writing the
/// `/DA` without the matching `/DR` entry produces a field whose
/// appearance pdfcer can regenerate (its `/AP` carries its own resources)
/// but which another viewer re-generating from `/DA` cannot resolve —
/// a document that works here and not elsewhere.
// `&self`, not `&mut self`. It allocates no object number and stages no
// bytes — it only reads the catalog and returns a write for the caller to
// commit. That is what lets `adopt_preview` share `adopt_plan` with
// `adopt_widget` outright instead of duplicating sixty lines of guards,
// which is the cost `pdfcer-gui` asked about when requesting the preview.
/// An [`ObjectWrite`] adding `font` to `/AcroForm` `/DR` `/Font`, or
/// `None` when it is already there and nothing needs writing.
///
/// # Why `edit_field` needs this and field AUTHORING did not
///
/// Authoring goes through [`acroform_register_write`], which already
/// touches the `/AcroForm` to append `/Fields` and calls
/// [`ensure_default_resources`] on the way past. `edit_field` does
/// not touch the `/AcroForm` at all — it edits one field dictionary — so
/// a `/DA` naming a face nobody had authored would resolve to nothing.
///
/// Returns `None` for "already present" rather than an empty write, so
/// setting `/DA` twice does not put the `/AcroForm` in the dirty set the
/// second time. The incremental save is a diff against the base
/// (`ARCHITECTURE.md` §11.1), and an object rewritten to its own bytes
/// still lands in the saved revision.
pub fn acroform_ensure_font_write(
    core: &mut SessionCore,
    font: pdfcer_fonts::fontdata::Std14,
) -> Result<Option<Vec<ObjectWrite>>, FormEditError> {
    let key = std14_resource_key(font);
    if acroform_dr_font_keys(core).iter().any(|k| k == key) {
        return Ok(None);
    }
    let (fonts, mut writes) = dr_font_objects(core, &[font])?;
    // Both `/AcroForm` shapes: the inline one is what pdfcer's own field
    // authoring produces on a document that had no form.
    writes.extend(acroform_write(core, &mut |af| {
        ensure_default_resources(af, &fonts)
    })?);
    Ok(Some(writes))
}

/// Register `field_id` in `/AcroForm /Fields`, creating the form if
/// needed; see [`acroform_write_parts`] for the returned pair.
pub fn acroform_register_write(
    core: &SessionCore,
    field_id: ObjId,
    dr_fonts: &DrFonts,
) -> Result<(ObjectWrite, Vec<ObjectWrite>), FormEditError> {
    let (fonts, font_writes) = dr_fonts;
    let (main, mut held) = acroform_write_parts(core, &mut |af| {
        let mut fields = match af.get(b"Fields") {
            Some(Object::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        fields.push(Object::Reference(field_id));
        af.insert(Name::from(b"Fields"), Object::Array(fields));
        ensure_default_resources(af, fonts);
    })?;
    held.extend(font_writes.iter().cloned());
    Ok((main, held))
}

/// The keys in `/AcroForm` `/DR` `/Font`, for validating a
/// [`FieldFont::Resource`](super::author_spec::FieldFont::Resource) and for naming the alternatives in the refusal.
///
/// Empty when there is no `/AcroForm`, no `/DR` or no `/Font` — all three
/// mean the same thing to a caller asking *"can I name this font?"*, and
/// the refusal says which it was in words rather than returning three
/// indistinguishable empties.
pub fn acroform_dr_font_keys(core: &SessionCore) -> Vec<Vec<u8>> {
    let g = core;
    let Some(Object::Dict(af)) = g
        .trailer_entry(b"Root")
        .map(|o| g.resolve(o))
        .and_then(Object::as_dict)
        .and_then(|root| root.get(b"AcroForm"))
        .map(|o| g.resolve(o).clone())
    else {
        return Vec::new();
    };
    let Some(Object::Dict(dr)) = af.get(b"DR").map(|o| g.resolve(o).clone()) else {
        return Vec::new();
    };
    let Some(Object::Dict(fonts)) = dr.get(b"Font").map(|o| g.resolve(o).clone()) else {
        return Vec::new();
    };
    fonts.0.iter().map(|(k, _)| k.as_bytes().to_vec()).collect()
}

/// The standard-14 faces `/AcroForm /DR /Font` lacks among Helvetica plus
/// `also`, each allocated as a NEW indirect font object: the ids for
/// [`ensure_default_resources`] and the writes that create them.
///
/// Indirect because Acrobat draws nothing for a filled text field whose
/// `/DA` font resolves to an inline `/DR` dictionary (pdfceGUI G068,
/// measured). §12.7.3 Table 224 does not require it; Acrobat relies on it.
/// A face already present is not re-added, so a second field reuses the
/// first field's object: one object per face per document.
pub fn dr_font_objects(
    core: &mut SessionCore,
    also: &[pdfcer_fonts::fontdata::Std14],
) -> Result<DrFonts, FormEditError> {
    let planned = planned_dr_font_objects(core, also)?;
    // Consume exactly the numbers the plan used, in order.
    for (_, id) in &planned.0 {
        let n = core
            .alloc_number()
            .ok_or(FormEditError::ObjectNumbersExhausted)?;
        debug_assert_eq!(n, id.num);
    }
    Ok(planned)
}

/// [`dr_font_objects`] without consuming object numbers, for a
/// side-effect-free preview. The ids are the ones the allocating form would
/// hand out next; nothing may commit them.
pub fn planned_dr_font_objects(
    core: &SessionCore,
    also: &[pdfcer_fonts::fontdata::Std14],
) -> Result<DrFonts, FormEditError> {
    let present = acroform_dr_font_keys(core);
    let mut faces = vec![pdfcer_fonts::fontdata::Std14::Helvetica];
    for face in also {
        if !faces.contains(face) {
            faces.push(*face);
        }
    }
    let mut ids = Vec::new();
    let mut writes = Vec::new();
    let mut next = core.next_number;
    for face in faces {
        let key = std14_resource_key(face);
        if present.iter().any(|k| k == key) {
            continue;
        }
        let num = next.ok_or(FormEditError::ObjectNumbersExhausted)?;
        next = num.checked_add(1);
        let id = ObjId::new(num, 0);
        writes.push(ObjectWrite {
            id,
            before: None,
            after: Some(Object::Dict(pdfcer_fonts::vartext::standard14_font_dict(
                face,
            ))),
        });
        ids.push((face, id));
    }
    Ok((ids, writes))
}

/// Ensure an `/AcroForm` carries a `/DA`, and a `/DR /Font` entry for each
/// face in `fonts` (from [`dr_font_objects`]) that the authored
/// fields' `/DA` can resolve against (§12.7.3.3).
///
/// Only ADDS what is missing — an existing `/DR` or `/DA` belongs to the
/// document's own author and is left exactly as found. The ONE place that
/// decides what `/DR /Font` gains, so no two writers disagree about
/// whether a key was already present.
pub fn ensure_default_resources(af: &mut Dict, fonts: &[(pdfcer_fonts::fontdata::Std14, ObjId)]) {
    if af.get(b"DA").is_none() {
        af.insert(
            Name::from(b"DA"),
            Object::String(pdfcer_fonts::vartext::default_appearance_string(
                b"Helv",
                0.0,
                pdfcer_fonts::vartext::TextColor::Gray(0.0),
            )),
        );
    }
    let mut dr = match af.get(b"DR") {
        Some(Object::Dict(d)) => d.clone(),
        _ => Dict::new(),
    };
    let mut font_dict = match dr.get(b"Font") {
        Some(Object::Dict(d)) => d.clone(),
        _ => Dict::new(),
    };
    for (face, id) in fonts {
        let key = std14_resource_key(*face);
        if font_dict.get(key).is_none() {
            font_dict.insert(Name::from(key), Object::Reference(*id));
        }
    }
    dr.insert(Name::from(b"Font"), Object::Dict(font_dict));
    af.insert(Name::from(b"DR"), Object::Dict(dr));
}

/// A `/DR /Font` entry list and the writes that created the fonts missing from it.
pub type DrFonts = (Vec<(Std14, ObjId)>, Vec<ObjectWrite>);
