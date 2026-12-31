//! A stroked glyph outline thinner than one device pixel draws at its true
//! width under `TextStrokeWidth::TrueWidth`, and at the one-pixel floor under
//! `OnePixelFloor`. Path strokes and `0 w` are the same under both.
//!
//! The glyph is `boxLow1` of the synthetic symbolic TrueType in
//! `fixtures/synthetic/text/symbolic-truetype-private-cmap.pdf`: a rectangle
//! `0.5 × 0.35` em. Stroked (mode 1) at width `w` with miter joins it inks
//! exactly the ring `2w(W + H)` px², so the analytic ink is known.
//! The page is an incremental update of that fixture, replacing the page and
//! its content and adding the objects a route needs.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Page};
use pdfcer_render::{
    EdgeAntialiasing, GlyphRaster, RenderOptions, RenderedPage, TextStrokeWidth, render_page_with,
};

/// Font size in px (scale 1, 1 pt = 1 px).
const S: f32 = 14.5;
/// Row origins in user space. The fractions step by 1/32 px across one
/// 1/4 px cell of the rasteriser's grid, so the edges sample it evenly.
const ORIGINS: [(f32, f32); 8] = [
    (30.0156, 15.0156),
    (30.2969, 26.5469),
    (30.5781, 38.0781),
    (30.8594, 49.6094),
    (30.1406, 61.1406),
    (30.4219, 72.6719),
    (30.7031, 84.2031),
    (30.9844, 95.7344),
];
/// Each row shows codes 1 and 2, both `boxLow` rectangles.
const PER_ROW: usize = 2;

fn fixture_bytes() -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/text/symbolic-truetype-private-cmap.pdf");
    std::fs::read(p).expect("fixture")
}

/// The fixture plus an update section holding `objects`.
fn update(objects: &[(u32, String)]) -> Vec<u8> {
    let mut buf = fixture_bytes();
    let prev = {
        let s = String::from_utf8_lossy(&buf);
        let at = s.rfind("startxref").expect("startxref");
        s[at + 9..].split_whitespace().next().unwrap().to_owned()
    };
    buf.push(b'\n');
    let mut offsets = Vec::new();
    for (num, body) in objects {
        offsets.push((*num, buf.len()));
        buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    }
    let xref_at = buf.len();
    let size = offsets.iter().map(|(n, _)| *n).max().unwrap().max(8) + 1;
    buf.extend_from_slice(b"xref\n");
    for (num, off) in &offsets {
        buf.extend_from_slice(format!("{num} 1\n{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!(
            "trailer\n<< /Size {size} /Root 1 0 R /Prev {prev} >>\nstartxref\n{xref_at}\n%%EOF\n"
        )
        .as_bytes(),
    );
    buf
}

fn stream(dict: &str, body: &str) -> String {
    format!(
        "<< {dict} /Length {} >>\nstream\n{body}\nendstream",
        body.len()
    )
}

const RESOURCES: &str = "<< /Font << /F1 5 0 R /F3 13 0 R >> /XObject << /X1 9 0 R >> \
     /ExtGState << /GS0 10 0 R >> /Pattern << /P1 11 0 R >> >>";

/// One page whose content is `content`, with `page_extra` in the page
/// dictionary and `extra` objects (numbered 9 upward).
fn page(content: &str, page_extra: &str, extra: &[(u32, String)]) -> (Document, Page) {
    let type3 = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1000 1000] \
         /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs << /a 14 0 R >> \
         /Encoding << /Type /Encoding /Differences [97 /a] >> \
         /FirstChar 97 /LastChar 97 /Widths [1000] >>";
    let mut objects = vec![
        (
            3,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 120 120] \
                 /Resources {RESOURCES} /Contents 4 0 R {page_extra} >>"
            ),
        ),
        (4, stream("", content)),
        (13, type3.to_owned()),
        // 6 glyph units at size 50 is a 0.3 px path stroke.
        (14, stream("", "1000 0 d0 6 w 100 100 m 900 600 l S")),
    ];
    objects.extend_from_slice(extra);
    let doc = Document::from_bytes(update(&objects)).expect("parses");
    let p = page_tree::pages(&doc).expect("pages").remove(0);
    (doc, p)
}

fn opts(mode: TextStrokeWidth) -> RenderOptions {
    RenderOptions::default().with_text_stroke_width(mode)
}

fn render(doc: &Document, p: &Page, o: &RenderOptions) -> RenderedPage {
    render_page_with(doc, p, 1.0, o).expect("renders")
}

/// Ink in px²: darkness summed over the page, black on white.
fn ink(r: &RenderedPage) -> f32 {
    let pm = &r.pixmap;
    let mut sum = 0u64;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            sum += u64::from(255 - pm.pixel(x, y).unwrap().demultiply().red());
        }
    }
    sum as f32 / 255.0
}

/// How the four benchmark variants place the same glyphs.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// `/F1 14.5 Tf`.
    Plain,
    /// `/F1 1 Tf` with the size in `Tm`.
    SizeInTm,
    /// A `0.05` `cm` in front; every user-space number is ×20.
    TinyCm,
    /// Rotated 25° about the page centre.
    Rotated,
}

/// Mode-2 (or `tr`) text at line width `w` px, as `variant` places it.
fn text(variant: Variant, w: f32, tr: u8) -> String {
    let (pre, k) = match variant {
        Variant::TinyCm => ("0.05 0 0 0.05 0 0 cm".to_owned(), 20.0),
        Variant::Rotated => {
            let (s, c) = 25f32.to_radians().sin_cos();
            let (tx, ty) = (60.0 - (c * 60.0 - s * 60.0), 60.0 - (s * 60.0 + c * 60.0));
            (format!("{c} {s} {} {c} {tx} {ty} cm", -s), 1.0)
        }
        _ => (String::new(), 1.0),
    };
    let (tf, tm) = match variant {
        Variant::SizeInTm => (1.0, S),
        _ => (S * k, 1.0),
    };
    let mut rows = String::new();
    for (x, y) in ORIGINS {
        rows.push_str(&format!(
            "{tm} 0 0 {tm} {} {} Tm (\\001\\002) Tj ",
            x * k,
            y * k
        ));
    }
    format!("q {pre} {} w BT /F1 {tf} Tf {tr} Tr {rows}ET Q", w * k)
}

fn glyphs() -> f32 {
    (ORIGINS.len() * PER_ROW) as f32
}

/// Mode 1 (stroke only): the miter-joined ring `2w(W + H)` per glyph.
fn ring(w: f32) -> f32 {
    glyphs() * 2.0 * w * (0.5 * S + 0.35 * S)
}

/// Mode 2's geometric union, `(W + w)(H + w)` per glyph. Fill and stroke
/// composite separately, so a pixel both partly cover is counted as if the
/// two were independent: measured ink lies between the union and the union
/// plus the ring's inner half.
fn union(w: f32) -> f32 {
    glyphs() * (0.5 * S + w) * (0.35 * S + w)
}

/// The stated tolerance for a 0.3 px ring: 10 % of its area. The rasteriser
/// resolves an edge to 1/4 px and the placements sample that grid evenly.
fn tolerance() -> f32 {
    0.10 * ring(0.3)
}

#[test]
fn ink_rises_with_width_in_mode_2() {
    let mut last = {
        let (d, p) = page(&text(Variant::Plain, 0.3, 0), "", &[]);
        ink(&render(&d, &p, &opts(TextStrokeWidth::TrueWidth)))
    };
    for w in [0.05, 0.3, 0.6, 1.0, 2.0] {
        let (d, p) = page(&text(Variant::Plain, w, 2), "", &[]);
        let now = ink(&render(&d, &p, &opts(TextStrokeWidth::TrueWidth)));
        assert!(now > last + 0.1, "w={w}: {now} not above {last}");
        last = now;
    }
}

#[test]
fn a_thin_outline_inks_its_analytic_area_in_every_variant() {
    let t = opts(TextStrokeWidth::TrueWidth);
    for v in [
        Variant::Plain,
        Variant::SizeInTm,
        Variant::TinyCm,
        Variant::Rotated,
    ] {
        let (d, p) = page(&text(v, 0.3, 1), "", &[]);
        let got = ink(&render(&d, &p, &t));
        assert!(
            (got - ring(0.3)).abs() <= tolerance(),
            "{v:?}: {got} vs {}",
            ring(0.3)
        );
        let (d2, p2) = page(&text(v, 0.3, 2), "", &[]);
        let both = ink(&render(&d2, &p2, &t));
        let (lo, hi) = (union(0.3), union(0.3) + ring(0.3) / 2.0);
        assert!(
            both > lo - tolerance() && both < hi + tolerance(),
            "{v:?}: {both}"
        );
        let (d1, p1) = page(&text(v, 1.0, 2), "", &[]);
        assert!(both < ink(&render(&d1, &p1, &t)), "{v:?}");
    }
}

/// The floor raises every sub-pixel outline to one pixel, so 0.05, 0.3 and 1
/// render the same bytes, and the same bytes as `TrueWidth` at width 1.
#[test]
fn the_floor_option_draws_every_thin_outline_at_one_pixel() {
    let floor = opts(TextStrokeWidth::OnePixelFloor);
    let (d1, p1) = page(&text(Variant::Plain, 1.0, 2), "", &[]);
    let one = render(&d1, &p1, &opts(TextStrokeWidth::TrueWidth));
    for w in [0.05, 0.3, 1.0] {
        let (d, p) = page(&text(Variant::Plain, w, 2), "", &[]);
        assert!(
            render(&d, &p, &floor).pixmap.data() == one.pixmap.data(),
            "w={w}"
        );
    }
}

#[test]
fn width_zero_is_one_pixel_under_both() {
    let (d, p) = page(&text(Variant::Plain, 0.0, 2), "", &[]);
    let t = render(&d, &p, &opts(TextStrokeWidth::TrueWidth));
    let f = render(&d, &p, &opts(TextStrokeWidth::OnePixelFloor));
    assert!(t.pixmap.data() == f.pixmap.data());
    let (d0, p0) = page(&text(Variant::Plain, 0.0, 0), "", &[]);
    let fill = ink(&render(&d0, &p0, &opts(TextStrokeWidth::TrueWidth)));
    assert!(
        ink(&t) > fill + 5.0,
        "a hairline still inks: {} vs {fill}",
        ink(&t)
    );
}

/// A 0.3 px path stroke, on the page and inside a Type 3 glyph procedure,
/// keeps the floor under both options.
#[test]
fn path_strokes_keep_the_floor_under_both() {
    for content in [
        "0.3 w 10 10 m 90 37 l S",
        "BT /F3 50 Tf 10 20 Td (a) Tj ET",
        "0.3 w BT /F3 50 Tf 2 Tr 10 20 Td (a) Tj ET",
    ] {
        let (d, p) = page(content, "", &[]);
        let t = render(&d, &p, &opts(TextStrokeWidth::TrueWidth));
        let f = render(&d, &p, &opts(TextStrokeWidth::OnePixelFloor));
        assert!(t.pixmap.data() == f.pixmap.data(), "{content}");
        assert!(ink(&t) > 30.0, "{content} inks {}", ink(&t));
    }
}

fn form(body: &str, extra_dict: &str) -> String {
    stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 120 120] /Resources {RESOURCES} {extra_dict}"
        ),
        body,
    )
}

/// A route's name, page content, extra page-dictionary entries and update objects.
type Route = (&'static str, String, String, Vec<(u32, String)>);

/// Every paint route draws the thin outline at its true width: a form, an
/// isolated group under a non-separable blend, a tiling pattern, an
/// annotation appearance, a CMYK page group and an overprinting state.
#[test]
fn every_route_draws_the_true_width() {
    let t = text(Variant::Plain, 0.3, 1);
    let pattern = stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 \
         /BBox [0 0 120 120] /XStep 120 /YStep 120 /Resources << /Font << /F1 5 0 R >> >>",
        &t,
    );
    let routes: Vec<Route> = vec![
        ("direct", t.clone(), String::new(), vec![]),
        (
            "form",
            "/X1 Do".into(),
            String::new(),
            vec![(9, form(&t, ""))],
        ),
        (
            "luminosity group",
            "/GS0 gs /X1 Do".into(),
            String::new(),
            vec![
                (9, form(&t, "/Group << /S /Transparency /I true >>")),
                (10, "<< /BM /Luminosity >>".into()),
            ],
        ),
        (
            "pattern",
            "/Pattern cs /P1 scn 0 0 120 120 re f".into(),
            String::new(),
            vec![(11, pattern)],
        ),
        (
            "annotation",
            String::new(),
            "/Annots [15 0 R]".into(),
            vec![
                (9, form(&t, "")),
                (
                    15,
                    "<< /Type /Annot /Subtype /Square /Rect [0 0 120 120] /AP << /N 9 0 R >> >>"
                        .into(),
                ),
            ],
        ),
        (
            "cmyk group",
            t.clone(),
            "/Group << /S /Transparency /CS /DeviceCMYK >>".into(),
            vec![],
        ),
        (
            "overprint",
            format!("/GS0 gs 0 0 0 1 k 0 0 0 1 K {t}"),
            "/Group << /S /Transparency /CS /DeviceCMYK >>".into(),
            vec![(10, "<< /OP true /op true /OPM 1 >>".into())],
        ),
    ];
    let fill_only = text(Variant::Plain, 0.3, 0);
    for (name, content, page_extra, extra) in &routes {
        // A CMYK canvas shows black as a dark grey; scale by the same route's
        // fill-only ink so every route is measured in px².
        let fill = {
            let c = content.replace(&t, &fill_only);
            let e: Vec<_> = extra
                .iter()
                .map(|(n, b)| (*n, b.replace(&t, &fill_only)))
                .collect();
            let (d, p) = page(&c, page_extra, &e);
            ink(&render(&d, &p, &opts(TextStrokeWidth::TrueWidth)))
        };
        let k = union(0.0) / fill;
        let (d, p) = page(content, page_extra, extra);
        let got = k * ink(&render(&d, &p, &opts(TextStrokeWidth::TrueWidth)));
        let floor = k * ink(&render(&d, &p, &opts(TextStrokeWidth::OnePixelFloor)));
        if *name == "overprint" {
            // This route draws every partly covered pixel lighter, fills
            // included, so only the ordering is asserted.
            assert!(
                got > 0.0 && got * 2.0 < floor,
                "{name}: {got} vs floor {floor}"
            );
            continue;
        }
        assert!(
            (got - ring(0.3)).abs() <= tolerance(),
            "{name}: {got} vs {}",
            ring(0.3)
        );
        assert!(floor > 2.0 * ring(0.3), "{name}: floor {floor}");
    }
}

#[test]
fn glyph_raster_modes_and_a_replayed_list_agree() {
    let (d, p) = page(&text(Variant::Plain, 0.3, 2), "", &[]);
    let fast = render(&d, &p, &opts(TextStrokeWidth::TrueWidth));
    let exact_o = opts(TextStrokeWidth::TrueWidth).with_glyph_raster(GlyphRaster::Exact);
    assert!(render(&d, &p, &exact_o).pixmap.data() == fast.pixmap.data());
    let whole = page_tree::Rect::from_corners(0.0, 0.0, 120.0, 120.0);
    for mode in [TextStrokeWidth::TrueWidth, TextStrokeWidth::OnePixelFloor] {
        let list = pdfcer_render::record_page(&d.view(), &p, 1.0, 0, &opts(mode)).expect("records");
        let replayed = list.replay_region(list.key(), whole).expect("replays");
        assert!(
            replayed.pixmap.data() == render(&d, &p, &opts(mode)).pixmap.data(),
            "{mode:?}"
        );
    }
}

/// Bilevel rasters keep one of their own pixels: `Off` is the floor itself,
/// `Supersampled` floors at one fine pixel and still sits between.
#[test]
fn bilevel_edges_keep_their_own_pixel() {
    let (d, p) = page(&text(Variant::Plain, 0.3, 1), "", &[]);
    let off = |m| opts(m).with_edge_antialiasing(EdgeAntialiasing::Off);
    assert!(
        render(&d, &p, &off(TextStrokeWidth::TrueWidth))
            .pixmap
            .data()
            == render(&d, &p, &off(TextStrokeWidth::OnePixelFloor))
                .pixmap
                .data()
    );
    let ss = |m| opts(m).with_edge_antialiasing(EdgeAntialiasing::Supersampled);
    let t = ink(&render(&d, &p, &ss(TextStrokeWidth::TrueWidth)));
    let f = ink(&render(&d, &p, &ss(TextStrokeWidth::OnePixelFloor)));
    assert!(
        (t - ring(0.3)).abs() <= 2.0 * tolerance(),
        "{t} vs {}",
        ring(0.3)
    );
    assert!(f > 2.0 * t, "{f} vs {t}");
}
