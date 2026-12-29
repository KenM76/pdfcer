//! `/W` widths of a CIDFont (ISO 32000-2 §9.7.4.3).

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;

/// `/W` (§9.7.4.3) — a two-shape state machine:
///
/// ```text
/// c        [ w1 w2 … wn ]     widths for n consecutive CIDs from c
/// cfirst   clast   w          one width for the whole cfirst..clast range
/// ```
///
/// Shape is decided by the type of the element AFTER `c`: an array
/// means shape 1, an integer means shape 2.
pub(crate) fn parse_w_array(doc: &DocumentView<'_>, descendant: &Dict) -> Vec<(u32, u32, f32)> {
    let Some(items) = doc
        .resolve(descendant.get(b"W").unwrap_or(&Object::Null))
        .as_array()
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < items.len() {
        let Some(first) = items
            .get(i)
            .map(|o| doc.resolve(o))
            .and_then(Object::as_int)
            .and_then(|v| u32::try_from(v).ok())
        else {
            break;
        };
        let Some(next) = items.get(i + 1).map(|o| doc.resolve(o)) else {
            break;
        };
        if let Some(list) = next.as_array() {
            for (k, w) in list.iter().enumerate() {
                if let Some(w) = doc.resolve(w).as_number()
                    && let Ok(k) = u32::try_from(k)
                    && let Some(cid) = first.checked_add(k)
                {
                    out.push((cid, cid, w as f32));
                }
            }
            i += 2;
        } else if let Some(last) = next.as_int().and_then(|v| u32::try_from(v).ok()) {
            let w = items
                .get(i + 2)
                .map(|o| doc.resolve(o))
                .and_then(Object::as_number)
                .unwrap_or(0.0) as f32;
            out.push((first, last.max(first), w));
            i += 3;
        } else {
            break;
        }
    }
    out
}
