//! The PDF/A conversion's session-level steps (XFA, signatures), kept off
//! [`Claims`] so that handle stays within the per-type method limit.

use super::Claims;
use pdfcer_session::apply::SessionHost;

/// The PDF/A conversion steps' view of a session.
pub struct PdfaSteps<'a, H: SessionHost + ?Sized>(pub(super) Claims<'a, H>);

impl<'a, H: SessionHost + ?Sized> PdfaSteps<'a, H> {
    /// Step writers over `host`.
    pub fn new(host: &'a mut H) -> Self {
        Self(Claims::new(host))
    }
}
