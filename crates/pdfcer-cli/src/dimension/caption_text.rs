//! The ce dimensions caption as typed on the command line and as printed on
//! a one-line report.

/// `--text` escapes: `\n` starts a new caption line and `\\` is one
/// backslash. Any other backslash is kept as typed.
pub(crate) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('n')) => {
                chars.next();
                out.push('\n');
            }
            ('\\', Some('\\')) => {
                chars.next();
                out.push('\\');
            }
            _ => out.push(c),
        }
    }
    out
}

/// A caption on a one-line report: a line break prints as `\n` and a double
/// quote as a single one, so the report stays one parseable line.
pub(crate) fn for_report(caption: &str) -> String {
    caption.replace('"', "'").replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_decode_and_unknown_ones_stay() {
        assert_eq!(unescape(r"2X\nTHRU"), "2X\nTHRU");
        assert_eq!(unescape(r"A\\nB"), r"A\nB");
        assert_eq!(unescape(r"C:\x\"), r"C:\x\");
        assert_eq!(for_report("a\"b\nc"), r"a'b\nc");
    }
}
