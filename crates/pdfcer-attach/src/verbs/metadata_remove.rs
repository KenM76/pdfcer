//! Removing metadata: the routing and staging around the verbs the host runs.
//!
//! `pdfcer_core::edit::RedactionsMut::remove_metadata` is the public surface.

use super::{AttachEditError, metadata_stage as stage};
use crate::doc_metadata::{
    MetadataItemId, MetadataRemoval, MetadataRemoveOptions, Target, metadata_inventory,
};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::checkpoint::{checkpoint, pushed_since};
use pdfcer_session::fold::coalesce;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::encryption_forbids;
use std::collections::HashSet;

/// The removals that go through another feature's own verb.
pub trait MetadataRemoveHost: SessionHost {
    /// Remove `target` (a comment, attachment, layer or the form data) with
    /// its verb, pushing any disclosure to `notes`; the refusal text on
    /// failure. Never called for a target that is not one of those four.
    ///
    /// # Errors
    ///
    /// The verb's refusal, as text.
    fn remove_by_verb(&mut self, target: &Target, notes: &mut Vec<String>) -> Result<(), String>;
}

/// Remove the items `ids` names; an item that fails is reported in
/// [`MetadataRemoval::not_removed`] and the rest still go. One undo entry.
///
/// # Errors
///
/// [`AttachEditError::DocumentEncrypted`] when the permissions forbid
/// modifying the document.
pub fn remove_metadata<H: MetadataRemoveHost>(
    host: &mut H,
    ids: &[MetadataItemId],
    options: &MetadataRemoveOptions,
) -> Result<MetadataRemoval, AttachEditError> {
    if encryption_forbids(&host.core().base, &[PermissionBit::ModifyContents]) {
        return Err(AttachEditError::DocumentEncrypted);
    }
    let listed: HashSet<MetadataItemId> =
        metadata_inventory(&host.core().view(), host.core().base.bytes())
            .items
            .into_iter()
            .map(|i| i.id)
            .collect();
    let mut out = MetadataRemoval::default();
    let mut seen = HashSet::new();
    let mut verbs = Vec::new();
    let mut direct = Vec::new();
    for id in ids.iter().filter(|id| seen.insert(*id)) {
        match id.target().filter(|_| listed.contains(id)) {
            None => out.not_found.push(id.clone()),
            Some(
                t @ (Target::Comment(_)
                | Target::Attachment(_)
                | Target::Layer(_)
                | Target::FormData),
            ) => verbs.push((id.clone(), t)),
            Some(t) => direct.push((id.clone(), t)),
        }
    }
    let start = checkpoint(host.core());
    for (id, target) in verbs {
        let result = host.remove_by_verb(&target, &mut out.disclosures);
        stage::record(&mut out, id, result);
    }
    let mut staged = stage::Staged::default();
    for (id, target) in direct {
        let result = stage::stage_metadata(
            host.core(),
            &target,
            options,
            &mut staged,
            &mut out.disclosures,
        );
        stage::record(&mut out, id, result);
    }
    stage::drop_emptied_info(host.core(), &mut staged);
    out.objects_freed = stage::commit_metadata_edits(host, staged);
    let pushed = pushed_since(host.core(), &start);
    if !coalesce(host, pushed, CommandKind::RemoveMetadata) {
        out.disclosures
            .push("the removal takes more than one undo".to_owned());
    }
    out.needs_full_rewrite = !out.removed.is_empty();
    Ok(out)
}
