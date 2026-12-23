//! Copy and paste a form field across documents: the field clipboard.
//!
//! The format, the closure walk and the paste plan live in
//! [`pdfcer_forms::formclip`]; the session verbs that produce and consume
//! them (`copy_field`, `paste_field`, `cut_field`) are on
//! [`EditSession`](crate::edit::EditSession); [`FieldCut`] lives beside the
//! form handle that returns it.

pub use pdfcer_forms::formclip::*;

pub use pdfcer_forms::verbs::form_handle::FieldCut;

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
