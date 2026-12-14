//! [`EditSession::flatten_transparency`]: replace a page's transparent
//! painting with an opaque drawing of how it composites (ISO 32000-2 §11).
//!
//! The drawing comes from an injected [`TransparencyFlattener`]; this file
//! writes it. In [`FlattenMode::Overlay`] the page keeps its content and
//! the transparency that content selects is switched off copy-on-write: an
//! `ExtGState` becomes a direct opaque copy, an image a copy without its
//! soft mask, a form a copy without its `/Group`, so an object another page
//! shares is never changed under it.

use std::collections::BTreeSet;

use super::{Command, CommandKind, EditError, EditSession, ObjectWrite, PageSlot};
use pdfcer_preflight::verbs::flatten::{self, Neutral};
use pdfcer_preflight::verbs::Claims;
use crate::graph::ObjectGraph as _;
use crate::object::{Dict, Name, ObjId, Object};
use crate::transparency::{
    self, FlattenMode, FlattenOptions, FlattenTransparencyReport, FlattenedPage, PageFlattenReport,
    TransparencyFlattener, TransparencyUse,
};

/// One page to write: index, page object, the scan, the drawing.
type Plan = (usize, ObjId, TransparencyUse, FlattenedPage);

impl EditSession {
    /// Flatten transparency on `pages` (0-based) as one undo entry,
    /// [`CommandKind::FlattenTransparency`].
    ///
    /// A page whose content uses no transparency
    /// ([`crate::transparency::has_transparency`]) is left untouched and
    /// reported with `mode: None`. Annotations that use transparency are
    /// left as they are and listed in
    /// [`PageFlattenReport::annotations_left`]; flatten them first with
    /// [`Self::flatten_annotations`] to include them. Everything the
    /// flattener inferred (rasterised areas, outlined text, spot inks
    /// redrawn in process colour) is in the report and its
    /// [`FlattenTransparencyReport::disclosures`] (rule 4).
    ///
    /// Every page is read and flattened before the first write, so a
    /// failure writes nothing.
    ///
    /// # Errors
    ///
    /// - [`EditError::DocumentEncrypted`], a certification refusal or
    ///   [`EditError::ObjectCreationWouldExposeHiddenObjects`]: the same
    ///   guards as [`Self::flatten_annotations`].
    /// - [`EditError::FlattenPpiOutOfRange`]: `raster_ppi` is outside
    ///   [`FlattenOptions::MIN_PPI`]`..=`[`FlattenOptions::MAX_PPI`].
    /// - [`EditError::PageOutOfRange`]: an index past the last page.
    /// - [`EditError::TransparencyFlattenFailed`]: the flattener failed,
    ///   or named a raster patch the page already uses.
    pub fn flatten_transparency(
        &mut self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
    ) -> Result<FlattenTransparencyReport, EditError> {
        self.flatten_guards()?;
        let ppi = options.raster_ppi;
        if !(FlattenOptions::MIN_PPI..=FlattenOptions::MAX_PPI).contains(&ppi) {
            return Err(EditError::FlattenPpiOutOfRange {
                ppi,
                min: FlattenOptions::MIN_PPI,
                max: FlattenOptions::MAX_PPI,
            });
        }
        let slots = self.page_slots()?;
        let (plans, mut report) = self.plan_flatten(pages, options, flattener, &slots)?;
        if plans.is_empty() {
            report.disclosures = flatten::disclosures(&report, ppi);
            return Ok(report);
        }
        let mut objects: Vec<ObjectWrite> = Vec::new();
        let mut memo = Neutral::default();
        let mut wrap = None;
        let count = plans.len();
        for (index, page_id, found, flat) in plans {
            self.write_flattened(page_id, &slots, &flat, &mut memo, &mut wrap, &mut objects)?;
            report.pages.push(flatten::page_report(index, found, flat));
        }
        report.pages.sort_by_key(|p| {
            pages
                .iter()
                .position(|&i| i == p.page)
                .unwrap_or(usize::MAX)
        });
        report.changed = true;
        report.disclosures = flatten::disclosures(&report, ppi);
        self.commit(Command {
            kind: CommandKind::FlattenTransparency { pages: count },
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(report)
    }

    /// The read phase: scan each page asked for once, and flatten those
    /// whose content uses transparency.
    fn plan_flatten(
        &self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
        slots: &[PageSlot],
    ) -> Result<(Vec<Plan>, FlattenTransparencyReport), EditError> {
        let all = crate::page_tree::pages_in(&self.graph())?;
        let mut seen = BTreeSet::new();
        let mut wanted = Vec::new();
        for &index in pages {
            let page = all.get(index).ok_or(EditError::PageOutOfRange {
                index,
                count: all.len(),
            })?;
            if seen.insert(index) {
                wanted.push((index, page));
            }
        }
        let mut report = FlattenTransparencyReport::default();
        let mut plans = Vec::new();
        for (index, page) in wanted {
            let found = transparency::scan_page(&self.graph(), page);
            if !found.in_page_content() {
                report
                    .pages
                    .push(PageFlattenReport::untouched(index, found));
                continue;
            }
            let failed = |reason: String| EditError::TransparencyFlattenFailed {
                page: index,
                reason,
            };
            let flat = flattener
                .flatten_page(&self.view(), index, options)
                .map_err(|e| failed(e.to_string()))?;
            if let Some(name) = self.taken_patch_name(page.id, slots, &flat) {
                return Err(failed(format!("the raster name /{name} is already in use")));
            }
            plans.push((index, page.id, found, flat));
        }
        Ok((plans, report))
    }

    /// A raster patch name an overlay would shadow in the page's
    /// `/XObject` resources.
    fn taken_patch_name(
        &self,
        page_id: ObjId,
        slots: &[PageSlot],
        flat: &FlattenedPage,
    ) -> Option<String> {
        if flat.mode != FlattenMode::Overlay {
            return None;
        }
        let res = self.effective_resources(page_id, slots);
        let graph = self.graph();
        let xobj = res
            .get(b"XObject")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_dict)?;
        flat.images
            .iter()
            .find(|p| xobj.get(p.name.as_bytes()).is_some())
            .map(|p| p.name.clone())
    }

    /// Write one page's drawing: the content stream, its raster patches,
    /// and the page dictionary without `/Group`.
    fn write_flattened(
        &mut self,
        page_id: ObjId,
        slots: &[PageSlot],
        flat: &FlattenedPage,
        memo: &mut Neutral,
        wrap: &mut Option<crate::page_tree::WrapStreams>,
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<(), EditError> {
        let Some(Object::Dict(page_dict)) = self.value(page_id).cloned() else {
            return Err(EditError::NotADictionary {
                id: page_id,
                key: "Contents",
            });
        };
        let mut updated = page_dict;
        updated.remove(b"Group");
        let mut xobjects = Vec::new();
        for patch in &flat.images {
            let id = Claims::new(self).write_patch(patch, objects)?;
            xobjects.push((patch.name.as_bytes().to_vec(), id));
        }
        let content = Claims::new(self).flate_stream(Dict::new(), &flat.content, objects)?;
        match flat.mode {
            FlattenMode::Rebuilt => {
                updated.insert(Name::from(b"Contents"), Object::Reference(content));
                updated.insert(Name::from(b"Resources"), Object::Dict(Dict::new()));
            }
            _ => {
                let graph = self.graph();
                let res = updated
                    .get(b"Resources")
                    .map(|o| graph.resolve(o))
                    .and_then(Object::as_dict)
                    .cloned()
                    .unwrap_or_else(|| self.effective_resources(page_id, slots));
                let res = Claims::new(self)
                    .neutral_resources(&res, memo, 0, objects)?
                    .unwrap_or(res);
                updated.insert(Name::from(b"Resources"), Object::Dict(res));
                self.append_page_content(&mut updated, content, wrap, objects)?;
            }
        }
        if !xobjects.is_empty() {
            self.add_page_xobjects(&mut updated, page_id, &xobjects, slots);
        }
        objects.push(self.core.dict_write(page_id, updated));
        Ok(())
    }

    /// Flatten every page for a conversion: one step line, and a disclosure
    /// per annotation left unflattened plus the flatten's own.
    pub(super) fn flatten_every_page(
        &mut self,
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
        steps: &mut Vec<String>,
        disclosures: &mut Vec<String>,
    ) -> Result<FlattenTransparencyReport, EditError> {
        let pages: Vec<usize> = (0..self.pages()?.len()).collect();
        let flat = self.flatten_transparency(&pages, options, flattener)?;
        let flattened = flat.pages.iter().filter(|p| p.mode.is_some()).count();
        steps.push(format!(
            "Flattened transparency on {flattened} of {} page(s).",
            pages.len()
        ));
        for p in &flat.pages {
            for annot in &p.annotations_left {
                disclosures.push(format!(
                    "Page {}: annotation {annot} R uses transparency and was not flattened.",
                    p.page + 1
                ));
            }
        }
        disclosures.extend(flat.disclosures.iter().cloned());
        Ok(flat)
    }
}

#[cfg(test)]
#[path = "flatten_transparency_tests.rs"]
mod tests;
