//! Copy and paste a form field across documents: the field clipboard.
//!
//! The format, the closure walk and the paste plan live in
//! [`pdfcer_forms::formclip`]; the session verbs that produce and consume
//! them (`copy_field`, `paste_field`, `cut_field`) are on
//! [`EditSession`](crate::edit::EditSession), and [`FieldCut`] stays here
//! because it carries a session outcome.

pub use pdfcer_forms::formclip::*;

use crate::edit::FieldDeletion;

/// What a **cut** did: the clip that was carried, and the deletion that
/// made room for it (`Pass 168.0`).
///
/// Both halves are returned because both carry information the operator
/// needs and neither can be derived from the other. The clip says what is now
/// on the clipboard; the deletion says what leaving cost — a cleared
/// selection value, a pruned grouping node, how many widgets went.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FieldCut {
    /// The field, on the clipboard. Serialise it with
    /// [`FieldClip::to_bytes`] to carry it to another document.
    pub clip: FieldClip,
    /// What removing it did to the form it left, including the disclosures
    /// `delete_field` owes: a `/V` that pointed at a state no remaining
    /// widget could show, and grouping nodes pruned because they became
    /// childless.
    pub deletion: FieldDeletion,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::ClipError;
    use std::collections::BTreeMap;

    #[test]
    fn an_object_clip_is_refused_by_the_field_clip_magic() {
        // An OBJECT clip is the near miss that matters: same project, same
        // shell, same clipboard.
        let object_clip = crate::vector::ObjectClip::from_parts(
            1,
            Vec::new(),
            BTreeMap::new(),
            crate::vector::Bounds::EMPTY,
            Vec::new(),
            0,
        )
        .to_bytes();
        assert_eq!(
            FieldClip::from_bytes(&object_clip),
            Err(ClipError::NotAClip),
            "the two pdfcer clipboard formats must not be confusable",
        );
    }
}
