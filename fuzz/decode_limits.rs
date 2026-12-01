//! Shared fuzz harness for the image decoders under decision 227's memory
//! budget (Pass 780.4): every decode runs with the harness's limits, and the
//! heap it actually holds is checked against `predict_peak`.
//!
//! A target includes this with `#[path = "../decode_limits.rs"] mod
//! decode_limits;` and calls [`decode_image`] in place of
//! `pdfcer_core::image_codec::decode_image`. The module installs the
//! binary's global allocator.
//!
//! ## Configuration (environment, read once)
//!
//! | variable | effect |
//! |---|---|
//! | `PDFCER_FUZZ_RSS_MB` | the `-rss_limit_mb` libFuzzer runs under (default 2048, libFuzzer's own default). The budget is this minus 1 GiB, leaving room for the harness, the corpus and libFuzzer itself. Must exceed 1024. |
//! | `PDFCER_FUZZ_NIGHTLY` | set: the budget alone, as a long run uses. Unset (fast config): also an operator pixel cap of 2^24, so a short run spends its time on header handling rather than on legitimately large decodes. |
//! | `PDFCER_FUZZ_UNDERCOUNT` | set: the tripwire's self-test. Quarters every prediction and drops the slack, so the first decode of any real image must trip the assertion. A run that does not crash with it set means the tripwire is dead. |
//!
//! ## The tripwire
//!
//! Wherever `predict_peak` returns a figure, the measured peak must satisfy
//! `measured <= predicted + 16 MiB`. A predictor that undercounts is the
//! one failure the budget cannot see on its own: the decode is admitted on
//! the low figure and then allocates past the budget. The 16 MiB slack
//! absorbs allocator rounding and the decoders' small fixed tables, which
//! the `peak_memory` test measures far below it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::OnceLock;

use pdfcer_core::document::Document;
use pdfcer_core::image_codec::peak::{DecodeLimits, predict_peak};
use pdfcer_core::image_codec::{
    CodedImage, DecodeOptions, ImageCodecError, decode_image_view_with,
};
use pdfcer_core::object::Dict;

/// Slack above the prediction before the tripwire fires.
const SLACK: u64 = 16 << 20;

/// The pixel cap of the fast configuration.
const FAST_MAX_PIXELS: u64 = 1 << 24;

struct Config {
    limits: DecodeLimits,
    undercount: bool,
}

fn config() -> &'static Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let rss_mb: u64 = std::env::var("PDFCER_FUZZ_RSS_MB")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2048);
        assert!(
            rss_mb > 1024,
            "PDFCER_FUZZ_RSS_MB must exceed 1024, got {rss_mb}"
        );
        let mut limits = DecodeLimits::new((rss_mb - 1024) << 20);
        if std::env::var_os("PDFCER_FUZZ_NIGHTLY").is_none() {
            limits = limits.with_max_pixels(Some(FAST_MAX_PIXELS));
        }
        Config {
            limits,
            undercount: std::env::var_os("PDFCER_FUZZ_UNDERCOUNT").is_some(),
        }
    })
}

/// `pdfcer_core::image_codec::decode_image` under the harness's limits,
/// with the tripwire checked on the way out.
pub fn decode_image(
    doc: &Document,
    dict: &Dict,
    raw: &[u8],
    inline: bool,
) -> Result<CodedImage, ImageCodecError> {
    let cfg = config();
    let view = doc.view();
    let predicted = predict_peak(&view, dict, raw).map(|p| if cfg.undercount { p / 4 } else { p });
    let options = DecodeOptions::default().with_limits(cfg.limits);
    let (measured, out) = peak_of(|| decode_image_view_with(&view, dict, raw, inline, options));
    // The self-test drops the slack: fuzz inputs are small, and 16 MiB
    // would hide a quartered prediction on every one of them.
    let slack = if cfg.undercount { 0 } else { SLACK };
    if let Some(predicted) = predicted {
        assert!(
            measured <= predicted.saturating_add(slack),
            "peak-memory tripwire: measured {measured} bytes > predicted {predicted} + {slack} \
             (undercount self-test: {})",
            cfg.undercount
        );
    }
    out
}

/// Heap bytes live on this thread, and the most seen since the last reset.
struct Counting;

thread_local! {
    static LIVE: Cell<u64> = const { Cell::new(0) };
    static PEAK: Cell<u64> = const { Cell::new(0) };
}

fn grow(n: usize) {
    let _ = LIVE.try_with(|live| {
        let now = live.get().saturating_add(n as u64);
        live.set(now);
        let _ = PEAK.try_with(|p| p.set(p.get().max(now)));
    });
}

fn shrink(n: usize) {
    let _ = LIVE.try_with(|live| live.set(live.get().saturating_sub(n as u64)));
}

// SAFETY: every method forwards to `System` with the caller's arguments
// unchanged; the counters are thread-local cells that never allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded verbatim; the caller upholds `alloc`'s contract.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            grow(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as `alloc`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            grow(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from this allocator with `layout`.
        unsafe { System.dealloc(ptr, layout) };
        shrink(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: as `dealloc`, and `new_size` is the caller's.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            // Old and new counted as held at once, as in the `peak_memory`
            // test: a moving realloc does hold both.
            grow(new_size);
            shrink(layout.size());
        }
        p
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// Peak bytes live above the starting level while `f` runs.
fn peak_of<T>(f: impl FnOnce() -> T) -> (u64, T) {
    let start = LIVE.with(Cell::get);
    PEAK.with(|p| p.set(start));
    let out = f();
    (PEAK.with(Cell::get).saturating_sub(start), out)
}
