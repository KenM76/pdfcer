//! The lossy attachment step of [`EditSession::convert_to_pdfa`]: embedded
//! files the level forbids (spec RAG `pdfa__req__embedded_oc_misc.md` rows
//! EO-1, EO-2 at 1b; EO-4 at 2b; ISO 19005-1 §6.1.11, -2 §6.8). Removed
//! only with [`PdfaConversion::remove_attachments`]; otherwise disclosed
//! and left for the validation to refuse.

use super::{CommandKind, EditSession, ObjectWrite};
use crate::object::{Dict, ObjId, Object};
use crate::preflight::{
    EmbeddedPdfa, PdfaConversion, PdfaConversionReport, PdfaLevel, embedded_pdfa_1_or_2,
};

impl EditSession {
    /// Remove, or disclose, the embedded files `level` forbids.
    pub(super) fn remove_pdfa_files(
        &mut self,
        level: PdfaLevel,
        conversion: &PdfaConversion,
        report: &mut PdfaConversionReport,
    ) {
        let part = level.part();
        if part == 3 {
            return;
        }
        let mut forbidden = Vec::new();
        for (id, spec) in self.file_specs() {
            match self.forbidden_reason(part, &spec) {
                Some(Ok(reason)) => forbidden.push((id, spec, reason)),
                Some(Err(())) => report.disclosures.push(format!(
                    "Attachment {} ({id} R) could not be decoded to check whether {} allows \
                     it; it was kept.",
                    file_name(&spec),
                    level.claim()
                )),
                None => {}
            }
        }
        let tree = (part == 1)
            .then(|| self.names_without_embedded_files())
            .flatten();
        if forbidden.is_empty() && tree.is_none() {
            return;
        }
        if !conversion.remove_attachments {
            report.disclosures.push(format!(
                "{} attachment(s) are not allowed in {} and were kept, so the claim will be \
                 refused; ask for attachments to be removed to convert.",
                forbidden.len().max(1),
                level.claim()
            ));
            return;
        }
        let mut writes: Vec<ObjectWrite> = Vec::new();
        for (id, mut spec, reason) in forbidden {
            spec.remove(b"EF");
            spec.remove(b"RF");
            report.disclosures.push(format!(
                "Removed the embedded file of attachment {} ({id} R): {reason}.",
                file_name(&spec)
            ));
            writes.push(self.write_of(id, Object::Dict(spec)));
        }
        if let Some((holder, value)) = tree {
            report
                .disclosures
                .push("Removed the document's attachment list (/EmbeddedFiles).".to_owned());
            writes.push(self.write_of(holder, value));
        }
        report.steps.push(format!(
            "Removed the attachments {} does not allow.",
            level.claim()
        ));
        self.commit_writes(CommandKind::ConvertToPdfa, writes);
    }

    /// Every top-level file specification holding `/EF`.
    pub(super) fn file_specs(&self) -> Vec<(ObjId, Dict)> {
        crate::prepress::live_ids(&self.view())
            .into_iter()
            .filter_map(|id| {
                let d = self.value(id)?.as_dict()?;
                d.contains_key(b"EF").then(|| (id, d.clone()))
            })
            .collect()
    }

    /// Why `part` forbids `spec`'s files: `None` when it allows them,
    /// `Err` when an embedded file could not be decoded to tell.
    fn forbidden_reason(&self, part: u8, spec: &Dict) -> Option<Result<&'static str, ()>> {
        if part == 1 {
            return Some(Ok("PDF/A-1 allows no embedded files"));
        }
        let view = self.view();
        let ef = match spec.get(b"EF")? {
            Object::Reference(r) => self.value(*r)?.as_dict()?,
            Object::Dict(d) => d,
            _ => return None,
        };
        let mut unread = false;
        for (_, entry) in ef.iter() {
            let stream = match entry {
                Object::Reference(r) => match self.value(*r) {
                    Some(Object::Stream(s)) => s,
                    _ => continue,
                },
                _ => continue,
            };
            match embedded_pdfa_1_or_2(&view, stream) {
                EmbeddedPdfa::Claimed => {}
                EmbeddedPdfa::Unread => unread = true,
                EmbeddedPdfa::NotPdf => {
                    return Some(Ok(
                        "PDF/A-2 embeds only PDF/A-1 or -2 files; this is not a PDF",
                    ));
                }
                EmbeddedPdfa::Unclaimed => {
                    return Some(Ok(
                        "PDF/A-2 embeds only PDF/A-1 or -2 files; this PDF does not claim either",
                    ));
                }
            }
        }
        unread.then_some(Err(()))
    }

    /// The name dictionary without `/EmbeddedFiles`, as the write that
    /// installs it: the indirect name dictionary, or the catalog holding a
    /// direct one. `None` when there is no such entry.
    fn names_without_embedded_files(&self) -> Option<(ObjId, Object)> {
        let root = self
            .core
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)?;
        let catalog = self.value(root)?.as_dict()?;
        match catalog.get(b"Names")? {
            Object::Reference(r) => {
                let mut names = self.value(*r)?.as_dict()?.clone();
                names.remove(b"EmbeddedFiles")?;
                Some((*r, Object::Dict(names)))
            }
            Object::Dict(d) => {
                let mut names = d.clone();
                names.remove(b"EmbeddedFiles")?;
                let mut catalog = catalog.clone();
                catalog.insert(crate::object::Name::from(b"Names"), Object::Dict(names));
                Some((root, Object::Dict(catalog)))
            }
            _ => None,
        }
    }
}

/// The attachment's name for a disclosure, quoted, or "(unnamed)".
fn file_name(spec: &Dict) -> String {
    [b"UF".as_slice(), b"F"]
        .iter()
        .find_map(|k| match spec.get(k) {
            Some(Object::String(s)) => Some(format!(
                "\"{}\"",
                crate::textstring::decode_text_string(s).text
            )),
            _ => None,
        })
        .unwrap_or_else(|| "(unnamed)".to_owned())
}
