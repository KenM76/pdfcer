//! Widening hairlines: every stroke below a minimum printed width is raised,
//! in its own user space, to exactly the minimum (ISO 32000-2 §8.4.3.2).

use super::{EditError, EditSession};
use pdfcer_preflight::verbs::hairline_fix::HairlineFixHost;
pub use pdfcer_preflight::verbs::hairline_fix::HairlineFixReport;

impl HairlineFixHost for EditSession {
    type Error = EditError;
}

#[cfg(test)]
#[path = "hairlines_tests.rs"]
mod tests;
