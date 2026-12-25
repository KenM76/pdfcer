//! Preflight fixups on a session: one fixup over a scope, or every rule of
//! a profile that found something, as one undo step. The read-only planning
//! lives in `pdfcer_preflight::verbs::fixup_plan`.

use super::{CommandKind, EditSession};
use crate::preflight::{
    Fixup, FixupReport, FixupScope, FixupStep, FixupTools, PreflightReport, Profile,
};
pub(super) use pdfcer_preflight::verbs::fixup_plan::Reach;
use pdfcer_preflight::verbs::fixup_plan::{fixup_reach, plan_profile_fixups};

impl EditSession {
    /// Run one preflight fixup over `scope` as ONE undo step
    /// ([`CommandKind::ApplyFixup`]), and say what it changed and what it
    /// could not.
    ///
    /// The scope narrows page-scoped fixups (flatten, hairlines, colour
    /// conversion) to the pages of its violations, and a downsample to the
    /// images they point at; a document-level violation widens to every
    /// page. Ink, PDF/UA and PDF/X fixups always act on the whole document,
    /// and the step says so when the scope was narrower. A scope with no
    /// violation runs nothing and says so. Needs-a-person and incomplete
    /// findings never select anything.
    ///
    /// Never fails: a verb's refusal, a missing engine or ICC profile, and
    /// anything the verb left undone are in [`FixupReport::steps`]. A failed
    /// verb writes nothing. [`Fixup::ConvertToPdfx`] is reported unavailable
    /// when this runs inside an outer undo group, because that verb takes
    /// back its own entries.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_model::document::Document;
    /// use pdfcer_core::edit::EditSession;
    /// use pdfcer_core::preflight::{Fixup, FixupScope, FixupTools};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let doc = Document::from_bytes(
    ///     include_bytes!("../../../../fixtures/synthetic/hello.pdf").to_vec(),
    /// )?;
    /// let mut session = EditSession::new(doc);
    /// let fixup = Fixup::FixHairlines { min_width_pt: 0.25 };
    /// let report = session.apply_fixup(&fixup, &FixupScope::All, &FixupTools::new());
    /// print!("{}", report.to_text());
    /// # Ok(())
    /// # }
    /// ```
    pub fn apply_fixup(
        &mut self,
        fixup: &Fixup,
        scope: &FixupScope<'_>,
        tools: &FixupTools<'_>,
    ) -> FixupReport {
        let rule = match scope {
            FixupScope::Rule { rule_id, .. } => Some(*rule_id),
            _ => None,
        };
        let reach = fixup_reach(&self.view(), fixup, scope);
        self.fixup_run(|s| vec![s.fixup_step(fixup, &reach, tools, rule)])
    }

    /// Run the fixups of every rule of `profile` that has a violation in
    /// `report`, in profile order, as ONE undo step. A rule's own
    /// [`crate::preflight::ProfileRule::fixups`] are used; with `suggest`, a
    /// rule that names none uses [`Fixup::suggested`]. A rule with
    /// violations and no fixup gets an unavailable `none` step, and a fixup
    /// two rules share runs once with both rule ids. Every reach is resolved
    /// before the first write.
    ///
    /// `report` should come from this session as it stands; findings point
    /// at objects by index. Re-run preflight afterwards for what remains.
    pub fn apply_profile_fixups(
        &mut self,
        profile: &Profile,
        report: &PreflightReport,
        tools: &FixupTools<'_>,
        suggest: bool,
    ) -> FixupReport {
        let (planned, none) = {
            let view = self.view();
            plan_profile_fixups(profile, report, suggest, |fixup, scope| {
                fixup_reach(&view, fixup, scope)
            })
        };
        let mut out = self.fixup_run(|s| {
            let mut steps = Vec::new();
            for (fixup, reach, rules) in &planned {
                let mut step = s.fixup_step(fixup, reach, tools, None);
                step.rule_ids.clone_from(rules);
                steps.push(step);
            }
            steps
        });
        out.steps.extend(none);
        out
    }

    /// Run `body`, then fold every undo entry it left into one.
    fn fixup_run(&mut self, body: impl FnOnce(&mut Self) -> Vec<FixupStep>) -> FixupReport {
        let start = self.undo_top_serial();
        let nested = self.in_undo_group();
        let steps = body(self);
        let own = self
            .core
            .undo
            .iter()
            .rev()
            .take_while(|e| e.serial > start)
            .count();
        let undo_entries = if nested {
            0
        } else {
            self.coalesce_top(own, CommandKind::ApplyFixup);
            own.min(1)
        };
        FixupReport::new(steps, undo_entries)
    }
}

#[cfg(test)]
#[path = "apply_fixup_tests.rs"]
mod tests;
