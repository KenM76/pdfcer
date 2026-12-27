//! The optimize run over a session: plan against the session as it stands,
//! apply a plan as one undo entry, and the save-time structure rebuild.
//! The clean-up, discard and unembed commits are the session's own verbs,
//! reached through [`OptimizeHost`].

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_attach::doc_metadata::{MetadataItemId, MetadataRemoval, MetadataRemoveOptions};
use pdfcer_fontsub::font_unembed::UnembedRequest;
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_model::writer::{
    self, RebuildOptions, RebuildReport, SaveOptions, SaveReport, WriteError,
};
use pdfcer_session::apply;
use pdfcer_session::history::Command;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::apply_steps;
use super::fold::Fold;
use super::merge_fragments::FragmentHost;
use super::{catalog, gate, packs_under, plan, resubset, unembed};
use super::{discard_items::plan_discard, discard_objects::plan_discard_objects};
use crate::resubset_plan::claims_pdfa1;
use crate::space_audit::{self, ObjectSpace};
use crate::{DiscardObject, OptimizeError, OptimizePlan, OptimizeSettings, OptimizedFile};

const PDFA1_PACK_NOTE: &str =
    "object streams not packed: PDF/A-1 forbids them and cross-reference streams";

const COMPAT_PACK_NOTE: &str =
    "object streams not packed: they need PDF 1.5, above the compatibility target";

/// The session verbs an optimize run commits through. Each folds its entries
/// into the run's [`Fold`] and reports failures as an [`OptimizeError`].
pub trait OptimizeHost: FragmentHost {
    /// Delete the link annotation `id`; the count of objects removed.
    ///
    /// # Errors
    ///
    /// The reason it could not be deleted.
    fn delete_link(&mut self, id: ObjId) -> Result<usize, String>;
    /// Delete the bookmark `id` and its subtree; the count removed.
    ///
    /// # Errors
    ///
    /// The reason it could not be deleted.
    fn delete_bookmark(&mut self, id: ObjId) -> Result<usize, String>;
    /// Remove the named destinations `names`; the count removed.
    ///
    /// # Errors
    ///
    /// The reason they could not be removed.
    fn remove_named_destinations(&mut self, names: &[Vec<u8>]) -> Result<usize, String>;
    /// The catalog's object id, when the document has one.
    fn catalog_id(&self) -> Option<ObjId>;
    /// Remove the metadata items `ids`.
    ///
    /// # Errors
    ///
    /// The reason the whole request failed.
    fn remove_metadata(
        &mut self,
        ids: &[MetadataItemId],
        options: &MetadataRemoveOptions,
    ) -> Result<MetadataRemoval, String>;
    /// Unembed the fonts of `request`: the count unembedded, or `None` when
    /// the document has none to unembed.
    ///
    /// # Errors
    ///
    /// The reason the unembed failed.
    fn unembed_fonts(&mut self, request: &UnembedRequest) -> Result<Option<usize>, String>;
    /// Flatten the optional-content layer `layer`, keeping its content.
    ///
    /// # Errors
    ///
    /// The reason it could not be flattened.
    fn flatten_layer(&mut self, layer: ObjId) -> Result<(), String>;
    /// Smooth the line work of `page` to `tolerance`.
    ///
    /// # Errors
    ///
    /// The reason it could not be smoothed.
    fn smooth_page(&mut self, page: ObjId, tolerance: f64) -> Result<(), String>;
    /// The document as a full rewrite, as `to_full_bytes` writes it.
    ///
    /// # Errors
    ///
    /// The save refuses or fails.
    fn to_full_bytes(&self, options: &SaveOptions) -> Result<(Vec<u8>, SaveReport), WriteError>;
}

/// What `settings` would change in the session's current document, with a
/// note for every check skipped and every change the operator must weigh.
///
/// # Errors
///
/// A signed or otherwise refused document.
pub fn plan_optimize(
    core: &SessionCore,
    settings: &OptimizeSettings,
) -> Result<OptimizePlan, OptimizeError> {
    let mut notes = gate::optimize_gate(core, settings)?;
    let audit = space_audit::audit(&core.base);
    let rows: BTreeMap<ObjId, &ObjectSpace> = audit.objects.iter().map(|o| (o.id, o)).collect();
    let ids: BTreeSet<ObjId> = rows
        .keys()
        .chain(core.state.keys())
        .copied()
        .filter(|id| !core.deleted.contains(id))
        .collect();
    let mut plan = OptimizePlan::new(
        core.base.bytes().len() as u64,
        settings.smooth_tolerance,
        settings.compatibility,
    );
    plan::plan_streams(core, &mut plan, settings, &ids, &rows);
    if plan.changes.iter().any(|c| c.lossy) {
        notes.push("some changes are lossy; each is listed".to_owned());
    }
    if plan.uses_brotli() {
        notes.push(catalog::BROTLI_NOTE.to_owned());
    }
    if settings.structure.object_streams && claims_pdfa1(&core.view()) {
        notes.push(PDFA1_PACK_NOTE.to_owned());
    } else if settings.structure.object_streams && !packs_under(settings.compatibility) {
        notes.push(COMPAT_PACK_NOTE.to_owned());
    }
    plan.cleanup = super::cleanup_session::plan_cleanup(core, &settings.cleanup, &mut notes);
    plan.discard = plan_discard(core, settings.discard, &mut notes);
    plan.discard_objects = plan_discard_objects(core, settings, &mut notes);
    unembed::plan_unembed(core, &mut plan, settings, &mut notes);
    resubset::plan_resubset(core, &mut plan, settings, &mut notes);
    if plan
        .discard_objects
        .iter()
        .any(|o| o.object == DiscardObject::Bookmarks)
    {
        // Every bookmark goes anyway; listing the broken ones too would
        // count them twice.
        plan.cleanup.bookmarks.clear();
    }
    plan.notes = notes;
    Ok(plan)
}

/// Commit `plan` as one undo entry; returns the objects it touched.
///
/// # Errors
///
/// The plan is stale, or a step failed; everything committed is undone.
pub fn apply_optimize<H: OptimizeHost>(
    host: &mut H,
    plan: &OptimizePlan,
) -> Result<usize, OptimizeError> {
    if let Some(w) = plan
        .writes
        .iter()
        .find(|w| host.core().value(w.id) != Some(&w.before) || host.core().deleted.contains(&w.id))
    {
        return Err(OptimizeError::StalePlan { id: w.id });
    }
    unembed::check_unembed_fresh(host.core(), plan)?;
    resubset::check_resubset_fresh(host.core(), plan)?;
    let mut fold = Fold::new(host, CommandKind::Optimize { count: 0 });
    let removed = apply_steps::apply_cleanup(host, &plan.cleanup, &mut fold)?
        + apply_steps::apply_discard(host, &plan.discard, &mut fold)?
        + apply_steps::apply_discard_objects(
            host,
            &plan.discard_objects,
            plan.smooth_tolerance,
            &mut fold,
        )?
        + apply_steps::apply_unembed(host, plan, &mut fold)?;
    let mut objects = plan::stream_writes(host.core_mut(), &plan.writes);
    match resubset::resubset_writes(host.core_mut(), plan) {
        Ok(writes) => objects.extend(writes),
        Err(error) => {
            fold.roll_back(host);
            return Err(OptimizeError::ResubsetFailed {
                reason: error.to_string(),
            });
        }
    }
    let removals = resubset::resubset_removals(host.core(), plan);
    if !objects.is_empty() {
        objects.extend(catalog::catalog_writes(
            host.core(),
            plan.version_raise(),
            plan.uses_brotli(),
        ));
    }
    if objects.is_empty() {
        fold.finish(host, removed);
        return Ok(removed);
    }
    let count = objects.len() + removals.len();
    apply::commit(
        host,
        Command {
            kind: CommandKind::Optimize { count },
            objects,
            removals,
            trailer: None,
        },
    );
    fold.finish(host, count + removed);
    Ok(count + removed)
}

/// The optimized file for `plan` as a full rewrite, with `structure`
/// applied on top where the document allows it. The session is not changed.
///
/// # Errors
///
/// The save refuses or fails, or the rewritten bytes cannot be reloaded.
pub fn save_optimized<H: OptimizeHost>(
    host: &H,
    plan: &OptimizePlan,
    options: &SaveOptions,
    structure: &RebuildOptions,
) -> Result<(OptimizedFile, Option<RebuildReport>), WriteError> {
    let (bytes, _) = host.to_full_bytes(options)?;
    let structure = &RebuildOptions {
        object_streams: structure.object_streams
            && !claims_pdfa1(&host.core().view())
            && packs_under(plan.compatibility),
        ..*structure
    };
    let (bytes, report) = if structure.is_none() {
        (bytes, None)
    } else {
        let doc =
            Document::from_bytes(bytes).map_err(|e| WriteError::RewriteReload(Box::new(e)))?;
        let (rebuilt, report) = writer::rebuild(&doc, structure, options)?;
        (rebuilt, Some(report))
    };
    let original = host.core().base.bytes().len() as u64;
    Ok((
        // A linearized file is written even when it is larger: the
        // operator asked for the layout, not only for fewer bytes.
        crate::keep_if_smaller(
            bytes,
            original,
            plan.removes_content() || structure.linearize,
        ),
        report,
    ))
}
