//! The annotation step of [`EditSession::convert_to_pdfa`]: annotation
//! flags and the shape of the appearance dictionary (spec RAG
//! `pdfa__req__interactive.md` rows IA-1 to IA-10).
//!
//! A changed `/AP` is written as a direct dictionary on the annotation, so
//! an appearance dictionary shared with another annotation is never edited.

use super::{EditError, EditSession};
use crate::object::{Dict, ObjId, Object};
use crate::preflight::{PdfaConversionReport, PdfaLevel, annotation_subtype_permitted};
use pdfcer_preflight::verbs::Claims;
use pdfcer_preflight::verbs::pdfa_claim::Log;

impl EditSession {
    /// Make every page annotation's `/F` and `/AP` conform to `level`, as
    /// one commit, and report it (rule 4: annotations made visible and
    /// appearance states removed are disclosed).
    pub(super) fn settle_pdfa_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let pages: Vec<ObjId> = self.pages()?.iter().map(|p| p.id).collect();
        let mut log = Log {
            steps: &mut report.steps,
            disclosures: &mut report.disclosures,
        };
        Ok(Claims::new(self).settle_pdfa_annotations(level, &pages, &mut log)?)
    }

    /// IA-7: write the look pdfcer draws as the `/AP` of every markup
    /// annotation with none ([`Self::bake_missing_appearances`]), disclosed
    /// as inferred. Runs before IA-1/2, so a forbidden one is burned rather
    /// than deleted. One that cannot be derived is left for the validation.
    pub(super) fn bake_pdfa_appearances(
        &mut self,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let outcome = self.bake_missing_appearances(Default::default())?;
        if outcome.baked.is_empty() {
            return Ok(());
        }
        let n = outcome.baked.len();
        report
            .steps
            .push(format!("Generated {n} missing annotation appearance(s)."));
        report.disclosures.push(format!(
            "{n} annotation(s) had no appearance; pdfcer generated one from the annotation's \
             own geometry and colours, the look it already drew on screen."
        ));
        for b in &outcome.baked {
            if b.rect_changed {
                report.disclosures.push(format!(
                    "The /Rect of /{} {} R was widened to hold its generated appearance.",
                    b.subtype, b.annot_id
                ));
            }
            for note in &b.notes {
                report
                    .disclosures
                    .push(format!("/{} {} R: {note}", b.subtype, b.annot_id));
            }
        }
        Ok(())
    }

    /// IA-1, IA-2: burn each annotation of a subtype `level` forbids into
    /// its page ([`Self::flatten_annotations`]), or delete it when it cannot
    /// be burned; both disclosed. A direct one is left and disclosed.
    pub(super) fn remove_forbidden_annotations(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let mut burned = 0;
        let mut popups = 0;
        for (index, page) in self.pages()?.into_iter().enumerate() {
            let forbidden: Vec<(Option<ObjId>, Vec<u8>)> = self
                .page_annots(page.id)
                .iter()
                .filter_map(|item| {
                    let d = self.deref(item)?.as_dict()?;
                    let subtype = self.name_of(d, b"Subtype").unwrap_or_default();
                    (!annotation_subtype_permitted(level.part(), &subtype))
                        .then(|| (item.as_reference(), subtype))
                })
                .collect();
            for (id, subtype) in forbidden {
                let what = format!("A /{} annotation", String::from_utf8_lossy(&subtype));
                let Some(id) = id else {
                    report.disclosures.push(format!(
                        "{what} on page {} is forbidden but is a direct object; it was left.",
                        index + 1
                    ));
                    continue;
                };
                match self
                    .annotations_mut()
                    .flatten_annotations(index, Some(&[id]))
                {
                    Ok(outcome) => {
                        burned += outcome.flattened;
                        popups += outcome.popups_removed;
                    }
                    Err(EditError::AnnotationNotFlattenable { reason, .. }) => {
                        let line = match self.annotations_mut().delete_annotation(id) {
                            Ok(_) => format!(
                                "{what} ({id} R) is forbidden and was deleted: it could not be \
                                 burned into the page because {reason}."
                            ),
                            Err(e) => format!("{what} ({id} R) is forbidden and was left: {e}."),
                        };
                        report.disclosures.push(line);
                    }
                    Err(e) => report
                        .disclosures
                        .push(format!("{what} ({id} R) is forbidden and was left: {e}.")),
                }
            }
        }
        if burned > 0 {
            report.steps.push(format!(
                "Burned {burned} annotation(s) of a subtype PDF/A forbids into the page."
            ));
            report.disclosures.push(format!(
                "{burned} annotation(s) of a forbidden subtype are now page content, no \
                 longer annotations; {popups} pop-up(s) went with them."
            ));
        }
        Ok(())
    }

    /// The page's `/Annots` entries, through one reference.
    pub(super) fn page_annots(&self, page: ObjId) -> Vec<Object> {
        let annots = self
            .value(page)
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"Annots"));
        match annots.and_then(|o| self.deref(o)) {
            Some(Object::Array(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    /// The name at `key`, following one reference.
    pub(super) fn name_of(&self, d: &Dict, key: &[u8]) -> Option<Vec<u8>> {
        pdfcer_preflight::verbs::pdfa_annots::name_of(&self.core, d, key)
    }

    /// `value`, following one reference.
    pub(super) fn deref<'v>(&'v self, value: &'v Object) -> Option<&'v Object> {
        self.core.deref(Some(value))
    }
}
