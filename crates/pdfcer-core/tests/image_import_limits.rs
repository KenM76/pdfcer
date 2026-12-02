//! `ImportOptions::limits` (decision 227): the configured budget, not the
//! default, decides whether an import is refused.

use pdfcer_core::image_codec::peak::DecodeLimits;
use pdfcer_core::image_import::{self, ImageImportError, ImportOptions};

/// A 10×10 24-bit BMP: 300 decoded samples, so 600 bytes counted with the
/// re-encoded stream.
fn bmp_10x10() -> Vec<u8> {
    const SIDE: u32 = 10;
    let row = (SIDE * 3).next_multiple_of(4);
    let pixels = row * SIDE;
    let mut b = Vec::new();
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(54 + pixels).to_le_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&SIDE.to_le_bytes());
    b.extend_from_slice(&SIDE.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(&[0; 24]);
    b.resize(b.len() + pixels as usize, 0x80);
    b
}

fn import(limits: DecodeLimits) -> Result<image_import::ImportedImage, ImageImportError> {
    image_import::import_with(&bmp_10x10(), &ImportOptions::new().with_limits(limits))
}

#[test]
fn an_import_exactly_at_the_configured_budget_is_admitted() {
    let img = import(DecodeLimits::new(600)).expect("600 bytes fits a 600-byte budget");
    assert_eq!((img.width, img.height), (10, 10));
}

#[test]
fn an_import_one_byte_over_the_configured_budget_is_refused() {
    assert!(matches!(
        import(DecodeLimits::new(599)),
        Err(ImageImportError::TooLarge)
    ));
}

#[test]
fn the_pixel_cap_refuses_past_it_and_admits_at_it() {
    let budget = DecodeLimits::FALLBACK_MEMORY_BUDGET;
    assert!(import(DecodeLimits::new(budget).with_max_pixels(Some(100))).is_ok());
    assert!(matches!(
        import(DecodeLimits::new(budget).with_max_pixels(Some(99))),
        Err(ImageImportError::TooLarge)
    ));
}

#[test]
fn the_default_options_carry_the_default_limits() {
    assert_eq!(ImportOptions::new().limits, DecodeLimits::default());
    assert_eq!(ImportOptions::default().limits, DecodeLimits::default());
}
