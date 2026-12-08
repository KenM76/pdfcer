//! Print production for pdfcer (decision 230): the inks a document names, the
//! PDF/X level and output intent it claims, and the plans behind the colour
//! rewrites (spot to process, ink aliasing, convert colours).
//!
//! Everything here reads a [`pdfcer_model::view::DocumentView`] and returns
//! reports or planned object writes; applying a plan is `pdfcer-core`'s edit
//! session (`EditSession::convert_colours`, `spot_to_process`, `alias_ink`),
//! which also re-exports this crate at `pdfcer_core::prepress`. [`walk`] is the
//! colour-use content walk the ink inventory and `pdfcer_core::preflight`
//! share. No GUI or network dependency; builds for wasm32.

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

mod colour_family;
mod convert_colours;
mod ink_alias;
mod inks;
mod output_intent;
mod pdfx;
mod rewrite;
mod spot_process;
#[cfg(test)]
mod tests;
#[doc(hidden)] // workspace-internal: pdfcer-core's preflight walks with it
pub mod walk;

pub use colour_family::ColourFamily;
pub use convert_colours::{
    ColourConversion, ColourConverter, ColourDestination, ColourSource, ColourTransform,
    ConvertColoursReport, ConvertFailure, ConvertScope, ConvertedColour, ImageConversion,
    IntentChoice, OutputIntentChange, SourceCount, SourceFamily, Unconverted,
};
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session applies the plan
pub use convert_colours::{
    ConvertPlan, PlanError, describe as describe_profile, embed_writes, plan_convert_colours,
};
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session applies the plan
pub use ink_alias::plan_alias;
pub use inks::{
    InkEditReport, InkKind, InkList, InkRefusal, InkSelection, InkUse, ink_name_bytes, inks,
};
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session and preflight
pub use inks::{InkPlan, Planned, each_array, live_ids};
pub use output_intent::{DocumentOutputIntent, PdfxOutputIntent, output_intent};
pub use pdfx::{PdfxClaim, pdfx_claim, pdfx_output_intents};
#[doc(hidden)] // workspace-internal: pdfcer-core's optimizer
pub use rewrite::is_image;
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session applies the plan
pub use spot_process::plan_spot_to_process;
