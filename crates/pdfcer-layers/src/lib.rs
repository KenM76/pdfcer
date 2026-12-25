//! # `pdfcer-layers` — optional content (layers), read and edit
//!
//! The reader ([`read_layers`], [`list_layers`], [`read_layers_with`]) walks
//! `/OCProperties` (ISO 32000-1 §8.11) over any
//! [`ObjectGraph`](pdfcer_model::graph::ObjectGraph) and reports the layers,
//! the layer-panel order tree and what the reader could not follow
//! ([`LayerDiagnostics`]). It never writes.
//!
//! The edit verbs in [`verbs`] stage their changes through a
//! [`SessionHost`](pdfcer_session::apply::SessionHost) and refuse with
//! [`LayerEditError`]; `pdfcer-core`'s `EditSession` is the public caller and
//! maps each refusal onto its own `EditError` variant for variant.
//!
//! Everything here is total on untrusted input: no panics, bounded recursion
//! (order-tree depth, node and layer counts) and checked arithmetic.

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

pub mod layer_edit;
mod layers;
pub mod verbs;

pub use layers::{
    Layer, LayerDiagnostics, LayerIntent, LayerOutputState, LayerScan, LayerSource, Layers,
    OrderNode, list_layers, read_layers, read_layers_with,
};
pub use verbs::{LayerEditError, LayersHost, LayersMut, LayersView};
