//! The XFA verbs that write into an edit session: replacing a dynamic form's
//! placeholder pages with painted ones over [`XfaHost`] (decision 204), and
//! filling a field's `datasets` value ([`fill`], [`sync`]) over the session
//! base alone.

use pdfcer_model::object::{Dict, ObjId};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;

mod fields;
pub mod fill;
pub mod materialize;
pub mod sync;

/// A refusal the XFA verbs raise themselves; the host's error type converts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XfaFault {
    /// The file has no dynamic XFA form to materialize.
    NotDynamic,
    /// Signatures sign the form and were not asked to be removed.
    Signed {
        /// How many signatures sign it.
        signatures: usize,
    },
    /// `id` is not a dictionary, so `/key` cannot be read from it.
    NotADictionary {
        /// The offending object.
        id: ObjId,
        /// The key wanted.
        key: &'static str,
    },
    /// The file's object numbers are used up.
    ObjectNumbersExhausted,
}

/// What the verbs need of the session beyond [`SessionHost`].
pub trait XfaHost: SessionHost + Sized {
    /// The host's error; carries every [`XfaFault`].
    type Error: From<XfaFault>;

    /// Refuse an encrypted or certified file (or, when `remove_signatures`,
    /// only an encrypted one); how many signatures sign the document.
    ///
    /// # Errors
    ///
    /// The host's encryption and certification refusals.
    fn gate_materialize(&self, remove_signatures: bool) -> Result<usize, Self::Error>;

    /// The page count of the working document, `0` when its tree cannot be walked.
    fn page_count(&self) -> usize;
}

/// The next free object number.
fn alloc_number<H: XfaHost>(host: &mut H) -> Result<u32, H::Error> {
    host.core_mut()
        .alloc_number()
        .ok_or_else(|| XfaFault::ObjectNumbersExhausted.into())
}

/// A new stream object, its write pushed onto `objects`.
fn new_stream<H: XfaHost>(
    host: &mut H,
    dict: Dict,
    content: &[u8],
    objects: &mut Vec<ObjectWrite>,
) -> Result<ObjId, H::Error> {
    host.core_mut()
        .new_stream(dict, content, objects)
        .ok_or_else(|| XfaFault::ObjectNumbersExhausted.into())
}
