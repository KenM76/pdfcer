//! Time and peak heap of `ocr::upscale::upscale_grey` at its output bound
//! (`MAX_OUTPUT_PIXELS`, 2^27), for each kernel and a few factors.
//!
//! `cargo run --release -p pdfcer-core --example upscale_bound_probe`
//!
//! Peak heap is counted by a wrapping global allocator, so it is the
//! resampler's own allocations (input copy, intermediate pass, output,
//! coefficient tables) above the probe's baseline, not the process's
//! working set.

#![allow(clippy::unwrap_used, clippy::cast_precision_loss)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use pdfcer_core::ocr::upscale::{MAX_OUTPUT_PIXELS, Upscale, UpscaleFilter, upscale_grey};

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards every call to `System` unchanged; only counts bytes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: same contract as the caller's.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: same contract as the caller's.
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// The largest square input whose `factor` enlargement stays within the bound.
fn side_for(factor: f32) -> u32 {
    let out_side = (MAX_OUTPUT_PIXELS as f64).sqrt().floor();
    (out_side / f64::from(factor)).floor() as u32
}

fn main() {
    println!("MAX_OUTPUT_PIXELS = {MAX_OUTPUT_PIXELS}");
    println!("filter   factor  input        output         out_px      secs   peak_MiB  peak/out"); // string-gap-exempt: column header aligned with the rows below
    for filter in [UpscaleFilter::Bicubic, UpscaleFilter::Lanczos] {
        for factor in [4.0_f32, 2.0, 1.5] {
            let side = side_for(factor);
            let pixels: Vec<u8> = (0..side as usize * side as usize)
                .map(|i| (i * 31 % 251) as u8)
                .collect();
            let up = Upscale::new(factor, filter).unwrap();
            let base = LIVE.load(Ordering::Relaxed);
            PEAK.store(base, Ordering::Relaxed);
            let t = Instant::now();
            let out = upscale_grey(side, side, &pixels, up).unwrap();
            let secs = t.elapsed().as_secs_f64();
            let peak = PEAK.load(Ordering::Relaxed) - base;
            let out_px = out.pixels.len();
            println!(
                "{:<8} {factor:<7} {side}x{side:<6} {}x{:<8} {out_px:<11} {secs:<6.2} {:<9.1} {:.2}",
                filter.as_str(),
                out.width,
                out.height,
                peak as f64 / (1024.0 * 1024.0),
                peak as f64 / out_px as f64,
            );
            drop(out);
        }
    }
}
