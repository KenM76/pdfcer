//! Real page sizes decode under the default budget, and the largest JPEG
//! the format can declare is refused by the budget before allocating
//! (decision 227, Pass 780.5: no fixed pixel ceiling remains).

use pdfcer_image_codec::peak::DecodeLimits;
use pdfcer_image_codec::{DecodeOptions, ImageCodecError, SizeLimit, decode_image_view_with};
use pdfcer_model::object::{Dict, Name, Object};

use crate::peak_memory::{empty_document, image_dict, peak_of};

/// A valid baseline JPEG whose every block is flat mid-grey: one DC and one
/// AC Huffman code, each the single 1-bit code `0` (DC category 0, AC EOB),
/// so the entropy data is two zero bits per block. Built rather than
/// encoded so a 65535-square image costs 16 MiB, not its pixels.
fn flat_jpeg(width: u16, height: u16, components: u8) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    out.extend_from_slice(&[0xFF, 0xDB, 0x00, 0x43, 0x00]);
    out.extend_from_slice(&[1u8; 64]);
    let sof_len = 8 + 3 * u16::from(components);
    out.extend_from_slice(&[0xFF, 0xC0]);
    out.extend_from_slice(&sof_len.to_be_bytes());
    out.push(8);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.push(components);
    for id in 1..=components {
        out.extend_from_slice(&[id, 0x11, 0x00]);
    }
    for class in [0x00, 0x10] {
        out.extend_from_slice(&[0xFF, 0xC4, 0x00, 0x14, class, 1]);
        out.extend_from_slice(&[0u8; 15]);
        out.push(0x00);
    }
    let sos_len = 6 + 2 * u16::from(components);
    out.extend_from_slice(&[0xFF, 0xDA]);
    out.extend_from_slice(&sos_len.to_be_bytes());
    out.push(components);
    for id in 1..=components {
        out.extend_from_slice(&[id, 0x00]);
    }
    out.extend_from_slice(&[0, 63, 0]);
    let blocks =
        u64::from(width.div_ceil(8)) * u64::from(height.div_ceil(8)) * u64::from(components);
    let data = usize::try_from(blocks.div_ceil(4)).expect("fits");
    out.resize(out.len() + data, 0);
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

fn decode(
    dict: &Dict,
    raw: &[u8],
    limits: DecodeLimits,
) -> Result<pdfcer_image_codec::CodedImage, ImageCodecError> {
    let options = DecodeOptions::default().with_limits(limits);
    decode_image_view_with(&empty_document().view(), dict, raw, false, options)
}

#[test]
fn a_600_dpi_colour_legal_scan_decodes_under_the_default_budget() {
    // 5100 x 8400 = 42.8 Mpx: the copier default for a legal page, past
    // the 2^27 ceiling's neighbourhood that decision 226 sized for it.
    let (w, h) = (5100, 8400);
    let jpeg = flat_jpeg(w, h, 3);
    let dict = image_dict(
        Some(b"DCTDecode"),
        u32::from(w),
        u32::from(h),
        8,
        b"DeviceRGB",
    );
    let img = decode(&dict, &jpeg, DecodeLimits::default()).expect("decodes");
    assert_eq!((img.width, img.height, img.components), (5100, 8400, 3));
    assert_eq!(img.samples.len(), 5100 * 8400 * 3);
    assert!(img.samples.iter().all(|&s| s.abs_diff(128) <= 1));
}

#[test]
fn a_600_dpi_d_size_bilevel_drawing_decodes_under_the_default_budget() {
    // 22 x 34 in at 600 dpi: 13200 x 20400 = 269 Mpx, twice the old
    // 2^27-pixel ceiling. G4 codes an all-white row against an all-white
    // reference as one V0 (the 1-bit code `1`), so 20400 rows are
    // 2550 bytes of 0xFF.
    let (w, h) = (13_200u32, 20_400u32);
    let data = vec![0xFFu8; (h / 8) as usize];
    let mut parms = Dict::new();
    parms.insert(Name::from(&b"K"[..]), Object::Integer(-1));
    parms.insert(Name::from(&b"Columns"[..]), Object::Integer(i64::from(w)));
    parms.insert(Name::from(&b"Rows"[..]), Object::Integer(i64::from(h)));
    let mut dict = image_dict(Some(b"CCITTFaxDecode"), w, h, 1, b"DeviceGray");
    dict.insert(Name::from(&b"DecodeParms"[..]), Object::Dict(parms));
    let img = decode(&dict, &data, DecodeLimits::default()).expect("decodes");
    assert_eq!((img.width, img.height), (w, h));
    assert_eq!(img.samples.len(), (w / 8 * h) as usize);
    assert!(img.samples.iter().all(|&b| b == 0xFF), "all white");
}

#[test]
fn a_flat_65535_square_jpeg_is_refused_by_a_1_gib_budget_before_allocating() {
    // Valid and backed by its 16 MiB of entropy data, so evidence admits
    // it; only the budget can refuse it, and must do so before the 4 GiB
    // output buffer is sized.
    let jpeg = flat_jpeg(65535, 65535, 1);
    let dict = image_dict(Some(b"DCTDecode"), 65535, 65535, 8, b"DeviceGray");
    let (peak, result) = peak_of(|| decode(&dict, &jpeg, DecodeLimits::new(1 << 30)));
    match result {
        Err(ImageCodecError::LimitExceeded {
            limit: SizeLimit::MemoryBudget,
            needed,
            allowed,
        }) => {
            assert_eq!(allowed, 1 << 30);
            assert!(needed >= 65535 * 65535, "{needed}");
        }
        other => panic!("expected a memory-budget refusal, got {other:?}"),
    }
    assert!(peak < 1 << 20, "refused after allocating {peak} bytes");
}
