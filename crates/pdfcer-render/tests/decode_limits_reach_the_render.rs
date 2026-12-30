//! `RenderOptions::decode_limits` (decision 227, Pass 780.3): an image over
//! the budget is left out and counted, with its figures, and the renderer
//! adds the RGBA pixmap it allocates after the decode to the budget check.
//! `RenderOptions::image_texel_dpi` (Pass 780.8) holds texels at a viewer's
//! resolution without changing what a render at that resolution shows.

use pdfcer_image_codec::SizeLimit;
use pdfcer_image_codec::peak::DecodeLimits;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_render::display_list::{PoisonReason, record_page, record_page_for_export};
use pdfcer_render::{RenderError, RenderOptions, render_page_with_view};

const SIDE: u64 = 64;

/// One page drawing one `SIDE` x `SIDE` DeviceGray image.
fn page() -> Vec<u8> {
    page_of(SIDE)
}

/// One 100 pt page drawing one `side` x `side` DeviceGray image whose every
/// texel differs from its neighbours, so a reduction that drops or shifts
/// one shows.
fn page_of(side: u64) -> Vec<u8> {
    #[allow(clippy::cast_possible_truncation)] // the pattern wraps on purpose
    let samples: Vec<u8> = (0..side * side)
        .map(|i| (((i % side) * 37) ^ ((i / side) * 11)) as u8)
        .collect();
    let content = b"100 0 0 100 0 0 cm /Im0 Do";
    let mut image = format!(
        "<< /Type /XObject /Subtype /Image /Width {side} /Height {side} \
         /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {} >>\nstream\n",
        samples.len()
    )
    .into_bytes();
    image.extend_from_slice(&samples);
    image.extend_from_slice(b"\nendstream");
    let mut contents = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    contents.extend_from_slice(content);
    contents.extend_from_slice(b"\nendstream");
    let objects: [Vec<u8>; 5] = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Contents 4 0 R \
          /Resources << /XObject << /Im0 5 0 R >> >> >>"
            .to_vec(),
        contents,
        image,
    ];
    let mut buf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    buf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f\r\n");
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

const DETAILED: u64 = 400;

/// The detailed page rendered at `scale` with texels capped at `dpi`.
fn render_capped(scale: f32, dpi: Option<f32>) -> Vec<u8> {
    let doc = Document::from_bytes(page_of(DETAILED)).expect("fixture parses");
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let options = RenderOptions::default().with_image_texel_dpi(dpi);
    let rendered = render_page_with_view(&doc.view(), &page, scale, &options).expect("renders");
    rendered.pixmap.data().to_vec()
}

#[test]
fn a_texel_cap_at_the_device_resolution_changes_no_pixel() {
    // 400 texels over 100 pt: 288 dpi of image, drawn at 72 and 144 dpi.
    assert_eq!(render_capped(1.0, None), render_capped(1.0, Some(72.0)));
    assert_eq!(render_capped(2.0, None), render_capped(2.0, Some(144.0)));
    // A cap below the device resolution is a real reduction, so it shows.
    assert_ne!(render_capped(2.0, None), render_capped(2.0, Some(36.0)));
}

#[test]
fn a_texel_cap_shrinks_a_deep_zoom_recording_and_never_an_export() {
    let doc = Document::from_bytes(page_of(DETAILED)).expect("fixture parses");
    let view = doc.view();
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let capped = RenderOptions::default().with_image_texel_dpi(Some(72.0));
    // At scale 4 the image is drawn texel for texel, so only the cap reduces it.
    let full = record_page(&view, &page, 4.0, 0, &RenderOptions::default()).expect("recorded");
    let held = record_page(&view, &page, 4.0, 0, &capped).expect("recorded");
    let saved = full.memory_bytes() - held.memory_bytes();
    let expected = 4 * (DETAILED * DETAILED - 100 * 100) as usize;
    assert!(saved >= expected, "saved {saved}, expected {expected}");

    let export = |o: &RenderOptions| {
        let r = record_page_for_export(&view, &page, 4.0, o, false).expect("recorded");
        format!("{:?}", r.ops)
    };
    assert_eq!(export(&RenderOptions::default()), export(&capped));
}

fn render(limits: DecodeLimits) -> pdfcer_render::Diagnostics {
    let doc = Document::from_bytes(page()).expect("fixture parses");
    let view = doc.view();
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let options = RenderOptions::default().with_decode_limits(limits);
    render_page_with_view(&view, &page, 1.0, &options)
        .expect("a refusal is not a render error")
        .diagnostics
}

#[test]
fn an_image_over_the_budget_is_left_out_and_counted_with_its_figures() {
    let d = render(DecodeLimits::new(1));
    assert_eq!(d.images_over_limit, 1);
    assert_eq!(d.largest_over_limit.len(), 1);
    let refusal = d.largest_over_limit[0];
    assert_eq!(refusal.limit, SizeLimit::MemoryBudget);
    assert_eq!(refusal.allowed, 1);
    // Samples plus the 4-byte-per-pixel RGBA pixmap the renderer allocates.
    assert!(refusal.needed >= 5 * SIDE * SIDE, "{}", refusal.needed);

    let at = render(DecodeLimits::new(refusal.needed));
    assert_eq!(
        at.images_over_limit, 0,
        "exactly the needed figure is admitted"
    );
    assert!(at.largest_over_limit.is_empty());
}

#[test]
fn the_pixel_cap_reaches_the_render() {
    let pixels = SIDE * SIDE;
    let limits = DecodeLimits::default().with_max_pixels(Some(pixels - 1));
    let d = render(limits);
    assert_eq!(d.images_over_limit, 1);
    let refusal = d.largest_over_limit[0];
    assert_eq!(refusal.limit, SizeLimit::OperatorPixelCap);
    assert_eq!((refusal.needed, refusal.allowed), (pixels, pixels - 1));

    let d = render(DecodeLimits::default());
    assert_eq!(d.images_over_limit, 0, "the default draws it");
}

/// A recorded list counts the image's texels, and is held to a quarter of
/// the shell's budget (Pass 780.7): a budget that admits the decode can
/// still refuse to cache the page.
#[test]
fn a_display_list_counts_its_texels_against_a_share_of_the_budget() {
    let doc = Document::from_bytes(page()).expect("fixture parses");
    let view = doc.view();
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let list = record_page(&view, &page, 1.0, 0, &RenderOptions::default()).expect("recorded");
    assert!(
        list.memory_bytes() > (4 * SIDE * SIDE) as usize,
        "{}",
        list.memory_bytes()
    );

    let needed = render(DecodeLimits::new(1)).largest_over_limit[0].needed;
    let tight = RenderOptions::default().with_decode_limits(DecodeLimits::new(needed));
    assert_eq!(render(DecodeLimits::new(needed)).images_over_limit, 0);
    let e = record_page(&view, &page, 1.0, 0, &tight).err();
    assert!(
        matches!(
            e,
            Some(RenderError::PageNotRecordable {
                reason: PoisonReason::TooLarge
            })
        ),
        "{e:?}"
    );
}

/// An image over the budget is decoded smaller and drawn whole, with a note
/// naming both sizes, instead of being left out.
#[test]
fn an_image_over_the_budget_is_drawn_from_a_reduced_decode() {
    let doc = Document::from_bytes(page_of(DETAILED)).expect("fixture parses");
    let view = doc.view();
    let page = page_tree::pages(&doc).expect("page tree").remove(0);
    let draw = |limits: DecodeLimits| {
        let options = RenderOptions::default().with_decode_limits(limits);
        render_page_with_view(&view, &page, 1.0, &options).expect("renders")
    };
    let full = draw(DecodeLimits::default());
    // A quarter of the full decode's own figure: over at 400 x 400, inside
    // at the 100 x 100 the device needs.
    let refused = draw(DecodeLimits::new(1));
    let needed = refused.diagnostics.largest_over_limit[0].needed;
    let reduced = draw(DecodeLimits::new(needed / 4));

    let d = &reduced.diagnostics;
    assert_eq!(d.images_over_limit, 0, "{:?}", d.image_notes);
    let note = "400x400 image decoded at 100x100 to fit the memory budget";
    assert!(
        d.image_notes.iter().any(|n| n.contains(note)),
        "{:?}",
        d.image_notes
    );
    assert!(full.diagnostics.image_notes.is_empty());
    let worst = full
        .pixmap
        .data()
        .iter()
        .zip(reduced.pixmap.data())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(worst <= Some(2), "the same picture: {worst:?}");
}
