//! The commands behind `EditSession::unembed_fonts` and
//! `EditSession::embed_fonts`: a plan in, one undoable [`Command`] out.
//!
//! The session owns the guards, the plan and the commit; these build the
//! object writes from the session state.

pub mod handle;
pub mod session;

use std::collections::BTreeMap;

use pdfcer_model::filters::flate;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use crate::font_embed_missing::{self, EmbedPlan, EmbedRequest, EmbedTarget};
use crate::font_unembed::{self, UnembedPlan, UnembedTarget};

/// The object-number space ran out while allocating a font program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumbersExhausted;

/// The font dictionary or descriptor as already edited in `edits`, else as
/// stored; `None` when it is not a dictionary.
fn current_dict(core: &SessionCore, edits: &BTreeMap<ObjId, Dict>, id: ObjId) -> Option<Dict> {
    match edits.get(&id) {
        Some(d) => Some(d.clone()),
        None => core.value(id).and_then(Object::as_dict).cloned(),
    }
}

/// Edit one target font and its descriptor into `edits`; `false` when either
/// is not a dictionary, and the target contributes nothing.
fn unembed_target(
    core: &SessionCore,
    target: &UnembedTarget,
    edits: &mut BTreeMap<ObjId, Dict>,
) -> bool {
    let Some(mut updated_font) = current_dict(core, edits, target.id) else {
        return false;
    };
    let mut font_changed = false;
    if let Some(new_name) = &target.rename {
        updated_font.insert(
            Name::from(b"BaseFont"),
            Object::Name(Name(new_name.as_bytes().to_vec())),
        );
        font_changed = true;
    }
    match target.descriptor_id {
        Some(descriptor_id) => {
            let Some(mut updated) = current_dict(core, edits, descriptor_id) else {
                return false;
            };
            if font_unembed::strip_descriptor(&mut updated, target) {
                edits.insert(descriptor_id, updated);
            }
        }
        None => {
            if let Some(Object::Dict(inline)) = updated_font.get(b"FontDescriptor") {
                let mut updated = inline.clone();
                if font_unembed::strip_descriptor(&mut updated, target) {
                    updated_font.insert(Name::from(b"FontDescriptor"), Object::Dict(updated));
                    font_changed = true;
                }
            }
        }
    }
    if font_changed {
        edits.insert(target.id, updated_font);
    }
    true
}

/// The font program and `/CIDSet` this target frees; a `/CIDSet` that is not
/// a stream is left alone.
fn freed_objects(core: &SessionCore, target: &UnembedTarget) -> Vec<Removal> {
    let cid_set = target.cid_set_id.filter(|id| core.resolves_to_stream(*id));
    target
        .program_id
        .filter(|_| target.program_freed)
        .into_iter()
        .chain(cid_set)
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect()
}

/// The command that removes every target in `plan`.
///
/// Edits are keyed by object id so two targets sharing one descriptor land
/// their edits on one write.
#[must_use]
pub fn unembed_command(core: &SessionCore, plan: &UnembedPlan) -> Command {
    let mut edits: BTreeMap<ObjId, Dict> = BTreeMap::new();
    let mut removals: Vec<Removal> = Vec::new();
    for target in &plan.targets {
        if unembed_target(core, target, &mut edits) {
            removals.extend(freed_objects(core, target));
        }
    }
    let objects = edits
        .into_iter()
        .map(|(id, dict)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(Object::Dict(dict)),
        })
        .collect();
    Command {
        kind: CommandKind::UnembedFonts {
            count: plan.targets.len(),
        },
        objects,
        removals,
        trailer: None,
    }
}

fn alloc(core: &mut SessionCore) -> Result<ObjId, NumbersExhausted> {
    core.alloc_number()
        .map(|n| ObjId::new(n, 0))
        .ok_or(NumbersExhausted)
}

/// Stage one target's donor program and the dictionaries that reference it
/// into `edits`; nothing when the donor or the font dictionary is gone.
fn embed_target(
    core: &mut SessionCore,
    request: &EmbedRequest,
    target: &EmbedTarget,
    edits: &mut BTreeMap<ObjId, Object>,
) -> Result<(), NumbersExhausted> {
    let Some(donor) = target
        .base_font
        .as_deref()
        .and_then(|name| request.supplied.get(name))
    else {
        return Ok(());
    };
    let Some(font_dict) = core.value(target.id).and_then(Object::as_dict).cloned() else {
        return Ok(());
    };
    let current_descriptor = match target.descriptor_id {
        Some(id) => core.value(id).and_then(Object::as_dict).cloned(),
        None => font_dict
            .get(b"FontDescriptor")
            .and_then(Object::as_dict)
            .cloned(),
    };
    // `/Length1` is the decoded length (ISO 32000-1 Table 127), taken from
    // the donor, never from the compressed buffer.
    let compressed = flate::encode(&donor.program);
    let program_id = alloc(core)?;
    let new_descriptor_id = if target.descriptor_written {
        alloc(core)?
    } else {
        program_id
    };
    let built = font_embed_missing::target_edits(
        &core.view(),
        &font_dict,
        current_descriptor.as_ref(),
        target,
        program_id,
        new_descriptor_id,
        compressed.len(),
    );
    let Some(built) = built else {
        return Ok(());
    };
    let span = core.stage_bytes(&compressed);
    edits.insert(
        program_id,
        Object::Stream(Stream {
            dict: built.stream_dict,
            data_span: span,
        }),
    );
    if let Some(descriptor) = built.descriptor {
        let id = target.descriptor_id.unwrap_or(new_descriptor_id);
        edits.insert(id, Object::Dict(descriptor));
    }
    if let Some(dict) = built.font_dict {
        edits.insert(target.id, Object::Dict(dict));
    }
    Ok(())
}

/// The command that embeds every target in `plan` from the donors in
/// `request`, staging each program's bytes in `core`.
///
/// # Errors
///
/// [`NumbersExhausted`] when no object number is left for a program.
pub fn embed_command(
    core: &mut SessionCore,
    request: &EmbedRequest,
    plan: &EmbedPlan,
) -> Result<Command, NumbersExhausted> {
    let mut edits: BTreeMap<ObjId, Object> = BTreeMap::new();
    for target in &plan.targets {
        embed_target(core, request, target, &mut edits)?;
    }
    let objects = edits
        .into_iter()
        .map(|(id, value)| ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(value),
        })
        .collect();
    Ok(Command {
        kind: CommandKind::EmbedFonts {
            count: plan.targets.len(),
        },
        objects,
        removals: Vec::new(),
        trailer: None,
    })
}
