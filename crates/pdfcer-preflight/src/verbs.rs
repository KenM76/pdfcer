//! Conversion-claim writes over the session base (decision 230): the PDF/A
//! and PDF/X output intents, file identifier and Info/XMP claims.
//!
//! Workspace-internal: the public `convert_to_pdfa` / `convert_to_pdfx`
//! verbs stay on `pdfcer_core::edit::EditSession`, which delegates here
//! through any [`SessionHost`], so its commit hooks run as they did when
//! these bodies lived in core.

use pdfcer_metadata::verbs::{Metadata, info_id, metadata, unfiltered_stream};
use pdfcer_model::object::{Dict, ObjId, Object, Stream};
use pdfcer_model::span::ByteSpan;
use pdfcer_model::view::DocumentView;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

pub mod conversion_host;
pub mod conversion_txn;
pub mod fixup_plan;
pub mod fixup_steps;
pub mod flatten;
pub mod hairline_fix;
pub mod handle;
pub mod pdfa_actions;
pub mod pdfa_annots;
pub mod pdfa_claim;
pub mod pdfa_defaults;
pub mod pdfa_detach;
pub mod pdfa_files;
pub mod pdfa_signatures;
pub mod pdfa_steps;
pub mod pdfa_xfa;
pub mod pdfua_fix;
pub mod pdfx_claim;
pub mod pdfx_convert;
pub mod ua_artifacts;
pub mod ua_title;

pub use pdfx_claim::name;

/// The object-number space is full, so a claim object cannot be created
/// (`pdfcer_core::edit::EditError::ObjectNumbersExhausted`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectNumbersExhausted;

/// The write that makes `id` hold `after`.
#[must_use]
pub fn write_of(core: &SessionCore, id: ObjId, after: Object) -> ObjectWrite {
    ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
        after: Some(after),
    }
}

/// The claim writers' view of a session: the host plus the few session
/// operations their bodies share.
pub struct Claims<'a, H: SessionHost + ?Sized> {
    host: &'a mut H,
}

impl<'a, H: SessionHost + ?Sized> Claims<'a, H> {
    /// Claim writers over `host`.
    pub fn new(host: &'a mut H) -> Self {
        Self { host }
    }

    fn core(&self) -> &SessionCore {
        self.host.core()
    }

    fn value(&self, id: ObjId) -> Option<&Object> {
        self.core().value(id)
    }

    fn view(&self) -> DocumentView<'_> {
        self.core().view()
    }

    fn stage_bytes(&mut self, bytes: &[u8]) -> ByteSpan {
        self.host.core_mut().stage_bytes(bytes)
    }

    fn alloc_number(&mut self) -> Result<u32, ObjectNumbersExhausted> {
        self.host
            .core_mut()
            .alloc_number()
            .ok_or(ObjectNumbersExhausted)
    }

    fn new_stream(
        &mut self,
        dict: Dict,
        content: &[u8],
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<ObjId, ObjectNumbersExhausted> {
        self.host
            .core_mut()
            .new_stream(dict, content, objects)
            .ok_or(ObjectNumbersExhausted)
    }

    fn commit(&mut self, command: Command) {
        apply::commit(&mut *self.host, command);
    }

    fn info_id(&self) -> Option<ObjId> {
        info_id(self.core())
    }

    fn metadata(&self) -> Metadata {
        metadata(self.core())
    }

    fn unfiltered_stream(&mut self, dict: Dict, data: &[u8]) -> Stream {
        unfiltered_stream(self.host.core_mut(), dict, data)
    }

    /// The write that makes `id` hold `after`.
    #[must_use]
    pub fn write_of(&self, id: ObjId, after: Object) -> ObjectWrite {
        write_of(self.core(), id, after)
    }

    /// Commit `objects` as one command of `kind`, when there are any.
    pub fn commit_writes(&mut self, kind: CommandKind, objects: Vec<ObjectWrite>) {
        if !objects.is_empty() {
            self.commit(Command {
                kind,
                objects,
                removals: Vec::new(),
                trailer: None,
            });
        }
    }
}
