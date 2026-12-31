//! The Adobe Glyph List names outside [`super::tables::GLYPH_TO_UNICODE`].

use std::sync::OnceLock;

/// `name;HHHH` lines sorted by name after a `#` notice, generated from the
/// AGL's `glyphlist.txt` (BSD-3-Clause) by `tools/gen-fontdata/generate.py`.
static REST: &str = include_str!("agl_rest.txt");

/// The code point the Adobe Glyph List gives `name` when the subset table
/// does not hold it, such as `afii10017` (U+0410).
pub(super) fn rest(name: &str) -> Option<char> {
    static ROWS: OnceLock<Vec<(&'static str, char)>> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        REST.lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let (n, hex) = l.split_once(';')?;
                Some((n, char::from_u32(u32::from_str_radix(hex, 16).ok()?)?))
            })
            .collect()
    });
    let at = rows.binary_search_by(|&(n, _)| n.cmp(name)).ok()?;
    rows.get(at).map(|&(_, ch)| ch)
}
