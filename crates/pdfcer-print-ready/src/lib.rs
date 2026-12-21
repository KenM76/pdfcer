//! # pdfcer-print-ready — prepress verbs over an edit session
//!
//! Three verbs the editing session delegates here, each generic over a small
//! host trait that `pdfcer-core`'s `EditSession` implements:
//!
//! - [`print_ready`]: the document as one finished PDF for a print service
//!   that may not draw annotations itself ([`print_ready::to_print_ready`]).
//! - [`flatten_transparency`]: replace a page's transparent painting with an
//!   opaque drawing of how it composites (ISO 32000-2 §11).
//! - [`ink_manager`]: alias one ink to another, convert spot inks to process.
//!
//! Each host trait names what only the session knows (its permission and
//! certification gates, the annotation burn, a private copy); everything the
//! verb decides lives here. A verb's faults are small enums ([`PrintReadyFault`],
//! [`FlattenFault`], [`InkFault`]) that the host's error converts from one for
//! one.
//!
//! ## Failure modes
//!
//! Every verb reads untrusted page trees, resources and annotation arrays and
//! returns an error or an empty result for a truncated or cyclic file; none
//! panics. Page-tree and resource walks are depth-bounded in the crates they
//! call.

#![forbid(unsafe_code)]
// Panic-free: the input is an untrusted document. Tests opt out per module.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub mod flatten_transparency;
pub mod ink_manager;
pub mod print_ready;

pub use flatten_transparency::{FlattenFault, FlattenHost};
pub use ink_manager::{InkFault, InkHost};
pub use print_ready::{
    PrintReadyCopy, PrintReadyError, PrintReadyFault, PrintReadyHost, PrintReadyLoss,
    PrintReadyReport, check_print_permission,
};
