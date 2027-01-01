//! `emf_import` driven through `pdfcer-import` alone, without the core façade.

use pdfcer_import::emf_import::import;

fn le(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn record(out: &mut Vec<u8>, kind: u32, fields: &[u8]) {
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&u32::try_from(8 + fields.len()).unwrap().to_le_bytes());
    out.extend_from_slice(fields);
}

/// `body` between a header (frame 100 x 50 mm; reference device 1000 x 1000
/// px over 100 x 100 mm, so one MM_TEXT unit is 0.1 mm) and EMR_EOF.
fn emf(body: &[u8]) -> Vec<u8> {
    let mut h = le(&[0, 0, 999, 499, 0, 0, 9_999, 4_999]);
    h.extend_from_slice(b" EMF");
    h.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    let total = 108 + body.len() + 20;
    h.extend_from_slice(&u32::try_from(total).unwrap().to_le_bytes());
    h.extend_from_slice(&5u32.to_le_bytes());
    h.extend_from_slice(&[8, 0, 0, 0]);
    h.extend_from_slice(&[0; 12]);
    for v in [1000u32, 1000, 100, 100, 0, 0, 0, 100_000, 100_000] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    let mut out = Vec::new();
    record(&mut out, 1, &h);
    out.extend_from_slice(body);
    record(&mut out, 0x0E, &le(&[0, 16, 20]));
    out
}

/// A red brush selected, then one rectangle.
fn filled_rectangle() -> Vec<u8> {
    let mut body = Vec::new();
    record(&mut body, 0x27, &le(&[1, 0, 0x0000_00FF, 0])); // CREATEBRUSHINDIRECT
    record(&mut body, 0x25, &le(&[1])); // SELECTOBJECT
    record(&mut body, 0x2B, &le(&[100, 100, 500, 300])); // RECTANGLE
    emf(&body)
}

#[test]
fn a_rectangle_imports_at_its_frame_size() {
    let emf = import(&filled_rectangle()).unwrap();
    let (w, h) = emf.natural_size_pt();
    assert!(
        (w - 283.46).abs() < 1.0 && (h - 141.73).abs() < 1.0,
        "{w} x {h}"
    );
    assert!(!emf.content().is_empty());
    assert!(emf.images().is_empty() && emf.fonts().is_empty());
}

#[test]
fn every_truncation_is_refused_not_panicked() {
    let bytes = filled_rectangle();
    for n in 0..bytes.len() {
        let _ = import(&bytes[..n]);
    }
    assert!(import(&bytes[..40]).is_err());
}

/// EMR_EXTCREATEFONTINDIRECTW as object 3, selected: `face`, lfHeight
/// -`em`, lfWidth `width`, lfEscapement `escapement`.
fn font(body: &mut Vec<u8>, face: &str, em: i32, width: i32, escapement: i32) {
    let mut d = le(&[3, -em, width, escapement, 0, 400]);
    d.extend_from_slice(&[0, 0, 0, 1, 4, 0, 0, 0]);
    let mut name = [0u8; 64];
    for (slot, u) in name
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(face.encode_utf16())
    {
        slot.copy_from_slice(&u.to_le_bytes());
    }
    d.extend_from_slice(&name);
    record(body, 0x52, &d);
    record(body, 0x25, &le(&[3]));
}

/// EMR_EXTTEXTOUTW at (x, y): `options` with a clip rectangle of the first
/// 400 x 400 units, and a Dx of `dx` per character when given.
fn text(body: &mut Vec<u8>, (x, y): (i32, i32), s: &str, options: i32, dx: Option<i32>) {
    let units: Vec<u16> = s.encode_utf16().collect();
    let n = i32::try_from(units.len()).unwrap();
    let string_bytes = (2 * units.len()).div_ceil(4) * 4;
    let off_dx = dx.map_or(0, |_| 76 + i32::try_from(string_bytes).unwrap());
    let mut d = le(&[0, 0, -1, -1, 1, 0, 0, x, y, n, 76, options]);
    d.extend_from_slice(&le(&[0, 0, 400, 400, off_dx]));
    for u in &units {
        d.extend_from_slice(&u.to_le_bytes());
    }
    d.resize(68 + string_bytes, 0);
    if let Some(dx) = dx {
        d.extend_from_slice(&le(&vec![dx; units.len()]));
    }
    record(body, 0x54, &d);
}

/// EMR_STRETCHDIBITS of a 2 x 2 24-bpp DIB to a 200 x 100 box at the origin.
fn bitmap(body: &mut Vec<u8>) {
    let mut d = le(&[0, 0, -1, -1, 0, 0, 0, 0, 2, 2]);
    d.extend_from_slice(&le(&[80, 40, 120, 16, 0, 0x00CC_0020, 200, 100]));
    d.extend_from_slice(&le(&[40, 2, 2, 0x0018_0001, 0, 0, 0, 0, 0, 0]));
    d.extend_from_slice(&[0x80; 16]);
    record(body, 0x51, &d);
}

/// EMR_SETWORLDTRANSFORM to a uniform scale of `k`.
fn world_scale(body: &mut Vec<u8>, k: f32) {
    let d: Vec<u8> = [k, 0.0, 0.0, k, 0.0, 0.0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    record(body, 0x23, &d);
}

fn content(body: &[u8]) -> String {
    String::from_utf8(import(&emf(body)).unwrap().content().to_vec()).unwrap()
}

/// The operands of every line ending in `op`.
fn operands(content: &str, op: &str) -> Vec<Vec<String>> {
    content
        .lines()
        .filter_map(|l| l.strip_suffix(op))
        .map(|l| l.split_whitespace().map(str::to_owned).collect())
        .collect()
}

fn number(s: &str) -> f64 {
    s.parse().unwrap()
}

/// Arial at 2000 units: the stand-in's average width is 882.
fn arial_text(width: i32, align: i32, dx: Option<i32>) -> String {
    let mut body = Vec::new();
    font(&mut body, "Arial", 2000, width, 0);
    record(&mut body, 0x16, &le(&[align])); // SETTEXTALIGN
    text(&mut body, (300, 200), "Hi", 0, dx);
    content(&body)
}

#[test]
fn a_font_width_of_the_average_draws_as_no_width_does() {
    for dx in [None, Some(600)] {
        assert_eq!(arial_text(882, 0x18, dx), arial_text(0, 0x18, dx));
        assert_eq!(arial_text(-882, 0x18, dx), arial_text(0, 0x18, dx));
    }
}

#[test]
fn half_the_average_font_width_halves_the_horizontal_scale_only() {
    for dx in [None, Some(600)] {
        let full = &operands(&arial_text(0, 0x18, dx), " Tm")[0];
        let half = &operands(&arial_text(441, 0x18, dx), " Tm")[0];
        let (a, b) = (number(&full[0]), number(&half[0]));
        assert!((b - a / 2.0).abs() < 1e-3, "{a} then {b}");
        assert_eq!(full[3], half[3], "the height is the font's");
    }
    // Dx still places each glyph: H is 722 wide, and 600 units are 300 or
    // 600 thousandths of the horizontal em.
    assert!(arial_text(0, 0x18, Some(600)).contains("(H) 422 "));
    assert!(arial_text(441, 0x18, Some(600)).contains("(H) 122 "));
    // Without Dx the run is half as long: right-aligned, it starts half as
    // far left of the reference point.
    let start = |width| number(&operands(&arial_text(width, 0x1A, None), " Tm")[0][4]);
    let reference = 300.0 * 72.0 / 254.0;
    let (long, short) = (reference - start(0), reference - start(441));
    assert!(
        long > 100.0 && (short - long / 2.0).abs() < 1e-3,
        "{long} {short}"
    );
}

#[test]
fn a_font_width_is_disclosed_as_an_approximation() {
    let notes = |width| {
        let mut body = Vec::new();
        font(&mut body, "Arial", 2000, width, 0);
        text(&mut body, (300, 200), "Hi", 0, Some(600));
        let emf = import(&emf(&body)).unwrap();
        emf.notes()
            .approximated
            .keys()
            .any(|k| k.contains("font width"))
    };
    assert!(notes(441) && !notes(0));
}

/// Walk `content` as lines: every `BT` must find the text state set in its
/// own `q` level or an enclosing one, and the state is only ever set at the
/// import's outermost level. Returns how often it was set.
fn text_state_sets(content: &str) -> usize {
    let mut levels = vec![false];
    let mut sets = 0;
    for line in content.lines() {
        match line {
            "q" => levels.push(*levels.last().unwrap()),
            "Q" => {
                levels.pop();
            }
            "0 Tc 0 Tw 100 Tz 0 Tr 0 Ts" => {
                assert_eq!(levels.len(), 2, "set in a nested q: {content}");
                *levels.last_mut().unwrap() = true;
                sets += 1;
            }
            "BT" => assert!(levels.last().unwrap(), "inherited text state: {content}"),
            _ => {}
        }
    }
    assert_eq!(levels.len(), 1, "unbalanced: {content}");
    sets
}

#[test]
fn text_sets_its_own_text_state_before_the_first_run() {
    let mut body = Vec::new();
    font(&mut body, "Arial", 50, 0, 0);
    text(&mut body, (100, 200), "one", 0, None);
    text(&mut body, (100, 300), "two", 0, None);
    assert_eq!(text_state_sets(&content(&body)), 1);
    let mut shape = Vec::new();
    record(&mut shape, 0x2B, &le(&[100, 100, 500, 300]));
    assert_eq!(text_state_sets(&content(&shape)), 0, "no text, no state");
}

#[test]
fn clipped_text_sets_the_text_state_outside_its_clip() {
    let mut body = Vec::new();
    font(&mut body, "Arial", 50, 0, 0);
    text(&mut body, (100, 200), "one", 4, None); // ETO_CLIPPED
    text(&mut body, (100, 300), "two", 0, None);
    let c = content(&body);
    assert!(c.contains("Ts\nq\n"), "{c}");
    assert_eq!(text_state_sets(&c), 1);
}

#[test]
fn a_widened_clip_sets_the_text_state_again() {
    let mut body = Vec::new();
    font(&mut body, "Arial", 50, 0, 0);
    text(&mut body, (100, 200), "one", 0, None);
    record(&mut body, 0x21, &[]); // SAVEDC
    record(&mut body, 0x1E, &le(&[0, 0, 50, 50])); // INTERSECTCLIPRECT
    record(&mut body, 0x22, &le(&[-1])); // RESTOREDC
    text(&mut body, (100, 300), "two", 0, None);
    assert_eq!(text_state_sets(&content(&body)), 2);
}

#[test]
fn a_tiny_text_or_picture_matrix_keeps_its_scale() {
    let mut body = Vec::new();
    world_scale(&mut body, 1e-7);
    font(&mut body, "Arial", 50, 0, 0);
    record(&mut body, 0x16, &le(&[0x18]));
    text(&mut body, (100, 200), "Hi", 0, None);
    bitmap(&mut body);
    let c = content(&body);
    let tm = &operands(&c, " Tm")[0];
    assert_eq!(
        (tm[0].as_str(), tm[3].as_str()),
        ("0.000001417", "0.000001417")
    );
    assert_eq!((tm[1].as_str(), tm[2].as_str()), ("0", "0"));
    let cm = &operands(&c, " cm")[0];
    assert_eq!(
        (cm[0].as_str(), cm[3].as_str()),
        ("0.000005669", "0.000002835")
    );
    let plain = |v: &String| v.bytes().all(|b| b.is_ascii_digit() || b"-.".contains(&b));
    assert!(tm.iter().chain(cm).all(plain), "no exponent: {c}");
}

#[test]
fn ordinary_operands_keep_their_four_decimals() {
    let mut body = Vec::new();
    font(&mut body, "Arial", 50, 0, 0);
    record(&mut body, 0x16, &le(&[0x18]));
    text(&mut body, (100, 200), "Hi", 0, Some(30));
    font(&mut body, "Arial", 50, 0, 900);
    text(&mut body, (100, 200), "Hi", 0, None);
    world_scale(&mut body, 0.01);
    bitmap(&mut body);
    let c = content(&body);
    // The bytes before tiny matrices kept their scale; a quarter turn's
    // rounding noise is still 0, not a long run of digits.
    let tm = [
        "14.1732 0 0 14.1732 28.3465 85.0394",
        "0 14.1732 -14.1732 0 28.3465 85.0394",
    ];
    let lines = |op| {
        operands(&c, op)
            .iter()
            .map(|l| l.join(" "))
            .collect::<Vec<_>>()
    };
    assert_eq!(lines(" Tm"), tm, "{c}");
    assert_eq!(lines(" cm"), ["0.5669 0 0 0.2835 0 141.4488"], "{c}");
}
