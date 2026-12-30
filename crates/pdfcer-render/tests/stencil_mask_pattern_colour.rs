//! A stencil mask paints its marked samples with the current nonstroking
//! colour (ISO 32000-1 §8.9.6.2), and that colour may be a pattern.

use super::type1_names_beat_builtin_codes::{build, render, stream};

/// A 2 × 1 stencil over the square (20,20)–(80,80): its left sample is
/// marked, its right one is not. The fill colour is `colour`.
fn page(colour: &str) -> Vec<u8> {
    let content = format!("{colour} q 60 0 0 60 20 20 cm /Im Do Q\n");
    build(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
        ),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << \
              /XObject << /Im 5 0 R >> /Pattern << /Red 6 0 R >> >> >>"
                .to_vec(),
        ),
        (4, stream("", content.as_bytes())),
        (
            5,
            stream(
                "/Type /XObject /Subtype /Image /ImageMask true /Width 2 /Height 1 \
                 /BitsPerComponent 1",
                &[0b0100_0000],
            ),
        ),
        (
            6,
            b"<< /Type /Pattern /PatternType 2 /Shading << /ShadingType 2 \
              /ColorSpace /DeviceRGB /Coords [0 0 100 0] /Extend [true true] \
              /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [1 0 0] /N 1 >> >> >>"
                .to_vec(),
        ),
    ])
}

fn rgb(bytes: Vec<u8>, x: u32, y: u32) -> (u8, u8, u8) {
    let r = render(bytes);
    let p = r.pixmap.pixel(x, y).expect("in bounds").demultiply();
    (p.red(), p.green(), p.blue())
}

#[test]
fn a_stencil_under_a_shading_pattern_is_painted_with_the_pattern() {
    let bytes = page("/Pattern cs /Red scn");
    assert_eq!(rgb(bytes.clone(), 35, 50), (255, 0, 0), "marked half");
    assert_eq!(rgb(bytes.clone(), 65, 50), (255, 255, 255), "unmarked half");
    assert_eq!(rgb(bytes, 10, 50), (255, 255, 255), "outside the image");
}

#[test]
fn a_stencil_under_a_plain_colour_is_unchanged() {
    let bytes = page("0 0 1 rg");
    assert_eq!(rgb(bytes.clone(), 35, 50), (0, 0, 255));
    assert_eq!(rgb(bytes, 65, 50), (255, 255, 255));
}
