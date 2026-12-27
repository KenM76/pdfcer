//! Fuzz target: the embedded CID CMap parser (`pdfcer_render::cid_cmap`;
//! `Pass 962.2`, ISO 32000-1 §9.7.5, §9.7.6.2).
//!
//! The CMap is untrusted PostScript-like text with file-controlled codespace
//! ranges and code lengths; `codes` then splits a show-string against them.
//! Checks: no panic, bounded parse, and every split code consumes at least
//! one byte so the walk always terminates.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pdfcer_render::cid_cmap::CidCmap;

fuzz_target!(|data: &[u8]| {
    let cut = data.len() / 2;
    let (cmap, show) = data.split_at(cut);
    if let Some((cmap, _use)) = CidCmap::parse(cmap) {
        let codes = cmap.codes(show);
        assert!(codes.len() <= show.len());
    }
    let _ = CidCmap::identity(true).codes(show);
});
