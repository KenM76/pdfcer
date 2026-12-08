//! Dictionary keys pdfcer writes outside ISO 32000, named once so every
//! crate that reads or writes them agrees on the spelling.

/// The private key naming a ce dimension polyline's measurement kind.
pub const MEASURE_KIND_KEY: &[u8] = b"PCMeasureKind";

/// The other writer's rim picks on a circular `/Line`, refitted on read.
pub const MEASURE_POINTS_KEY: &[u8] = b"PCMeasurePoints";
