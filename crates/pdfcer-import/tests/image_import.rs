//! `image_import` driven through `pdfcer-import` alone, without the core façade.

use pdfcer_import::image_import::{
    self, ImageCompression, ImageFormat, ImportColorSpace, ImportFilter, ImportOptions,
    ImportedImage, xobject_dict,
};
use pdfcer_model::object::{ObjId, Object};

/// A 2×1 24-bit BI_RGB bottom-up BMP: one red pixel, one blue.
fn bmp() -> Vec<u8> {
    let pixels: [u8; 8] = [0, 0, 255, 255, 0, 0, 0, 0]; // BGR BGR + 2 pad
    let mut f = Vec::new();
    f.extend_from_slice(b"BM");
    f.extend_from_slice(&(54u32 + 8).to_le_bytes());
    f.extend_from_slice(&[0; 4]);
    f.extend_from_slice(&54u32.to_le_bytes());
    f.extend_from_slice(&40u32.to_le_bytes());
    f.extend_from_slice(&2i32.to_le_bytes());
    f.extend_from_slice(&1i32.to_le_bytes());
    f.extend_from_slice(&1u16.to_le_bytes());
    f.extend_from_slice(&24u16.to_le_bytes());
    f.extend_from_slice(&[0; 24]);
    f.extend_from_slice(&pixels);
    f
}

#[test]
fn a_bmp_imports_as_flate_rgb() {
    let img = image_import::import(&bmp()).unwrap();
    assert_eq!(img.format, ImageFormat::Bmp);
    assert_eq!((img.width, img.height, img.bits_per_component), (2, 1, 8));
    assert_eq!(img.color_space, ImportColorSpace::DeviceRgb);
    assert_eq!(img.filter, ImportFilter::Flate);
}

#[test]
fn jpeg_compression_re_encodes_and_bad_quality_is_refused() {
    let opts = ImportOptions::new().with_compression(ImageCompression::Jpeg { quality: 80 });
    let img = image_import::import_with(&bmp(), &opts).unwrap();
    assert_eq!(img.filter, ImportFilter::DctDecode);
    assert!(img.data.starts_with(&[0xFF, 0xD8]));
    let bad = ImportOptions::new().with_compression(ImageCompression::Jpeg { quality: 101 });
    assert!(image_import::import_with(&bmp(), &bad).is_err());
}

#[test]
fn from_rgb_alpha_checks_sample_counts() {
    let img = ImportedImage::from_rgb_alpha(ImageFormat::Bmp, 2, 1, &[0; 6], &[255; 2]).unwrap();
    assert!(img.soft_mask.is_some() && img.notes.alpha_to_soft_mask);
    assert!(ImportedImage::from_rgb_alpha(ImageFormat::Bmp, 2, 1, &[0; 5], &[255; 2]).is_err());
    assert!(ImportedImage::from_rgb_alpha(ImageFormat::Bmp, 2, 1, &[0; 6], &[255; 3]).is_err());
}

#[test]
fn the_xobject_dict_keys_come_in_a_fixed_order() {
    let img = image_import::import(&bmp()).unwrap();
    let d = xobject_dict(&img, Some(ObjId::new(7, 0)));
    let keys: Vec<&[u8]> = d.iter().map(|(k, _)| k.as_bytes()).collect();
    assert_eq!(&keys[..4], [&b"Type"[..], b"Subtype", b"Width", b"Height"]);
    assert_eq!(d.get(b"SMask"), Some(&Object::Reference(ObjId::new(7, 0))));
}
