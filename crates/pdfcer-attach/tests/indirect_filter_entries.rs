//! An embedded file whose `/Filter` or `/DecodeParms` is reached through an
//! indirect reference decodes as if it were written directly
//! (ISO 32000-1 §7.3.10, §7.3.8.2 Table 5).

use pdfcer_attach::{DeclaredSizeCheck, extract_attachment, list_attachments};
use pdfcer_model::document::Document;

/// The decoded bytes and size verdict of `name` in `indirect-decode-parms.pdf`.
fn extracted(name: &str) -> (Vec<u8>, DeclaredSizeCheck) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/attachments/indirect-decode-parms.pdf");
    let doc = Document::load(&path).expect("load fixture");
    let listed = list_attachments(&doc);
    assert_eq!(listed.len(), 6);
    let found = listed.iter().find(|a| a.name == name).expect("listed");
    let got = extract_attachment(&doc.view(), found).expect("decodes");
    (got.data, got.size_check)
}

const EIGHT: DeclaredSizeCheck = DeclaredSizeCheck::Agrees { bytes: 8 };

#[test]
fn direct_parameters_decode_as_they_always_did() {
    assert_eq!(extracted("direct.bin"), (b"direct01".to_vec(), EIGHT));
}

#[test]
fn an_indirect_parameter_dictionary_is_followed() {
    assert_eq!(
        extracted("indirect-dict.bin"),
        (b"indirect".to_vec(), EIGHT)
    );
}

#[test]
fn an_indirect_dictionary_inside_the_parameter_array_is_followed() {
    assert_eq!(
        extracted("array-of-indirect.bin"),
        (b"arrayind".to_vec(), EIGHT)
    );
}

#[test]
fn an_indirect_parameter_array_is_followed() {
    assert_eq!(
        extracted("indirect-array.bin"),
        (b"indarray".to_vec(), EIGHT)
    );
}

#[test]
fn the_second_filter_of_a_chain_gets_its_indirect_parameters() {
    assert_eq!(extracted("chain.bin"), (b"chained!".to_vec(), EIGHT));
}

#[test]
fn an_indirect_filter_name_is_followed() {
    assert_eq!(
        extracted("indirect-filter.bin"),
        (b"indfiltr".to_vec(), EIGHT)
    );
}
