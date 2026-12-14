//! What the live document holds, as the optimize planners read it.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use pdfcer_model::content::ContentStream;
use pdfcer_model::object::{ObjId, Object};
use pdfcer_model::reach::{collect_references, reachable};
use pdfcer_model::view::DocumentView;
use pdfcer_session::session::SessionCore;

/// Every object reachable from the trailer's `/Root` and `/Info`.
#[must_use]
pub fn live_objects(core: &SessionCore) -> BTreeSet<ObjId> {
    let roots: Vec<ObjId> = [b"Root".as_slice(), b"Info"]
        .iter()
        .filter_map(|k| core.trailer.get(k).and_then(Object::as_reference))
        .collect();
    reachable(&core.view(), &roots, &HashSet::new())
        .into_iter()
        .collect()
}

/// How many references to each object the live document holds.
#[must_use]
pub fn reference_counts(core: &SessionCore) -> BTreeMap<ObjId, usize> {
    let mut out = BTreeMap::new();
    for id in live_objects(core) {
        let mut refs = Vec::new();
        if let Some(value) = core.value(id) {
            collect_references(value, false, 0, &mut refs);
        }
        for r in refs {
            *out.entry(r).or_default() += 1;
        }
    }
    out
}

/// Stream `id` decoded and tokenized, when it is a stream that decodes.
#[must_use]
pub fn parsed_content(
    core: &SessionCore,
    view: &DocumentView<'_>,
    id: ObjId,
) -> Option<ContentStream> {
    let Some(Object::Stream(stream)) = core.value(id) else {
        return None;
    };
    let raw = view.slice(stream.data_span)?;
    let decoded = pdfcer_model::filters::decode_stream(&stream.dict, raw).ok()?;
    ContentStream::parse(decoded).ok()
}
