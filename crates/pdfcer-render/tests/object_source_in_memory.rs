//! A page renders from an object model that is not a parsed `Document`:
//! an in-memory `ObjectGraph` wrapped in a `DocumentView`, reached through
//! `ObjectSource` (inherited `/MediaBox` and `/Resources`, a Flate content
//! stream, an indirect `/XObject` subdictionary). The oracle is the same
//! objects written as a PDF file and parsed: the pixels must be identical.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeMap;
use std::io::Write;

use pdfcer_model::PdfVersion;
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::source::ObjectSource;
use pdfcer_model::span::ByteSpan;
use pdfcer_model::view::DocumentView;
use pdfcer_render::{render_page, render_page_view};

const RED: &[u8] = b"1 0 0 rg 0 0 10 10 re f";
const DO: &[u8] = b"/X0 Do";
const BLUE: &[u8] = b"0 0 1 rg 10 0 10 10 re f";

fn flate(bytes: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

struct MemGraph {
    objects: BTreeMap<ObjId, Object>,
    trailer: Dict,
}

impl ObjectGraph for MemGraph {
    fn value(&self, id: ObjId) -> Option<&Object> {
        self.objects.get(&id)
    }
    fn trailer_entry(&self, key: &[u8]) -> Option<&Object> {
        self.trailer.get(key)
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

fn nums(v: &[i64]) -> Object {
    Object::Array(v.iter().map(|&n| Object::Integer(n)).collect())
}

/// The in-memory model plus the one buffer its stream spans index.
fn in_memory() -> (MemGraph, Vec<u8>) {
    let mut data = Vec::new();
    let mut stream = |extra: Vec<(&[u8], Object)>, bytes: &[u8]| {
        let span = ByteSpan::new(data.len(), bytes.len());
        data.extend_from_slice(bytes);
        let mut d = dict(extra);
        d.insert(Name::from(b"Length"), Object::Integer(bytes.len() as i64));
        Object::Stream(Stream {
            dict: d,
            data_span: span,
        })
    };
    let s4 = stream(vec![(b"Filter", name(b"FlateDecode"))], &flate(RED));
    let s5 = stream(vec![], DO);
    let s7 = stream(
        vec![
            (b"Type", name(b"XObject")),
            (b"Subtype", name(b"Form")),
            (b"BBox", nums(&[0, 0, 20, 10])),
        ],
        BLUE,
    );
    let mut objects = BTreeMap::new();
    let mut put = |n: u32, o: Object| objects.insert(ObjId::new(n, 0), o);
    put(
        1,
        Object::Dict(dict(vec![(b"Type", name(b"Catalog")), (b"Pages", r(2))])),
    );
    put(
        2,
        Object::Dict(dict(vec![
            (b"Type", name(b"Pages")),
            (b"Kids", Object::Array(vec![r(3)])),
            (b"Count", Object::Integer(1)),
            (b"MediaBox", nums(&[0, 0, 20, 10])),
            (b"Resources", Object::Dict(dict(vec![(b"XObject", r(6))]))),
        ])),
    );
    put(
        3,
        Object::Dict(dict(vec![
            (b"Type", name(b"Page")),
            (b"Parent", r(2)),
            (b"Contents", Object::Array(vec![r(4), r(5)])),
        ])),
    );
    put(4, s4);
    put(5, s5);
    put(6, Object::Dict(dict(vec![(b"X0", r(7))])));
    put(7, s7);
    let trailer = dict(vec![(b"Root", r(1))]);
    (MemGraph { objects, trailer }, data)
}

/// The same objects as a classic-xref PDF file.
fn as_file() -> Vec<u8> {
    let red = flate(RED);
    let mut s4 = format!("<< /Filter /FlateDecode /Length {} >>\nstream\n", red.len()).into_bytes();
    s4.extend_from_slice(&red);
    s4.extend_from_slice(b"\nendstream");
    let text = |s: &str| s.as_bytes().to_vec();
    let bodies: Vec<Vec<u8>> = vec![
        text("<< /Type /Catalog /Pages 2 0 R >>"),
        text(
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 20 10] \
             /Resources << /XObject 6 0 R >> >>",
        ),
        text("<< /Type /Page /Parent 2 0 R /Contents [4 0 R 5 0 R] >>"),
        s4,
        text(&format!(
            "<< /Length {} >>\nstream\n/X0 Do\nendstream",
            DO.len()
        )),
        text("<< /X0 7 0 R >>"),
        text(&format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 20 10] /Length {} >>\nstream\n{}\nendstream",
            BLUE.len(),
            std::str::from_utf8(BLUE).unwrap()
        )),
    ];
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

#[test]
fn a_page_renders_from_an_in_memory_object_source_as_from_the_file() {
    let (graph, data) = in_memory();
    let page = graph.page_list().unwrap().remove(0);
    assert_eq!(page.media_box.width(), 20.0, "MediaBox inherited");
    let view = DocumentView::new(&graph, &data, PdfVersion { major: 1, minor: 7 });
    let mem = render_page_view(&view, &page, 1.0).unwrap();

    let px = |x: u32, y: u32| {
        let p = mem.pixmap.pixel(x, y).unwrap();
        (p.red(), p.green(), p.blue())
    };
    assert_eq!(px(5, 5), (255, 0, 0), "Flate content stream painted");
    assert_eq!(px(15, 5), (0, 0, 255), "form XObject via indirect /XObject");

    let doc = Document::from_bytes(as_file()).unwrap();
    let file_page = doc.page_list().unwrap().remove(0);
    let file = render_page(&doc, &file_page, 1.0).unwrap();
    assert_eq!(mem.pixmap.data(), file.pixmap.data());
}
