//! A stream dictionary's filter entries with their references resolved.

use std::borrow::Cow;

use pdfcer_model::filters::{self, FilterError};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_model::view::DocumentView;

/// The entries of a stream dictionary that drive its decoding (ISO 32000-1
/// §7.3.8.2, Table 5).
const FILTER_KEYS: [&[u8]; 2] = [b"Filter", b"DecodeParms"];

/// Decode `raw` through the filter chain of the stream dictionary `dict`,
/// following indirect references in its filter entries first.
///
/// # Errors
///
/// As `filters::decode_stream`.
pub(crate) fn decode(
    view: &DocumentView<'_>,
    dict: &Dict,
    raw: &[u8],
) -> Result<Vec<u8>, FilterError> {
    filters::decode_stream(&direct_filter_entries(view, dict), raw)
}

/// `dict` with `/Filter` and `/DecodeParms`, and each element of either
/// when it is an array, written as direct objects.
///
/// §7.3.10 lets any object value be an indirect reference, and the filter
/// chain decodes from the dictionary alone: a referenced `/DecodeParms`
/// would read as absent and its predictor would never be undone. A
/// reference to nothing is the null object (§7.3.10), which as a dictionary
/// value is the same as no entry (§7.3.9), so that entry is dropped.
/// Borrowed when nothing was indirect.
fn direct_filter_entries<'d>(view: &DocumentView<'_>, dict: &'d Dict) -> Cow<'d, Dict> {
    let mut out = Cow::Borrowed(dict);
    for key in FILTER_KEYS {
        let Some(direct) = dict.get(key).and_then(|value| inlined(view, value)) else {
            continue;
        };
        if direct == Object::Null {
            out.to_mut().remove(key);
        } else {
            out.to_mut().insert(Name::from(key), direct);
        }
    }
    out
}

/// `value` with its own reference and its array elements' references
/// followed, or `None` when it holds none.
fn inlined(view: &DocumentView<'_>, value: &Object) -> Option<Object> {
    let is_reference = |o: &Object| matches!(o, Object::Reference(_));
    let target = view.resolve(value);
    match target {
        Object::Array(items) if items.iter().any(is_reference) => Some(Object::Array(
            items
                .iter()
                .map(|item| view.resolve(item).clone())
                .collect(),
        )),
        _ if is_reference(value) => Some(target.clone()),
        _ => None,
    }
}
