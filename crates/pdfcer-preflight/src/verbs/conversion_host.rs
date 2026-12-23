//! What every claim-bearing conversion needs of its session beyond the
//! undo transaction: the ink-edit gate, the hidden-object refusal and the
//! all-pages transparency flatten.

use super::ObjectNumbersExhausted;
use super::conversion_txn::UndoGroupHost;
use crate::transparency::{FlattenOptions, FlattenTransparencyReport, TransparencyFlattener};

/// A session a PDF/A or PDF/X conversion runs on. `Error` is the session's
/// own error type, so a conversion fails with exactly what its verbs fail
/// with.
pub trait ConversionHost: UndoGroupHost {
    /// The session's edit error.
    type Error: From<ObjectNumbersExhausted>;
    /// The encryption and certification gate of an ink-level edit.
    ///
    /// # Errors
    ///
    /// The session's refusal when the document may not be edited.
    fn check_ink_edit(&self) -> Result<(), Self::Error>;
    /// The refusal for creating objects while `count` suppressed objects
    /// would be exposed.
    fn hidden_objects(count: usize) -> Self::Error;
    /// How many objects are suppressed from the document.
    fn suppressed_objects(&self) -> usize;
    /// How many pages the page tree holds.
    ///
    /// # Errors
    ///
    /// The page tree cannot be read.
    fn page_count(&self) -> Result<usize, Self::Error>;
    /// Flatten transparency on `pages`.
    ///
    /// # Errors
    ///
    /// The flatten's own refusals.
    fn flatten_pages(
        &mut self,
        pages: &[usize],
        options: &FlattenOptions,
        flattener: &dyn TransparencyFlattener,
    ) -> Result<FlattenTransparencyReport, Self::Error>;
}

/// Refuse a conversion that would create objects beside suppressed ones.
///
/// # Errors
///
/// [`ConversionHost::hidden_objects`] when any object is suppressed.
pub fn refuse_hidden_objects<H: ConversionHost>(host: &H) -> Result<(), H::Error> {
    match host.suppressed_objects() {
        0 => Ok(()),
        count => Err(H::hidden_objects(count)),
    }
}

/// Flatten every page for a conversion: one step line, and a disclosure
/// per annotation left unflattened plus the flatten's own.
///
/// # Errors
///
/// The page tree cannot be read, or the flatten refuses.
pub fn flatten_every_page<H: ConversionHost>(
    host: &mut H,
    options: &FlattenOptions,
    flattener: &dyn TransparencyFlattener,
    steps: &mut Vec<String>,
    disclosures: &mut Vec<String>,
) -> Result<FlattenTransparencyReport, H::Error> {
    let total = host.page_count()?;
    let pages: Vec<usize> = (0..total).collect();
    let flat = host.flatten_pages(&pages, options, flattener)?;
    let flattened = flat.pages.iter().filter(|p| p.mode.is_some()).count();
    steps.push(format!(
        "Flattened transparency on {flattened} of {total} page(s)."
    ));
    for p in &flat.pages {
        for annot in &p.annotations_left {
            disclosures.push(format!(
                "Page {}: annotation {annot} R uses transparency and was not flattened.",
                p.page.saturating_add(1)
            ));
        }
    }
    disclosures.extend(flat.disclosures.iter().cloned());
    Ok(flat)
}
