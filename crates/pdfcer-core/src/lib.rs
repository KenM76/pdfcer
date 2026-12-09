//! # pdfcer-core — the GUI-agnostic PDF engine, as one facade
//!
//! The editing layer ([`edit::EditSession`] and every verb behind it) lives
//! here. The layers below it are separate crates, each re-exported at its
//! `pdfcer_core::<module>` path, so a consumer depends on this crate alone
//! and never names the others (`docs/ARCHITECTURE.md` §3).
//!
//! | modules | crate |
//! |---|---|
//! | `content`, `crypto`, `document`, `filters`, `graph`, `lexer`, `linearization`, `object`, `objstm`, `page_tree`, `paper`, `parser`, `recover`, `span`, `view`, `writer`, `xref`, header probing | `pdfcer-model` |
//! | `image_codec` (`ccitt`, `dct`, `jbig2`, `jpx`) | `pdfcer-image-codec` |
//! | `font_embed`, `fontdata`, `fontinfo`, `linebreak`, `textstring`, `vartext` | `pdfcer-fonts` |
//! | `trust_chain`, `trust_store` (and the private `asn1`, `cms`) | `pdfcer-pkix` |
//! | `color` | `pdfcer-color` |
//! | `text_extract`, `text_state` | `pdfcer-text` |
//! | `function` | `pdfcer-function` |
//! | `settings` | `pdfcer-settings` |
//! | `redact` | `pdfcer-redact` |
//! | everything else | this crate |
//!
//! Items marked `#[doc(hidden)]` with a "workspace-internal" comment are
//! `pub` only so a sibling crate can call them. They are not API.
//!
//! ## Load-bearing invariants
//!
//! No GUI/windowing dependency (egui, eframe, winit, wgpu) and no network
//! client, in this crate or any it re-exports; every one builds for
//! `wasm32-unknown-unknown`. CI checks `cargo tree` and the wasm32 build.

// Panic-free library policy (docs/decisions/001-oxidize-pdf-adopt-vs-build.md
// §6.1 item 5, serving docs/ARCHITECTURE.md §10's adversarial-input posture):
// pdfcer-core parses untrusted input, so a panic reachable from library code is
// a denial-of-service bug, not a style issue. `unwrap`/`expect`/`panic!` and
// unchecked indexing/slicing are DENIED crate-wide; fallible paths must return
// `Result` and bounds-dependent accesses must use `.get(..)`-style checked
// forms. Tests are exempt (a panicking test is just a failing test) via an
// `#[allow]` on each `tests` module.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub use pdfcer_annot::annot;
pub use pdfcer_attach as attachments;
pub use pdfcer_forms::annot_author;
pub use pdfcer_pagemarks::bates;
/// Build provenance — what this binary is and when it was made
/// (`Pass 101.0`; see the module's own docs for the `icccer` question).
pub mod build;
/// Unix timestamp to RFC 3339 UTC, shared with this crate's BUILD SCRIPT via
/// `include!` so the calendar arithmetic exists once and stays testable.
///
/// Private: it serves the build stamp and, since `Pass 119.0`, the
/// `/LastModified` bump a form-XObject content edit owes a `/PieceInfo`
/// holder (ISO 32000-1 14.5). Still private — a general-purpose date formatter
/// is not something `pdfcer-core` should be offering. The file's own header
/// comments carry the reasoning and the leap-year cases.
mod civil_time;
pub mod compare;
pub mod deskew;
pub use pdfcer_attach::doc_metadata;
pub use pdfcer_dimension as dimension;
pub mod edit;
pub mod editable;
pub use pdfcer_import::emf_import;
mod encryption_gate;
pub mod export;
pub use pdfcer_fontsub::{font_embed_missing, font_unembed};
pub use pdfcer_forms::fdf;
pub use pdfcer_forms::field_display;
pub use pdfcer_forms::form_script;
pub mod formclip;
pub use pdfcer_forms::formcsv;
pub use pdfcer_forms::forms;
pub use pdfcer_forms::forms_author;
pub mod hand_sig;
pub use pdfcer_import::image_import;
mod image_resample;
use pdfcer_import::jpeg_write;
pub mod layers;
/// OCR text layers — turning recognised words into an invisible, selectable
/// layer over an untouched scan (ISO 32000-1 §9.3.6 mode 3). Engine-agnostic:
/// the recogniser is a trait, so the engine choice stays a separate decision.
pub mod ocr;
pub mod offpage;
pub mod optimize;
pub use pdfcer_annot::outline;
pub use pdfcer_pagemarks::page_labels;
pub mod pageops;
pub use pdfcer_model::paper;
/// Password-field values stored in any of a file's revisions (ISO 32000-1
/// §12.7.4.3 Table 228 bit 14, §7.5.6).
pub use pdfcer_attach::password_history;
pub mod preflight;
pub mod prepress;
pub use pdfcer_3d_annot::sound;
pub use pdfcer_forms::richtext;
pub use pdfcer_optimize::space_audit;
/// The print presets a document carries (ISO 32000-1 §12.2 Table 150).
pub use pdfcer_pagemarks::print_presets;
/// Header and footer lines (ISO 32000-1 §14.8.2.2).
pub use pdfcer_pagemarks::printer_marks;
pub use pdfcer_pagemarks::running_text;
pub use pdfcer_redact as redact;
use pdfcer_redact::{image as redact_image, quad_inset as redact_quad_inset};
pub use pdfcer_settings as settings;
#[cfg(feature = "signing")]
pub use pdfcer_sign::sign;
pub use pdfcer_sign::signature;
pub use pdfcer_sign::signature_verify;
/// Acrobat-compatible stamp collection files -- one file per category,
/// one page per stamp, names in the catalog's `/Names` -> `/Pages` tree.
pub mod stamp_file;
#[cfg(test)]
mod test_pdf;
/// SVG import as vector content (SVG 1.1 via `usvg`), placed by
/// [`edit::EditSession::add_svg`].
#[cfg(feature = "svg-import")]
pub use pdfcer_import::svg_import;
use pdfcer_structure::struct_page;
pub use pdfcer_structure::{structure, table_detect};
pub mod text_edit;
pub use pdfcer_preflight::transparency;
pub use pdfcer_threed as threed;
pub mod vector;
pub use pdfcer_forms::widget_draw;
pub mod wrapper;
pub mod xcut;
pub use pdfcer_xfa as xfa;

// The facade: each lower crate's modules at their `pdfcer_core::` paths.
// `tests/facade_paths.rs` fails if one stops resolving.
pub use pdfcer_color::color;
pub use pdfcer_fonts::{font_embed, fontdata, fontinfo, linebreak, sfnt, textstring, vartext};
pub use pdfcer_function::{function, mesh_shading};
pub use pdfcer_image_codec as image_codec;
pub use pdfcer_model::{
    HEADER_SCAN_WINDOW, PdfError, PdfVersion, probe_cos_header, probe_file, probe_header,
};
pub use pdfcer_model::{
    content, crypto, document, filters, graph, lexer, linearization, object, objstm, page_tree,
    parser, recover, span, view, writer, xref,
};
#[cfg(feature = "signing")]
use pdfcer_pkix::{asn1, cms};
pub use pdfcer_pkix::{trust_chain, trust_store};
pub use pdfcer_text::{
    block_layout, structure_bounds, structure_tree, tagged_layout, text_extract, text_state,
};
