use pdfcer_forms::formclip::FieldClip;
use pdfcer_vector::ClipError;
use std::collections::BTreeMap;

#[test]
fn an_object_clip_is_refused_by_the_field_clip_magic() {
    // An OBJECT clip is the near miss that matters: same project, same
    // shell, same clipboard.
    let object_clip = pdfcer_vector::ObjectClip::from_parts(
        1,
        Vec::new(),
        BTreeMap::new(),
        pdfcer_vector::Bounds::EMPTY,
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
