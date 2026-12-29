//! CID to Unicode through an Adobe character collection (ISO 32000-2
//! §9.10.2, its third method), for a non-embedded CIDFont with no usable
//! `/ToUnicode`: the collection's bundled `Adobe-<Ordering>-UCS2` CMap,
//! read by the same parser as a `ToUnicode` stream. `Adobe-Identity` has no
//! collection and so no mapping.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use pdfcer_cmap_data::Collection;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;
use pdfcer_text::text_extract::cmap::ToUnicodeCMap;

/// CID to Unicode for one collection.
pub(crate) type CidUnicode = Arc<HashMap<u32, char>>;

thread_local! {
    static INVERSES: RefCell<HashMap<Collection, CidUnicode>> = RefCell::new(HashMap::new());
}

/// The collection a CIDFont's `/CIDSystemInfo` names (Table 115), if it is
/// one of the four bundled ones.
pub(crate) fn collection_of(doc: &DocumentView<'_>, descendant: &Dict) -> Option<Collection> {
    let info = doc.resolve(descendant.get(b"CIDSystemInfo")?).as_dict()?;
    let text = |key: &[u8]| match doc.resolve(info.get(key)?) {
        Object::String(s) => Some(s.clone()),
        _ => None,
    };
    Collection::from_registry_ordering(&text(b"Registry")?, &text(b"Ordering")?)
}

/// CID to Unicode for `collection`, built once per thread. A CID whose
/// destination is several characters, or whose character another CID
/// shares, is kept: each CID still names one character.
pub(crate) fn cid_to_unicode(collection: Collection) -> Option<CidUnicode> {
    if let Some(hit) = INVERSES.with(|m| m.borrow().get(&collection).cloned()) {
        return Some(hit);
    }
    let text = pdfcer_model::filters::flate::decode(collection.ucs2(), None).ok()?;
    let inverse = ToUnicodeCMap::parse(&text).partial_inverse().ok()?;
    let mut table: HashMap<u32, char> = inverse
        .unambiguous
        .iter()
        .map(|(&ch, &cid)| (cid, ch))
        .collect();
    for (&ch, cids) in &inverse.ambiguous {
        for &cid in cids {
            table.entry(cid).or_insert(ch);
        }
    }
    let table = Arc::new(table);
    INVERSES.with(|m| m.borrow_mut().insert(collection, Arc::clone(&table)));
    Some(table)
}

#[cfg(test)]
#[allow(clippy::expect_used)] // test assertions
mod tests {
    use super::*;

    #[test]
    fn japan1_maps_full_and_proportional_cids() {
        let m = cid_to_unicode(Collection::Japan1).expect("bundled");
        // CID 34 is full-width-table `A`, 264 the proportional `A` that
        // 90ms-RKSJ-H selects, 843 HIRAGANA LETTER A, 1200 `一`.
        for (cid, ch) in [(34, 'A'), (264, 'A'), (843, '\u{3042}'), (1200, '\u{4E00}')] {
            assert_eq!(m.get(&cid), Some(&ch), "CID {cid}");
        }
    }

    #[test]
    fn every_collection_has_a_table() {
        for c in [Collection::Gb1, Collection::Cns1, Collection::Korea1] {
            assert!(cid_to_unicode(c).is_some_and(|m| m.len() > 10_000), "{c:?}");
        }
    }
}
