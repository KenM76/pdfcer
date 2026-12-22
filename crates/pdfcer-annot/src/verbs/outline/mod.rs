//! Outline (bookmark) verb bodies over the session base (decision 230).
//!
//! The handles ([`OutlineItems`], [`OutlineItemsMut`]) are re-exported by
//! `pdfcer_core::edit` over `EditSession`; the free functions are the bodies
//! they call, and `OutlineEditError` maps onto `EditError` in core.

mod append;
mod clip;
mod destination;
mod error;
mod handle;
mod items;
mod moving;
mod named_dest;
mod scratch;
mod tree;

pub use append::append_outline_items;
pub use clip::{copy_outline_item, cut_outline_item, paste_outline_item};
pub use destination::{explicit_destination, page_destination};
pub use error::OutlineEditError;
pub use handle::{OutlineHost, OutlineItems, OutlineItemsMut};
pub use items::{add_outline_item, delete_outline_item, set_outline_open, set_outline_title};
pub use moving::move_outline_item;
pub use named_dest::add_named_destination;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::{AnnotEditError, check_certification};

/// Refuse every outline edit of an encrypted document without the Assemble
/// permission (ISO 32000-1 §7.6.3.2 Table 22), then of one whose
/// certification forbids structural changes.
fn check_editable(core: &SessionCore) -> Result<(), OutlineEditError> {
    check_encryption(core)?;
    Ok(check_certification(core)?)
}

/// The encryption half of [`check_editable`].
fn check_encryption(core: &SessionCore) -> Result<(), OutlineEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::Assemble]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    Ok(())
}
