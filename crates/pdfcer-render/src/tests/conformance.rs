//! Structure, optional-content and colour conformance: indirect filter
//! entries, membership dictionaries written in place, an appearance on an
//! OFF layer, and default colour spaces. Each page fills red first; the
//! passing render is the colour named.

use super::{build_pdf, pixel, stream_object};
use crate::{RenderOptions, SubPixelFill, render_page, render_page_with};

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

/// A PostScript calculator function of `inputs` components that returns
/// blue, for a default colour space whose alternate is `DeviceRGB`.
fn to_blue(id: u32, inputs: usize) -> (u32, Vec<u8>) {
    let body = format!("{{ {}0 0 1 }}", "pop ".repeat(inputs));
    let dict = format!(
        "/FunctionType 4 /Domain [{}] /Range [0 1 0 1 0 1]",
        "0 1 ".repeat(inputs)
    );
    (id, stream_object(&dict, body.as_bytes()))
}

const DEFAULTS: &str = "/ColorSpace << /DefaultGray [/Separation /X /DeviceRGB 5 0 R] \
     /DefaultRGB [/DeviceN [/X /Y /Z] /DeviceRGB 6 0 R] \
     /DefaultCMYK [/DeviceN [/X /Y /Z /W] /DeviceRGB 7 0 R] >>";

fn strips(resources: &str, content: &[u8]) -> Vec<(u8, u8, u8)> {
    let objects = [
        catalog(""),
        pages(),
        page(resources, ""),
        (4, stream_object("", content)),
        to_blue(5, 1),
        to_blue(6, 3),
        to_blue(7, 4),
    ];
    let (doc, page) = build_pdf(&objects);
    let pm = render_page(&doc, &page, 1.0).unwrap().pixmap;
    [15, 50, 85].iter().map(|&y| pixel(&pm, 50, y)).collect()
}

#[test]
fn device_colour_operators_paint_in_the_default_colour_spaces() {
    let content = b"0 g 0 0 100 33 re f 0 0 0 rg 0 33 100 34 re f 0 0 0 1 k 0 67 100 33 re f";
    assert_eq!(strips(DEFAULTS, content), [BLUE; 3]);
}

#[test]
fn a_device_space_named_by_cs_is_remapped_too() {
    let content = b"/DeviceRGB cs 0 0 0 sc 0 0 100 100 re f";
    assert_eq!(strips(DEFAULTS, content), [BLUE; 3]);
}

#[test]
fn a_default_with_the_wrong_component_count_is_ignored() {
    let wrong = "/ColorSpace << /DefaultRGB [/Separation /X /DeviceRGB 5 0 R] >>";
    let content = b"1 0 0 rg 0 0 100 100 re f";
    assert_eq!(strips(wrong, content), [RED; 3]);
}

/// §8.6.5.6: a Separation whose alternate is a device space paints
/// through that space's default.
#[test]
fn a_separation_alternate_is_remapped_too() {
    let spot = "/T [/Separation /S /DeviceRGB << /FunctionType 2 /Domain [0 1] \
                /C0 [1 0 0] /C1 [1 0 0] /N 1 >>]";
    let resources = DEFAULTS.replace(" >>", &format!(" {spot} >>"));
    let content = b"/T cs 1 scn 0 0 100 100 re f";
    assert_eq!(strips(&resources, content), [BLUE; 3]);
}

/// §8.6.5.6: an image XObject, an inline image and an `/Indexed` base in a
/// device space are remapped through the default as painted colour is.
#[test]
fn images_in_a_device_space_use_the_default() {
    let cases: [(&str, &[u8]); 3] = [
        ("/XObject << /I 8 0 R >>", b"100 0 0 100 0 0 cm /I Do"),
        (
            "",
            b"100 0 0 100 0 0 cm BI /W 1 /H 1 /CS /RGB /BPC 8 ID \xff\x00\x00\nEI",
        ),
        ("/XObject << /J 9 0 R >>", b"100 0 0 100 0 0 cm /J Do"),
    ];
    let image = "/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8";
    let mut wrong = Vec::new();
    for (i, (xobjects, content)) in cases.iter().enumerate() {
        let resources = format!("{DEFAULTS} {xobjects}");
        let objects = [
            catalog(""),
            pages(),
            page(&resources, ""),
            (4, stream_object("", content)),
            to_blue(5, 1),
            to_blue(6, 3),
            to_blue(7, 4),
            (
                8,
                stream_object(&format!("{image} /ColorSpace /DeviceRGB"), b"\xff\x00\x00"),
            ),
            (
                9,
                stream_object(
                    &format!("{image} /ColorSpace [/Indexed /DeviceRGB 0 <ff0000>]"),
                    b"\x00",
                ),
            ),
        ];
        let (doc, page) = build_pdf(&objects);
        let pm = render_page(&doc, &page, 1.0).unwrap().pixmap;
        if pixel(&pm, 50, 50) != BLUE {
            wrong.push(i);
        }
    }
    assert!(wrong.is_empty(), "cases {wrong:?}");
}

/// A 250 x 2 image drawn 100 x 100: shrunk across, 50:1 tall. Its two rows
/// stay point-sampled (§8.9.5.3, no `/Interpolate`) even though the shrunk
/// axis is smoothed.
#[test]
fn a_wide_short_image_keeps_its_rows_hard_edged() {
    let mut texels = vec![0u8; 250];
    texels.extend([255u8; 250]);
    let image = stream_object(
        "/Type /XObject /Subtype /Image /Width 250 /Height 2 \
         /BitsPerComponent 8 /ColorSpace /DeviceGray",
        &texels,
    );
    let objects = [
        catalog(""),
        pages(),
        page("/XObject << /I 5 0 R >>", ""),
        (4, stream_object("", b"q 100 0 0 100 0 0 cm /I Do Q")),
        (5, image),
    ];
    let (doc, page) = build_pdf(&objects);
    let pm = render_page(&doc, &page, 1.0).unwrap().pixmap;
    assert_eq!(pixel(&pm, 50, 46), (0, 0, 0));
    assert_eq!(pixel(&pm, 50, 54), (255, 255, 255));
}

const WHITE: (u8, u8, u8) = (255, 255, 255);

/// A page that invokes form 5 after `setup`, with pattern 6 painting red
/// over the left half of each 100-pt cell.
fn form_under(setup: &[u8], form_dict: &str, form_body: &[u8]) -> tiny_skia::Pixmap {
    let mut content = setup.to_vec();
    content.extend_from_slice(b" /F Do");
    let form = format!("/Type /XObject /Subtype /Form /BBox [0 0 100 100] {form_dict}");
    let pattern = "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 50 100] \
                   /XStep 100 /YStep 100 /Resources << >>";
    let objects = [
        catalog(""),
        pages(),
        page("/XObject << /F 5 0 R >> /Pattern << /P 6 0 R >>", ""),
        (4, stream_object("", &content)),
        (5, stream_object(&form, form_body)),
        (6, stream_object(pattern, b"1 0 0 rg 0 0 50 100 re f")),
    ];
    let (doc, page) = build_pdf(&objects);
    render_page(&doc, &page, 1.0).unwrap().pixmap
}

/// §8.10.1: the form starts in the caller's colour space, so three `sc`
/// operands are an RGB colour and not a refused gray one.
#[test]
fn a_form_fills_in_the_colour_space_it_inherits() {
    let pm = form_under(
        b"/DeviceRGB cs",
        "/Resources << >>",
        b"1 0 0 sc 0 0 100 100 re f",
    );
    assert_eq!(pixel(&pm, 50, 50), RED);
}

/// §8.10.1: a form invoked under a pattern colour fills with that pattern,
/// found in the caller's resources although the form's own lack it.
#[test]
fn a_form_fills_with_the_pattern_it_inherits() {
    let pm = form_under(
        b"/Pattern cs /P scn",
        "/Resources << /ProcSet [/PDF] >>",
        b"0 0 100 100 re f",
    );
    assert_eq!(pixel(&pm, 25, 50), RED);
    assert_eq!(pixel(&pm, 75, 50), WHITE);
}

/// §8.7.3.1: an inherited pattern stays anchored to the page that named
/// it, not to the form's `/Matrix`.
#[test]
fn an_inherited_pattern_keeps_the_callers_anchor() {
    let pm = form_under(
        b"/Pattern cs /P scn",
        "/Matrix [1 0 0 1 25 0] /Resources << /ProcSet [/PDF] >>",
        b"0 0 100 100 re f",
    );
    assert_eq!(pixel(&pm, 10, 50), WHITE);
    assert_eq!(pixel(&pm, 35, 50), RED);
    assert_eq!(pixel(&pm, 60, 50), WHITE);
}

/// The form memo keys on the inherited colour space: a group form drawn
/// hundreds of times (through form 6, as the memo counts nested streams)
/// under gray, where its RGB `sc` is refused, is redrawn and not replayed
/// once the caller selects RGB.
#[test]
fn the_form_memo_keys_on_the_inherited_colour_space() {
    let mut content = b"/DeviceGray cs ".to_vec();
    for _ in 0..300 {
        content.extend_from_slice(b"q 100 0 0 100 0 0 cm /W Do Q\n");
    }
    content.extend_from_slice(b"/DeviceRGB cs q 100 0 0 100 0 0 cm /W Do Q");
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 1 1] /Resources << >> \
                /Group << /S /Transparency /I true >>";
    let wrapper = "/Type /XObject /Subtype /Form /BBox [0 0 1 1] \
                   /Resources << /XObject << /F 5 0 R >> >>";
    let objects = [
        catalog(""),
        pages(),
        page("/XObject << /W 6 0 R >>", ""),
        (4, stream_object("", &content)),
        (5, stream_object(form, b"1 0 0 sc 0 0 1 1 re f")),
        (6, stream_object(wrapper, b"/F Do")),
    ];
    assert_eq!(centre(&objects), RED);
}

/// A page whose group blends in DeviceCMYK, with a 30% black background
/// and then `paint` under `/BM /Multiply` over its left half.
fn multiply_on_cmyk(paint: &[u8]) -> tiny_skia::Pixmap {
    let mut content = b"0 0 0 .3 k 0 0 100 100 re f /M gs ".to_vec();
    content.extend_from_slice(paint);
    let pattern = "/PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] \
                   /XStep 10 /YStep 10 /Resources << >>";
    let shading = "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 100 0] \
                   /Function << /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [1 1 1] /N 1 >> >>";
    let resources = format!(
        "/ExtGState << /M << /BM /Multiply >> >> /Pattern << /P 5 0 R /S2 6 0 R >> \
         /Shading << /S {shading} >>"
    );
    let objects = [
        catalog(""),
        pages(),
        page(&resources, "/Group << /S /Transparency /CS /DeviceCMYK >>"),
        (4, stream_object("", &content)),
        (5, stream_object(pattern, b"0 0 0 0 k 0 0 10 10 re f")),
        (
            6,
            format!("<< /PatternType 2 /Shading {shading} >>").into_bytes(),
        ),
    ];
    let (doc, page) = build_pdf(&objects);
    render_page(&doc, &page, 1.0).unwrap().pixmap
}

/// §11.3.5: white multiplies to no change, on the routes that bridge an
/// sRGB paint into a subtractive group buffer too.
#[test]
fn white_under_multiply_leaves_a_cmyk_group_unchanged() {
    let changed: Vec<usize> = [
        &b"/Pattern cs /P scn 0 0 50 100 re f"[..],
        b"q 0 0 50 100 re W n /S sh Q",
        b"/Pattern cs /S2 scn 0 0 50 100 re f",
    ]
    .iter()
    .enumerate()
    .filter(|(_, paint)| {
        let pm = multiply_on_cmyk(paint);
        pixel(&pm, 25, 50) != pixel(&pm, 75, 50)
    })
    .map(|(i, _)| i)
    .collect();
    assert_eq!(changed, Vec::<usize>::new());
}

/// A type 4 mesh over the page whose colour runs from `left` at x = 0 to
/// `right` at x = 100, one byte per component, with `decode` as its colour
/// ranges; the centre pixel.
fn mesh_centre(
    space: &str,
    decode: &str,
    left: &[u8],
    right: &[u8],
    extra: (u32, Vec<u8>),
) -> (u8, u8, u8) {
    let mut data = Vec::new();
    for (x, y) in [(0, 0), (255, 0), (0, 255), (255, 0), (0, 255), (255, 255)] {
        data.extend_from_slice(&[0, x, y]);
        data.extend_from_slice(if x == 0 { left } else { right });
    }
    let dict = format!(
        "/ShadingType 4 /ColorSpace {space} /BitsPerCoordinate 8 /BitsPerComponent 8 \
         /BitsPerFlag 8 /Decode [0 100 0 100 {decode}]"
    );
    centre(&[
        catalog(""),
        pages(),
        page("/Shading << /S 5 0 R >>", ""),
        (4, stream_object("", b"1 0 0 rg 0 0 100 100 re f /S sh")),
        (5, stream_object(&dict, &data)),
        extra,
    ])
}

/// §8.7.4.4.1: a `Separation` mesh interpolates its tint, then converts. The
/// tint transform is green only between tints 0.2 and 0.8, so the centre
/// (tint 0.5) is green; blending the converted corners (red, blue) is not.
#[test]
fn a_separation_mesh_interpolates_its_tint() {
    let f = b"{ dup .2 lt { pop 1 0 0 } { .8 gt { 0 0 1 } { 0 1 0 } ifelse } ifelse }";
    let func = stream_object("/FunctionType 4 /Domain [0 1] /Range [0 1 0 1 0 1]", f);
    let (r, g, b) = mesh_centre(
        "[/Separation /T /DeviceRGB 6 0 R]",
        "0 1",
        &[0],
        &[255],
        (6, func),
    );
    assert!(r < 8 && g > 247 && b < 8, "{:?}", (r, g, b));
}

/// §8.7.4.4.1: a CIE-based mesh interpolates in its space. From a = +90 to
/// a = −90 at L = 72, b = 0, the centre is a = 0: neutral grey.
#[test]
fn a_lab_mesh_interpolates_in_lab() {
    let lab = "[/Lab << /WhitePoint [.9505 1 1.089] /Range [-100 100 -100 100] >>]";
    let unused = (6, b"null".to_vec());
    let (r, g, b) = mesh_centre(
        lab,
        "0 100 -90 90 0 0",
        &[184, 255, 0],
        &[184, 0, 0],
        unused,
    );
    let spread = r.max(g).max(b) - r.min(g).min(b);
    assert!(spread <= 3, "{:?}", (r, g, b));
}

/// §8.5.4, §8.10.1: a fill inside a form's `/BBox` is not clipped by it. A
/// half-point form filling its whole box covers a quarter of a pixel; its
/// anti-aliased box clip must not multiply that quarter by itself.
#[test]
fn a_fill_inside_a_sub_pixel_bbox_keeps_its_coverage() {
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 100 100]";
    let (doc, page) = build_pdf(&[
        catalog(""),
        pages(),
        page("/XObject << /F 5 0 R >>", ""),
        (
            4,
            stream_object(
                "",
                b"1 1 1 rg 0 0 100 100 re f q .005 0 0 .005 50 50 cm /F Do Q",
            ),
        ),
        (5, stream_object(form, b"0 0 0 rg 0 0 100 100 re f")),
    ]);
    // Coverage: under `Touched` the fill is a whole pixel, which hides the clip.
    let opts = RenderOptions::default().with_sub_pixel_fill(SubPixelFill::Coverage);
    let pm = render_page_with(&doc, &page, 1.0, &opts).unwrap().pixmap;
    let (r, _, _) = pixel(&pm, 50, 49);
    assert!(
        (180..=200).contains(&r),
        "a quarter of the pixel inked, got {r}"
    );
}

/// A stroke's ink reaches past its path's bounds, so a border stroked on a
/// form's `/BBox` edge keeps the box clip (§8.10.1).
#[test]
fn a_border_stroked_on_the_bbox_edge_stays_inside_it() {
    let form = "/Type /XObject /Subtype /Form /BBox [0 0 40 40]";
    let (doc, page) = build_pdf(&[
        catalog(""),
        pages(),
        page("/XObject << /F 5 0 R >>", ""),
        (
            4,
            stream_object("", b"1 1 1 rg 0 0 100 100 re f q 1 0 0 1 30 30 cm /F Do Q"),
        ),
        (5, stream_object(form, b"0 0 0 RG 10 w 0 0 40 40 re S")),
    ]);
    let pm = render_page(&doc, &page, 1.0).unwrap().pixmap;
    assert_eq!(pixel(&pm, 27, 50), (255, 255, 255), "outside the BBox");
    assert_eq!(pixel(&pm, 32, 50), (0, 0, 0), "inside the BBox");
}

/// §10.6.4: abutting sub-pixel squares tile solid instead of 1 − (1 − 1/n)ⁿ.
fn tiny_squares(mode: SubPixelFill) -> u8 {
    let mut c = b"1 1 1 rg 0 0 20 20 re f 0 0 0 rg\n".to_vec();
    for i in 0..10 {
        for j in 0..10 {
            c.extend(
                format!(
                    "{} {} .1 .1 re f\n",
                    5.0 + f64::from(i) * 0.1,
                    5.0 + f64::from(j) * 0.1
                )
                .as_bytes(),
            );
        }
    }
    let (doc, page) = build_pdf(&[
        catalog(""),
        pages(),
        page("", "/MediaBox [0 0 20 20]"),
        (4, stream_object("", &c)),
    ]);
    let opts = RenderOptions::default().with_sub_pixel_fill(mode);
    let pm = render_page_with(&doc, &page, 1.0, &opts).unwrap().pixmap;
    pixel(&pm, 5, 14).0
}

#[test]
fn sub_pixel_fills_paint_the_pixels_they_touch() {
    assert_eq!(tiny_squares(SubPixelFill::Touched), 0);
    let faded = tiny_squares(SubPixelFill::Coverage);
    assert!(
        faded > 60,
        "coverage compositing leaves the pixel grey, got {faded}"
    );
}
