// Test code: a panic is the failure report.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use pdfcer_model::document::Document;
use pdfcer_model::filters::decode_stream;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_model::writer::serialize::stream_data;

use super::*;

/// A `w × h` sheet: red left half, blue right half, one translucent
/// premultiplied pixel at (0, 0) of half-alpha black.
fn sheet_pixels(w: u32, h: u32) -> Vec<u8> {
    let mut px = Vec::new();
    for _y in 0..h {
        for x in 0..w {
            px.extend_from_slice(if x < w / 2 {
                &[255, 0, 0, 255]
            } else {
                &[0, 0, 255, 255]
            });
        }
    }
    px[..4].copy_from_slice(&[0, 0, 0, 128]);
    px
}

fn open(pdf: Vec<u8>) -> (Document, Vec<Page>) {
    let doc = Document::from_bytes(pdf).unwrap();
    let pages = page_tree::pages(&doc).unwrap();
    (doc, pages)
}

/// Page `page`'s `/Im0`: its dictionary and its decoded samples.
fn image(doc: &Document, page: &Page) -> (Dict, Vec<u8>) {
    let xobjects = doc.resolve(page.resources.get(b"XObject").unwrap());
    let Object::Dict(xobjects) = xobjects else {
        panic!("no /XObject")
    };
    let Object::Stream(s) = doc.resolve(xobjects.get(b"Im0").unwrap()) else {
        panic!("/Im0 is not a stream")
    };
    let raw = stream_data(s, doc.bytes()).unwrap();
    (
        s.dict.clone(),
        decode_stream(&s.dict, raw).unwrap_or_default(),
    )
}

fn int_of(d: &Dict, key: &[u8]) -> i64 {
    match d.get(key) {
        Some(Object::Integer(v)) => *v,
        other => panic!("{key:?} is {other:?}"),
    }
}

fn name_of(d: &Dict, key: &[u8]) -> Vec<u8> {
    match d.get(key) {
        Some(Object::Name(n)) => n.as_bytes().to_vec(),
        other => panic!("{key:?} is {other:?}"),
    }
}

#[test]
fn an_rgb_sheet_round_trips_through_the_parser() {
    let px = sheet_pixels(8, 4);
    let pdf = raster_sheets(
        &[
            RasterSheet::rgb(&px, 8, 4, (595.275_590_551_181_1, 841.889_763_779_527_6)),
            RasterSheet::rgb(&px, 8, 4, (792.0, 612.0)),
        ],
        &RasterOptions::default(),
    )
    .unwrap();
    let (doc, pages) = open(pdf);
    assert_eq!(pages.len(), 2);
    let mb = pages[0].media_box;
    assert_eq!((mb.llx, mb.lly), (0.0, 0.0));
    assert!((mb.urx - 595.275_590_551_181_1).abs() < 1e-4, "{mb:?}");
    assert!((mb.ury - 841.889_763_779_527_6).abs() < 1e-4, "{mb:?}");
    let mb = pages[1].media_box;
    assert_eq!((mb.urx, mb.ury), (792.0, 612.0));

    let (dict, samples) = image(&doc, &pages[0]);
    assert_eq!(int_of(&dict, b"Width"), 8);
    assert_eq!(int_of(&dict, b"Height"), 4);
    assert_eq!(int_of(&dict, b"BitsPerComponent"), 8);
    assert_eq!(name_of(&dict, b"ColorSpace"), b"DeviceRGB");
    assert_eq!(name_of(&dict, b"Filter"), b"FlateDecode");
    assert_eq!(samples.len(), 8 * 4 * 3);
    // Half-alpha black over white is mid grey; then red, and blue on the right.
    assert_eq!(&samples[..3], &[127, 127, 127]);
    assert_eq!(&samples[3..6], &[255, 0, 0]);
    assert_eq!(&samples[7 * 3..8 * 3], &[0, 0, 255]);
}

#[test]
fn a_plate_is_device_gray_with_its_darkest_channel() {
    let mut px = Vec::new();
    for v in [0u8, 64, 200, 255] {
        px.extend_from_slice(&[v, v, v, 255]);
    }
    // A non-neutral pixel: its darkest channel is the grey.
    px[..4].copy_from_slice(&[90, 30, 200, 255]);
    let pdf = raster_sheets(
        &[RasterSheet::plate(&px, 2, 2, (100.0, 100.0))],
        &RasterOptions::default(),
    )
    .unwrap();
    let (doc, pages) = open(pdf);
    let (dict, samples) = image(&doc, &pages[0]);
    assert_eq!(name_of(&dict, b"ColorSpace"), b"DeviceGray");
    assert_eq!(int_of(&dict, b"BitsPerComponent"), 8);
    assert_eq!(samples, vec![30, 64, 200, 255]);
}

#[test]
fn a_neutral_rgb_sheet_stays_rgb() {
    let px = vec![128u8; 4 * 4];
    let pdf = raster_sheets(
        &[RasterSheet::rgb(&px, 2, 2, (10.0, 10.0))],
        &RasterOptions::default(),
    )
    .unwrap();
    let (doc, pages) = open(pdf);
    assert_eq!(
        name_of(&image(&doc, &pages[0]).0, b"ColorSpace"),
        b"DeviceRGB"
    );
}

#[test]
fn jpeg_writes_dct_in_both_colour_routes() {
    let px = sheet_pixels(16, 16);
    let opts = RasterOptions::default().with_compression(RasterCompression::Jpeg { quality: 90 });
    let pdf = raster_sheets(
        &[
            RasterSheet::rgb(&px, 16, 16, (72.0, 72.0)),
            RasterSheet::plate(&px, 16, 16, (72.0, 72.0)),
        ],
        &opts,
    )
    .unwrap();
    let (doc, pages) = open(pdf);
    for (page, space) in pages.iter().zip([&b"DeviceRGB"[..], b"DeviceGray"]) {
        let (dict, _) = image(&doc, page);
        assert_eq!(name_of(&dict, b"Filter"), b"DCTDecode");
        assert_eq!(name_of(&dict, b"ColorSpace"), space);
    }
}

#[test]
fn the_same_sheets_give_the_same_bytes() {
    let px = sheet_pixels(4, 4);
    let write = || {
        raster_sheets(
            &[RasterSheet::rgb(&px, 4, 4, (72.0, 72.0))],
            &RasterOptions::default(),
        )
        .unwrap()
    };
    assert_eq!(write(), write());
}

#[test]
fn the_rendered_page_matches_the_sheet() {
    let px = sheet_pixels(8, 8);
    let pdf = raster_sheets(
        &[RasterSheet::rgb(&px, 8, 8, (72.0, 72.0))],
        &RasterOptions::default(),
    )
    .unwrap();
    let (doc, pages) = open(pdf);
    // 72 pt at scale 1 is 72 px: each sheet pixel covers 9 x 9 device pixels.
    let page = pdfcer_render::render_page(&doc, &pages[0], 1.0).unwrap();
    let data = page.pixmap.data();
    let at = |x: usize, y: usize| &data[(y * 72 + x) * 4..(y * 72 + x) * 4 + 3];
    assert_eq!(at(20, 40), &[255, 0, 0], "left half is red");
    assert_eq!(at(60, 40), &[0, 0, 255], "right half is blue");
    let grey = at(4, 4);
    assert!(
        grey.iter().all(|c| (120..=135).contains(c)),
        "top-left is grey: {grey:?}"
    );
}

#[test]
fn refusals_name_the_sheet_and_the_reason() {
    let px = sheet_pixels(2, 2);
    let ok = RasterSheet::rgb(&px, 2, 2, (72.0, 72.0));
    let run =
        |sheets: &[RasterSheet<'_>], opts: RasterOptions| raster_sheets(sheets, &opts).unwrap_err();
    let d = RasterOptions::default();
    assert_eq!(run(&[], d), RasterSheetsError::NoSheets);
    assert_eq!(
        run(&[ok, RasterSheet::rgb(&[], 0, 2, (72.0, 72.0))], d),
        RasterSheetsError::EmptySheet {
            sheet: 1,
            width_px: 0,
            height_px: 2
        }
    );
    assert_eq!(
        run(&[RasterSheet::rgb(&px[..15], 2, 2, (72.0, 72.0))], d),
        RasterSheetsError::BufferLength {
            sheet: 0,
            expected: 16,
            actual: 15
        }
    );
    assert_eq!(
        run(&[RasterSheet::plate(&px, 2, 1, (72.0, 72.0))], d),
        RasterSheetsError::BufferLength {
            sheet: 0,
            expected: 8,
            actual: 16
        }
    );
    for size in [
        (0.0, 72.0),
        (72.0, -1.0),
        (f64::NAN, 72.0),
        (72.0, f64::INFINITY),
    ] {
        let err = run(&[RasterSheet::rgb(&px, 2, 2, size)], d);
        assert!(
            matches!(err, RasterSheetsError::BadSize { sheet: 0, .. }),
            "{size:?}: {err:?}"
        );
    }
    let capped = d.with_limits(DecodeLimits::default().with_max_pixels(Some(3)));
    assert_eq!(
        run(&[ok], capped),
        RasterSheetsError::TooManyPixels {
            sheet: 0,
            pixels: 4,
            cap: 3
        }
    );
    let small = d.with_limits(DecodeLimits::new(100));
    assert!(matches!(
        run(&[ok], small),
        RasterSheetsError::OverBudget { budget: 100, .. }
    ));
    for quality in [0, 101] {
        let jpeg = d.with_compression(RasterCompression::Jpeg { quality });
        assert_eq!(run(&[ok], jpeg), RasterSheetsError::JpegQuality(quality));
    }
}

#[test]
fn jpeg_refuses_a_side_over_its_limit_before_reading_pixels() {
    // The length check comes first, so the buffer must be the real size;
    // 65 536 x 1 RGBA is 256 KiB.
    let px = vec![255u8; 65_536 * 4];
    let jpeg = RasterOptions::default().with_compression(RasterCompression::Jpeg { quality: 80 });
    assert_eq!(
        raster_sheets(&[RasterSheet::rgb(&px, 65_536, 1, (72.0, 72.0))], &jpeg).unwrap_err(),
        RasterSheetsError::JpegTooLarge {
            sheet: 0,
            width_px: 65_536,
            height_px: 1
        }
    );
}

#[test]
fn a_placed_image_lands_in_its_rectangle_on_a_white_sheet() {
    let red: Vec<u8> = [255, 0, 0, 255].repeat(16);
    let rect = Rect::new(18.0, 9.0, 36.0, 27.0);
    let sheet = RasterSheet::rgb(&red, 4, 4, (72.0, 72.0)).placed(rect);
    assert_eq!(sheet.image_rect_pt(), rect);
    let pdf = raster_sheets(&[sheet], &RasterOptions::default()).unwrap();
    let (doc, pages) = open(pdf);
    let page = pdfcer_render::render_page(&doc, &pages[0], 1.0).unwrap();
    let data = page.pixmap.data();
    let at = |x: usize, y: usize| &data[(y * 72 + x) * 4..(y * 72 + x) * 4 + 3];
    assert_eq!(at(30, 20), &[255, 0, 0], "inside the rectangle");
    assert_eq!(at(5, 20), &[255, 255, 255], "left of it");
    assert_eq!(at(60, 20), &[255, 255, 255], "right of it");
    assert_eq!(at(30, 4), &[255, 255, 255], "above it: y runs down");
    assert_eq!(at(30, 50), &[255, 255, 255], "below it");
}

#[test]
fn an_unplaced_sheet_fills_itself() {
    let px = sheet_pixels(2, 2);
    let sheet = RasterSheet::plate(&px, 2, 2, (100.0, 50.0));
    assert_eq!(sheet.image_rect_pt(), Rect::new(0.0, 0.0, 100.0, 50.0));
    let pdf = raster_sheets(&[sheet], &RasterOptions::default()).unwrap();
    let needle = b"q 100 0 0 50 0 0 cm /Im0 Do Q";
    assert!(pdf.windows(needle.len()).any(|w| w == needle));
}

#[test]
fn a_placement_without_area_is_refused() {
    let px = sheet_pixels(2, 2);
    for rect in [
        Rect::new(0.0, 0.0, 0.0, 10.0),
        Rect::new(0.0, 0.0, 10.0, -1.0),
        Rect::new(f64::NAN, 0.0, 10.0, 10.0),
    ] {
        let sheets = [
            RasterSheet::rgb(&px, 2, 2, (72.0, 72.0)),
            RasterSheet::rgb(&px, 2, 2, (72.0, 72.0)).placed(rect),
        ];
        let err = raster_sheets(&sheets, &RasterOptions::default()).unwrap_err();
        assert!(
            matches!(err, RasterSheetsError::BadPlacement { sheet: 1, .. }),
            "{err:?}"
        );
    }
}
