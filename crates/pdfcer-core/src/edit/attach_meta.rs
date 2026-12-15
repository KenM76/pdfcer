//! The options of `attach_file_with`; the embedded-file objects and the media
//! type table live in `pdfcer_attach::embed`.

use super::{EditError, MarkupNote};

/// Options for [`EditSession::attach_file_with`](super::EditSession::attach_file_with).
///
/// # Examples
///
/// ```
/// use pdfcer_core::edit::AttachFileOptions;
///
/// let opts = AttachFileOptions::default()
///     .with_description("Quarterly figures")
///     .with_modified("D:20261128120000Z");
/// assert_eq!(opts.modified.as_deref(), Some("D:20261128120000Z"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct AttachFileOptions {
    /// The file specification's `/Desc` (§7.11.3, Table 44).
    pub description: Option<String>,
    /// A PDF date string (§7.9.4), written verbatim as the embedded file's
    /// `/Params /ModDate` and `/CreationDate`. pdfcer reads no clock, for
    /// the reasons on [`MarkupNote`]; `None` writes neither key.
    pub modified: Option<String>,
}

impl AttachFileOptions {
    /// Set the description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Set the date written to `/Params /ModDate` and `/CreationDate`.
    #[must_use]
    pub fn with_modified(mut self, pdf_date: impl Into<String>) -> Self {
        self.modified = Some(pdf_date.into());
        self
    }

    /// Check the date's shape, by the same rule as [`MarkupNote::validate`].
    ///
    /// # Errors
    ///
    /// [`EditError::MarkupDateMalformed`] naming the offending string.
    pub fn validate(&self) -> Result<(), EditError> {
        match &self.modified {
            Some(d) => Ok(MarkupNote::new("").at(d.clone()).validate()?),
            None => Ok(()),
        }
    }
}
