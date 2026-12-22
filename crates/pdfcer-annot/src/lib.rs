//! Annotation and outline readers for pdfcer (ISO 32000-1 §12.3, §12.5),
//! and the annotation value types shared by everything above them.
//!
//! - [`annot`] — the per-page annotation census: flags, appearance-stream
//!   selection, optional-content visibility.
//! - [`outline`] — the `/Outlines` tree and destination resolution.
//! - [`style`] — [`style::Color`], [`style::BorderDash`], [`style::Quad`] and
//!   the `/BS`, `/DA` and number-array readers.
//! - [`options`] — reader policies for two spec ambiguities.
//! - [`annot_change`] — what the flag, layer, order, move and rotate verbs
//!   report.
//! - [`outline_change`] — where the outline verbs put a bookmark, and what
//!   they report.
//!
//! Reading never needs an edit session. The verb bodies in `verbs` are
//! generic over `pdfcer_session::apply::SessionHost` and are reached through
//! `pdfcer_core::edit::AnnotationsMut`. `pdfcer-core` re-exports [`annot`] and
//! [`outline`] at their old paths, and [`style`] and [`options`] items at
//! `annot_author` and `settings`.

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

pub mod annot;
pub mod annot_change;
pub mod flatten_refusal;
pub mod markup_note;
pub mod options;
pub mod outline;
pub mod outline_change;
pub mod region_mark;
pub mod stamp_file;
pub mod style;
#[doc(hidden)]
pub mod verbs;
#[doc(hidden)]
pub mod widget_frame;
