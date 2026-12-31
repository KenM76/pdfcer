//! A `stream` keyword ended by CR alone (ISO 32000-2 §7.3.8.1).
//!
//! The standard forbids it because the reader cannot tell whether a
//! following LF is the rest of the EOL or the first data byte (NOTE 2).
//! Without a following LF there is one reading left, and it is accepted
//! only where the stored `/Length` from the byte after the CR ends at
//! `endstream`, as other readers do. Each acceptance is counted.

use super::Parser;
use crate::lexer::Lexer;

impl Parser<'_> {
    /// Whether `length` bytes from `data_start` end at an optional EOL and
    /// then `endstream`; counts the stream when they do.
    pub(super) fn lone_cr_fits(&mut self, data_start: usize, length: Option<usize>) -> bool {
        let Some(end) = length.and_then(|n| data_start.checked_add(n)) else {
            return false;
        };
        if end > self.buf.len() {
            return false;
        }
        let fits = matches!(
            Lexer::at(self.buf, end).next_token(),
            Ok(Some(t)) if self.buf.get(t.span.start..t.span.end()) == Some(b"endstream")
        );
        self.lone_cr_eols += usize::from(fits);
        fits
    }

    /// How many streams this parser read after a `stream` keyword ended by
    /// CR alone, which §7.3.8.1 forbids.
    ///
    /// Non-zero only for a file that broke that rule and whose `/Length`
    /// settled where the data starts; callers disclose it.
    #[must_use]
    pub const fn lone_cr_stream_eols(&self) -> usize {
        self.lone_cr_eols
    }
}
