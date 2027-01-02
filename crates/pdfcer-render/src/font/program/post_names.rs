//! Glyph names in an sfnt's `post` table.

use skrifa::GlyphId16;
use skrifa::raw::tables::post::Post;

/// `post`'s name for `gid`, `None` where it has none.
///
/// `read-fonts` 0.39 unwraps a version 2.0 table's string data when a name
/// index is past the 258 standard names, so a `post` whose name index
/// outruns its (absent or unreadable) strings panics there. Such an index
/// names nothing (OpenType `post`, version 2.0), so it is answered here.
pub(crate) fn post_glyph_name<'a>(post: &'a Post<'a>, gid: u16) -> Option<&'a str> {
    if post.version() == skrifa::raw::types::Version16Dot16::VERSION_2_0
        && post.string_data().is_none()
    {
        let index = post.glyph_name_index()?.get(usize::from(gid))?.get();
        if usize::from(index) >= STANDARD_POST_NAMES {
            return None;
        }
    }
    post.glyph_name(GlyphId16::new(gid))
}

/// The Macintosh standard glyph names a `post` version 2.0 index below this
/// refers to.
const STANDARD_POST_NAMES: usize = 258;

/// The first glyph `post` calls `name`.
///
/// A version 2.0 table stores its names as strings that can only be walked
/// from the start, so they are walked once here and glyphs are then matched
/// by name index. [`post_glyph_name`] per glyph would walk them every time.
pub(super) fn find(post: &Post<'_>, name: &str) -> Option<u16> {
    let count = u16::try_from(post.num_names()).unwrap_or(u16::MAX);
    let Some(indices) = post.glyph_name_index() else {
        return (0..count).find(|&gid| post_glyph_name(post, gid) == Some(name));
    };
    let strings = post.string_data();
    let wanted: Vec<usize> = strings
        .iter()
        .flat_map(|all| all.iter().enumerate())
        .filter(|(_, s)| s.as_ref().is_ok_and(|s| **s == *name))
        .map(|(at, _)| at)
        .collect();
    (0..count).zip(indices).find_map(|(gid, index)| {
        let named = match usize::from(index.get()).checked_sub(STANDARD_POST_NAMES) {
            Some(own) => wanted.contains(&own),
            None => post_glyph_name(post, gid) == Some(name),
        };
        named.then_some(gid)
    })
}

#[cfg(test)]
#[path = "post_names_tests.rs"]
mod post_names_tests;
