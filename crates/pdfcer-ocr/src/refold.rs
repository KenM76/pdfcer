//! Keeping pdfcer OCR layers in their own `/Contents` streams when an edit
//! folds a multi-stream page into its first stream.
//!
//! An edit splices the page's concatenated content and writes the result to
//! `/Contents[0]`. The array's streams are one content stream divided at token
//! boundaries (ISO 32000-1 §7.8.2), so cutting the folded buffer back apart at
//! operator boundaries draws the same page. Cutting each whole layer section
//! back into the stream it came from keeps it a layer for [`marker`](crate::marker),
//! whose identity rule (a whole stream) is unchanged.

use super::marker::{is_layer_stream, layer_props};
use crate::content::ContentStream;
use crate::object::{ObjId, Object};
use crate::view::DocumentView;

/// How a folded buffer is written back across the page's `/Contents`.
#[doc(hidden)] // workspace-internal: pdfcer-core
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refold {
    /// The new payload of `/Contents[0]`.
    pub first: Vec<u8>,
    /// Every other entry whose payload changes, with its new payload (empty
    /// when emptied). An untouched layer stream is absent: it is not rewritten.
    pub others: Vec<(ObjId, Vec<u8>)>,
    /// Non-layer streams this refold empties.
    pub emptied: u64,
    /// Layer streams kept as their own entries.
    pub layers_kept: usize,
}

/// The refold of `folded` (the page's whole edited content) over `contents`,
/// or `None` when the page carries no pdfcer layer or the edited buffer does
/// not line up with the layers it had (one was deleted, or content now sits
/// between two layers with no stream of its own to hold it). `None` means the
/// caller folds everything into `/Contents[0]`.
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn refold(view: &DocumentView<'_>, contents: &[ObjId], folded: &[u8]) -> Option<Refold> {
    let layers: Vec<usize> = contents
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, id)| is_layer_stream(view, **id))
        .map(|(i, _)| i)
        .collect();
    if layers.is_empty() {
        return None;
    }
    let sections = layer_sections(folded)?;
    if sections.len() != layers.len() {
        return None;
    }
    let mut payload = vec![Vec::new(); contents.len()];
    let mut cursor = 0;
    let mut prev_layer = 0;
    for k in 0..=layers.len() {
        let section = sections.get(k).copied();
        let gap = folded.get(cursor..section.map_or(folded.len(), |s| s.0))?;
        // Content before the first layer stays in /Contents[0]; content after
        // a layer goes to the first non-layer stream that followed it.
        let owner = if k == 0 {
            Some(0)
        } else if trim(gap).is_empty() {
            None
        } else {
            let next = layers.get(k).copied().unwrap_or(contents.len());
            Some((prev_layer + 1..next).next()?)
        };
        if let Some(i) = owner {
            *payload.get_mut(i)? = if k == 0 { gap } else { trim(gap) }.to_vec();
        }
        if let (Some((s, e)), Some(&slot)) = (section, layers.get(k)) {
            *payload.get_mut(slot)? = folded.get(s..e)?.to_vec();
            cursor = e;
            prev_layer = slot;
        }
    }
    let mut payload = payload.into_iter();
    let mut out = Refold {
        first: payload.next()?,
        others: Vec::new(),
        emptied: 0,
        layers_kept: layers.len(),
    };
    for (&id, new) in contents.iter().skip(1).zip(payload) {
        if decoded(view, id).as_deref().map(trim) == Some(trim(&new)) {
            continue;
        }
        if new.is_empty() {
            out.emptied += 1;
        }
        out.others.push((id, new));
    }
    Some(out)
}

/// `[start, end)` of each top-level pdfcer layer section in `buf`, from its
/// `BDC`'s first operand to the end of the `EMC` that closes it. `None` when
/// the buffer does not parse or its marked content is unbalanced.
fn layer_sections(buf: &[u8]) -> Option<Vec<(usize, usize)>> {
    let cs = ContentStream::parse(buf.to_vec()).ok()?;
    let b = cs.buf.as_slice();
    let mut depth = 0_i64;
    let mut open: Option<usize> = None;
    let mut out = Vec::new();
    for op in cs.operations() {
        match op.operator_name(b) {
            Some(b"BDC" | b"BMC") => {
                if depth == 0 && layer_props(&op, b).is_some() {
                    open = Some(op.operands.first()?.span.start);
                }
                depth += 1;
            }
            Some(b"EMC") => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
                if depth == 0
                    && let Some(start) = open.take()
                {
                    out.push((start, op.operator.span.start + op.operator.span.len));
                }
            }
            _ => {}
        }
    }
    (depth == 0).then_some(out)
}

/// The current decoded payload of stream `id`.
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn decoded(view: &DocumentView<'_>, id: ObjId) -> Option<Vec<u8>> {
    let Object::Stream(stream) = view.graph().value(id)? else {
        return None;
    };
    let raw = view.slice(stream.data_span)?;
    crate::filters::decode_stream(&stream.dict, raw).ok()
}

fn trim(b: &[u8]) -> &[u8] {
    b.trim_ascii()
}

/// The disclosure for a refolded edit, replacing the plain fold's
/// "multi-stream page" line in `disclosures`.
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn restate(disclosures: &mut Vec<String>, r: &Refold) {
    disclosures.retain(|d| !d.starts_with("multi-stream page:"));
    let mut line = format!(
        "multi-stream page: {} pdfcer OCR layer stream(s) kept as their own /Contents entries",
        r.layers_kept
    );
    if r.emptied > 0 {
        line.push_str(&format!(
            "; {} other stream(s) collapsed into the first and emptied so the edit's byte \
             offsets stay coherent",
            r.emptied
        ));
    }
    line.push('.');
    disclosures.push(line);
}

/// Where `folded` differs from `parts` joined as
/// `ContentStream::from_page` joins them (a `\n` before every non-empty part
/// after the first): `Some((i, payload))` when every differing byte lies
/// inside non-empty part `i` and its new payload is non-empty, else `None`
/// (including when nothing differs).
#[must_use]
pub fn single_part_change(parts: &[Vec<u8>], folded: &[u8]) -> Option<(usize, Vec<u8>)> {
    let mut old = Vec::with_capacity(folded.len());
    let mut ranges = Vec::with_capacity(parts.len());
    for (i, p) in parts.iter().enumerate() {
        if i > 0 && !p.is_empty() {
            old.push(b'\n');
        }
        ranges.push((old.len(), old.len() + p.len()));
        old.extend_from_slice(p);
    }
    if old == folded {
        return None;
    }
    let prefix = old.iter().zip(folded).take_while(|(a, b)| a == b).count();
    let room = old.len().min(folded.len()) - prefix;
    let suffix = old
        .iter()
        .rev()
        .zip(folded.iter().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    let changed_end = old.len() - suffix;
    let index = ranges
        .iter()
        .position(|&(s, e)| s < e && s <= prefix && changed_end <= e)?;
    let (start, end) = *ranges.get(index)?;
    let new_end = (end + folded.len()).checked_sub(old.len())?;
    let payload = folded.get(start..new_end)?;
    (!payload.is_empty())
        .then(|| payload.to_vec())
        .map(|p| (index, p))
}

#[cfg(test)]
// A test panicking on a bad index is the failure it reports.
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::layer_sections;

    #[test]
    fn sections_are_top_level_pdfcer_layers_only() {
        let buf = b"q 1 0 0 1 0 0 cm Q\n/pdfc_OCR <</Producer (pdfcer)>> BDC BT ET \
                    /Span <<>> BDC EMC EMC\n/pdfc_OCR <</Producer (other)>> BDC EMC";
        let s = layer_sections(buf).unwrap();
        assert_eq!(s.len(), 1);
        let (a, e) = s[0];
        assert!(buf[a..e].starts_with(b"/pdfc_OCR"));
        assert!(buf[a..e].ends_with(b"EMC EMC"));
    }

    #[test]
    fn unbalanced_marked_content_is_not_split() {
        assert!(layer_sections(b"EMC /pdfc_OCR <</Producer (pdfcer)>> BDC EMC").is_none());
        assert!(layer_sections(b"/pdfc_OCR <</Producer (pdfcer)>> BDC").is_none());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // Tests fail loudly.
mod single_part_tests {
    use super::single_part_change;

    fn parts(p: &[&str]) -> Vec<Vec<u8>> {
        p.iter().map(|s| s.as_bytes().to_vec()).collect()
    }

    #[test]
    fn a_change_inside_one_part_rewrites_only_that_part() {
        let p = parts(&["0 0 m 9 9 l S", "1 1 m 5 5 l S", "2 2 m 7 7 l S"]);
        let got = single_part_change(&p, b"0 0 m 9 9 l S\n61 1 m 65 5 l S\n2 2 m 7 7 l S");
        assert_eq!(got, Some((1, b"61 1 m 65 5 l S".to_vec())));
    }

    #[test]
    fn a_change_spanning_a_separator_is_not_local() {
        let p = parts(&["0 0 m", "9 9 l S"]);
        assert_eq!(single_part_change(&p, b"0 0 m 9 9 l S"), None);
        assert_eq!(single_part_change(&p, b"0 1 m\n8 9 l S"), None);
    }

    #[test]
    fn empty_parts_carry_no_separator() {
        let p = parts(&["a b c", "", "d e f"]);
        assert_eq!(
            single_part_change(&p, b"a b c\nd x f"),
            Some((2, b"d x f".to_vec()))
        );
    }

    #[test]
    fn growth_and_shrink_at_either_end_of_a_part() {
        let p = parts(&["q Q", "1 2 m"]);
        assert_eq!(
            single_part_change(&p, b"q Q\n1 2 m 3 4 l S"),
            Some((1, b"1 2 m 3 4 l S".to_vec()))
        );
        assert_eq!(
            single_part_change(&p, b"q\nQ\n1 2 m"),
            Some((0, b"q\nQ".to_vec()))
        );
    }

    #[test]
    fn no_change_or_an_emptied_part_falls_back() {
        let p = parts(&["a", "b"]);
        assert_eq!(single_part_change(&p, b"a\nb"), None);
        assert_eq!(single_part_change(&p, b"a\n"), None);
    }
}
