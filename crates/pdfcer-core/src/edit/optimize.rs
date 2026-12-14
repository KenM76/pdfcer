//! Optimize on a session: [`EditSession::plan_optimize`],
//! [`EditSession::apply_optimize`] and [`EditSession::save_optimized`].

use std::collections::{BTreeMap, BTreeSet};

use super::{Command, CommandKind, EditSession};
use crate::document::Document;
use crate::object::ObjId;
use crate::optimize::resubset_plan::claims_pdfa1;
use crate::optimize::verbs::{self, packs_under};
use crate::optimize::{OptimizeError, OptimizePlan, OptimizeSettings, OptimizedFile, Refusal};
use crate::space_audit::{self, ObjectSpace};
use crate::writer::{self, RebuildOptions, RebuildReport, SaveOptions, WriteError};

impl EditSession {
    /// Plan an optimize run over the session as it stands, performing every
    /// encoding in memory (see [`crate::optimize`]). Changes nothing.
    ///
    /// Categories and page uses come from a space audit of the file as
    /// opened; an object created in this session has neither, so only id,
    /// size and filter constraints select it.
    ///
    /// # Errors
    ///
    /// [`OptimizeError::Refused`] for an encrypted document, or a signed one
    /// without [`OptimizeSettings::allow_signed`].
    ///
    /// # Example
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::EditSession, optimize::Preset};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// # let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/synthetic/hello.pdf"))?;
    /// let session = EditSession::new(Document::from_bytes(bytes)?);
    /// let plan = session.plan_optimize(&Preset::Standard.settings())?;
    /// println!("{} streams, {} B saved", plan.changes.len(), plan.stream_saving());
    /// # Ok(()) }
    /// ```
    pub fn plan_optimize(
        &self,
        settings: &OptimizeSettings,
    ) -> Result<OptimizePlan, OptimizeError> {
        let mut notes = self.optimize_gate(settings)?;
        let audit = space_audit::audit(&self.core.base);
        let rows: BTreeMap<ObjId, &ObjectSpace> = audit.objects.iter().map(|o| (o.id, o)).collect();
        let ids: BTreeSet<ObjId> = rows
            .keys()
            .chain(self.core.state.keys())
            .copied()
            .filter(|id| !self.core.deleted.contains(id))
            .collect();
        let mut plan = OptimizePlan::new(
            self.core.base.bytes().len() as u64,
            settings.smooth_tolerance,
            settings.compatibility,
        );
        verbs::plan::plan_streams(&self.core, &mut plan, settings, &ids, &rows);
        if plan.changes.iter().any(|c| c.lossy) {
            notes.push("some changes are lossy; each is listed".to_owned());
        }
        if plan.uses_brotli() {
            notes.push(crate::optimize::verbs::catalog::BROTLI_NOTE.to_owned());
        }
        if settings.structure.object_streams && claims_pdfa1(&self.view()) {
            notes.push(PDFA1_PACK_NOTE.to_owned());
        } else if settings.structure.object_streams && !packs_under(settings.compatibility) {
            notes.push(COMPAT_PACK_NOTE.to_owned());
        }
        plan.cleanup = self.plan_cleanup(&settings.cleanup, &mut notes);
        plan.discard = self.plan_discard(settings.discard, &mut notes);
        plan.discard_objects = self.plan_discard_objects(settings, &mut notes);
        self.plan_unembed(&mut plan, settings, &mut notes);
        verbs::resubset::plan_resubset(&self.core, &mut plan, settings, &mut notes);
        if plan
            .discard_objects
            .iter()
            .any(|o| o.object == crate::optimize::DiscardObject::Bookmarks)
        {
            // Every bookmark goes anyway; listing the broken ones too would
            // count them twice.
            plan.cleanup.bookmarks.clear();
        }
        plan.notes = notes;
        Ok(plan)
    }

    /// The refusals, or the disclosures for overridden ones.
    fn optimize_gate(&self, settings: &OptimizeSettings) -> Result<Vec<String>, OptimizeError> {
        let mut refusals = Vec::new();
        let mut notes = Vec::new();
        if self.core.base.encryption().is_some() {
            refusals.push(Refusal::Encrypted);
        }
        let census = crate::signature::census(self);
        if census.signatures > 0 {
            if settings.allow_signed {
                notes.push(format!(
                    "{} signature(s) will be invalidated by the rewrite",
                    census.signatures
                ));
            } else {
                refusals.push(Refusal::Signed {
                    signatures: census.signatures,
                    certifications: census.certifications,
                });
            }
        }
        if refusals.is_empty() {
            Ok(notes)
        } else {
            Err(OptimizeError::Refused(refusals))
        }
    }

    /// Commit `plan` as ONE undoable command and return how many objects it
    /// rewrote or removed. Pair with [`Self::save_optimized`].
    ///
    /// # Errors
    ///
    /// [`OptimizeError::StalePlan`] when an object the plan rewrites has
    /// changed since planning, and [`OptimizeError::CleanupFailed`] when a
    /// clean-up deletion fails, [`OptimizeError::DiscardFailed`] or
    /// [`OptimizeError::ObjectDiscardFailed`] when a discarded item cannot
    /// be removed, [`OptimizeError::ResubsetFailed`] when a re-subset
    /// write cannot be made. Nothing is committed in any case.
    pub fn apply_optimize(&mut self, plan: &OptimizePlan) -> Result<usize, OptimizeError> {
        if let Some(w) = plan
            .writes
            .iter()
            .find(|w| self.value(w.id) != Some(&w.before) || self.core.deleted.contains(&w.id))
        {
            return Err(OptimizeError::StalePlan { id: w.id });
        }
        self.check_unembed_fresh(plan)?;
        verbs::resubset::check_resubset_fresh(&self.core, plan)?;
        let mut fold = super::optimize_cleanup::Fold::new(self, CommandKind::Optimize { count: 0 });
        let removed = self.apply_cleanup(&plan.cleanup, &mut fold)?
            + self.apply_discard(&plan.discard, &mut fold)?
            + self.apply_discard_objects(
                &plan.discard_objects,
                plan.smooth_tolerance,
                &mut fold,
            )?
            + self.apply_unembed(plan, &mut fold)?;
        let mut objects = verbs::plan::stream_writes(&mut self.core, &plan.writes);
        match verbs::resubset::resubset_writes(&mut self.core, plan) {
            Ok(writes) => objects.extend(writes),
            Err(error) => {
                fold.roll_back(self);
                return Err(OptimizeError::ResubsetFailed {
                    reason: error.to_string(),
                });
            }
        }
        let removals = verbs::resubset::resubset_removals(&self.core, plan);
        if !objects.is_empty() {
            objects.extend(verbs::catalog::catalog_writes(
                &self.core,
                plan.version_raise(),
                plan.uses_brotli(),
            ));
        }
        if objects.is_empty() {
            fold.finish(self, removed);
            return Ok(removed);
        }
        let count = objects.len() + removals.len();
        self.commit(Command {
            kind: CommandKind::Optimize { count },
            objects,
            removals,
            trailer: None,
        });
        fold.finish(self, count + removed);
        Ok(count + removed)
    }

    /// The full rewrite of this session, rebuilt under `structure`, written
    /// **only if it is strictly smaller** than the file as opened (decision
    /// 191's whole-file rule) **or `plan` removes content**
    /// ([`OptimizePlan::removes_content`]): a removal the operator asked for
    /// is not dropped because it did not save bytes. `plan` is the one
    /// passed to [`Self::apply_optimize`]. The report is `None` when
    /// `structure` is all off and the file's structure was kept.
    /// Object streams are not packed in a document claiming PDF/A-1, which
    /// forbids them and cross-reference streams (ISO 19005-1 §6.1.4).
    ///
    /// # Errors
    ///
    /// As [`Self::to_full_bytes`], and [`WriteError::RewriteReload`] if the
    /// rewrite cannot be reloaded for the rebuild.
    pub fn save_optimized(
        &self,
        plan: &OptimizePlan,
        options: &SaveOptions,
        structure: &RebuildOptions,
    ) -> Result<(OptimizedFile, Option<RebuildReport>), WriteError> {
        let (bytes, _) = self.to_full_bytes(options)?;
        let structure = &RebuildOptions {
            object_streams: structure.object_streams
                && !claims_pdfa1(&self.view())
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
        let original = self.core.base.bytes().len() as u64;
        Ok((
            // A linearized file is written even when it is larger: the
            // operator asked for the layout, not only for fewer bytes.
            crate::optimize::keep_if_smaller(
                bytes,
                original,
                plan.removes_content() || structure.linearize,
            ),
            report,
        ))
    }
}

/// The plan note for object streams left unpacked under a PDF/A-1 claim.
const PDFA1_PACK_NOTE: &str =
    "object streams not packed: PDF/A-1 forbids them and cross-reference streams";

/// The plan note for object streams left unpacked under a target below 1.5.
const COMPAT_PACK_NOTE: &str =
    "object streams not packed: they need PDF 1.5, above the compatibility target";

#[cfg(test)]
#[path = "optimize_resubset_tests.rs"]
mod resubset_tests;
