//! Fuzz target: the two FlateDecode inflaters must agree
//! (`pdfcer_model::filters::flate`).
//!
//! `flate::decode` tries the fast inflater and falls back to
//! `miniz_oxide`; `flate::decode_miniz_only` is `miniz_oxide` alone.
//!
//! Invariant asserted: for ANY input the two return the same `Result`:
//! the same bytes, or the same error kind and text. The input is tried as
//! it is, with a valid zlib header in front (so the deflate body is
//! reached), and both again under a PNG-Up predictor.

#![no_main]

use libfuzzer_sys::fuzz_target;
use pdfcer_model::filters::flate::{decode, decode_miniz_only};
use pdfcer_model::object::{Dict, Name, Object};

fuzz_target!(|data: &[u8]| {
    let mut parms = Dict::new();
    parms.insert(Name::from(b"Predictor"), Object::Integer(12));
    parms.insert(Name::from(b"Columns"), Object::Integer(8));
    let mut framed = vec![0x78, 0x9c];
    framed.extend_from_slice(data);
    for bytes in [data, &framed[..]] {
        for p in [None, Some(&parms)] {
            assert_eq!(decode(bytes, p), decode_miniz_only(bytes, p));
        }
    }
});
