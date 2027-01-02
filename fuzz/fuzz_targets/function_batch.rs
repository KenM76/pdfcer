//! A type 4 (PostScript calculator) function, ISO 32000-1 §7.10.5, taken
//! from untrusted bytes: compiling it must not panic or run away, and every
//! input the batch finishes must equal one-at-a-time interpretation bit for
//! bit.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pdfcer_function::function::{BatchScratch, PdfFunction};
use pdfcer_model::PdfVersion;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::span::ByteSpan;
use pdfcer_model::view::DocumentView;

struct NoObjects;

impl ObjectGraph for NoObjects {
    fn value(&self, _: ObjId) -> Option<&Object> {
        None
    }
    fn trailer_entry(&self, _: &[u8]) -> Option<&Object> {
        None
    }
}

fn load(program: &[u8], shape: u8) -> Option<PdfFunction> {
    let (m, n) = (1 + usize::from(shape & 1), 1 + usize::from(shape >> 1 & 3));
    let pairs = |k: usize, lo: f64, hi: f64| {
        Object::Array(
            (0..k)
                .flat_map(|_| [Object::Real(lo), Object::Real(hi)])
                .collect(),
        )
    };
    let mut dict = Dict::new();
    dict.insert(Name::from(&b"FunctionType"[..]), Object::Integer(4));
    dict.insert(Name::from(&b"Domain"[..]), pairs(m, -4.0, 4.0));
    dict.insert(Name::from(&b"Range"[..]), pairs(n, -1e30, 1e30));
    let stream = Stream {
        dict,
        data_span: ByteSpan::new(0, program.len()),
    };
    let view = DocumentView::new(&NoObjects, program, PdfVersion { major: 1, minor: 7 });
    PdfFunction::load(&view, &Object::Stream(stream)).ok()
}

fuzz_target!(|data: &[u8]| {
    let Some((&shape, rest)) = data.split_first() else {
        return;
    };
    let (seeds, program) = rest.split_at(rest.len().min(16));
    let Some(f) = load(program, shape) else {
        return;
    };
    if !f.batches() {
        return;
    }
    let (m, n) = (f.inputs(), f.outputs());
    let mut inputs: Vec<f64> = seeds
        .iter()
        .map(|&b| (f64::from(b) - 128.0) / 16.0)
        .collect();
    inputs.extend([0.0, 1.0, -1.0, 0.5, 3.0, -0.0]);
    inputs.truncate(inputs.len() / m * m);
    let points = inputs.len() / m;
    let (mut out, mut done) = (vec![0.0; points * n], vec![false; points]);
    f.eval_batch(&mut BatchScratch::default(), &inputs, &mut out, &mut done);
    let mut one = Vec::new();
    for (i, row) in inputs.chunks_exact(m).enumerate() {
        if !done[i] {
            continue;
        }
        assert!(
            f.eval_into(row, &mut one).is_ok(),
            "batch finished what the interpreter refuses"
        );
        let got = &out[i * n..(i + 1) * n];
        let same = got
            .iter()
            .zip(&one)
            .all(|(a, b)| a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()));
        assert!(same, "at {row:?}: batch {got:?}, interpreter {one:?}");
    }
});
