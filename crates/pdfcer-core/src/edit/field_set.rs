//! Several form fields copied and pasted as one: one shared closure on the
//! way out, one all-or-nothing undo entry on the way in.

use super::{Forms, FormsMut};
use std::collections::{BTreeMap, BTreeSet};

use super::{CommandKind, EditError, EditSession, copyable_field};
use crate::formclip::{
    FieldClipSet, FieldCopyNaming, FieldPasteOutcome, FieldPastePolicy, FieldSetPasteOutcome,
    FieldSetPastePolicy, MAX_CLIP_SET_FIELDS,
};
use crate::forms;
use crate::page_tree::Rect;
use crate::vector::ClipError;

/// One single-field paste of a batch.
struct Step {
    member: usize,
    widget: Option<usize>,
    page_index: usize,
    rect: Rect,
    policy: FieldPastePolicy,
}

/// Where one member lands: a 0-based page index and a displacement
/// `(dx, dy)` in points from the member's copied position.
type Placement = (usize, (f64, f64));

fn moved(rect: Rect, (dx, dy): (f64, f64)) -> Rect {
    Rect {
        llx: rect.llx + dx,
        lly: rect.lly + dy,
        urx: rect.urx + dx,
        ury: rect.ury + dy,
    }
}

impl EditSession {
    /// The body of both set pastes: one placement per member.
    fn paste_placed(
        &mut self,
        set: &FieldClipSet,
        placements: &[Placement],
        policy: &FieldSetPastePolicy,
    ) -> Result<FieldSetPasteOutcome, EditError> {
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
                    Some(given) => self.check_given_names(&set, given)?,
                    None => self.batch_field_names(&set, *naming, &mut disclosures),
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
        let mut fields =
            self.all_or_nothing(&steps, CommandKind::PasteFormField, |session, step| {
                set.with_member(step.member, |clip| {
                    session.paste_field_with(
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

    /// The name each member of a `NewFields` paste lands under, disclosing
    /// every one that differs from its source.
    fn batch_field_names(
        &self,
        set: &FieldClipSet,
        naming: FieldCopyNaming,
        disclosures: &mut Vec<String>,
    ) -> Vec<String> {
        let mut taken = self.taken_field_names();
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
    fn check_given_names(
        &self,
        set: &FieldClipSet,
        given: &[String],
    ) -> Result<Vec<String>, EditError> {
        if given.len() != set.len() {
            return Err(EditError::PasteNamesCount {
                fields: set.len(),
                names: given.len(),
            });
        }
        let mut taken = self.taken_field_names();
        for name in given {
            if !taken.insert(name.clone()) {
                return Err(EditError::FieldNameTaken { name: name.clone() });
            }
        }
        Ok(given.to_vec())
    }

    /// Every field and grouping-node name the document holds.
    fn taken_field_names(&self) -> BTreeSet<String> {
        forms::parse_acroform(&self.graph())
            .map(|f| {
                f.fields
                    .into_iter()
                    .map(|x| x.fully_qualified_name)
                    .chain(f.groups.into_iter().map(|g| g.fully_qualified_name))
                    .collect()
            })
            .unwrap_or_default()
    }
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

impl<'a> Forms<'a> {
    /// **Copy several form fields as one clip** (`Pass 587.0`).
    ///
    /// The fields share one object closure, so a font, appearance or action
    /// two of them use travels once ([`FieldClipSet::object_count`]) and
    /// [`FormsMut::paste_fields`] lands it once. A name given twice is copied
    /// once; order is first appearance.
    ///
    /// # Errors
    ///
    /// The same as [`Self::copy_field`], for the first field that fails —
    /// [`EditError::NoInteractiveForm`], [`EditError::FieldNotFound`],
    /// [`EditError::FieldHasNoWidget`], [`EditError::SignedFieldNotCopyable`]
    /// — and [`EditError::Clip`] with `ClipTooLarge` for more than
    /// [`MAX_CLIP_SET_FIELDS`] fields or a closure over the object ceiling.
    pub fn copy_fields(self, fqns: &[&str]) -> Result<FieldClipSet, EditError> {
        let mut seen = BTreeSet::new();
        let wanted: Vec<&str> = fqns.iter().copied().filter(|f| seen.insert(*f)).collect();
        if wanted.len() > MAX_CLIP_SET_FIELDS {
            return Err(ClipError::ClipTooLarge {
                found: wanted.len(),
                limit: MAX_CLIP_SET_FIELDS,
            }
            .into());
        }
        let form =
            forms::parse_acroform(&self.session.graph()).ok_or(EditError::NoInteractiveForm)?;
        let view = self.session.view();
        let mut closure = crate::formclip::Closure::new(&view);
        let mut fields = Vec::with_capacity(wanted.len());
        for fqn in wanted {
            let field = form
                .field_by_name(fqn)
                .ok_or_else(|| EditError::FieldNotFound {
                    name: fqn.to_owned(),
                })?;
            copyable_field(field, fqn)?;
            fields.push(crate::formclip::build_field_clip(
                &mut closure,
                &view,
                &form,
                field,
            )?);
        }
        Ok(FieldClipSet {
            fields,
            objects: closure.objects,
        })
    }
}

impl FormsMut<'_> {
    /// **Paste several copied form fields onto a page** as ONE undoable
    /// command, all or nothing (`Pass 587.0`).
    ///
    /// The selection keeps its layout: everything is translated so the
    /// lower-left of [`FieldClipSet::bbox`] lands on `origin` (page user
    /// space, points). Each field then lands exactly as [`Self::paste_field`]
    /// would place it at its translated rectangle.
    ///
    /// - [`FieldSetPastePolicy::NewFields`] creates one field per member. The
    ///   names are the policy's `names` when given (each checked free), else
    ///   chosen here — the source name when free, else
    ///   [`FieldCopyNaming::free_name`] — against the document and the batch
    ///   together; every derived name is disclosed and
    ///   [`FieldSetPasteOutcome::names`] lists them. With `copy_actions`, a calculate script naming another member
    ///   (a quoted literal) is re-pointed at that member's copy, disclosed.
    /// - [`FieldSetPastePolicy::AdditionalWidgets`] adds every copied widget
    ///   to the field bearing its source name here. Radio members are
    ///   committed one after another, so each claims an on-state the group
    ///   and the batch do not already use.
    ///
    /// A font several members' `/DA` name is installed in `/DR` once.
    /// Disclosures are collected into [`FieldSetPasteOutcome::disclosures`],
    /// each sentence once. An empty set pastes nothing and returns an empty
    /// outcome.
    ///
    /// # Errors
    ///
    /// Any refusal of [`Self::paste_field`], for the first member that
    /// refuses; nothing is written and the undo stack is unchanged.
    /// [`EditError::PasteNamesCount`] when `names` is not one per member;
    /// [`EditError::FieldNameTaken`] when a given name is taken or repeated.
    /// [`EditError::SelectionTooLargeForOneUndo`] when the batch needs more
    /// than [`MAX_UNDO_DEPTH`](super::MAX_UNDO_DEPTH) steps.
    pub fn paste_fields(
        &mut self,
        set: &FieldClipSet,
        page_index: usize,
        origin: (f64, f64),
        policy: &FieldSetPastePolicy,
    ) -> Result<FieldSetPasteOutcome, EditError> {
        let Some(bbox) = set.bbox() else {
            return Ok(FieldSetPasteOutcome {
                fields: Vec::new(),
                names: Vec::new(),
                disclosures: Vec::new(),
            });
        };
        let delta = (origin.0 - bbox.llx, origin.1 - bbox.lly);
        self.session
            .paste_placed(set, &vec![(page_index, delta); set.len()], policy)
    }

    /// **Paste several copied form fields, each onto its own page**, as ONE
    /// undoable command, all or nothing (`G340`).
    ///
    /// `placements` holds one `(page_index, (dx, dy))` per member, in copy
    /// order: the member lands on that 0-based page, displaced by `(dx, dy)`
    /// points from where it was copied. Members may share a page or each
    /// take a different one. Everything else is [`Self::paste_fields`]: the
    /// same policies, naming, script re-pointing, disclosures and outcome,
    /// and an object several members share is pasted once whatever pages
    /// they land on. Under
    /// [`FieldSetPastePolicy::AdditionalWidgets`] every widget of a member
    /// takes that member's placement.
    ///
    /// ```no_run
    /// # use pdfcer_core::edit::EditSession;
    /// # use pdfcer_core::formclip::FieldSetPastePolicy;
    /// # fn demo(s: &mut EditSession) -> Result<(), pdfcer_core::edit::EditError> {
    /// // A onto page 1 and B onto page 3, each as another widget of its
    /// // field, 10 pt right of and below where it was copied.
    /// let set = s.forms().copy_fields(&["A", "B"])?;
    /// let shift = (10.0, -10.0);
    /// s.forms_mut().paste_fields_each(&set, &[(0, shift), (2, shift)], &FieldSetPastePolicy::AdditionalWidgets)?;
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    ///
    /// [`EditError::PastePlacementsCount`] when `placements` is not one per
    /// member; otherwise those of [`Self::paste_fields`], with a page out of
    /// range refused for the first member placed on it. Nothing is written
    /// and the undo stack is unchanged.
    pub fn paste_fields_each(
        &mut self,
        set: &FieldClipSet,
        placements: &[(usize, (f64, f64))],
        policy: &FieldSetPastePolicy,
    ) -> Result<FieldSetPasteOutcome, EditError> {
        if placements.len() != set.len() {
            return Err(EditError::PastePlacementsCount {
                fields: set.len(),
                placements: placements.len(),
            });
        }
        self.session.paste_placed(set, placements, policy)
    }
}
