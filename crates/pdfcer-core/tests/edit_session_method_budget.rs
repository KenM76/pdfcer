//! `EditSession` keeps exactly 49 non-deprecated inherent methods (decisions
//! 236 and 237): every other verb lives on a feature handle. Counted the way
//! `tools/check-code-structure.py` counts: each `fn` directly inside an
//! `impl EditSession {` block, minus `#[deprecated]` forwarders.

use std::path::Path;

const BUDGET: usize = 49;

fn count_in(text: &str, found: &mut Vec<String>) {
    let mut indent: Option<String> = None;
    let mut deprecated = false;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.trim_start().starts_with("#[cfg(test)]") {
            skip_item(&mut lines);
            continue;
        }
        let Some(ind) = &indent else {
            if line.trim_start() == "impl EditSession {" {
                indent = Some(line[..line.len() - line.trim_start().len()].to_owned());
            }
            continue;
        };
        if line == format!("{ind}}}") {
            indent = None;
            continue;
        }
        let body = line.strip_prefix(ind.as_str()).unwrap_or("");
        let trimmed = line.trim_start();
        if trimmed.starts_with("#[deprecated") {
            deprecated = true;
        } else if body.starts_with("    ") && !body.starts_with("     ") && is_fn(trimmed) {
            if !deprecated {
                found.push(trimmed.to_owned());
            }
            deprecated = false;
        }
    }
}

/// Skips the item a `#[cfg(test)]` attribute guards: a `mod x;` line, or a
/// braced item up to its closing brace at the same indent.
fn skip_item<'a>(lines: &mut impl Iterator<Item = &'a str>) {
    let Some(item) = lines.find(|l| !l.trim_start().starts_with("#[")) else {
        return;
    };
    if item.trim_end().ends_with(';') {
        return;
    }
    let close = format!("{}}}", &item[..item.len() - item.trim_start().len()]);
    for line in lines.by_ref() {
        if line.trim_end() == close {
            return;
        }
    }
}

fn is_fn(line: &str) -> bool {
    let rest = line.strip_prefix("pub ").unwrap_or(line);
    let rest = rest.strip_prefix("const ").unwrap_or(rest);
    rest.starts_with("fn ")
}

fn walk(dir: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("read src dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            walk(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            count_in(&std::fs::read_to_string(&path).expect("read source"), found);
        }
    }
}

#[test]
fn edit_session_method_budget() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    walk(&src, &mut found);
    assert_eq!(
        found.len(),
        BUDGET,
        "EditSession inherent methods (decisions 236, 237); move a new verb onto a handle:\n{}",
        found.join("\n")
    );
}
