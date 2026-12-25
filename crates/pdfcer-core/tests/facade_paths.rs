//! The `pub mod` facades `pdfcer-core` keeps resolve at their
//! `pdfcer_core::<module>` paths, as seen from outside the crate (the view a
//! consumer such as `pdfcer-gui` has). A failed import is a compile error,
//! so this file needs no assertions; the allow only silences "unused".

// Policy types that moved below their old modules keep their old paths.
#[allow(unused_imports)]
use pdfcer_core::{
    edit::ContainerDecomposition, pageops::separation::SeparationPolicy,
    vector::linepick::ParallelPolicy,
};

#[test]
fn facade_paths_resolve() {}
