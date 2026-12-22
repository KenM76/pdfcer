//! The signature step of `EditSession::convert_to_pdfa`, run only with
//! `PdfaConversion::remove_signatures`: a converter's changes break every
//! signature, so the converted file stops claiming them (spec RAG
//! `pdfa__req__interactive.md` IA-X2: refuse or strip, never silent).
//!
//! Each signed field loses `/V` (§12.7.4.5) and keeps its widget and
//! appearance: the page still shows what was signed, and PDF/A needs a
//! widget appearance (IA-12) pdfcer cannot draw for every field. The
//! catalog's `/Perms` (certification and usage rights, §12.8.4) and the
//! AcroForm's `/SigFlags` (Table 218) go too.

use super::pdfa_claim::Log;
use super::pdfa_steps::PdfaSteps;
use pdfcer_forms::forms::{self, FieldValue};
use pdfcer_model::object::{Name, Object};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

impl<H: SessionHost + ?Sized> PdfaSteps<'_, H> {
    /// Remove every signature, each disclosed.
    pub fn strip_pdfa_signatures(&mut self, report: &mut Log<'_>) {
        let mut writes: Vec<ObjectWrite> = Vec::new();
        let mut removed = 0usize;
        let signed: Vec<_> = forms::parse_acroform(self.0.core())
            .map(|form| form.fields)
            .unwrap_or_default()
            .into_iter()
            .filter(|f| matches!(f.value, FieldValue::Signature))
            .collect();
        for field in signed {
            let Some(mut dict) = self.0.value(field.id).and_then(Object::as_dict).cloned() else {
                continue;
            };
            if dict.remove(b"V").is_none() {
                report.disclosures.push(format!(
                    "Signature field {} inherits its signature from a parent field; it was \
                     left signed.",
                    field.fully_qualified_name
                ));
                continue;
            }
            writes.push(self.0.write_of(field.id, Object::Dict(dict)));
            report.disclosures.push(format!(
                "Removed the signature of field {}; its appearance stays on the page.",
                field.fully_qualified_name
            ));
            removed = removed.saturating_add(1);
        }
        self.strip_signature_keys(&mut writes, report);
        if writes.is_empty() {
            return;
        }
        report.steps.push(format!(
            "Removed {removed} signature(s); the file is no longer signed."
        ));
        self.0.commit_writes(CommandKind::ConvertToPdfa, writes);
    }

    /// The catalog's `/Perms` and the AcroForm's `/SigFlags`.
    fn strip_signature_keys(&self, writes: &mut Vec<ObjectWrite>, report: &mut Log<'_>) {
        let Some(root) = self
            .0
            .core()
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
        else {
            return;
        };
        let Some(mut catalog) = self.0.value(root).and_then(Object::as_dict).cloned() else {
            return;
        };
        let mut catalog_changed = false;
        if let Some(perms) = catalog.remove(b"Perms") {
            catalog_changed = true;
            let perms = match perms {
                Object::Reference(id) => self.0.value(id).and_then(Object::as_dict).cloned(),
                Object::Dict(d) => Some(d),
                _ => None,
            }
            .unwrap_or_default();
            if perms.contains_key(b"DocMDP") {
                report
                    .disclosures
                    .push("Removed the certification (/Perms /DocMDP).".to_owned());
            }
            if perms.contains_key(b"UR3") {
                report
                    .disclosures
                    .push("Removed the usage rights (/Perms /UR3).".to_owned());
            }
        }
        match catalog.get(b"AcroForm") {
            Some(Object::Reference(id)) => {
                let id = *id;
                if let Some(mut acro) = self.0.value(id).and_then(Object::as_dict).cloned()
                    && acro.remove(b"SigFlags").is_some()
                {
                    writes.push(self.0.write_of(id, Object::Dict(acro)));
                }
            }
            Some(Object::Dict(d)) => {
                let mut acro = d.clone();
                if acro.remove(b"SigFlags").is_some() {
                    catalog.insert(Name::from(b"AcroForm"), Object::Dict(acro));
                    catalog_changed = true;
                }
            }
            _ => {}
        }
        if catalog_changed {
            writes.push(self.0.write_of(root, Object::Dict(catalog)));
        }
    }
}
