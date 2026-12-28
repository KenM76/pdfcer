//! Page marks for pdfcer (decision 230): Bates numbering ([`bates`]),
//! header and footer lines ([`running_text`]), printer's marks
//! ([`printer_marks`]), page labels ([`page_labels`]) and the print presets a
//! document carries ([`print_presets`]). Pure types, geometry and tree
//! codecs; writing them onto pages is `pdfcer-core`'s edit session, which
//! re-exports each module at its old path.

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

pub mod bates;
pub mod page_labels;
pub mod print_decoration;
pub mod print_presets;
pub mod printer_marks;
pub mod running_text;
