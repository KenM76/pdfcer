//! `--threads`: every verb that draws several pages prints the same lines,
//! exits with the same code and writes the same bytes at any thread count.
//!
//! Fixtures are built inline (`docs/LEGAL.md` §5).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");

/// Thread counts compared against `--threads 1`; `None` is the default.
const COUNTS: [Option<&str>; 4] = [Some("2"), Some("4"), Some("8"), None];

fn build_pdf(objects: &[String]) -> Vec<u8> {
    let mut buf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = objects.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
    for off in offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// One page per content stream, 200 x 200 pt.
fn document(contents: &[String]) -> Vec<u8> {
    let kids: Vec<String> = (0..contents.len())
        .map(|i| format!("{} 0 R", 3 + 2 * i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} /MediaBox [0 0 200 200] \
             /Resources << /ExtGState << /GS0 << /ca 0.5 >> >> \
             /XObject << /Im9 {} 0 R >> >> >>",
            kids.join(" "),
            contents.len(),
            3 + 2 * contents.len()
        ),
    ];
    for (i, content) in contents.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>",
            4 + 2 * i
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    // A 200 x 200 grey noise image every page draws, in printable bytes.
    let mut x = 0x9E37_79B9_u32;
    let px: String = (0..200 * 200)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            char::from(b'a' + (x >> 24) as u8 % 26)
        })
        .collect();
    objects.push(format!(
        "<< /Type /XObject /Subtype /Image /Width 200 /Height 200 /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /Length {} >>\nstream\n{px}\nendstream",
        px.len()
    ));
    build_pdf(&objects)
}

/// Page `i` of the fixture: a different picture on every page, an operator
/// the renderer does not know on every third (a note on stderr), and many
/// more strokes on the early pages so they finish after the later ones.
fn content(i: usize, shift: usize) -> String {
    let mut c = format!(
        "q 50 0 0 50 {} 140 cm /Im9 Do Q {} {} {} rg {} {} 60 40 re f /GS0 gs 0 0 1 rg 30 30 90 90 re f ",
        10 + 9 * i,
        (i % 5) as f32 / 4.0,
        (i % 3) as f32 / 2.0,
        (i % 2) as f32,
        20 + 7 * i + shift,
        30 + 5 * i,
    );
    if i % 3 == 1 {
        c.push_str("BOGUS ");
    }
    let strokes = if i < 4 { 700 } else { 40 };
    for k in 0..strokes {
        c.push_str(&format!(
            "{} {} m {} {} l S ",
            k % 200,
            (k * 7) % 200,
            (k * 3) % 200,
            199
        ));
    }
    c
}

fn fixture(pages: usize, shift_from: usize) -> Vec<u8> {
    let contents: Vec<String> = (0..pages)
        .map(|i| content(i, if i >= shift_from { 15 } else { 0 }))
        .collect();
    document(&contents)
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("pdfcer-threads-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Everything a script can observe of one run.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    files: Vec<(String, Vec<u8>)>,
}

/// Run `args` with `threads` into a fresh `out`, and read back what it left.
fn seen(out: &Path, threads: Option<&str>, args: &[&str]) -> Seen {
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out).expect("out dir");
    let mut command = Command::new(BIN);
    command.args(args);
    if let Some(n) = threads {
        command.args(["--threads", n]);
    }
    let o = command.output().expect("pdfcer runs");
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(out)
        .expect("out dir listing")
        .map(|e| e.expect("entry").path())
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&p).expect("output file"))
        })
        .collect();
    files.sort();
    Seen {
        code: o.status.code(),
        stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        files,
    }
}

/// `args` at one thread, then the same at every other count.
fn same_at_every_count(out: &Path, args: &[&str]) -> Seen {
    let serial = seen(out, Some("1"), args);
    for threads in COUNTS {
        let got = seen(out, threads, args);
        assert_eq!(got.code, serial.code, "exit code at {threads:?}: {args:?}");
        assert_eq!(got.stdout, serial.stdout, "stdout at {threads:?}: {args:?}");
        assert_eq!(got.stderr, serial.stderr, "stderr at {threads:?}: {args:?}");
        let names = |s: &Seen| s.files.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
        assert_eq!(
            names(&got),
            names(&serial),
            "files at {threads:?}: {args:?}"
        );
        assert!(
            got.files == serial.files,
            "file bytes at {threads:?}: {args:?}"
        );
    }
    serial
}

#[test]
fn export_image_is_the_same_at_every_thread_count_in_every_format() {
    let dir = TempDir::new("export");
    let input = dir.0.join("in.pdf");
    std::fs::write(&input, fixture(14, usize::MAX)).unwrap();
    let out = dir.0.join("out");
    for format in ["png", "jpeg", "svg", "emf"] {
        let serial = same_at_every_count(
            &out,
            &[
                "export-image",
                input.to_str().unwrap(),
                "--format",
                format,
                "--pages",
                "all",
                "--dpi",
                "50",
                "--output-dir",
                out.to_str().unwrap(),
            ],
        );
        assert_eq!(serial.code, Some(0), "{format}: {}", serial.stderr);
        assert_eq!(serial.files.len(), 14, "{format}");
        assert_eq!(
            serial
                .stdout
                .lines()
                .filter(|l| l.starts_with("exported "))
                .count(),
            14,
            "{format}: {}",
            serial.stdout
        );
        let pages: Vec<String> = serial
            .stdout
            .lines()
            .filter_map(|l| {
                l.split(" page ")
                    .nth(1)?
                    .split(' ')
                    .next()
                    .map(str::to_owned)
            })
            .collect();
        let expected: Vec<String> = (1..=14).map(|n| n.to_string()).collect();
        assert_eq!(pages, expected, "{format}: lines in page order");
        assert!(
            serial.stderr.contains("BOGUS"),
            "{format}: {}",
            serial.stderr
        );
    }
}

#[test]
fn a_run_that_stops_at_a_page_stops_at_the_same_page_at_every_count() {
    let dir = TempDir::new("stop");
    let input = dir.0.join("in.pdf");
    std::fs::write(&input, fixture(12, usize::MAX)).unwrap();
    let out = dir.0.join("out");
    // Far past what JPEG can hold on every page: the first page's encode
    // is refused and nothing after it is written or reported.
    let serial = same_at_every_count(
        &out,
        &[
            "export-image",
            input.to_str().unwrap(),
            "--format",
            "jpeg",
            "--dpi",
            "24000",
            "--pages",
            "5-12",
            "--output-dir",
            out.to_str().unwrap(),
        ],
    );
    assert_ne!(serial.code, Some(0), "{}", serial.stdout);
    assert!(serial.files.is_empty(), "{:?}", serial.files.len());
}

#[test]
fn compare_visual_is_the_same_at_every_thread_count() {
    let dir = TempDir::new("compare");
    let (old, new) = (dir.0.join("old.pdf"), dir.0.join("new.pdf"));
    std::fs::write(&old, fixture(10, usize::MAX)).unwrap();
    std::fs::write(&new, fixture(10, 6)).unwrap();
    let out = dir.0.join("out");
    let serial = same_at_every_count(
        &out,
        &[
            "compare",
            old.to_str().unwrap(),
            new.to_str().unwrap(),
            "--visual",
            "--json",
        ],
    );
    assert!(serial.stdout.contains("\"rect\":"), "{}", serial.stdout);
}

#[test]
fn optimize_visual_diff_is_the_same_at_every_thread_count() {
    let dir = TempDir::new("optimize");
    let input = dir.0.join("in.pdf");
    std::fs::write(&input, fixture(6, usize::MAX)).unwrap();
    let out = dir.0.join("out");
    let serial = same_at_every_count(
        &out,
        &[
            "optimize",
            input.to_str().unwrap(),
            "--dry-run",
            "--target-size",
            "1KB",
            "--visual-diff-dpi",
            "288",
            "--visual-diff-dir",
            out.to_str().unwrap(),
        ],
    );
    assert!(serial.stdout.contains("6 page(s)"), "{}", serial.stdout);
    assert_eq!(serial.files.len(), 6, "a picture per changed page");
}

#[test]
fn remove_white_margins_is_the_same_at_every_thread_count() {
    let dir = TempDir::new("crop");
    let input = dir.0.join("in.pdf");
    std::fs::write(&input, fixture(10, usize::MAX)).unwrap();
    let out = dir.0.join("out");
    let serial = same_at_every_count(
        &out,
        &[
            "set-crop-box",
            input.to_str().unwrap(),
            "--remove-white-margins",
            "--pages",
            "all",
            "-o",
            out.join("fitted.pdf").to_str().unwrap(),
        ],
    );
    assert_eq!(serial.code, Some(0), "{}", serial.stderr);
    assert_eq!(serial.stderr.matches("content found within").count(), 10);
    assert_eq!(serial.files.len(), 1);
}
