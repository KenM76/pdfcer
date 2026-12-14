//! Renaming a field or grouping node (ISO 32000-1 §12.7.3.2, §7.9.2.2).

use pdfcer_fonts::textstring::encode_text_string;
use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::outcome::FieldRename;
use super::tree::sweep_action_targets;
use super::{FormEditError, check_certification, refuse_if_encrypted};
use crate::forms_author::{self, FieldPath};

/// Workspace-internal body of `FormsMut::rename_field`.
///
/// # Errors
///
/// As that verb.
pub fn rename_field<H: SessionHost + ?Sized>(
    host: &mut H,
    fqn: &str,
    new_partial: &str,
) -> Result<FieldRename, FormEditError> {
    refuse_if_encrypted(host.core())?;
    check_certification(host.core())?;

    // A partial name is ONE segment. Routing it through the same splitter
    // the authoring paths use means the period rule, the empty rule and
    // the depth rule cannot drift between create and rename — and a
    // caller who passes a dotted name here gets the period refusal rather
    // than a silently re-parented field.
    // `single_segment` is the one reading of "exactly one segment", shared
    // with `validate_partial_name`.
    let only_segment = forms_author::single_segment(new_partial)?;

    // What does the OLD name denote? A grouping node is renameable too —
    // it is the case that moves a whole subtree — so this accepts both,
    // and only `Vacant` is a failure.
    let target = match forms_author::resolve_field_path(host.core(), fqn)? {
        FieldPath::Terminal { id, .. } | FieldPath::Grouping { id } => id,
        FieldPath::Vacant { .. } => {
            return Err(FormEditError::FieldNotFound {
                name: fqn.to_owned(),
            });
        }
    };

    // The destination FQN: the same path with its LAST segment replaced.
    let mut path = forms_author::split_field_path(fqn)?;
    path.pop();
    path.push(only_segment.clone());
    let new_fqn = path.join(".");

    if new_fqn == fqn {
        // A no-op rename reaches neither the undo stack nor the file.
        return Ok(FieldRename {
            from: fqn.to_owned(),
            to: new_fqn,
            descendants_renamed: 0,
            // A no-op rename repairs nothing because it breaks nothing.
            action_targets_retargeted: 0,
        });
    }

    // Refused, not merged. See `RenameCollision`.
    if !matches!(
        forms_author::resolve_field_path(host.core(), &new_fqn)?,
        FieldPath::Vacant { .. }
    ) {
        return Err(crate::forms_author::FormAuthorError::RenameCollision {
            from: fqn.to_owned(),
            to: new_fqn,
        }
        .into());
    }

    // The blast radius, counted BEFORE the write, off the reader's
    // projection. `descendants_of` owns the definition — including the
    // separator in the prefix, which is what makes `Address` rename
    // `Address.City` and leave `Addressed` alone. Shared rather than
    // inlined so a shell needing the same notion (to re-key per-field
    // state it holds under the old names) cannot re-derive it slightly
    // differently.
    let descendants_renamed = crate::forms::parse_acroform(host.core())
        .map(|form| form.descendants_of(fqn).count())
        .unwrap_or(0);

    // REPAIR the actions that name this field, in the SAME command as
    // the rename itself. Two properties depend on it being one command:
    // undo restores the name and the buttons together, and a save can
    // never contain one without the other.
    //
    // The prefix carries the dot, which is what makes renaming `Address`
    // rewrite `Address.City` and leave `Addressed` alone -- the same
    // distinction `descendants_of` draws, and the same one that makes
    // `descendants_renamed` a real number rather than a guess.
    let old_prefix = format!("{fqn}.");
    let new_prefix = format!("{new_fqn}.");
    let matches = |name: &str| name == fqn || name.starts_with(&old_prefix);
    let replace = |name: &str| {
        if name == fqn {
            new_fqn.clone()
        } else {
            format!("{}{}", new_prefix, &name[old_prefix.len()..])
        }
    };
    let (action_targets_retargeted, mut action_writes) =
        sweep_action_targets(host.core(), &matches, Some(&replace));

    action_writes.retain(|w| w.id != target);
    let mut objects = vec![renamed_write(host.core(), target, fqn, &only_segment)?];
    objects.append(&mut action_writes);
    apply::commit(
        host,
        Command {
            kind: CommandKind::RenameFormField,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );

    Ok(FieldRename {
        from: fqn.to_owned(),
        to: new_fqn,
        descendants_renamed,
        action_targets_retargeted,
    })
}

/// The write giving `target` the new partial name `/T`.
fn renamed_write(
    core: &SessionCore,
    target: ObjId,
    fqn: &str,
    only_segment: &str,
) -> Result<ObjectWrite, FormEditError> {
    let Some(Object::Dict(dict)) = core.value(target) else {
        return Err(FormEditError::FieldNotFound {
            name: fqn.to_owned(),
        });
    };
    let mut dict = dict.clone();
    // A partial name is a text string (§7.9.2.2): outside PDFDocEncoding it is
    // UTF-16BE behind a BOM, never raw UTF-8.
    dict.insert(
        Name::from(b"T"),
        Object::String(encode_text_string(only_segment)),
    );

    // The field's own `/T` first, then the repairs. If the sweep already
    // staged a write for this object -- an action parked inside the field
    // dictionary itself is unusual but legal -- the `/T` edit wins and the
    // sweep's copy is dropped, because the sweep read the object BEFORE
    // this dictionary was rebuilt and would otherwise write the old name
    // back over it.
    Ok(ObjectWrite {
        id: target,
        before: core.state.get(&target).cloned(),
        after: Some(Object::Dict(dict)),
    })
}
