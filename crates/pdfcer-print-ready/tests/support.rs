//! A minimal host over a bare session, so the verbs run without `pdfcer-core`.

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::flatten_refusal::AnnotFlattenRefusalReason;
use pdfcer_annot::options::FreeTextC;
use pdfcer_model::document::Document;
use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree::PageSlot;
use pdfcer_print_ready::{
    FlattenFault, FlattenHost, InkFault, InkHost, PrintReadyFault, PrintReadyHost,
};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

/// What a verb on [`Host`] refused with.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("ink: {0:?}")]
    Ink(InkFault),
    #[error("flatten: {0:?}")]
    Flatten(FlattenFault),
    #[error("print: {0:?}")]
    Print(PrintReadyFault),
}

impl From<InkFault> for HostError {
    fn from(f: InkFault) -> Self {
        Self::Ink(f)
    }
}
impl From<FlattenFault> for HostError {
    fn from(f: FlattenFault) -> Self {
        Self::Flatten(f)
    }
}
impl From<PrintReadyFault> for HostError {
    fn from(f: PrintReadyFault) -> Self {
        Self::Print(f)
    }
}

pub struct Host(pub SessionCore);

impl Host {
    /// A host over `bytes`, or `None` when the file does not open.
    pub fn open(bytes: Vec<u8>) -> Option<Self> {
        Document::from_bytes(bytes)
            .ok()
            .map(|d| Self(SessionCore::new(d)))
    }
}

impl SessionHost for Host {
    fn core(&self) -> &SessionCore {
        &self.0
    }
    fn core_mut(&mut self) -> &mut SessionCore {
        &mut self.0
    }
}

impl InkHost for Host {
    type Error = HostError;
    fn check_ink_edit(&self) -> Result<(), HostError> {
        Ok(())
    }
}

impl FlattenHost for Host {
    type Error = HostError;
    fn flatten_guards(&self) -> Result<(), HostError> {
        Ok(())
    }
}

impl PrintReadyHost for Host {
    type Error = HostError;
    type Burn = ();
    fn redaction_pending(&self) -> bool {
        false
    }
    fn fork_for_print(&self) -> Self {
        Self(self.0.snapshot())
    }
    fn layers_with_print_setting(&self) -> usize {
        0
    }
    fn bake_missing_appearances(&mut self, _: FreeTextC) -> Result<usize, HostError> {
        Ok(0)
    }
    fn regenerate_form_appearances(&mut self) -> Option<usize> {
        None
    }
    fn burn_of(&self, _: &Annotation, _: u16) -> Result<(), AnnotFlattenRefusalReason> {
        Err(AnnotFlattenRefusalReason::NoAppearance)
    }
    fn burn_overlay(
        &mut self,
        _: Vec<()>,
        _: ObjId,
        _: &[PageSlot],
        _: &mut Vec<ObjectWrite>,
    ) -> Result<(ObjId, Vec<(Vec<u8>, ObjId)>), HostError> {
        Err(PrintReadyFault::ObjectNumbersExhausted.into())
    }
}

/// A PDF with a correct cross-reference table over `objects` (object 1 is the
/// catalog).
pub fn pdf(objects: &[&str]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    let n = objects.len() + 1;
    out.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

/// A one-page file.
pub fn one_page() -> Vec<u8> {
    pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << >> >>",
    ])
}

/// A page tree whose only node lists itself as a kid.
pub fn cyclic() -> Vec<u8> {
    pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [2 0 R] /Count 1 >>",
    ])
}

/// A page tree that claims a billion pages and lists one.
pub fn oversized_count() -> Vec<u8> {
    pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 999999999 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
    ])
}
