//! Structure and optional-content conformance: indirect filter entries,
//! membership dictionaries written in place, and an appearance on an OFF
//! layer. Each page fills red first; the passing render is the colour named.

use super::{build_pdf, pixel, stream_object};
use crate::render_page;

const RED: (u8, u8, u8) = (255, 0, 0);
const BLUE: (u8, u8, u8) = (0, 0, 255);

fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}

/// The centre pixel of the page built from `objects` (object 3 the page).
fn centre(objects: &[(u32, Vec<u8>)]) -> (u8, u8, u8) {
    let (doc, page) = build_pdf(objects);
    let pm = render_page(&doc, &page, 1.0).unwrap().pixmap;
    pixel(&pm, 50, 50)
}

fn catalog(oc_properties: &str) -> (u32, Vec<u8>) {
    (
        1,
        format!("<< /Type /Catalog /Pages 2 0 R {oc_properties} >>").into_bytes(),
    )
}

fn pages() -> (u32, Vec<u8>) {
    (
        2,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".to_vec(),
    )
}

fn page(resources: &str, extra: &str) -> (u32, Vec<u8>) {
    (
        3,
        format!(
            "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << {resources} >> {extra} >>"
        )
        .into_bytes(),
    )
}

const RED_FILL: &[u8] = b"1 0 0 rg 0 0 100 100 re f ";

#[test]
fn an_image_with_an_indirect_filter_is_decoded() {
    let blue = zlib(&[0, 0, 255].repeat(64));
    let objects = [
        catalog(""),
        pages(),
        page("/XObject << /I 5 0 R >>", ""),
        (
            4,
            stream_object("", &[RED_FILL, b"100 0 0 100 0 0 cm /I Do"].concat()),
        ),
        (
            5,
            stream_object(
                "/Type /XObject /Subtype /Image /Width 8 /Height 8 /BitsPerComponent 8 \
                 /ColorSpace 6 0 R /Filter 7 0 R /DecodeParms 8 0 R",
                &blue,
            ),
        ),
        (6, b"/DeviceRGB".to_vec()),
        (7, b"[/FlateDecode]".to_vec()),
        (8, b"null".to_vec()),
    ];
    assert_eq!(centre(&objects), BLUE);
}

#[test]
fn a_content_stream_with_an_indirect_filter_is_decoded() {
    let objects = [
        catalog(""),
        pages(),
        page("", ""),
        (
            4,
            stream_object("/Filter 5 0 R", &zlib(b"0 0 1 rg 0 0 100 100 re f")),
        ),
        (5, b"/FlateDecode".to_vec()),
    ];
    assert_eq!(centre(&objects), BLUE);
}

/// `/P /AllOff` over a group that is ON: the section is hidden.
const ALL_OFF: &str = "<< /Type /OCMD /OCGs 5 0 R /P /AllOff >>";
const OC_ON: &str = "/OCProperties << /OCGs [5 0 R] /D << /Order [5 0 R] >> >>";

#[test]
fn a_membership_dictionary_written_in_place_in_properties_is_evaluated() {
    let objects = [
        catalog(OC_ON),
        pages(),
        page(&format!("/Properties << /M {ALL_OFF} >>"), ""),
        (
            4,
            stream_object(
                "",
                &[RED_FILL, b"/OC /M BDC 0 0 1 rg 0 0 100 100 re f EMC"].concat(),
            ),
        ),
        (5, b"<< /Type /OCG /Name (On) >>".to_vec()),
    ];
    assert_eq!(centre(&objects), RED);
}

#[test]
fn a_form_whose_oc_is_a_membership_dictionary_written_in_place_is_hidden() {
    let objects = [
        catalog(OC_ON),
        pages(),
        page("/XObject << /F 6 0 R >>", ""),
        (4, stream_object("", &[RED_FILL, b"/F Do"].concat())),
        (5, b"<< /Type /OCG /Name (On) >>".to_vec()),
        (
            6,
            stream_object(
                &format!("/Type /XObject /Subtype /Form /BBox [0 0 100 100] /OC {ALL_OFF}"),
                b"0 0 1 rg 0 0 100 100 re f",
            ),
        ),
    ];
    assert_eq!(centre(&objects), RED);
}

#[test]
fn an_appearance_stream_on_an_off_layer_is_not_painted() {
    let objects = [
        catalog("/OCProperties << /OCGs [7 0 R] /D << /Order [7 0 R] /OFF [7 0 R] >> >>"),
        pages(),
        page("", "/Annots [5 0 R]"),
        (4, stream_object("", RED_FILL)),
        (
            5,
            b"<< /Type /Annot /Subtype /Stamp /F 4 /Rect [0 0 100 100] /AP << /N 6 0 R >> >>"
                .to_vec(),
        ),
        (
            6,
            stream_object(
                "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /OC 7 0 R",
                b"0 0 1 rg 0 0 100 100 re f",
            ),
        ),
        (7, b"<< /Type /OCG /Name (Off) >>".to_vec()),
    ];
    assert_eq!(centre(&objects), RED);
}
