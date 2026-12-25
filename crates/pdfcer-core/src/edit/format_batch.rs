//! [`EditSession::format_texts`]: many format requests as one command
//! (request G227).

use super::TextEditsMut;
#[cfg(doc)]
use super::{EditSession, MAX_UNDO_DEPTH};
use crate::text_edit::{FormatBatch, FormatBatchError, FormatOptions, FormatRequest};
#[cfg(doc)]
use crate::text_edit::{FormatError, FormatReport};

impl TextEditsMut<'_> {
    /// Apply many [`Self::format_text`] requests as **one command and one
    /// undo entry**: the result is the same as calling `format_text` for each
    /// request in descending pinned-span order.
    ///
    /// When every request is pinned (`FormatRequest::whole_operator` or a
    /// pinned span) to the same page's own `/Contents`, with spans that do
    /// not overlap, the stream is walked once, every request is planned
    /// against that walk, and the page is rewritten once — so the cost is
    /// close to one `format_text` call, not one per request
    /// ([`FormatBatch::planned_once`]). A request that adds a font or an
    /// opacity resource, draws a decoration, synthesises or removes an
    /// italic slant, lands in a form XObject, or is unpinned makes the batch
    /// apply the requests one at a time instead, folded into one undo entry.
    ///
    /// An empty slice changes nothing and returns an empty batch.
    ///
    /// # Errors
    ///
    /// [`FormatBatchError::Request`] names the first refused request by its
    /// index in `reqs`, with the [`FormatError`] `format_text` would have
    /// returned; [`FormatBatchError::TooManyForOneUndo`] when a batch that
    /// must be applied one at a time is longer than
    /// [`MAX_UNDO_DEPTH`]. On any error **nothing is applied**.
    ///
    /// # Example
    ///
    /// ```no_run
    /// # use pdfcer_core::{edit::EditSession};
    /// # use pdfcer_model::document::Document;
    /// # use pdfcer_model::span::ByteSpan;
    /// # use pdfcer_core::text_edit::{FormatOptions, FormatRequest};
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let mut session = EditSession::new(Document::load(std::path::Path::new("in.pdf"))?);
    /// let spans = [ByteSpan { start: 120, len: 14 }, ByteSpan { start: 40, len: 9 }];
    /// let reqs: Vec<_> = spans
    ///     .iter()
    ///     .map(|s| FormatRequest::whole_operator(0, *s).drawn_size(6.0))
    ///     .collect();
    /// let batch = session.text_mut().format_texts(&reqs, &FormatOptions::default())?;
    /// assert_eq!(batch.reports.len(), 2);
    /// session.undo(); // one step restores the page
    /// # Ok(())
    /// # }
    /// ```
    pub fn format_texts(
        &mut self,
        reqs: &[FormatRequest],
        opts: &FormatOptions,
    ) -> Result<FormatBatch, FormatBatchError> {
        pdfcer_text_edit::verbs::format_batch::format_texts(self.session, reqs, opts)
    }
}
