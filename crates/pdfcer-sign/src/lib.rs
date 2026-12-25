//! The signature reader for pdfcer (ISO 32000-1 §12.8).
//!
//! [`signature`] lists signatures and classifies what each covers;
//! [`signature_verify`] checks the CMS, chain and revocation evidence;
//! `sign` (feature `signing`) creates signatures and time-stamps.
//! Depends on `pdfcer-model`, `pdfcer-pkix`, `pdfcer-fonts`, `pdfcer-forms`
//! and `pdfcer-session` (plus `pdfcer-import` with `signing`); `pdfcer-core`
//! re-exports every module at its old path and keeps the session verbs.

#![forbid(unsafe_code)]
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

/// Declares a `#[non_exhaustive]` report and a hidden exhaustive twin with the
/// same fields, so pdfcer-core can build the report with a struct literal the
/// compiler still checks for completeness.
#[cfg(feature = "signing")]
macro_rules! report_with_parts {
    ($(#[$m:meta])* pub struct $name:ident / $parts:ident {
        $($(#[$fm:meta])* pub $f:ident: $t:ty,)*
    }) => {
        $(#[$m])*
        pub struct $name { $($(#[$fm])* pub $f: $t,)* }

        #[doc(hidden)] // workspace-internal: pdfcer-core builds the report through it
        pub struct $parts { $(pub $f: $t,)* }

        impl From<$parts> for $name {
            fn from(p: $parts) -> Self {
                Self { $($f: p.$f,)* }
            }
        }
    };
}

#[cfg(feature = "signing")]
pub mod sign;
pub mod signature;
pub mod signature_verify;
#[doc(hidden)] // workspace-internal: pdfcer-core aliases it
pub mod signing_read;
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub mod tst_info;
#[cfg(feature = "signing")]
#[doc(hidden)] // workspace-internal: pdfcer-core delegates to these bodies
pub mod verbs;

// The paths `sign` was written against inside pdfcer-core.
#[cfg(feature = "signing")]
use pdfcer_fonts::textstring;
#[cfg(feature = "signing")]
use pdfcer_forms::widget_draw;
#[cfg(feature = "signing")]
use pdfcer_import::image_import;
#[cfg(feature = "signing")]
use pdfcer_model::{crypto, object, page_tree, writer};
#[cfg(feature = "signing")]
use pdfcer_pkix::{asn1, cms};
