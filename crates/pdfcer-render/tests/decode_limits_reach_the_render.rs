//! `RenderOptions::decode_limits` (decision 227, Pass 780.3): an image over
//! the budget is left out and counted, with its figures, and the renderer
//! adds the RGBA pixmap it allocates after the decode to the budget check.

use pdfcer_core::document::Document;
use pdfcer_core::image_codec::SizeLimit;
use pdfcer_core::image_codec::peak::DecodeLimits;
use pdfcer_core::page_tree;
use pdfcer_render::display_list::{PoisonReason, record_page};
use pdfcer_render::{RenderError, RenderOptions, render_page_with_view};

const SIDE: u64 = 64;

/// One page drawing one `SIDE` x `SIDE` DeviceGray image.
fn page() -> Vec<u8> {
    let samples = vec![128u8; (SIDE * SIDE) as usize];
    let content = b"100 0 0 100 0 0 cm /Im0 Do";
    let mut image = format!(
        "<< /Type /XObject /Subtype /Image /Width {SIDE} /Height {SIDE} \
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
