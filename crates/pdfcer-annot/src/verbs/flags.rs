//! Annotation flags (`/F`, ISO 32000-1 §12.5.3), the `/Open` window state
//! (Tables 172, 183) and the optional-content membership `/OC` (§8.11.3.3).

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::optional_content::oc_value_groups;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;

use super::{
    AnnotEditError, check_certification_for_annotation, is_registered_layer, locate_annotation,
};
use crate::annot::AnnotFlags;
use crate::annot_change::{AnnotationFlagsChange, AnnotationLayerChange, AnnotationOpenChange};

/// Workspace-internal body of `AnnotationsMut::set_annotation_flags`.
///
/// # Errors
///
/// As that verb.
pub fn set_annotation_flags<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    flags: AnnotFlags,
) -> Result<AnnotationFlagsChange, AnnotEditError> {
    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    let subtype = target.subtype_label();

    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    if target.subtype == b"Widget" {
        return Err(AnnotEditError::AnnotationMoveWrongVerb {
            subtype: "form widget".to_owned(),
            use_instead: "edit_widget",
            why: "a widget's /F is written through edit_widget's Visibility, a four-combination type that cannot express a contradictory pair; two writers of one key with different vocabularies is how a field reaches a state its own editor cannot describe",
        });
    }
    check_certification_for_annotation(host.core())?;

    let Some(Object::Dict(dict)) = host.core().value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "F",
        });
    };
    let mut updated = dict.clone();
    let before = target.flags;
    updated.insert(Name::from(b"F"), Object::Integer(i64::from(flags.0)));

    let command = Command {
        kind: CommandKind::SetAnnotationFlags,
        objects: vec![ObjectWrite {
            id: annot_id,
            before: host.core().state.get(&annot_id).cloned(),
            after: Some(Object::Dict(updated)),
        }],
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);

    Ok(AnnotationFlagsChange {
        subtype,
        before,
        after: flags,
    })
}

/// Workspace-internal body of `AnnotationsMut::set_annotation_open`.
///
/// # Errors
///
/// As that verb.
pub fn set_annotation_open<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    open: bool,
) -> Result<AnnotationOpenChange, AnnotEditError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    check_certification_for_annotation(host.core())?;

    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    let subtype = target.subtype_label();

    let Some(Object::Dict(current)) = host.core().value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "Open",
        });
    };
    let mut updated = current.clone();

    // Which objects carry an `/Open` worth writing? The annotation
    // itself only when its subtype HAS one -- Table 172 gives it to
    // `/Text` and Table 183 to `/Popup`, and nothing else in Table 169
    // has the key. Writing it onto a `/Square` would add a key the
    // standard does not define there, which is noise a later reader
    // could mistake for meaning.
    let takes_own_open = matches!(target.subtype.as_slice(), b"Text" | b"Popup");
    let popup_id = updated.get(b"Popup").and_then(Object::as_reference);

    let mut objects = Vec::new();
    let was = {
        let graph = host.core();
        match updated.get(b"Open").map(|o| graph.resolve(o)) {
            Some(Object::Boolean(v)) => Some(*v),
            _ => None,
        }
    };

    if takes_own_open {
        updated.insert(Name::from(b"Open"), Object::Boolean(open));
        objects.push(ObjectWrite {
            id: annot_id,
            before: host.core().state.get(&annot_id).cloned(),
            after: Some(Object::Dict(updated)),
        });
    }

    let mut popup_written = false;
    if let Some(pid) = popup_id
        && let Some(Object::Dict(popup)) = host.core().value(pid)
    {
        let mut popup = popup.clone();
        popup.insert(Name::from(b"Open"), Object::Boolean(open));
        objects.push(ObjectWrite {
            id: pid,
            before: host.core().state.get(&pid).cloned(),
            after: Some(Object::Dict(popup)),
        });
        popup_written = true;
    }

    let annotation_written = takes_own_open;
    if objects.is_empty() {
        // Nothing carries the key and nothing was invented. Reported as
        // a no-op rather than refused: asking a shape with no window to
        // open is a reasonable thing for a shell to do over a mixed
        // selection, and a refusal there would make the caller filter by
        // subtype -- which is the copy of this crate's knowledge that
        // `MarkupStyleSupport` exists to prevent.
        return Ok(AnnotationOpenChange {
            annot_id,
            subtype,
            open,
            was,
            annotation_written: false,
            popup_written: false,
        });
    }
    let command = Command {
        kind: CommandKind::SetAnnotationOpen,
        objects,
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);

    Ok(AnnotationOpenChange {
        annot_id,
        subtype,
        open,
        was,
        annotation_written,
        popup_written,
    })
}

/// `d` with its `/OC` set to `layer`, or removed when `layer` is `None`.
fn with_layer(d: &Dict, layer: Option<ObjId>) -> Dict {
    let mut d = d.clone();
    match layer {
        Some(l) => d.insert(Name::from(b"OC"), Object::Reference(l)),
        None => {
            d.remove(b"OC");
        }
    }
    d
}

/// Workspace-internal body of `AnnotationsMut::set_annotation_layer`.
///
/// # Errors
///
/// As that verb.
pub fn set_annotation_layer<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    layer: Option<ObjId>,
) -> Result<AnnotationLayerChange, AnnotEditError> {
    let (target, _all) = locate_annotation(host.core(), annot_id)?;
    if encryption_forbids(&host.core().base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    check_certification_for_annotation(host.core())?;
    if let Some(layer) = layer
        && !is_registered_layer(host.core(), layer)
    {
        return Err(AnnotEditError::LayerNotFound { id: layer });
    }
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype: String::from_utf8_lossy(&target.subtype).into_owned(),
        });
    }
    let Some(Object::Dict(dict)) = host.core().value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "OC",
        });
    };
    let before = dict.get(b"OC").and_then(Object::as_reference);
    let with_oc = |d: &Dict| with_layer(d, layer);
    let mut writes = Vec::new();
    let updated = with_oc(dict);
    if updated != *dict {
        writes.push((annot_id, updated));
    }
    let mut popup_written = false;
    if let Some(popup) = target.popup
        && let Some(Object::Dict(pd)) = host.core().value(popup)
    {
        let updated = with_oc(pd);
        popup_written = true;
        if updated != *pd {
            writes.push((popup, updated));
        }
    }
    let changed = !writes.is_empty();
    if changed {
        let objects = writes
            .into_iter()
            .map(|(id, after)| ObjectWrite {
                id,
                before: host.core().state.get(&id).cloned(),
                after: Some(Object::Dict(after)),
            })
            .collect();
        let command = Command {
            kind: CommandKind::SetAnnotationLayer { annot: annot_id },
            objects,
            removals: Vec::new(),
            trailer: None,
        };
        apply::commit(host, command);
    }
    Ok(AnnotationLayerChange {
        changed,
        subtype: target.subtype_label(),
        before,
        before_in_place: target
            .oc_in_place
            .map(|d| oc_value_groups(host.core(), &Object::Dict(d))),
        after: layer,
        popup_written,
    })
}
