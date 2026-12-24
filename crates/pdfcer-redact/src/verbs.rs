//! Redaction-mark verb bodies over the session base (decision 230).
//!
//! Workspace-internal: `pdfcer_core::edit::RedactionsMut` is the public
//! surface, and its `add_redaction` and `delete_redaction_mark` are one-line
//! delegators mapping [`MarkError`] onto `pdfcer_core::edit::EditError`
//! variant for variant. A verb takes any
//! [`SessionHost`](pdfcer_session::apply::SessionHost), so the wrapper's
//! commit hooks run exactly as when the body lived in core.

use pdfcer_annot::verbs::{
    AnnotEditError, annots_append, check_certification_for_annotation, remove_from_annots,
};
use pdfcer_forms::annot_author::{RedactSpec, build_redact_mark};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, PageTreeError};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::{AnnotKind, CommandKind};
use pdfcer_session::session::{SessionCore, encryption_forbids};

use crate::redaction_marks;

pub mod redact_handle;
pub mod session_state;

/// A refusal from a verb in this module.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart on
/// `pdfcer_core::edit::EditError`, where each is documented.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum MarkError {
    /// A refusal the annotation verbs share.
    Annot(AnnotEditError),
    EmptyGeometry,
    NotARedactionMark {
        id: ObjId,
    },
}

impl From<AnnotEditError> for MarkError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<PageTreeError> for MarkError {
    fn from(e: PageTreeError) -> Self {
        Self::Annot(e.into())
    }
}

/// Author a `/Redact` mark onto a page (ISO 32000-1 §12.5.6.23): body of
/// `RedactionsMut::add_redaction`.
///
/// # Errors
///
/// As that verb.
pub fn add_redaction<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    spec: &RedactSpec,
) -> Result<ObjId, MarkError> {
    let core = host.core_mut();
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    // Annotation-aware gate: authoring a `/Redact` mark is annotation
    // creation (§12.8.2.2 Table 254, `P = 3` permits); applying never comes
    // through here.
    check_certification_for_annotation(core)?;
    if spec.quads.is_empty() {
        return Err(MarkError::EmptyGeometry);
    }
    let slots = page_tree::page_slots(core)?;
    let count = slots.len();
    let page_id = slots
        .get(page_index)
        .ok_or(AnnotEditError::PageOutOfRange {
            index: page_index,
            count,
        })?
        .id;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(
            AnnotEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed }.into(),
        );
    }

    let (annot_id, mut objects) = authored_mark(core, spec, page_id)?;
    objects.append(&mut annots_append(core, page_id, &[annot_id], &slots)?);

    apply::commit(
        host,
        Command {
            kind: CommandKind::AddAnnotation {
                kind: AnnotKind::Redact,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(annot_id)
}

/// The new `/Redact` annotation and its appearance stream as writes, with
/// the annotation's id. No `/F Print`: a mark is transient review state, not
/// page content.
fn authored_mark(
    core: &mut SessionCore,
    spec: &RedactSpec,
    page_id: ObjId,
) -> Result<(ObjId, Vec<ObjectWrite>), MarkError> {
    let authored = build_redact_mark(spec);
    let exhausted = || AnnotEditError::ObjectNumbersExhausted;
    let ap_id = ObjId::new(core.alloc_number().ok_or_else(exhausted)?, 0);
    let annot_id = ObjId::new(core.alloc_number().ok_or_else(exhausted)?, 0);

    let mut ap_dict = authored.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let ap_span = core.stage_bytes(&authored.ap_content);
    let ap_stream = Object::Stream(Stream {
        dict: ap_dict,
        data_span: ap_span,
    });

    let mut annot = authored.annot;
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    annot.insert(Name::from(b"P"), Object::Reference(page_id));

    let write = |id, after| ObjectWrite {
        id,
        before: None,
        after: Some(after),
    };
    let objects = vec![
        write(ap_id, ap_stream),
        write(annot_id, Object::Dict(annot)),
    ];
    Ok((annot_id, objects))
}

/// Remove one unapplied `/Redact` mark and its appearance stream as one
/// undoable command: body of `RedactionsMut::delete_redaction_mark`.
///
/// # Errors
///
/// As that verb.
pub fn delete_redaction_mark<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
) -> Result<(), MarkError> {
    let core = host.core();
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    // Annotation deletion, which `P = 3` permits: an unapplied mark never
    // removed anything. `delete_annotation` routes a `/Redact` target here,
    // so this gate also governs that route.
    check_certification_for_annotation(core)?;

    // Walk the SESSION's pages and annotations, never the base, so a mark
    // authored this session is findable; `redaction_marks` is the one
    // definition of "a /Redact mark".
    let marks = redaction_marks(core);
    let not_a_mark = MarkError::NotARedactionMark { id: annot_id };
    let mark = marks
        .iter()
        .find(|m| m.annot_id == annot_id)
        .ok_or_else(|| not_a_mark.clone())?;
    let slots = page_tree::page_slots(core)?;
    let page_id = slots
        .get(mark.page_index)
        .ok_or_else(|| not_a_mark.clone())?
        .id;

    // Callers other than `delete_annotation` reach this verb directly.
    if let Some(id) = core.first_in_page_tree(&[annot_id])? {
        return Err(AnnotEditError::ObjectInPageTree {
            name: "the redaction mark".to_owned(),
            object: id.num,
        }
        .into());
    }

    let ap_id = core
        .value(annot_id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"AP").cloned())
        .map(|ap| core.resolve(&ap).clone())
        .and_then(|ap| {
            ap.as_dict()
                .and_then(|d| d.get(b"N").and_then(Object::as_reference))
        });

    let Some(Object::Dict(page_dict)) = core.value(page_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: page_id,
            key: "Annots",
        }
        .into());
    };
    let mut updated = page_dict.clone();
    // `Some` when `/Annots` is an indirect array (the patch lands on that
    // object and the page dict is untouched); `None` when it is inline.
    let objects = vec![match remove_from_annots(core, &mut updated, &[annot_id]) {
        Some(shared) => shared,
        None => core.dict_write(page_id, updated),
    }];

    // A mark's `/AP` `/N` is attacker-writable and may point anywhere:
    // filtered rather than refused, so a malformed `/AP` cannot make the
    // mark undeletable.
    let ap_id = ap_id.filter(|id| core.resolves_to_stream(*id));
    let removals = removals_of(core, std::iter::once(annot_id).chain(ap_id));

    apply::commit(
        host,
        Command {
            kind: CommandKind::DeleteRedactionMark,
            objects,
            removals,
            trailer: None,
        },
    );
    Ok(())
}

fn removals_of(core: &SessionCore, ids: impl Iterator<Item = ObjId>) -> Vec<Removal> {
    ids.filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect()
}
