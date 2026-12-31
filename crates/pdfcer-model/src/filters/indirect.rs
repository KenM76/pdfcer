//! A stream dictionary's filter entries with their indirect references
//! followed.

use std::borrow::Cow;

use crate::graph::ObjectGraph;
use crate::object::{Dict, Object};

/// The keys whose values the filter chain reads: Table 5's `/Filter` and
/// `/DecodeParms`, and the `/DP` spelling the decoders also accept. Not
/// `/F`, which in a stream dictionary is a file specification.
const FILTER_KEYS: [&[u8]; 3] = [b"Filter", b"DecodeParms", b"DP"];

/// `dict` with `/Filter` and `/DecodeParms` resolved one level deep: the
/// entry itself and each element of an array.
///
/// §7.3.10 lets any value be an indirect reference unless the standard
/// says otherwise, and Table 5 does not, so `/Filter 7 0 R` naming
/// `/FlateDecode` is the same filter chain as `/Filter /FlateDecode`. The
/// decoders read the dictionary without a graph, so a caller holding one
/// passes the dictionary through here first. Borrowed when nothing in it
/// is indirect, which is nearly always.
///
/// # Examples
///
/// ```
/// use pdfcer_model::filters::with_direct_filter_entries;
/// use pdfcer_model::object::{Dict, Object};
/// # use pdfcer_model::graph::ObjectGraph;
/// # struct NoObjects;
/// # impl ObjectGraph for NoObjects {
/// #     fn value(&self, _: pdfcer_model::object::ObjId) -> Option<&Object> { None }
/// #     fn trailer_entry(&self, _: &[u8]) -> Option<&Object> { None }
/// # }
/// let dict = Dict::default();
/// assert!(matches!(
///     with_direct_filter_entries(&NoObjects, &dict),
///     std::borrow::Cow::Borrowed(_)
/// ));
/// ```
#[must_use]
pub fn with_direct_filter_entries<'d, G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &'d Dict,
) -> Cow<'d, Dict> {
    let indirect = |o: &Object| match o {
        Object::Reference(_) => true,
        Object::Array(items) => items.iter().any(|i| matches!(i, Object::Reference(_))),
        _ => false,
    };
    if !dict
        .iter()
        .any(|(k, v)| FILTER_KEYS.contains(&k.as_bytes()) && indirect(v))
    {
        return Cow::Borrowed(dict);
    }
    let mut out = dict.clone();
    for (key, value) in &mut out.0 {
        if !FILTER_KEYS.contains(&key.as_bytes()) {
            continue;
        }
        let resolved = match graph.resolve(value) {
            Object::Array(items) => {
                Object::Array(items.iter().map(|i| graph.resolve(i).clone()).collect())
            }
            other => other.clone(),
        };
        *value = resolved;
    }
    Cow::Owned(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::object::{Name, ObjId};

    struct Graph(HashMap<ObjId, Object>);

    impl ObjectGraph for Graph {
        fn value(&self, id: ObjId) -> Option<&Object> {
            self.0.get(&id)
        }
        fn trailer_entry(&self, _: &[u8]) -> Option<&Object> {
            None
        }
    }

    fn name(n: &[u8]) -> Object {
        Object::Name(Name::from(n))
    }

    #[test]
    fn an_indirect_filter_and_parms_decode_as_the_direct_ones() {
        let (f, p) = (ObjId::new(7, 0), ObjId::new(8, 0));
        let parms = Dict(vec![(Name::from(b"Predictor"), Object::Integer(12))]);
        let graph = Graph(HashMap::from([
            (f, name(b"FlateDecode")),
            (p, Object::Dict(parms.clone())),
        ]));
        let dict = Dict(vec![
            (Name::from(b"Filter"), Object::Reference(f)),
            (
                Name::from(b"DecodeParms"),
                Object::Array(vec![Object::Reference(p)]),
            ),
        ]);
        let out = with_direct_filter_entries(&graph, &dict);
        assert_eq!(
            super::super::filter_names(&out).unwrap(),
            vec![b"FlateDecode".to_vec()]
        );
        assert_eq!(
            out.get(b"DecodeParms"),
            Some(&Object::Array(vec![Object::Dict(parms)]))
        );

        let raw = {
            use std::io::Write;
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            z.write_all(b"indirect").unwrap();
            z.finish().unwrap()
        };
        let plain = Dict(vec![(Name::from(b"Filter"), Object::Reference(f))]);
        assert!(super::super::decode_stream(&plain, &raw).is_err());
        let resolved = with_direct_filter_entries(&graph, &plain);
        assert_eq!(
            super::super::decode_stream(&resolved, &raw).unwrap(),
            b"indirect"
        );
    }

    #[test]
    fn a_dictionary_without_references_is_borrowed() {
        let dict = Dict(vec![(Name::from(b"Filter"), name(b"FlateDecode"))]);
        let graph = Graph(HashMap::new());
        assert!(matches!(
            with_direct_filter_entries(&graph, &dict),
            Cow::Borrowed(_)
        ));
    }
}
