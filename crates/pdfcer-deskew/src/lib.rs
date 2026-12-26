//! # `pdfcer-deskew` — straighten and enlarge a placed scan image.
//!
//! Skew measurement and correction (pdfcer-gui request G165) and sample
//! upscaling (G198) of one placed image XObject, each one undo entry over a
//! [`DeskewHost`] edit session: the image is decoded, resampled by
//! `pdfcer-samples`, re-encoded in its codec family ([`DeskewEncoding`]) and
//! drawn by a `Do` that replaces this placement's own. Re-exported by
//! `pdfcer-core`, whose `EditSession` methods document each verb.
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

mod deskew;
mod encode;
mod handle;
mod host;
mod orphan;
mod placed;
mod replace;
mod upscale;

pub use deskew::{
    ImageDeskew, MIN_DESKEW_DEGREES, deskew_image_with, detect_image_skew, detect_skew_of,
    largest_image,
};
pub use encode::DeskewEncoding;
pub use handle::DeskewMut;
pub use host::{DeskewFault, DeskewHost};
pub use orphan::drop_replaced_image;
pub use placed::{PlacedFault, placed_image, view_detect_image_skew, view_page_scan_image};
pub use replace::{ImageReplaceHost, ImageReplaceOutcome, replace_image};
pub use upscale::{ImageUpscale, upscale_image};
