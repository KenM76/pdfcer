#![allow(clippy::unwrap_used)]

use super::{find, post_glyph_name};
use skrifa::raw::FontRead;
use skrifa::raw::tables::post::Post;

/// A `post` of `version` whose glyphs have these name indices, then `tail`.
fn table(version: u8, indices: &[u16], tail: &[u8]) -> Vec<u8> {
    let mut t = vec![0, version, 0, 0];
    t.extend([0; 28]);
    t.extend(u16::try_from(indices.len()).unwrap().to_be_bytes());
    t.extend(indices.iter().flat_map(|i| i.to_be_bytes()));
    t.extend(tail);
    t
}

/// `find` answers as asking every glyph its name in turn does.
fn agrees(bytes: &[u8], names: &[&str]) -> Vec<Option<u16>> {
    let post = Post::read(bytes.into()).unwrap();
    let count = u16::try_from(post.num_names()).unwrap();
    names
        .iter()
        .map(|name| {
            let slow = (0..count).find(|&g| post_glyph_name(&post, g) == Some(name));
            assert_eq!(find(&post, name), slow, "{name:?}");
            slow
        })
        .collect()
}

const NAMES: [&str; 8] = ["space", "A", "foo", "bar", "", "zz", "last", "absent"];

#[test]
fn own_standard_and_repeated_names_find_their_first_glyph() {
    // Strings: foo, bar, (empty), foo, A, one not ASCII, last.
    let tail = b"\x03foo\x03bar\x00\x03foo\x01A\x02\xff\xfe\x04last";
    let indices = [0, 263, 264, 261, 258, 259, 3, 262, 36, 260, 900];
    let got = agrees(&table(2, &indices, tail), &NAMES);
    let want = [6, 7, 3, 5, 9].map(Some);
    assert_eq!(got.get(..5).unwrap(), want);
    assert_eq!(got.get(5..).unwrap(), [None, Some(2), None]);
}

#[test]
fn cut_short_absent_and_unnamed_tables_agree_too() {
    let cut = agrees(&table(2, &[258, 259, 3], b"\x03foo\x09bar"), &NAMES);
    assert_eq!(cut.get(..4).unwrap(), [Some(2), None, Some(0), None]);
    agrees(&table(2, &[258, 3], b""), &NAMES);
    let standard = agrees(&table(1, &[], b""), &NAMES);
    assert_eq!(standard.first().unwrap(), &Some(3));
    agrees(&table(3, &[], b""), &NAMES);
    // More glyphs declared than the table holds.
    let mut short = table(2, &[258, 3], b"");
    *short.get_mut(33).unwrap() = 200;
    agrees(&short, &NAMES);
}
