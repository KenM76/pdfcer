//! The output handles of an [`EditSession`]: `session.output()` and
//! `session.output_mut()` hold the verbs that shape what a save writes:
//! encryption and permissions, and the PDF/UA identification and language
//! setters.
//!
//! The verbs sit beside the code they drive, in `encryption.rs`,
//! `pdfua_fix.rs` and `pdfua_title.rs`.

use super::*;

/// Output verbs of an [`EditSession`] that leave it unchanged; from
/// [`EditSession::output`].
#[derive(Debug, Clone, Copy)]
pub struct Output<'a> {
    pub(super) session: &'a EditSession,
}

/// Output verbs of an [`EditSession`] that change it or its document; from
/// [`EditSession::output_mut`].
#[derive(Debug)]
pub struct OutputMut<'a> {
    pub(super) session: &'a mut EditSession,
}

impl EditSession {
    /// The output verbs that do not change this session.
    pub const fn output(&self) -> Output<'_> {
        Output { session: self }
    }

    /// The output verbs that change this session or its document.
    pub const fn output_mut(&mut self) -> OutputMut<'_> {
        OutputMut { session: self }
    }
}

impl<'a> Output<'a> {
    /// The read-only optimize verbs.
    #[must_use]
    pub const fn optimize(self) -> OptimizeView<'a> {
        OptimizeView::new(self.session)
    }
}

impl<'a> OutputMut<'a> {
    /// The PDF/A conversion verbs.
    pub const fn pdfa(self) -> PdfaMut<'a> {
        PdfaMut::new(self.session)
    }

    /// The mutating optimize verbs.
    pub const fn optimize(self) -> OptimizeMut<'a> {
        OptimizeMut::new(self.session)
    }
}

