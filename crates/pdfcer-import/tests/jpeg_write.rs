//! The encoder through `pdfcer_import` directly, not the `pdfcer-core` façade.

use pdfcer_import::jpeg_write::{Chroma, JpegOptions, encode, unpack_to_bytes};

const OPTS: JpegOptions = JpegOptions {
    quality: 90,
    chroma: Chroma::Auto,
    progressive: false,
    optimize_huffman: false,
};

#[test]
fn encodes_a_gray_image_as_a_jpeg_codestream() {
    let data = encode(&[128; 64], 8, 8, 1, OPTS).unwrap();
    assert_eq!(data.get(..2), Some(&[0xFF, 0xD8][..]), "SOI marker");
    assert_eq!(
        data.get(data.len() - 2..),
        Some(&[0xFF, 0xD9][..]),
        "EOI marker"
    );
}

#[test]
fn refuses_a_buffer_of_the_wrong_length_and_two_components() {
    assert!(encode(&[0; 10], 8, 8, 1, OPTS).is_err());
    assert!(encode(&[0; 128], 8, 8, 2, OPTS).is_err());
}

#[test]
fn chroma_spellings_round_trip() {
    for c in Chroma::ALL {
        assert_eq!(Chroma::from_name(c.as_str()), Some(c));
    }
}

#[test]
fn unpacks_sub_byte_samples_onto_the_full_range() {
    // 4-bit 0x0F then 0xF0: endpoints map exactly, not 15 -> 240.
    assert_eq!(unpack_to_bytes(&[0x0F], 2, 1, 1, 4, 1), vec![0, 255]);
    // 2-bit 0b00_01_10_11.
    assert_eq!(
        unpack_to_bytes(&[0x1B], 4, 1, 1, 2, 1),
        vec![0, 85, 170, 255]
    );
    // 1-bit, row padding dropped: 3 samples from one byte.
    assert_eq!(
        unpack_to_bytes(&[0b1010_0000], 3, 1, 1, 1, 1),
        vec![255, 0, 255]
    );
    // 16-bit: the high byte.
    assert_eq!(unpack_to_bytes(&[0xAB, 0xCD], 1, 1, 1, 16, 2), vec![0xAB]);
}
