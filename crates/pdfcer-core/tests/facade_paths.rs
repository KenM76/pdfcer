//! The paths `pdfcer_core::edit` keeps for another crate's item resolve as
//! seen from outside the crate (the view a consumer such as `pdfcer-gui`
//! has). A failed import is a compile error, so this file needs no
//! assertions; the allow only silences "unused".

// Each stands in the signature of an `EditSession`, `Revision` or handle
// method, so a caller of the method needs no second crate to name it.
#[allow(unused_imports)]
use pdfcer_core::edit::{
    CommandKind, ContainerDecomposition, EditError, EncryptError, EncryptionSettings, InfoField,
    InfoText, MarkupOptions, ObjectsLayerChange, is_group_form,
};

#[test]
fn facade_paths_resolve() {}
