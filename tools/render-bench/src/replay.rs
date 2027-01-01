//! `--replay`: record once, then replay a run of pans. With
//! `RENDER_BENCH_DIRECT` set, each pan is also rendered directly and the
//! differing pixels counted.

use std::time::{Duration, Instant};

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_model::view::DocumentView;
use pdfcer_render::display_list::record_page;
use pdfcer_render::{GlyphRaster, RenderOptions, render_page_region};

pub fn run(args: &[String]) {
    let file = &args[0];
    let side: f64 = args[1].parse().expect("SIDE_PX");
    let pans: u32 = args[2].parse().expect("PANS");
    let mode = match args[3].as_str() {
        "fast" => GlyphRaster::Fast,
        "exact" => GlyphRaster::Exact,
        "area" => GlyphRaster::Area,
        other => panic!("glyph mode {other:?}: fast, area or exact"),
    };
    let direct = std::env::var_os("RENDER_BENCH_DIRECT").is_some();
    let doc = Document::from_bytes(std::fs::read(file).expect("read")).expect("parse");
    let pages = page_tree::pages(&doc).expect("pages");
    let view = DocumentView::new(&doc, doc.bytes(), doc.version());
    let opts = RenderOptions::default().with_glyph_raster(mode);
    for p in args[4..].iter().map(|a| a.parse::<usize>().expect("PAGE")) {
        let Some(page) = pages.get(p.wrapping_sub(1)) else {
            continue;
        };
        let cb = page.crop_box;
        let (w, h) = (cb.width().abs(), cb.height().abs());
        let scale = (side / (w.max(h) * page.user_unit).max(1e-6)) as f32;
        let t = Instant::now();
        let list = match record_page(&view, page, scale, 0, &opts) {
            Ok(list) => list,
            Err(e) => {
                println!("page {p}: not recorded: {e}");
                continue;
            }
        };
        let t_record = t.elapsed();
        let (mut t_pans, mut hashes, mut differ) = (Duration::ZERO, Vec::new(), (0, 0));
        for i in 0..pans {
            let f = f64::from(i) / f64::from(pans.max(2) - 1) * 0.5;
            let (x0, y0) = (cb.llx + w * f, cb.lly + h * f);
            let region = Rect::from_corners(x0, y0, x0 + w * 0.5, y0 + h * 0.5);
            let t = Instant::now();
            let r = list.replay_region(list.key(), region).expect("replay");
            t_pans += t.elapsed();
            hashes.push(fnv(r.pixmap.data()));
            if direct {
                let d = render_page_region(&view, page, scale, region, &opts).expect("direct");
                let px = |p: &[u8]| p.chunks(4).map(<[u8]>::to_vec).collect::<Vec<_>>();
                let (a, b) = (px(r.pixmap.data()), px(d.pixmap.data()));
                differ.0 += a.iter().zip(&b).filter(|(x, y)| x != y).count();
                differ.1 += a.len();
            }
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        println!(
            "page {p} {mode:?}: record {:.2} ms | replay {:.2} ms/pan ({pans} pans) | hashes {}",
            ms(t_record),
            ms(t_pans) / f64::from(pans.max(1)),
            hashes
                .iter()
                .map(|h| format!("{h:016x}"))
                .collect::<Vec<_>>()
                .join(",")
        );
        if direct {
            println!(
                "page {p} {mode:?}: replay vs direct {} of {} pixels differ",
                differ.0, differ.1
            );
        }
    }
}

fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}
