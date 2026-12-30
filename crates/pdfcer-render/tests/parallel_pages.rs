//! Several pages at once (`Pass 972.0`, decision 242): the result of
//! `parallel::render_pages` and `parallel::in_order` is the same at every
//! thread count and with the `parallel` feature on or off.
//!
//! The reference is always the plain per-page loop over
//! `render_page_with_view`, which does not go through the driver.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use pdfcer_model::document::Document;
use pdfcer_model::page_tree::{self, Page};
use pdfcer_render::parallel::{self, LOOK_AHEAD};
use pdfcer_render::{
    RenderError, RenderOptions, RenderedPage, VisualCompareOptions, VisualDiffOptions,
    render_page_with_view, visual_compare, visual_diff,
};

const SANS: &[u8] = include_bytes!("../assets/fonts/FoxitSans.cff");

/// The thread counts every comparison runs at; `0` is every core.
const THREADS: [usize; 5] = [1, 2, 4, 8, 0];

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut s = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    s.extend_from_slice(data);
    s.extend_from_slice(b"\nendstream");
    s
}

fn pdf(objects: Vec<Vec<u8>>) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    let n = offsets.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {n}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    buf
}

/// The forms of a tree in which each level draws the next one twice, the
/// leaf filling a square whose colour encodes `tag`. `first` is the object
/// number of the root form. 40 levels spend the nested-paint budget.
fn doubling_forms(first: usize, levels: usize, tag: usize) -> Vec<Vec<u8>> {
    (0..levels)
        .map(|i| {
            if i + 1 == levels {
                let leaf = format!("0 {} 1 rg 5 5 10 10 re f", (tag % 10) as f32 / 10.0);
                stream(
                    "/Type /XObject /Subtype /Form /BBox [0 0 20 20]",
                    leaf.as_bytes(),
                )
            } else {
                stream(
                    &format!(
                        "/Type /XObject /Subtype /Form /BBox [0 0 20 20] \
                         /Resources << /XObject << /Fm {} 0 R >> >>",
                        first + i + 1
                    ),
                    b"/Fm Do /Fm Do",
                )
            }
        })
        .collect()
}

/// What page `i` of the mixed document draws. Every page also carries a
/// bar whose position encodes `i`, so no two pages share pixels.
fn mixed_content(i: usize) -> String {
    let bar = format!("0.2 0.2 0.2 rg {} 4 6 6 re f\n", 4 + i * 7);
    let body = match i % 6 {
        0 => format!("BT /F1 14 Tf 8 50 Td (Page {i} in an embedded face) Tj ET"),
        1 => "q 60 0 0 40 20 30 cm BI /W 2 /H 2 /CS /RGB /BPC 8 ID \
              \u{1}\u{2}\u{3}zzzAAA~~~ EI Q"
            .to_owned(),
        2 => "/Fm0 Do".to_owned(),
        3 => "1 0 0 rg 20 20 80 40 re f 3 3 notAnOperator 0 1 0 rg 30 30 20 20 re f".to_owned(),
        4 => "q 0.5 g 10 10 100 60 re W n /Sh0 sh Q".to_owned(),
        _ => "0 0 1 RG 3 w 10 10 m 110 80 l S [4 2] 0 d 10 80 m 110 10 l S".to_owned(),
    };
    bar + &body
}

/// A document of `count` pages cycling through text in an embedded font, an
/// inline image, a form tree `levels` deep (40 spends the nested-paint
/// budget), an unknown operator, an axial shading and stroked lines. Page
/// `oversize`, if any, has a `MediaBox` too large to rasterize.
fn mixed_document(count: usize, levels: usize, oversize: Option<usize>) -> Vec<u8> {
    let fixed = 6;
    let per_page = 2 + levels;
    let kids: String = (0..count)
        .map(|i| format!("{} 0 R ", fixed + 1 + i * per_page))
        .collect();
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>").into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Embedded /FontDescriptor 4 0 R >>"
            .to_vec(),
        b"<< /Type /FontDescriptor /FontName /ABCDEF+Embedded /Flags 32 \
          /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 900 /Descent -200 \
          /CapHeight 700 /StemV 80 /FontFile3 5 0 R >>"
            .to_vec(),
        stream("/Subtype /Type1C", SANS),
        b"<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [10 0 110 0] \
          /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> \
          /Extend [true true] >>"
            .to_vec(),
    ];
    for i in 0..count {
        let page = fixed + 1 + i * per_page;
        let media = if oversize == Some(i) {
            "[0 0 100000 100000]"
        } else {
            "[0 0 120 90]"
        };
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox {media} /Contents {} 0 R \
                 /Resources << /Font << /F1 3 0 R >> /Shading << /Sh0 6 0 R >> \
                 /XObject << /Fm0 {} 0 R >> >> >>",
                page + 1,
                page + 2
            )
            .into_bytes(),
        );
        objects.push(stream("", mixed_content(i).as_bytes()));
        objects.extend(doubling_forms(page + 2, levels, i));
    }
    pdf(objects)
}

fn load(bytes: Vec<u8>) -> (Document, Vec<Page>) {
    let doc = Document::from_bytes(bytes).expect("synthetic file parses");
    let pages = page_tree::pages(&doc).expect("page tree");
    (doc, pages)
}

/// Everything a caller can observe of one page's result, as comparable
/// values: size, pixel bytes and the whole diagnostics record, or the error.
fn observed(result: &Result<RenderedPage, RenderError>) -> (u32, u32, Vec<u8>, String) {
    match result {
        Ok(p) => (
            p.pixmap.width(),
            p.pixmap.height(),
            p.pixmap.data().to_vec(),
            format!("{:?}", p.diagnostics),
        ),
        Err(err) => (0, 0, Vec::new(), format!("error: {err} / {err:?}")),
    }
}

type Observed = Vec<(u32, u32, Vec<u8>, String)>;

/// The reference: one page after another on this thread, no driver.
fn serial_reference(doc: &Document, pages: &[Page], options: &RenderOptions) -> Observed {
    pages
        .iter()
        .map(|page| observed(&render_page_with_view(&doc.view(), page, 2.0, options)))
        .collect()
}

fn assert_same(threads: usize, reference: &Observed, got: &[Result<RenderedPage, RenderError>]) {
    assert_eq!(got.len(), reference.len(), "threads={threads}: page count");
    for (i, (want, result)) in reference.iter().zip(got).enumerate() {
        let have = observed(result);
        assert_eq!(
            (have.0, have.1),
            (want.0, want.1),
            "threads={threads} page {i}: size"
        );
        assert!(
            have.2 == want.2,
            "threads={threads} page {i}: pixels differ"
        );
        assert_eq!(have.3, want.3, "threads={threads} page {i}: diagnostics");
    }
}

#[test]
fn pixels_and_diagnostics_match_the_serial_loop_at_every_thread_count() {
    let (doc, pages) = load(mixed_document(18, 5, None));
    let options = RenderOptions::default();
    let reference = serial_reference(&doc, &pages, &options);
    // The fixture must exercise what it claims to: distinct pages, and
    // diagnostics that differ from page to page.
    assert!(reference.windows(2).all(|w| w[0].2 != w[1].2));
    assert_ne!(reference[3].3, reference[5].3);
    for threads in THREADS {
        let got = parallel::render_pages(&doc.view(), &pages, 2.0, &options, threads);
        assert_same(threads, &reference, &got);
    }
}

#[test]
fn a_page_that_spends_its_budget_reports_the_same_at_one_thread_and_many() {
    // Both pages are the budget-spending kind, so they run at once.
    let (doc, all) = load(mixed_document(12, 40, None));
    let pages: Vec<Page> = all.into_iter().skip(2).step_by(6).collect();
    assert_eq!(pages.len(), 2);
    let options = RenderOptions::default();
    let one = parallel::render_pages(&doc.view(), &pages, 2.0, &options, 1);
    for page in &one {
        let d = &page.as_ref().expect("renders").diagnostics;
        assert!(d.content_truncated > 0, "the budget must have been spent");
    }
    let reference: Observed = one.iter().map(observed).collect();
    assert_ne!(reference[0].2, reference[1].2, "the two pages differ");
    let many = parallel::render_pages(&doc.view(), &pages, 2.0, &options, 2);
    assert_same(2, &reference, &many);
}

#[test]
fn a_refused_page_keeps_its_place_among_the_rendered_ones() {
    let (doc, pages) = load(mixed_document(9, 5, Some(4)));
    let options = RenderOptions::default();
    let reference = serial_reference(&doc, &pages, &options);
    assert!(reference[4].3.starts_with("error: "), "{}", reference[4].3);
    for threads in THREADS {
        let got = parallel::render_pages(&doc.view(), &pages, 2.0, &options, threads);
        assert!(got[4].is_err() && got[3].is_ok() && got[5].is_ok());
        assert_same(threads, &reference, &got);
    }
}

#[test]
fn page_comparisons_report_the_same_at_every_thread_count() {
    // A page fewer on one side and a page that cannot be rendered on the
    // other, so matching, a failed pair and an unpaired page all occur.
    let (old, _) = load(mixed_document(8, 5, None));
    let (new, _) = load(mixed_document(9, 5, Some(3)));
    let diff = |threads| {
        let options = VisualDiffOptions::default().with_threads(threads);
        format!("{:?}", visual_diff(&old, &new, &options))
    };
    let compare = |threads| {
        let options = VisualCompareOptions::default().with_threads(threads);
        format!("{:?}", visual_compare(&old, &new, &options))
    };
    let mapped = |threads| {
        let options = VisualCompareOptions::default()
            .with_mapping(vec![(0, 1), (3, 3), (5, 0)])
            .with_threads(threads);
        format!("{:?}", visual_compare(&old, &new, &options))
    };
    let (d, c, m) = (diff(1), compare(1), mapped(1));
    assert!(d.contains("MissingPage") && d.contains("Render"), "{d}");
    assert!(c.contains("Inserted") && c.contains("Deleted"), "{c}");
    assert!(m.contains("could not be rendered"), "{m}");
    for threads in [2, 4, 8, 0] {
        assert_eq!(diff(threads), d, "threads={threads}");
        assert_eq!(compare(threads), c, "threads={threads}");
        assert_eq!(mapped(threads), m, "threads={threads}");
    }
}

#[test]
fn results_arrive_in_job_order_when_later_jobs_finish_first() {
    for threads in THREADS {
        let finished = Mutex::new(Vec::new());
        let several = parallel::worker_count(threads, 16) > 1;
        let taken = parallel::in_order(
            threads,
            16,
            |i| {
                // Job 0 holds until another job has finished, so the order is
                // out of step by construction and not by a race of sleeps.
                let deadline = Instant::now() + Duration::from_secs(30);
                while several && i == 0 && finished.lock().expect("lock").is_empty() {
                    assert!(Instant::now() < deadline, "no other job ran beside job 0");
                    std::thread::sleep(Duration::from_millis(1));
                }
                finished.lock().expect("lock").push(i);
                i
            },
            |results| results.collect::<Vec<_>>(),
        );
        assert_eq!(taken, (0..16).collect::<Vec<_>>(), "threads={threads}");
        if several {
            let finished = finished.into_inner().expect("lock");
            assert_ne!(
                finished, taken,
                "threads={threads}: the jobs must really have finished out of order"
            );
        }
    }
}

#[test]
fn one_thread_runs_each_job_on_the_caller_when_its_result_is_asked_for() {
    let caller = std::thread::current().id();
    let started = AtomicUsize::new(0);
    parallel::in_order(
        1,
        10,
        |i| {
            started.fetch_add(1, Ordering::SeqCst);
            assert_eq!(std::thread::current().id(), caller);
            assert!(!parallel::on_worker_thread());
            i
        },
        |results| {
            assert_eq!(started.load(Ordering::SeqCst), 0, "nothing runs ahead");
            assert_eq!(results.next(), Some(0));
            assert_eq!(started.load(Ordering::SeqCst), 1);
            assert_eq!(results.next(), Some(1));
        },
    );
    assert_eq!(
        started.load(Ordering::SeqCst),
        2,
        "untaken jobs are never run"
    );
    assert_eq!(parallel::worker_count(1, 10), 1);
    assert_eq!(parallel::worker_count(0, 1), 1);
    assert_eq!(parallel::worker_count(8, 0), 1);
}

#[test]
fn workers_never_run_further_ahead_than_the_look_ahead() {
    let workers = parallel::worker_count(4, 200);
    let taken = AtomicUsize::new(0);
    let furthest = AtomicUsize::new(0);
    let started = AtomicUsize::new(0);
    parallel::in_order(
        4,
        200,
        |i| {
            started.fetch_add(1, Ordering::SeqCst);
            furthest.fetch_max(i - taken.load(Ordering::SeqCst), Ordering::SeqCst);
            i
        },
        |results| {
            for (n, i) in results.take(50).enumerate() {
                assert_eq!(i, n);
                std::thread::sleep(Duration::from_millis(1));
                taken.store(n + 1, Ordering::SeqCst);
            }
        },
    );
    // `taken` is stored after the driver's own count moves, so a job may see
    // it one behind.
    let bound = workers * LOOK_AHEAD + 1;
    assert!(furthest.load(Ordering::SeqCst) <= bound);
    assert!(
        started.load(Ordering::SeqCst) <= 50 + bound,
        "stopping early drops the jobs not yet started"
    );
}

#[test]
fn a_panicking_job_surfaces_on_the_caller_in_its_turn() {
    for threads in [1, 4] {
        let caller = std::thread::current().id();
        let seen = Mutex::new(Vec::new());
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            parallel::in_order(
                threads,
                8,
                |i| {
                    if i == 3 && std::thread::current().id() == caller {
                        panic!("job three (expected by this test)");
                    }
                    assert!(i != 3, "job three (expected by this test, on a worker)");
                    i
                },
                |results| {
                    for i in results {
                        seen.lock().expect("lock").push(i);
                    }
                },
            );
        }));
        let payload = outcome.expect_err("job three panics");
        let text = payload.downcast_ref::<&str>().copied().unwrap_or_default();
        assert_eq!(
            text, "job three (expected by this test)",
            "threads={threads}"
        );
        assert_eq!(*seen.lock().expect("lock"), [0, 1, 2], "threads={threads}");
    }
}

/// A job that catches its own panic on a worker, under a hook that asks
/// whether to withhold the message, runs once more on the caller: the last
/// run of that job is the caller's, at every thread count.
#[test]
fn a_job_whose_panic_message_was_withheld_runs_again_on_the_caller() {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let earlier = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if !parallel::withhold_panic_on_worker() {
                earlier(info);
            }
        }));
    });
    for threads in [1, 4] {
        let caller = std::thread::current().id();
        let runs = Mutex::new(Vec::new());
        let results = parallel::in_order(
            threads,
            8,
            |i| {
                if i != 5 {
                    return i;
                }
                let me = std::thread::current().id();
                runs.lock().expect("lock").push(me);
                let caught = std::panic::catch_unwind(|| {
                    assert!(std::thread::current().id() == caller, "caught by this test");
                });
                if caught.is_ok() { 50 } else { 51 }
            },
            |results| results.collect::<Vec<_>>(),
        );
        assert_eq!(results, [0, 1, 2, 3, 4, 50, 6, 7], "threads={threads}");
        assert_eq!(runs.lock().expect("lock").last(), Some(&caller));
    }
}

#[cfg(feature = "parallel")]
#[test]
fn with_the_feature_on_jobs_run_on_worker_threads() {
    let caller = std::thread::current().id();
    let off_caller = AtomicUsize::new(0);
    parallel::in_order(
        4,
        32,
        |_| {
            if std::thread::current().id() != caller && parallel::on_worker_thread() {
                off_caller.fetch_add(1, Ordering::SeqCst);
            }
        },
        |results| results.count(),
    );
    assert_eq!(off_caller.load(Ordering::SeqCst), 32);
    assert_eq!(parallel::worker_count(4, 32), 4);
    assert_eq!(parallel::worker_count(4, 3), 3);
    assert!(parallel::worker_count(0, 1000) >= 1);
    assert!(!parallel::on_worker_thread());
}

#[cfg(not(feature = "parallel"))]
#[test]
fn with_the_feature_off_every_request_is_serial_on_the_caller() {
    let caller = std::thread::current().id();
    for threads in THREADS {
        assert_eq!(parallel::worker_count(threads, 100), 1);
        let order = Mutex::new(Vec::new());
        parallel::in_order(
            threads,
            12,
            |i| {
                assert_eq!(std::thread::current().id(), caller);
                assert!(!parallel::on_worker_thread());
                order.lock().expect("lock").push(i);
            },
            |results| results.count(),
        );
        assert_eq!(
            order.into_inner().expect("lock"),
            (0..12).collect::<Vec<_>>()
        );
    }
}
