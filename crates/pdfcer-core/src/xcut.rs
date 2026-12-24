//! Cross-cutting coverage (decision 228): the object-kind list, the operation
//! list and the policy table live in `pdfcer-xcut`; this module re-exports
//! them and holds the gate tests that drive them against an `EditSession`.

pub use pdfcer_xcut::{
    CLIPBOARD_MARKUP, CLIPBOARD_RAW, Change, Disclosure, Expect, KindGroup, ObjectKind, Op,
    OpGroup, classify_annot, expect,
};

#[cfg(test)]
pub(crate) mod dump;

#[cfg(test)]
mod tests;
