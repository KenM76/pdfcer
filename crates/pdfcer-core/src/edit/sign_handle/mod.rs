//! The digital-signature feature handle: the signature census and save
//! impact, signing, time-stamping and long-term validation material,
//! reached as `session.signing()` (queries) or `session.signing_mut()`
//! (signing saves and edits); `signing` collides with no other
//! [`EditSession`] method. Saves stay byte-identical for
//! incremental signing (`ARCHITECTURE.md` §5).

mod census;
#[cfg(feature = "signing")]
#[cfg(feature = "signing")]
mod host;

use crate::edit::*;
#[cfg(feature = "signing")]
use pdfcer_sign::verbs::signing_handle as handle;

/// Read-only signature queries; a `Copy` borrow from [`EditSession::signing`].
#[derive(Debug, Clone, Copy)]
pub struct Signing<'a> {
    pub(in crate::edit) session: &'a EditSession,
}

/// Signing edits, from [`EditSession::signing_mut`]; the verbs live in
/// `pdfcer_sign::verbs::signing_handle`.
#[cfg(feature = "signing")]
pub type SigningMut<'a> = handle::SigningMut<'a, EditSession>;

impl EditSession {
    /// The signature queries of this session.
    pub const fn signing(&self) -> Signing<'_> {
        Signing { session: self }
    }

    /// The signing edits of this session.
    #[cfg(feature = "signing")]
    pub const fn signing_mut(&mut self) -> SigningMut<'_> {
        SigningMut::new(self)
    }
}
