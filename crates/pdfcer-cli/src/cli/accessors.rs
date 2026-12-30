//! Readers of the process-wide flags set once before dispatch.

use super::*;

/// The load options in force, defaulting to the tolerant ones.
pub(crate) fn cli_load_options() -> pdfcer_model::document::LoadOptions {
    CLI_LOAD_OPTIONS
        .get()
        .copied()
        .unwrap_or_else(pdfcer_model::document::LoadOptions::new)
}

/// The password for opening encrypted documents, or `None` if none was given.
///
/// `None` is **not** the empty password. §7.6.3.1's silent empty-password
/// attempt happens inside `pdfcer-core` for every document regardless; `None`
/// means only that if that attempt fails there is nothing else to try.
pub(crate) fn cli_password() -> Option<&'static [u8]> {
    CLI_PASSWORD
        .get()
        .and_then(Option::as_ref)
        .map(Vec::as_slice)
}
