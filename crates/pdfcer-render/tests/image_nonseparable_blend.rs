//! An image is blended through a non-separable blend mode exactly as a path
//! fill of the same colour is (ISO 32000-1 §11.3.5.3).

use super::type1_names_beat_builtin_codes::{build, render, stream};

/// A red page, then a blue square over (20,20)–(80,80) painted by `paint`
/// under blend mode `mode`.
fn page(mode: &str, paint: &str) -> Vec<u8> {
    let content = format!("1 0 0 rg 0 0 100 100 re f /B gs {paint}\n");
    build(&[
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
        ),
        (
            3,
            format!(
                "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << \
                 /XObject << /Im 5 0 R >> /ExtGState << /B << /BM /{mode} >> >> >> >>"
            )
            .into_bytes(),
        ),
        (4, stream("", content.as_bytes())),
        (
            5,
            stream(
                "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB \
                 /BitsPerComponent 8",
                &[0, 0, 255],
            ),
        ),
    ])
}

const IMAGE: &str = "q 60 0 0 60 20 20 cm /Im Do Q";
const INLINE: &str = "q 60 0 0 60 20 20 cm BI /W 1 /H 1 /CS /RGB /BPC 8 /F /AHx ID 0000ff> EI Q";
const PATH: &str = "0 0 1 rg 20 20 60 60 re f";

fn centre(bytes: Vec<u8>) -> [i32; 3] {
    let r = render(bytes);
    let p = r.pixmap.pixel(50, 50).expect("in bounds").demultiply();
    [
        i32::from(p.red()),
        i32::from(p.green()),
        i32::from(p.blue()),
    ]
}

fn close(a: [i32; 3], b: [i32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 2)
}

#[test]
fn an_image_blends_as_a_fill_of_the_same_colour_does() {
    for mode in ["Hue", "Saturation", "Color", "Luminosity"] {
        let fill = centre(page(mode, PATH));
        assert!(
            !close(fill, [0, 0, 255]),
            "{mode}: the fill itself must not be plain blue, or this proves nothing"
        );
        assert!(
            close(centre(page(mode, IMAGE)), fill),
            "{mode}: image XObject"
        );
        assert!(
            close(centre(page(mode, INLINE)), fill),
            "{mode}: inline image"
        );
    }
}

#[test]
fn a_luminosity_image_keeps_the_backdrops_hue() {
    // Red at blue's luminosity (0.11): §11.3.5.3 SetLum then ClipColor.
    let [r, g, b] = centre(page("Luminosity", IMAGE));
    assert!((85..=100).contains(&r) && g <= 3 && b <= 3, "{r} {g} {b}");
}
