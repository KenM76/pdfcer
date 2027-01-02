//! A glyph whose instructions move one corner, under two family names.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::Instructions;
use crate::font::program::FontProgram;
use crate::font::sfnt::{Directory, assemble};

const FACE: &[u8] = include_bytes!("../../../../../fixtures/synthetic/text/augment/face.ttf");

fn be(values: &[i16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// A `name` table whose only record is the Windows English family name.
fn family(name: &str) -> Vec<u8> {
    let text: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut out = be(&[0, 1, 18, 3, 1, 0x409, 1, text.len() as i16, 0]);
    out.extend(text);
    out
}

/// The triangle (0,0) (200,0) (200,300), whose instructions are
/// `SVTCA[x] PUSHB[2] PUSHW[amount] SHPIX`: corner 2 moves 100 pixels right.
fn glyph() -> Vec<u8> {
    let mut out = be(&[1, 0, 0, 200, 300, 2, 7]);
    out.extend([0x01, 0xB0, 2, 0xB8, 0x19, 0x00, 0x38]);
    out.extend([1, 1, 1]);
    out.extend(be(&[0, 200, 0, 0, 0, 300]));
    out
}

fn face(name: &str) -> Vec<u8> {
    let source = Directory::parse(FACE).unwrap();
    let glyf = glyph();
    let glyphs = usize::from(u16::from_be_bytes(
        source.table(*b"maxp").unwrap()[4..6].try_into().unwrap(),
    ));
    let end = (glyf.len() as u32).to_be_bytes();
    let loca = [[0; 4], [0; 4]].into_iter();
    let loca = loca.chain(std::iter::repeat_n(end, glyphs - 1)).flatten();
    let mut tables = vec![
        (*b"glyf", glyf.clone()),
        (*b"loca", loca.collect()),
        (*b"name", family(name)),
    ];
    for tag in [b"head", b"hhea", b"hmtx", b"maxp"] {
        let mut data = source.table(*tag).unwrap().to_vec();
        match tag {
            // Long `loca` offsets.
            b"head" => data[51] = 1,
            // No side bearing, so the triangle stays where it is written.
            b"hmtx" => data[6..8].fill(0),
            // Room for two stack entries and seven bytes of instructions.
            b"maxp" => data[24..28].copy_from_slice(&[0, 2, 0, 7]),
            _ => {}
        }
        tables.push((*tag, data));
    }
    assemble(0x0001_0000, tables)
}

fn corners(name: &str) -> Vec<(f32, f32)> {
    let data = face(name);
    let program = FontProgram::parse(&data).unwrap();
    let path = program.outline(1).unwrap().unwrap();
    let mut kept = Instructions::default();
    for _ in 0..2 {
        let again = program.outline_keeping(1, &mut kept).unwrap();
        assert_eq!(again.as_ref(), Some(&path), "state kept between glyphs");
    }
    path.points().iter().map(|p| (p.x, p.y)).collect()
}

#[test]
fn only_a_font_that_relies_on_its_instructions_has_them_run() {
    assert_eq!(
        corners("DFKaiShu"),
        [(0.0, 0.0), (200.0, 0.0), (300.0, 300.0)]
    );
    assert_eq!(corners("Plain"), [(0.0, 0.0), (200.0, 0.0), (200.0, 300.0)]);
}
