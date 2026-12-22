//! Literal and `#`/`?` pattern matching over plain text, returning byte ranges.

/// Find every occurrence of `needle` in `hay`, returned as `(start, end)`
/// byte ranges into `hay`. Case-insensitive matching (when requested) is
/// ASCII-only and **byte-offset preserving** — it compares windows with
/// [`u8::eq_ignore_ascii_case`] rather than lower-casing (which would
/// shift offsets for non-ASCII text and break the glyph mapping).
pub fn find_matches(hay: &str, needle: &str, case_insensitive: bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let hb = hay.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return out;
    }
    let mut i = 0;
    while i + nb.len() <= hb.len() {
        let matched = hb.get(i..i + nb.len()).is_some_and(|w| {
            if case_insensitive {
                w.eq_ignore_ascii_case(nb)
            } else {
                w == nb
            }
        });
        if matched && hay.is_char_boundary(i) && hay.is_char_boundary(i + nb.len()) {
            out.push((i, i + nb.len()));
            i += nb.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Find every match of a simple pattern in `hay`, as `(start, end)` byte
/// ranges. `#` matches any ASCII digit, `?` matches any single character,
/// every other pattern character is a literal (ASCII case-insensitive when
/// requested). Matches are non-overlapping. Character-aligned, so a
/// multi-byte code point is never split.
pub fn find_pattern_matches(
    hay: &str,
    pattern: &str,
    case_insensitive: bool,
) -> Vec<(usize, usize)> {
    let pchars: Vec<char> = pattern.chars().collect();
    let hchars: Vec<(usize, char)> = hay.char_indices().collect();
    let mut out = Vec::new();
    if pchars.is_empty() {
        return out;
    }
    let mut i = 0;
    while i < hchars.len() {
        let mut k = i;
        let mut matched = true;
        for pc in &pchars {
            let Some(&(_, hc)) = hchars.get(k) else {
                matched = false;
                break;
            };
            let ok = match pc {
                '#' => hc.is_ascii_digit(),
                '?' => true,
                _ => {
                    if case_insensitive {
                        hc.eq_ignore_ascii_case(pc)
                    } else {
                        hc == *pc
                    }
                }
            };
            if !ok {
                matched = false;
                break;
            }
            k += 1;
        }
        if matched {
            let start = hchars.get(i).map_or(0, |&(o, _)| o);
            let end = hchars.get(k).map_or(hay.len(), |&(o, _)| o);
            out.push((start, end));
            i = k.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}
