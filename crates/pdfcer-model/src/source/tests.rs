//! `ObjectSource` over an in-memory graph that is not a `Document`.

use super::*;
use crate::object::{Name, ObjId};
use crate::span::ByteSpan;
use std::collections::BTreeMap;

/// An object model of its own: objects in a map, stream bytes in one buffer.
struct MemGraph {
    objects: BTreeMap<ObjId, Object>,
    trailer: Dict,
    data: Vec<u8>,
}

impl ObjectGraph for MemGraph {
    fn value(&self, id: ObjId) -> Option<&Object> {
        self.objects.get(&id)
    }
    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        self.trailer.get(key)
    }
    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]> {
        stream.data_span.slice(&self.data)
    }
}

fn dict(entries: Vec<(&[u8], Object)>) -> Dict {
    let mut d = Dict::new();
    for (k, v) in entries {
        d.insert(Name::from(k), v);
    }
    d
}

fn name(n: &[u8]) -> Object {
    Object::Name(Name::from(n))
}

fn r(n: u32) -> Object {
    Object::Reference(ObjId::new(n, 0))
}

fn rect(w: i64, h: i64) -> Object {
    Object::Array(vec![
        Object::Integer(0),
        Object::Integer(0),
        Object::Integer(w),
        Object::Integer(h),
    ])
}

/// Catalog 1 -> Pages 2 (inheritable Resources, MediaBox, Rotate) -> Page 3
/// with three content streams (4, 5 empty, 6) and an indirect /Font
/// subdictionary 7 holding a dangling entry.
fn graph() -> MemGraph {
    let mut data = Vec::new();
    let mut stream = |bytes: &[u8]| {
        let span = ByteSpan::new(data.len(), bytes.len());
        data.extend_from_slice(bytes);
        Object::Stream(Stream {
            dict: dict(vec![(b"Length", Object::Integer(bytes.len() as i64))]),
            data_span: span,
        })
    };
    let s4 = stream(b"q 1 0 0 RG");
    let s5 = stream(b"");
    let s6 = stream(b"Q");
    let resources = dict(vec![
        (b"Font", r(7)),
        (b"XObject", Object::Dict(dict(vec![(b"Im0", r(8))]))),
    ]);
    let mut objects = BTreeMap::new();
    objects.insert(
        ObjId::new(1, 0),
        Object::Dict(dict(vec![(b"Type", name(b"Catalog")), (b"Pages", r(2))])),
    );
    objects.insert(
        ObjId::new(2, 0),
        Object::Dict(dict(vec![
            (b"Type", name(b"Pages")),
            (b"Kids", Object::Array(vec![r(3)])),
            (b"Count", Object::Integer(1)),
            (b"Resources", Object::Dict(resources)),
            (b"MediaBox", rect(200, 100)),
            (b"Rotate", Object::Integer(90)),
        ])),
    );
    objects.insert(
        ObjId::new(3, 0),
        Object::Dict(dict(vec![
            (b"Type", name(b"Page")),
            (b"Parent", r(2)),
            (b"Contents", Object::Array(vec![r(4), r(5), r(6)])),
            (b"UserUnit", Object::Real(2.0)),
        ])),
    );
    objects.insert(ObjId::new(4, 0), s4);
    objects.insert(ObjId::new(5, 0), s5);
    objects.insert(ObjId::new(6, 0), s6);
    objects.insert(
        ObjId::new(7, 0),
        Object::Dict(dict(vec![(b"F1", r(9)), (b"Gone", r(99))])),
    );
    objects.insert(ObjId::new(8, 0), Object::Integer(8));
    objects.insert(
        ObjId::new(9, 0),
        Object::Dict(dict(vec![(b"Type", name(b"Font"))])),
    );
    MemGraph {
        objects,
        trailer: dict(vec![(b"Root", r(1))]),
        data,
    }
}

#[test]
fn pages_inherit_resources_boxes_and_rotation_from_the_parent() {
    let g = graph();
    let pages = g.page_list().unwrap();
    assert_eq!(pages.len(), 1);
    let page = pages.first().unwrap();
    assert_eq!(page.media_box.width(), 200.0);
    assert_eq!(page.media_box.height(), 100.0);
    assert_eq!(page.rotate, 90);
    assert_eq!(page.user_unit, 2.0);
    assert!(page.resources.contains_key(b"Font"));
}

#[test]
fn page_content_joins_streams_and_skips_the_separator_for_an_empty_one() {
    let g = graph();
    let page = g.page_list().unwrap().remove(0);
    assert_eq!(g.page_content(&page).unwrap(), b"q 1 0 0 RG\nQ");
}

#[test]
fn a_contents_entry_that_is_not_a_stream_is_refused() {
    let g = graph();
    let mut page = g.page_list().unwrap().remove(0);
    page.contents.push(ObjId::new(8, 0));
    assert!(matches!(
        g.page_content(&page),
        Err(SourceError::NotAStream)
    ));
}

#[test]
fn a_stream_with_no_bytes_in_the_source_is_missing_data() {
    let g = graph();
    let orphan = Stream {
        dict: Dict::new(),
        data_span: ByteSpan::new(10_000, 4),
    };
    assert!(matches!(
        g.decoded_stream(&orphan),
        Err(SourceError::MissingData)
    ));
}

#[test]
fn named_resources_resolve_through_an_indirect_subdictionary() {
    let g = graph();
    let page = g.page_list().unwrap().remove(0);
    let res = &page.resources;
    assert_eq!(
        g.resource_entry(res, ResourceCategory::Font, b"F1"),
        Some(&r(9))
    );
    let font = g
        .named_resource(res, ResourceCategory::Font, b"F1")
        .unwrap();
    assert!(font.as_dict().unwrap().contains_key(b"Type"));
    assert_eq!(
        g.named_resource(res, ResourceCategory::XObject, b"Im0"),
        Some(&Object::Integer(8))
    );
    // §7.3.10: dangling is null, not absent; an unknown name is absent.
    assert_eq!(
        g.named_resource(res, ResourceCategory::Font, b"Gone"),
        Some(&Object::Null)
    );
    assert_eq!(g.named_resource(res, ResourceCategory::Font, b"F2"), None);
    assert_eq!(
        g.named_resource(res, ResourceCategory::Shading, b"F1"),
        None
    );
}

#[test]
fn every_category_names_its_table_34_key() {
    assert_eq!(ResourceCategory::ExtGState.as_key(), b"ExtGState");
    assert_eq!(ResourceCategory::Properties.as_key(), b"Properties");
}
