//! Wrapping page objects in a stroke-style or opacity prefix, and reusing the
//! engine's own wrapper when the style changes again.

pub mod alpha;
pub mod merge;
pub mod style;
