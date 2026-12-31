//! Render timing + sampling profiler for `pdfcer-render`.
//!
//! ```text
//! render-bench FILE.pdf SIDE_PX REPS PAGE [PAGE...] [--sample]
//! ```
//!
//! Opens the document once (timing read, parse, page tree, view), renders the
//! listed pages REPS times at the arena's sizing, and prints each phase's
//! total. With `--sample` (Windows only) a second thread suspends the render
//! thread every millisecond, unwinds its stack, and at the end prints the top
//! functions by self and inclusive samples — no admin rights or ETW needed.
//!
//! ```text
//! render-bench --replay FILE.pdf SIDE_PX PANS fast|exact PAGE [PAGE...]
//! ```
//!
//! Records each page once in the named glyph mode, then replays PANS
//! half-page viewports sliding diagonally across it, as a viewer pans; prints
//! the record and per-pan times and an FNV-1a hash of every pan raster, so
//! two builds can be compared byte for byte.

use std::time::{Duration, Instant};

use pdfcer_model::document::Document;
use pdfcer_model::page_tree;
use pdfcer_model::view::DocumentView;
use pdfcer_render::{RenderOptions, render_page_with_view};

mod replay;

#[cfg(windows)]
mod sampler;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sample = args.iter().any(|a| a == "--sample");
    let args: Vec<String> = args.into_iter().filter(|a| a != "--sample").collect();
    let worker = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            pdfcer_render::declare_thread_stack(256 << 20);
            match args.split_first() {
                Some((flag, rest)) if flag == "--replay" => replay::run(rest),
                _ => run(&args, sample),
            }
        })
        .expect("spawn");
    worker.join().expect("render thread panicked");
}

fn run(args: &[String], sample: bool) {
    let file = &args[0];
    let side: f64 = args[1].parse().expect("SIDE_PX");
    let reps: usize = args[2].parse().expect("REPS");
    let pages_wanted: Vec<usize> = args[3..].iter().map(|a| a.parse().expect("PAGE")).collect();

    #[cfg(windows)]
    let prof = sample.then(sampler::Sampler::start);
    #[cfg(not(windows))]
    let _ = sample;

    let t = Instant::now();
    let bytes = std::fs::read(file).expect("read");
    let t_read = t.elapsed();
    let t = Instant::now();
    let doc = Document::from_bytes(bytes).expect("parse");
    let t_parse = t.elapsed();
    let t = Instant::now();
    let pages = page_tree::pages(&doc).expect("pages");
    let t_tree = t.elapsed();
    let t = Instant::now();
    let view = DocumentView::new(&doc, doc.bytes(), doc.version());
    let t_view = t.elapsed();
    let opts = RenderOptions::default();
    let (mut t_render, mut t_ppm, mut n) = (Duration::ZERO, Duration::ZERO, 0usize);
    let mut sink = Vec::new();
    for _ in 0..reps {
        for &p in &pages_wanted {
            let Some(page) = pages.get(p.wrapping_sub(1)) else {
                continue;
            };
            let (w, h) = (page.crop_box.width().abs(), page.crop_box.height().abs());
            let scale = (side / (w.max(h) * page.user_unit).max(1e-6)) as f32;
            let t = Instant::now();
            let r = render_page_with_view(&view, page, scale, &opts).expect("render");
            t_render += t.elapsed();
            let t = Instant::now();
            sink.clear();
            for px in r.pixmap.data().as_chunks::<4>().0 {
                sink.extend_from_slice(&px[..3]);
            }
            t_ppm += t.elapsed();
            n += 1;
        }
    }
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    println!(
        "read {:.2} ms | parse {:.2} ms | page tree {:.2} ms | view {:.2} ms | render {:.2} ms/page ({} pages) | ppm {:.2} ms/page",
        ms(t_read),
        ms(t_parse),
        ms(t_tree),
        ms(t_view),
        ms(t_render) / n.max(1) as f64,
        n,
        ms(t_ppm) / n.max(1) as f64
    );
    #[cfg(windows)]
    if let Some(p) = prof {
        p.finish_and_report();
    }
}
