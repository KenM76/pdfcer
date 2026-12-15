//! The two field-paste branches behind `EditSession::paste_field`: `Ctrl+V`
//! plants an independent field from a [`FieldClip`], `Ctrl+Shift+V` adds a
//! widget to a field that already exists. See `crate::formclip` for what a
//! clip carries.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageSlot};
use pdfcer_session::apply;
use pdfcer_session::carry::{take_markers, unique_name};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::materialize::{materialize, materialize_value};

use super::author_dr::{dr_font_objects, ensure_default_resources};
use super::author_kernel::{
    annots_append, annots_writes, field_authoring_preflight, merge_widget_into_field,
    place_new_field_deferred,
};
use super::author_spec::TooltipChoice;
use super::field_paste::{
    AcroFormJobs, PASTE_DROPPED_WIDGET_KEYS, disclose_dropped_actions,
    field_dropped_keys_disclosure, fold_widget_into_field, font_renames, insert_dr_fonts,
    mark_widget, materialized_keys, name_pasted_field, own_da_font, planted_widget, rename_da,
};
use super::paste_dr::{
    dr_font_name_of, dr_font_object, free_dr_font_name, page_annotation_names,
    paste_placement_disclosures, paste_tooltip_choice, placed_rects, same_font_object,
};
use super::radio_state::claim_radio_state;
use super::{FormEditError, FormHost, PasteRefusal, acroform_write};
use crate::annot_author::rect_array;
use crate::formclip::{FieldClip, FieldPasteOutcome, FieldPastePolicy};
use crate::forms;
use crate::forms_author::{self, FieldPath};

type Imported = BTreeMap<u32, ObjId>;
type DaInstall = (Vec<(Vec<u8>, ObjId)>, BTreeMap<Vec<u8>, Vec<u8>>);

/// What the `Ctrl+V` branch fixed before its widgets are written.
struct Landing<'c> {
    clip: &'c FieldClip,
    field_id: ObjId,
    page_id: ObjId,
    rect: page_tree::Rect,
    copy_actions: bool,
    /// The `/DR` font renames (copied name to installed name), applied to the
    /// field's and every widget's `/DA`.
    da_renames: BTreeMap<Vec<u8>, Vec<u8>>,
}

/// [`paste_field`](super) with the clip-to-session object map supplied, so a
/// batch materialises an object several clips share only once. `widget` is
/// the clip widget an `AdditionalWidget` paste takes: `None` is the single
/// paste (widget 0, and the "only one of N" disclosure); `Some(i)` is one
/// step of a batch that pastes every widget.
///
/// # Errors
///
/// As `EditSession::paste_field`.
pub fn paste_field_with<H: FormHost + ?Sized>(
    host: &mut H,
    clip: &FieldClip,
    page_index: usize,
    rect: page_tree::Rect,
    policy: &FieldPastePolicy,
    imported: &mut Imported,
    widget: Option<usize>,
) -> Result<FieldPasteOutcome, FormEditError> {
    let Some(ft) = clip.field_type() else {
        return Err(PasteRefusal::FieldClipUntyped {
            name: clip.source_name().to_owned(),
        }
        .into());
    };
    let mut disclosures: Vec<String> = Vec::new();
    let tooltip = paste_tooltip_choice(clip, policy, &mut disclosures);
    let name = policy.target_name().to_owned();
    let (page_id, slots, path, author_disclosures) = field_authoring_preflight(
        host.core_mut(),
        &name,
        rect,
        page_index,
        ft,
        clip.button_kind(),
        &tooltip,
    )?;
    paste_placement_disclosures(&author_disclosures, &mut disclosures);
    let tagged = author_disclosures.tagged_document;

    let mut outcome = match policy.new_field_options() {
        Some((_, copy_value, copy_actions)) => paste_new_field(
            host,
            clip,
            NewField {
                name: &name,
                page_id,
                slots: &slots,
                path,
                rect,
                tooltip: &tooltip,
                copy_value,
                copy_actions,
                ft,
            },
            disclosures,
            imported,
        ),
        None => paste_additional_widget(
            host,
            clip,
            ExistingField {
                name: &name,
                page_id,
                slots: &slots,
                path,
                rect,
                widget,
            },
            disclosures,
            imported,
        ),
    }?;
    if let Some(sentence) = field_dropped_keys_disclosure(&outcome.dropped_keys, tagged) {
        outcome.disclosures.push(sentence);
    }
    Ok(outcome)
}

/// Where and as what a `Ctrl+V` paste lands.
struct NewField<'a> {
    name: &'a str,
    page_id: ObjId,
    slots: &'a [PageSlot],
    path: FieldPath,
    rect: page_tree::Rect,
    tooltip: &'a TooltipChoice,
    copy_value: bool,
    copy_actions: bool,
    ft: forms::FieldType,
}

/// The `Ctrl+V` half: plant an independent field.
fn paste_new_field<H: FormHost + ?Sized>(
    host: &mut H,
    clip: &FieldClip,
    at: NewField<'_>,
    mut disclosures: Vec<String>,
    imported: &mut Imported,
) -> Result<FieldPasteOutcome, FormEditError> {
    let NewField {
        name,
        page_id,
        slots,
        path,
        rect,
        tooltip,
        copy_value,
        copy_actions,
        ft,
    } = at;
    let FieldPath::Vacant { deepest, remaining } = path else {
        return Err(name_taken(name));
    };
    let field_id = alloc_id(host.core_mut())?;
    // Deferred: the `/AcroForm` is written once, by `AcroFormJobs`.
    let (mut objects, parent, partial, register_root) =
        place_new_field_deferred(host.core_mut(), deepest, &remaining, field_id)?;
    let (field, dr_fonts, da_renames) = new_field_dict(
        host.core_mut(),
        clip,
        (&partial, parent, tooltip),
        (copy_value, copy_actions, ft),
        (imported, &mut objects, &mut disclosures),
    )?;
    let font_renames = font_renames(&da_renames);
    let materialized_keys = materialized_keys(clip, &field, &mut disclosures);
    let dropped_actions = disclose_dropped_actions(clip, copy_actions, &mut disclosures);
    let landing = Landing {
        clip,
        field_id,
        page_id,
        rect,
        copy_actions,
        da_renames,
    };
    let mut dropped_keys = BTreeMap::new();
    let widget_ids = paste_field_widgets(
        host.core_mut(),
        &landing,
        field,
        slots,
        (imported, &mut objects),
        &mut dropped_keys,
        &mut disclosures,
    )?;
    let jobs = AcroFormJobs {
        register_root,
        dr_fonts,
        calculation: (copy_actions && clip.carries_calculation()).then_some(field_id),
        sig_flag: ft == forms::FieldType::Signature,
    };
    objects.extend(pasted_field_acroform(
        host.core_mut(),
        &jobs,
        &mut disclosures,
    )?);
    commit_paste(host, objects);
    Ok(FieldPasteOutcome {
        field_id,
        widget_ids,
        merged: clip.widget_count() == 1,
        created: true,
        disclosures,
        radio_on_state: None,
        materialized_keys,
        dropped_keys,
        dropped_actions,
        font_renames,
    })
}

/// `Ctrl+V` onto a name that is taken. The preflight MERGES a same-type
/// terminal, which is what `Ctrl+Shift+V` wants and `Ctrl+V` must refuse.
fn name_taken(name: &str) -> FormEditError {
    PasteRefusal::FieldNameTaken {
        name: name.to_owned(),
    }
    .into()
}

/// The next free object id, or the exhaustion refusal.
fn alloc_id(core: &mut pdfcer_session::session::SessionCore) -> Result<ObjId, FormEditError> {
    let number = core
        .alloc_number()
        .ok_or(FormEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

/// Record `objects` as one `PasteFormField` undo entry.
fn commit_paste<H: FormHost + ?Sized>(host: &mut H, objects: Vec<ObjectWrite>) {
    apply::commit(
        host,
        Command {
            kind: CommandKind::PasteFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
}

type PastedHalf = (Dict, Vec<(Vec<u8>, ObjId)>, BTreeMap<Vec<u8>, Vec<u8>>);

/// The pasted field dictionary, named and with its `/DA` fonts installed:
/// `(field, /DR fonts to write, /DA renames)`. `ids` is the partial name,
/// parent and tooltip; `flags` is `copy_value`, `copy_actions`, `/FT`.
fn new_field_dict(
    core: &mut pdfcer_session::session::SessionCore,
    clip: &FieldClip,
    (partial, parent, tooltip): (&str, Option<ObjId>, &TooltipChoice),
    flags: (bool, bool, forms::FieldType),
    (imported, objects, disclosures): (&mut Imported, &mut Vec<ObjectWrite>, &mut Vec<String>),
) -> Result<PastedHalf, FormEditError> {
    let mut field = pasted_field_half(core, clip, flags, imported, objects, disclosures)?;
    name_pasted_field(&mut field, partial, parent, tooltip);
    let (dr_fonts, da_renames) =
        install_pasted_da_fonts(core, clip, None, imported, objects, disclosures)?;
    rename_da(&mut field, &da_renames);
    Ok((field, dr_fonts, da_renames))
}

/// The clip's field half materialised here, minus the value and actions the
/// operator declined (`flags` is `copy_value`, `copy_actions`, `/FT`).
fn pasted_field_half(
    core: &mut pdfcer_session::session::SessionCore,
    clip: &FieldClip,
    (copy_value, copy_actions, ft): (bool, bool, forms::FieldType),
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
    disclosures: &mut Vec<String>,
) -> Result<Dict, FormEditError> {
    let mut field = materialize_value(
        core,
        clip.objects(),
        &Object::Dict(clip.field_dict().clone()),
        imported,
        objects,
    )?
    .as_dict()
    .cloned()
    .unwrap_or_default();
    if !copy_value && field.remove(b"V").is_some() {
        disclosures.push(
            "paste: the copied field's VALUE was not carried -- the new field starts empty. Its default value (/DV) travelled, so Reset Form restores what the original reset to."
                .to_owned(),
        );
    }
    if ft == forms::FieldType::Signature && field.remove(b"V").is_some() {
        disclosures.push(
            "paste: a signature's value covers a byte range of the document it was made in (ISO 32000-1 12.7.4.5), so it cannot travel. The pasted field is an EMPTY signature field."
                .to_owned(),
        );
    }
    if !copy_actions {
        if field.remove(b"AA").is_some() || clip.carries_actions() {
            disclosures.push(
                "paste: the copied field's actions (/AA on the field, /A and /AA on its widgets -- format, calculate, validate, keystroke or click scripts) were NOT carried. Nothing on the page shows this; a field that used to reformat or compute now does neither."
                    .to_owned(),
            );
        }
    } else if clip.carries_actions() {
        disclosures.push(
            "paste: the copied field's actions (/AA) travelled with it. pdfcer never executes them (decision 008, NF4), and it does NOT check whether the field names inside a script exist in this document -- a calculation that referred to fields the source had can be silently inert here."
                .to_owned(),
        );
    }
    Ok(field)
}

/// Install the clip's `/DA` fonts (only `only`, when given) into this
/// document's `/DR /Font` under the names the `/DA` strings use (§12.7.3.3).
/// A name this document binds to a DIFFERENT font gets a free name instead,
/// never one the clip itself installs. Returns the `/DR` entries to write and
/// the renames every pasted `/DA` must receive.
fn install_pasted_da_fonts(
    core: &mut pdfcer_session::session::SessionCore,
    clip: &FieldClip,
    only: Option<&[u8]>,
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
    disclosures: &mut Vec<String>,
) -> Result<DaInstall, FormEditError> {
    let entries: Vec<(Vec<u8>, u32)> = clip
        .da_font_entries()
        .iter()
        .filter(|(name, _)| only.is_none_or(|o| o == name.as_slice()))
        .cloned()
        .collect();
    let mut reserved: BTreeSet<Vec<u8>> = entries.iter().map(|(n, _)| n.clone()).collect();
    let (mut installs, mut renames) = (Vec::new(), BTreeMap::new());
    for (wanted, clip_object) in entries {
        let font_id = materialize(core, clip.objects(), clip_object, imported, objects)?;
        let shown = String::from_utf8_lossy(&wanted).into_owned();
        let name = match (
            dr_font_object(core, &wanted),
            dr_font_name_of(core, font_id),
        ) {
            (Some(present), _) if same_font_object(core, &present, clip, clip_object) => {
                wanted.clone()
            }
            // An earlier paste of the same batch installed this very object.
            (_, Some(installed)) => {
                if installed != wanted {
                    disclosures.push(format!(
                        "paste: the copied font /{shown} is already installed here as /{}, so every pasted /DA that named it was rewritten to that name.",
                        String::from_utf8_lossy(&installed),
                    ));
                }
                installed
            }
            (Some(_), None) => {
                let fresh = free_dr_font_name(core, &wanted, &reserved);
                reserved.insert(fresh.clone());
                disclosures.push(format!(
                    "paste: this document already uses the font resource /{shown} for a different font, so the copied one was installed as /{} and every pasted /DA that named it rewritten to name it. The pasted field therefore keeps the face, size and colour it had.",
                    String::from_utf8_lossy(&fresh),
                ));
                installs.push((fresh.clone(), font_id));
                fresh
            }
            (None, None) => {
                installs.push((wanted.clone(), font_id));
                wanted.clone()
            }
        };
        if name != wanted {
            renames.insert(wanted, name);
        }
    }
    Ok((installs, renames))
}

/// Write the widgets: one merged (Shape A) dictionary for a single-widget
/// clip, else the field with a `/Kids` of bare widgets (Shape B).
fn paste_field_widgets(
    core: &mut pdfcer_session::session::SessionCore,
    landing: &Landing<'_>,
    mut field: Dict,
    slots: &[PageSlot],
    (imported, objects): (&mut Imported, &mut Vec<ObjectWrite>),
    dropped: &mut BTreeMap<String, u64>,
    disclosures: &mut Vec<String>,
) -> Result<Vec<ObjId>, FormEditError> {
    let (clip, field_id, page_id) = (landing.clip, landing.field_id, landing.page_id);
    let rects = placed_rects(clip, landing.rect, disclosures);
    let rect_of = |i: usize| rect_array(rects.get(i).copied().unwrap_or(landing.rect));
    if clip.widget_count() == 1 {
        // Shape A (§12.5.6.19), the shape every `add_*_field` verb writes.
        let widget = pasted_widget(core, landing, 0, field_id, imported, objects, dropped)?;
        fold_widget_into_field(&mut field, widget, disclosures);
        mark_widget(&mut field, page_id, rect_of(0));
        objects.push(ObjectWrite {
            id: field_id,
            before: None,
            after: Some(Object::Dict(field)),
        });
        objects.extend(annots_writes(core, page_id, field_id, slots)?);
        return Ok(vec![field_id]);
    }
    let mut widget_ids = Vec::with_capacity(clip.widget_count());
    let mut pending = Vec::with_capacity(clip.widget_count());
    for index in 0..clip.widget_count() {
        let widget_id = alloc_id(core)?;
        let mut widget =
            pasted_widget(core, landing, index, widget_id, imported, objects, dropped)?;
        // R101: a kid with `/T`, `/FT` or `/Kids` is read as a child field.
        // Its own `/AA` is a legal annotation trigger (Table 194).
        for key in forms_author::FIELD_ONLY_KEYS
            .iter()
            .filter(|k| **k != b"AA")
        {
            widget.remove(key);
        }
        mark_widget(&mut widget, page_id, rect_of(index));
        widget.insert(Name::from(b"Parent"), Object::Reference(field_id));
        widget_ids.push(widget_id);
        pending.push(ObjectWrite {
            id: widget_id,
            before: None,
            after: Some(Object::Dict(widget)),
        });
    }
    let kids = widget_ids.iter().map(|id| Object::Reference(*id)).collect();
    field.insert(Name::from(b"Kids"), Object::Array(kids));
    objects.push(ObjectWrite {
        id: field_id,
        before: None,
        after: Some(Object::Dict(field)),
    });
    objects.extend(pending);
    objects.extend(annots_append(core, page_id, &widget_ids, slots)?);
    Ok(widget_ids)
}

/// One clip widget materialised for `Ctrl+V`: a fresh `/NM` when the source
/// had one, and the field's `/DA` font rename applied.
fn pasted_widget(
    core: &mut pdfcer_session::session::SessionCore,
    landing: &Landing<'_>,
    index: usize,
    widget_id: ObjId,
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
    dropped: &mut BTreeMap<String, u64>,
) -> Result<Dict, FormEditError> {
    let (mut widget, renamed) = materialize_widget_dict(
        core,
        landing.clip,
        (index, landing.copy_actions),
        imported,
        objects,
        dropped,
    )?;
    if renamed {
        name_pasted_widget(core, &mut widget, widget_id, landing.page_id);
    }
    rename_da(&mut widget, &landing.da_renames);
    Ok(widget)
}

/// Give a widget whose source had an `/NM` a name unique on `page_id`
/// (§12.5.2 Table 164).
fn name_pasted_widget(
    core: &pdfcer_session::session::SessionCore,
    widget: &mut Dict,
    seed: ObjId,
    page_id: ObjId,
) {
    let taken = page_annotation_names(core, page_id);
    widget.insert(
        Name::from(b"NM"),
        Object::String(unique_name(seed.num, &taken)),
    );
}

/// The single `/AcroForm` write of a `Ctrl+V`, with the disclosures its
/// calculation-order and signature-flag jobs owe.
fn pasted_field_acroform(
    core: &mut pdfcer_session::session::SessionCore,
    jobs: &AcroFormJobs,
    disclosures: &mut Vec<String>,
) -> Result<Vec<ObjectWrite>, FormEditError> {
    if jobs.calculation.is_some() {
        disclosures.push(
            "paste: the copied field carries a CALCULATE action, so it was appended to the document's calculation order (/AcroForm /CO) -- ISO 32000-1 Table 218 requires that array once any field has one. It is appended at the end; if this field must compute before another, reorder it deliberately."
                .to_owned(),
        );
    }
    if jobs.sig_flag {
        disclosures.push(
            "paste: /AcroForm /SigFlags bit 1 (SignaturesExist) was set, because the document now contains a signature field."
                .to_owned(),
        );
    }
    let (dr_fonts, mut objects) = dr_font_objects(core, &[])?;
    objects.extend(acroform_write(core, &mut |af| {
        ensure_default_resources(af, &dr_fonts);
        jobs.apply(af);
    })?);
    Ok(objects)
}

/// Where a `Ctrl+Shift+V` paste lands.
struct ExistingField<'a> {
    name: &'a str,
    page_id: ObjId,
    slots: &'a [PageSlot],
    path: FieldPath,
    rect: page_tree::Rect,
    widget: Option<usize>,
}

/// The `Ctrl+Shift+V` half: another view of a field that already exists.
fn paste_additional_widget<H: FormHost + ?Sized>(
    host: &mut H,
    clip: &FieldClip,
    at: ExistingField<'_>,
    mut disclosures: Vec<String>,
    imported: &mut Imported,
) -> Result<FieldPasteOutcome, FormEditError> {
    let ExistingField {
        name,
        page_id,
        slots,
        path,
        rect,
        widget,
    } = at;
    // The mirror refusal: a field that is not here has no view to add, and
    // creating one would be an independent field nobody asked for.
    let FieldPath::Terminal { id, shape, .. } = path else {
        return Err(FormEditError::FieldNotFound {
            name: name.to_owned(),
        });
    };
    let (index, dropped_actions) = planted_widget(clip, widget, &mut disclosures);
    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut dropped_keys = BTreeMap::new();
    let (mut widget, renamed) = materialize_widget_dict(
        host.core_mut(),
        clip,
        (index, true),
        imported,
        &mut objects,
        &mut dropped_keys,
    )?;
    if renamed {
        name_pasted_widget(host.core(), &mut widget, id, page_id);
    }
    let (dr_fonts, da_renames) = install_widget_da_font(
        host.core_mut(),
        clip,
        &mut widget,
        imported,
        &mut objects,
        &mut disclosures,
    )?;
    widget.insert(Name::from(b"P"), Object::Reference(page_id));
    widget.insert(Name::from(b"Rect"), rect_array(rect));
    let radio_on_state = claim_radio_state(
        host.core(),
        id,
        name,
        &mut widget,
        &mut objects,
        &mut disclosures,
    )?;
    let (merge_writes, widget_id) =
        merge_widget_into_field(host.core_mut(), id, shape, widget, page_id, slots)?;
    objects.extend(merge_writes);
    if !dr_fonts.is_empty() {
        objects.extend(acroform_write(host.core(), &mut |af| {
            insert_dr_fonts(af, &dr_fonts);
        })?);
    }
    commit_paste(host, objects);
    disclosures.push(
        "paste: this is another view of the SAME field -- it shares one value, so typing in either shows in both, and its font, colour, alignment, default value and actions are the original's exactly because the field object was not touched."
            .to_owned(),
    );
    Ok(FieldPasteOutcome {
        field_id: id,
        widget_ids: vec![widget_id],
        merged: false,
        created: false,
        disclosures,
        radio_on_state,
        materialized_keys: Vec::new(),
        dropped_keys,
        dropped_actions,
        font_renames: font_renames(&da_renames),
    })
}

/// Install the font a pasted widget's own `/DA` names and rewrite that `/DA`
/// on a rename: the field is untouched, but the widget's font must still
/// resolve in this document's `/DR` (§12.7.3.3).
fn install_widget_da_font(
    core: &mut pdfcer_session::session::SessionCore,
    clip: &FieldClip,
    widget: &mut Dict,
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
    disclosures: &mut Vec<String>,
) -> Result<DaInstall, FormEditError> {
    let Some(font) = own_da_font(widget) else {
        return Ok((Vec::new(), BTreeMap::new()));
    };
    let installed =
        install_pasted_da_fonts(core, clip, Some(&font), imported, objects, disclosures)?;
    rename_da(widget, &installed.1);
    Ok(installed)
}

/// Materialise one clip widget's dictionary into this session, removing its
/// dropped-key markers into `dropped`. `(index, copy_actions)` picks the
/// widget and whether its `/A` and `/AA` stay. The flag returned is whether
/// the source had an `/NM` (`name_pasted_widget` owes it a fresh one).
fn materialize_widget_dict(
    core: &mut pdfcer_session::session::SessionCore,
    clip: &FieldClip,
    (index, copy_actions): (usize, bool),
    imported: &mut Imported,
    objects: &mut Vec<ObjectWrite>,
    dropped: &mut BTreeMap<String, u64>,
) -> Result<(Dict, bool), FormEditError> {
    let Some(source) = clip.widgets().get(index) else {
        return Ok((Dict::new(), false));
    };
    let mut dict = materialize_value(
        core,
        clip.objects(),
        &Object::Dict(source.dict().clone()),
        imported,
        objects,
    )?
    .as_dict()
    .cloned()
    .unwrap_or_default();
    let renamed = take_markers(&mut dict, PASTE_DROPPED_WIDGET_KEYS, b"NM", dropped);
    if !copy_actions {
        dict.remove(b"A");
        dict.remove(b"AA");
    }
    Ok((dict, renamed))
}
