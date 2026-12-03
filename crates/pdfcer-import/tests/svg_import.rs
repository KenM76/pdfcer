//! `svg_import` driven through `pdfcer-import` alone, without the core façade.
#![cfg(feature = "svg")]

use pdfcer_import::svg_import::{SvgObject, import};

#[test]
fn a_rect_becomes_a_root_form_among_the_objects() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
      <rect width="20" height="10" fill="red"/></svg>"#;
    let imported = import(svg).unwrap();
    assert_eq!(imported.size_px(), (20.0, 10.0));
    assert_eq!(imported.objects().len(), imported.object_count());
    let root = imported.root();
    let index = usize::try_from(root.num).unwrap() - 1;
    let Some(SvgObject::Stream { dict, data }) = imported.objects().get(index) else {
        panic!("root {root:?} is not a stream: {:?}", imported.objects());
    };
    assert!(dict.get(b"BBox").is_some(), "{dict:?}");
    assert!(!data.is_empty());
}

#[test]
fn garbage_is_refused_not_panicked() {
    assert!(import(b"not an svg").is_err());
}
