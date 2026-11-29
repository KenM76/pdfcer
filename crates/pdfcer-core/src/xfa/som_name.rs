//! Finding the template field an AcroForm field name describes, on a
//! static-XFA hybrid whose AcroForm names are SOM expressions (XFA 3.3 SOM
//! pp.94-96; spec RAG `adobe_ext__xfa_som_data_binding.md` §5).

use super::{Template, XfaNode};

/// How deep a template is walked; deeper than any XDP the reader accepts.
const MAX_DEPTH: usize = 256;

/// The template path of the field or exclusion group whose SOM name is
/// `fqn`, the AcroForm field's fully qualified name on a static-XFA hybrid
/// (`form1[0].#subform[0].Name[0]`).
///
/// Each `.`-separated part names one container: `name[k]` for the `k`-th
/// sibling with that name (`name` alone for `k` = 0), or `#class[k]` for an
/// unnamed one. An unnamed subform, subform set, page set or page area is
/// transparent to SOM (pp.94-95), so its part may also be left out, and an
/// `area` always is; both spellings match. `#class[k]` counts either every
/// earlier sibling of that class (p.96) or only the unnamed ones, since
/// producers differ. The first match in document order wins.
///
/// Feed the path to [`crate::edit::EditSession::fill_xfa_field`].
///
/// # Example
///
/// ```no_run
/// use pdfcer_core::document::Document;
/// use pdfcer_core::xfa::{read_template, read_xdp, template_path_for_field};
///
/// let doc = Document::from_bytes(std::fs::read("hybrid.pdf")?)?;
/// if let Some(xdp) = read_xdp(&doc.view())? {
///     if let Some(template) = read_template(&xdp)? {
///         let path = template_path_for_field(&template, "form1[0].#subform[0].Name[0]");
///         println!("{path:?}");
///     }
/// }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[must_use]
pub fn template_path_for_field(template: &Template, fqn: &str) -> Option<Vec<usize>> {
    let parts: Vec<&str> = fqn.split('.').collect();
    if parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let mut path = Vec::new();
    find(template.element(), &parts, &mut path, 0).then_some(path)
}

/// Whether a container under `parent` matches `parts`, leaving its path in
/// `path` when it does.
fn find(parent: &XfaNode, parts: &[&str], path: &mut Vec<usize>, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    for (i, node) in parent.children.iter().enumerate() {
        let terminal = matches!(node.tag.as_str(), "field" | "exclGroup");
        let scope = matches!(
            node.tag.as_str(),
            "subform" | "subformSet" | "pageSet" | "pageArea" | "area"
        );
        if !terminal && !scope {
            continue;
        }
        path.push(i);
        let names = matches!(parts.first(), Some(p) if part_matches(parent, i, p));
        let found = if terminal {
            names && parts.len() == 1
        } else {
            let transparent = node.tag == "area" || node.attr("name").is_none();
            (names && find(node, parts.get(1..).unwrap_or_default(), path, depth + 1))
                || (transparent && find(node, parts, path, depth + 1))
        };
        if found {
            return true;
        }
        path.pop();
    }
    false
}

/// Whether `part` names `parent`'s child `i`.
fn part_matches(parent: &XfaNode, i: usize, part: &str) -> bool {
    let Some(node) = parent.children.get(i) else {
        return false;
    };
    let (stem, index) = split_index(part);
    let Some(index) = index else {
        return false;
    };
    let earlier = parent.children.get(..i).unwrap_or_default();
    if let Some(class) = stem.strip_prefix('#') {
        if class != node.tag {
            return false;
        }
        let all = earlier.iter().filter(|c| c.tag == node.tag).count();
        let unnamed = earlier
            .iter()
            .filter(|c| c.tag == node.tag && c.attr("name").is_none())
            .count();
        return index == all || (node.attr("name").is_none() && index == unnamed);
    }
    node.attr("name") == Some(stem)
        && index
            == earlier
                .iter()
                .filter(|c| c.attr("name") == Some(stem))
                .count()
}

/// `name[k]` as `(name, Some(k))`, `name` as `(name, Some(0))`; a malformed
/// index is `None`.
fn split_index(part: &str) -> (&str, Option<usize>) {
    match part.strip_suffix(']').and_then(|p| p.split_once('[')) {
        Some((stem, k)) => (stem, k.parse().ok()),
        None => (part, Some(0)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a panic is the test failing
mod tests {
    use super::*;
    use crate::xfa::{parse_xdp, read_template};

    fn template(body: &str) -> Template {
        let xdp = format!(
            r#"<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/"><template>{body}</template></xdp:xdp>"#
        );
        read_template(&parse_xdp(xdp).unwrap()).unwrap().unwrap()
    }

    #[test]
    fn named_parts_count_same_named_siblings() {
        let t = template(
            r#"<subform name="f"><field name="a"/><field name="b"/><field name="a"/></subform>"#,
        );
        assert_eq!(template_path_for_field(&t, "f[0].a[1]"), Some(vec![0, 2]));
        assert_eq!(template_path_for_field(&t, "f[0].b[0]"), Some(vec![0, 1]));
        assert_eq!(template_path_for_field(&t, "f[0].a[2]"), None);
        assert_eq!(template_path_for_field(&t, "f[0].a[x]"), None);
        assert_eq!(
            template_path_for_field(&t, "f[0]"),
            None,
            "a subform is not a field"
        );
    }

    #[test]
    fn an_unnamed_subform_is_spelled_by_class_or_left_out() {
        let t = template(
            r#"<subform name="f"><subform name="s"/><subform><field name="x"/></subform><subform><exclGroup name="g"/></subform></subform>"#,
        );
        assert_eq!(
            template_path_for_field(&t, "f[0].#subform[0].x[0]"),
            Some(vec![0, 1, 0])
        );
        assert_eq!(
            template_path_for_field(&t, "f[0].#subform[1].x[0]"),
            Some(vec![0, 1, 0])
        );
        assert_eq!(
            template_path_for_field(&t, "f[0].#subform[2].g[0]"),
            Some(vec![0, 2, 0])
        );
        assert_eq!(
            template_path_for_field(&t, "f[0].#subform[1].g[0]"),
            Some(vec![0, 2, 0])
        );
        assert_eq!(template_path_for_field(&t, "f.g"), Some(vec![0, 2, 0]));
        assert_eq!(template_path_for_field(&t, "f[0].s[0].x[0]"), None);
    }

    #[test]
    fn page_set_fields_and_unnamed_fields_resolve() {
        let t = template(
            r#"<subform name="f"><pageSet><pageArea name="P"><field name="hdr"/></pageArea></pageSet><field/></subform>"#,
        );
        assert_eq!(
            template_path_for_field(&t, "f[0].#pageSet[0].P[0].hdr[0]"),
            Some(vec![0, 0, 0, 0])
        );
        assert_eq!(
            template_path_for_field(&t, "f[0].#field[0]"),
            Some(vec![0, 1])
        );
        assert_eq!(template_path_for_field(&t, "f..x"), None);
    }
}
