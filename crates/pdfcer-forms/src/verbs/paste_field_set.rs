//! Several form fields pasted as one all-or-nothing undo entry.

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::page_tree::Rect;
use pdfcer_session::batch::all_or_nothing;
use pdfcer_session::kind::CommandKind;

use super::paste_field::paste_field_with;
use super::{FormEditError, FormHost, PasteRefusal};
use crate::formclip::{
    FieldClipSet, FieldCopyNaming, FieldPasteOutcome, FieldPastePolicy, FieldSetPasteOutcome,
    FieldSetPastePolicy,
};
use crate::forms;

/// One single-field paste of a batch.
struct Step {
    member: usize,
    widget: Option<usize>,
    page_index: usize,
    rect: Rect,
    policy: FieldPastePolicy,
}

/// Where one member lands: a 0-based page index and a displacement `(dx, dy)`
/// in points from the member's copied position.
pub type Placement = (usize, (f64, f64));

fn moved(rect: Rect, (dx, dy): (f64, f64)) -> Rect {
    Rect {
        llx: rect.llx + dx,
        lly: rect.lly + dy,
        urx: rect.urx + dx,
        ury: rect.ury + dy,
    }
}

/// The body of both set pastes: one placement per member.
///
/// # Errors
///
/// As `FormsMut::paste_fields`.
pub fn paste_placed<H: FormHost + ?Sized>(
    host: &mut H,
    set: &FieldClipSet,
    placements: &[Placement],
    policy: &FieldSetPastePolicy,
) -> Result<FieldSetPasteOutcome, FormEditError> {
    let mut disclosures = Vec::new();
    let mut set = set.clone();
    let (steps, names) = match policy {
        FieldSetPastePolicy::NewFields {
            names,
            naming,
            tooltip,
            copy_value,
            copy_actions,
        } => {
            let names = match names {
                Some(given) => check_given_names(host, &set, given)?,
                None => batch_field_names(host, &set, *naming, &mut disclosures),
            };
            if *copy_actions {
                repoint(&mut set, &names, &mut disclosures);
            }
            let steps = set
                .fields
                .iter()
                .zip(&names)
                .zip(placements)
                .enumerate()
                .filter_map(|(member, ((clip, name), &(page_index, delta)))| {
                    Some(Step {
                        member,
                        widget: None,
                        page_index,
                        rect: moved(clip.widgets().first()?.rect(), delta),
                        policy: FieldPastePolicy::NewField {
                            name: name.clone(),
                            tooltip: tooltip.clone(),
                            copy_value: *copy_value,
                            copy_actions: *copy_actions,
                        },
                    })
                })
                .collect();
            (steps, names)
        }
        FieldSetPastePolicy::AdditionalWidgets => additional_widget_steps(&set, placements),
    };

    let mut imported = BTreeMap::new();
    let mut fields = all_or_nothing(host, &steps, CommandKind::PasteFormField, |host, step| {
        set.with_member(step.member, |clip| {
            paste_field_with(
                host,
                clip,
                step.page_index,
                step.rect,
                &step.policy,
                &mut imported,
                step.widget,
            )
        })
        .transpose()
    })?;
    collect_disclosures(&mut fields, &mut disclosures);
    Ok(FieldSetPasteOutcome {
        fields,
        names,
        disclosures,
    })
}

/// The name each member of a `NewFields` paste lands under, disclosing every
/// one that differs from its source.
fn batch_field_names<H: FormHost + ?Sized>(
    host: &H,
    set: &FieldClipSet,
    naming: FieldCopyNaming,
    disclosures: &mut Vec<String>,
) -> Vec<String> {
    let mut taken = taken_field_names(host);
    let mut names = Vec::with_capacity(set.len());
    for source in set.source_names() {
        let name = if taken.contains(source) {
            let renamed = naming.free_name(source, &taken);
            disclosures.push(format!(
                "paste: \"{source}\" is already a field name here, so its copy is named \"{renamed}\"."
            ));
            renamed
        } else {
            source.to_owned()
        };
        taken.insert(name.clone());
        names.push(name);
    }
    names
}

/// `given`, once each is checked free in the document and the batch.
fn check_given_names<H: FormHost + ?Sized>(
    host: &H,
    set: &FieldClipSet,
    given: &[String],
) -> Result<Vec<String>, FormEditError> {
    if given.len() != set.len() {
        return Err(PasteRefusal::PasteNamesCount {
            fields: set.len(),
            names: given.len(),
        }
        .into());
    }
    let mut taken = taken_field_names(host);
    for name in given {
        if !taken.insert(name.clone()) {
            return Err(PasteRefusal::FieldNameTaken { name: name.clone() }.into());
        }
    }
    Ok(given.to_vec())
}

/// Every field and grouping-node name the document holds.
fn taken_field_names<H: FormHost + ?Sized>(host: &H) -> BTreeSet<String> {
    forms::parse_acroform(host.core())
        .map(|f| {
            f.fields
                .into_iter()
                .map(|x| x.fully_qualified_name)
                .chain(f.groups.into_iter().map(|g| g.fully_qualified_name))
                .collect()
        })
        .unwrap_or_default()
}

/// Re-point calculate scripts at the copies, disclosing each script changed.
fn repoint(set: &mut FieldClipSet, names: &[String], disclosures: &mut Vec<String>) {
    let renames: BTreeMap<String, String> = set
        .source_names()
        .into_iter()
        .zip(names)
        .filter(|(source, name)| source != name)
        .map(|(source, name)| (source.to_owned(), name.clone()))
        .collect();
    if renames.is_empty() {
        return;
    }
    for source in set.repoint_calculations(&renames) {
        disclosures.push(format!(
            "paste: the calculation copied from \"{source}\" now refers to the pasted copies of the fields it named, not the originals."
        ));
    }
}

/// One step per copied widget, each added to the field of its source name.
fn additional_widget_steps(
    set: &FieldClipSet,
    placements: &[Placement],
) -> (Vec<Step>, Vec<String>) {
    let mut steps = Vec::new();
    for ((member, clip), &(page_index, delta)) in set.fields.iter().enumerate().zip(placements) {
        for (widget, w) in clip.widgets().iter().enumerate() {
            steps.push(Step {
                member,
                widget: Some(widget),
                page_index,
                rect: moved(w.rect(), delta),
                policy: FieldPastePolicy::AdditionalWidget {
                    existing: clip.source_name().to_owned(),
                },
            });
        }
    }
    let names = set.source_names().into_iter().map(str::to_owned).collect();
    (steps, names)
}

/// Move every step's sentences into `disclosures`, each once, in order.
fn collect_disclosures(fields: &mut [FieldPasteOutcome], disclosures: &mut Vec<String>) {
    for outcome in fields {
        for sentence in std::mem::take(&mut outcome.disclosures) {
            if !disclosures.contains(&sentence) {
                disclosures.push(sentence);
            }
        }
    }
}
