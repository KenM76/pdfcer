//! The XFA step of `EditSession::convert_to_pdfa` (spec RAG
//! `pdfa__req__interactive.md` IA-13, IA-14, IA-X1; ISO 19005-2/-3 §6.4.2).
//!
//! A static or hybrid XFA form's pages and AcroForm fields are the document,
//! so the `/XFA` layer is dropped and the AcroForm carries the content. A
//! dynamic form's pages are a placeholder: dropping its XFA would archive the
//! placeholder, so it is left for the validation to refuse and the operator
//! is told to materialize it first.

use super::pdfa_claim::Log;
use super::pdfa_steps::PdfaSteps;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::xfa_kind::{XfaFormKind, form_kind};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

impl<H: SessionHost + ?Sized> PdfaSteps<'_, H> {
    /// Drop a static form's `/XFA` and any `/NeedsRendering`, or disclose a
    /// dynamic form.
    pub fn settle_pdfa_xfa(&mut self, report: &mut Log<'_>) {
        let kind = form_kind(self.0.core());
        if kind == XfaFormKind::Dynamic {
            report.disclosures.push(
                "The document is a dynamic XFA form: its pages are a placeholder, so it was \
                 not converted; write its computed pages first (xfa-materialize, or to-pdfa \
                 --materialize-xfa)."
                    .to_owned(),
            );
            return;
        }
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
        let mut writes: Vec<ObjectWrite> = Vec::new();
        let mut catalog_changed = catalog.remove(b"NeedsRendering").is_some();
        let mut dropped_xfa = false;
        match catalog.get(b"AcroForm") {
            Some(Object::Reference(id)) => {
                let id = *id;
                if let Some(mut acro) = self.0.value(id).and_then(Object::as_dict).cloned()
                    && strip_xfa(&mut acro, &mut dropped_xfa)
                {
                    writes.push(self.0.write_of(id, Object::Dict(acro)));
                }
            }
            Some(Object::Dict(d)) => {
                let mut acro = d.clone();
                if strip_xfa(&mut acro, &mut dropped_xfa) {
                    catalog.insert(Name::from(b"AcroForm"), Object::Dict(acro));
                    catalog_changed = true;
                }
            }
            _ => {}
        }
        if catalog_changed {
            writes.push(self.0.write_of(root, Object::Dict(catalog)));
        }
        if writes.is_empty() {
            return;
        }
        if dropped_xfa {
            report.steps.push(
                "Removed the XFA form; the AcroForm fields and page content carry it.".to_owned(),
            );
            report.disclosures.push(
                "The XFA form data was removed; the form is kept as its AcroForm fields, which \
                 PDF/A allows."
                    .to_owned(),
            );
        } else {
            report
                .steps
                .push("Removed /NeedsRendering, which PDF/A forbids.".to_owned());
        }
        self.0.commit_writes(CommandKind::ConvertToPdfa, writes);
    }
}

/// Remove `/XFA` and `/NeedsRendering` from an AcroForm; whether it changed.
fn strip_xfa(acro: &mut Dict, dropped_xfa: &mut bool) -> bool {
    let xfa = acro.remove(b"XFA").is_some();
    *dropped_xfa |= xfa;
    acro.remove(b"NeedsRendering").is_some() || xfa
}
