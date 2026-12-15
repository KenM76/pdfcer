//! Scrubbing the stored value of every Password text field (ISO 32000-1
//! §12.7.4.3: a password is never to be stored) and the appearances that
//! drew it.

use std::collections::{BTreeMap, HashSet};

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::reach::reachable;
use pdfcer_session::apply;
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::pending::PendingGraph;
use pdfcer_session::session::SessionCore;

use super::host::FormHost;
use super::outcome::LayoutDisclosure;
use super::pending::PendingWidgetEdit;
use super::{FormEditError, appearance, guard};
use crate::forms::{self, Field, FieldType};

/// What `purge_password_values` removed, and what it could not.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct PasswordPurgeOutcome {
    /// Fully qualified names of the Password fields whose own `/V` was
    /// removed and whose appearance was redrawn empty.
    pub fields_purged: Vec<String>,
    /// Of [`Self::fields_purged`], the read-only ones. Purged anyway — the
    /// read-only flag restricts the operator's typing, not a scrub — and
    /// named so a shell can say so.
    pub read_only_purged: Vec<String>,
    /// Password fields whose value is INHERITED from an ancestor's `/V`
    /// (§12.7.3.1): the ancestor may carry other fields' values too, so it is
    /// not edited. The value stays in the file.
    pub inherited_not_removed: Vec<String>,
    /// Superseded appearance objects removed because nothing live referenced
    /// them after the redraw. Left in place, a full rewrite writes them (it
    /// keeps unreferenced objects), and their content may draw the value.
    pub appearance_objects_removed: usize,
    /// What the empty redraw decided (rule 4).
    pub layout: LayoutDisclosure,
}

impl PasswordPurgeOutcome {
    /// Whether the command changed anything.
    #[must_use]
    pub fn changed(&self) -> bool {
        !self.fields_purged.is_empty()
    }
}

/// The appearance streams a widget's `/AP` reaches directly: the `/AP`
/// itself when indirect, and each of `/N`, `/R`, `/D` with their states.
fn appearance_object_ids(core: &SessionCore, widget: ObjId) -> Vec<ObjId> {
    let mut out = Vec::new();
    let Some(Object::Dict(d)) = core.value(widget) else {
        return out;
    };
    let ap = match d.get(b"AP") {
        Some(Object::Reference(r)) => {
            out.push(*r);
            core.value(*r)
        }
        other => other,
    };
    let Some(Object::Dict(ap)) = ap else {
        return out;
    };
    for key in [&b"N"[..], b"R", b"D"] {
        match ap.get(key) {
            Some(Object::Reference(r)) => {
                out.push(*r);
                if let Some(Object::Dict(states)) = core.value(*r) {
                    out.extend(states.iter().filter_map(|(_, v)| v.as_reference()));
                }
            }
            Some(Object::Dict(states)) => {
                out.extend(states.iter().filter_map(|(_, v)| v.as_reference()));
            }
            _ => {}
        }
    }
    out
}

/// The Password text fields that hold a non-empty value.
fn password_targets(form: &forms::AcroForm) -> Vec<Field> {
    form.fields
        .iter()
        .filter(|f| {
            f.field_type == Some(FieldType::Text)
                && f.flags.has(forms::FieldFlags::PASSWORD)
                && matches!(&f.value, forms::FieldValue::Text(t) if !t.is_empty())
        })
        .cloned()
        .collect()
}

/// The superseded appearances, and what they reach, that nothing live
/// references once `objects` are written; a candidate still reachable from
/// the trailer is shared and stays.
fn unreferenced_after(
    core: &SessionCore,
    objects: &[ObjectWrite],
    superseded: &[ObjId],
) -> Vec<Removal> {
    let candidates = reachable(core, superseded, &HashSet::new());
    let scratch: BTreeMap<ObjId, Object> = objects
        .iter()
        .filter_map(|w| w.after.clone().map(|v| (w.id, v)))
        .collect();
    let none_removed = HashSet::new();
    let pending = PendingGraph {
        core,
        scratch: &scratch,
        removed: &none_removed,
    };
    let mut roots: Vec<ObjId> = Vec::new();
    roots.extend(pending.catalog_id());
    roots.extend(
        pending
            .trailer_entry(b"Info")
            .and_then(Object::as_reference),
    );
    let live_after = reachable(&pending, &roots, &HashSet::new());
    candidates
        .into_iter()
        .filter(|id| {
            !live_after.contains(id) && !core.deleted.contains(id) && core.value(*id).is_some()
        })
        .map(|id| Removal {
            id,
            was_deleted: false,
            is_deleted: true,
        })
        .collect()
}

/// Redraw `field` with no text, recording what the layout decided.
fn redraw_empty<H: FormHost + ?Sized>(
    host: &mut H,
    field: &Field,
    default_da: &[u8],
    fonts: &[pdfcer_fonts::vartext::FontResource],
    objects: &mut Vec<ObjectWrite>,
    layout: &mut LayoutDisclosure,
) -> Result<Option<ObjId>, FormEditError> {
    let precedence = host.rich_style_precedence();
    appearance::regen_field_appearance(
        host.core_mut(),
        precedence,
        field,
        "",
        default_da,
        field.flags.has(forms::FieldFlags::MULTILINE),
        fonts,
        objects,
        &mut layout.applied_autosize,
        &mut layout.applied_autosize_bound,
        &mut layout.da_colour_unmodelled,
        &mut layout.unencodable_chars,
        &PendingWidgetEdit::default(),
        &mut layout.display,
    )
}

/// Body of `EditSession::purge_password_values`.
///
/// # Errors
///
/// As that verb.
pub fn purge_password_values<H: FormHost + ?Sized>(
    host: &mut H,
) -> Result<PasswordPurgeOutcome, FormEditError> {
    guard::fill_guards(host.core())?;
    let mut out = PasswordPurgeOutcome::default();
    let Some(form) = forms::parse_acroform(host.core()) else {
        return Ok(out);
    };
    let targets = password_targets(&form);
    if targets.is_empty() {
        return Ok(out);
    }
    let fonts = appearance::resolve_dr_fonts(host.core());
    let default_da = form
        .default_appearance
        .clone()
        .unwrap_or_else(|| b"/Helv 0 Tf 0 g".to_vec());

    let mut objects: Vec<ObjectWrite> = Vec::new();
    let mut superseded: Vec<ObjId> = Vec::new();
    for field in &targets {
        let Some(Object::Dict(field_dict)) = host.core().value(field.id) else {
            return Err(FormEditError::NotADictionary {
                id: field.id,
                key: "V",
            });
        };
        if field_dict.get(b"V").is_none() {
            out.inherited_not_removed
                .push(field.fully_qualified_name.clone());
            continue;
        }
        let mut updated = field_dict.clone();
        updated.remove(b"V");
        for w in &field.widgets {
            superseded.extend(appearance_object_ids(host.core(), w.id));
        }
        let merged_ap = redraw_empty(
            host,
            field,
            &default_da,
            &fonts,
            &mut objects,
            &mut out.layout,
        )?;
        if let Some(ap_id) = merged_ap {
            let mut ap = Dict::new();
            ap.insert(Name::from(b"N"), Object::Reference(ap_id));
            updated.insert(Name::from(b"AP"), Object::Dict(ap));
        }
        objects.push(ObjectWrite {
            id: field.id,
            before: host.core().state.get(&field.id).cloned(),
            after: Some(Object::Dict(updated)),
        });
        out.fields_purged.push(field.fully_qualified_name.clone());
        if field.flags.read_only() {
            out.read_only_purged
                .push(field.fully_qualified_name.clone());
        }
    }
    if out.fields_purged.is_empty() {
        return Ok(out);
    }
    let removals = unreferenced_after(host.core(), &objects, &superseded);
    out.appearance_objects_removed = removals.len();
    apply::commit(
        host,
        Command {
            kind: CommandKind::PurgePasswordValues,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(out)
}
