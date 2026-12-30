//! The search over temp folders: markers, the cap, misses and the cache.

// Tests assert by panicking; the crate's panic-free lints guard production code.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// A fresh folder under the system temp folder, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pdfcer-host-cjk-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn addon(dir: &TempDir) -> CjkFaces {
    CjkFaces::new(CjkSearch::new().with_addon_dir(&dir.0))
}

#[test]
fn add_on_file_names_pick_their_language() {
    let jp = CidCollection::Japan1;
    let sc = CidCollection::Gb1;
    assert!(names_collection("NotoSansCJKjp-Regular", jp));
    assert!(names_collection("NotoSansJP-Regular", jp));
    assert!(names_collection("SourceHanSansSC-Regular", sc));
    assert!(!names_collection("NotoSansCJKjp-Regular", sc));
    // `sc` inside `NotoSansCJK` is not a marker.
    assert!(!names_collection("NotoSansCJK-Regular", sc));
    assert!(names_collection(
        "NotoSansCJKkr-Regular",
        CidCollection::Korea1
    ));
    assert!(names_collection("NotoSerifTC-Regular", CidCollection::Cns1));
}

#[test]
fn add_on_folder_serves_each_marker_and_is_labelled() {
    let dir = TempDir::new("markers");
    dir.write("NotoSansCJKkr-Regular.otf", b"OTTOkkkk");
    let jp = dir.write("NotoSansCJKjp-Regular.otf", b"OTTOyyyy");
    dir.write("NotoSerifTC-Regular.TTF", b"OTTOtttt");
    dir.write("notes-jp.txt", b"not a font");
    let report = addon(&dir).resolve_all();
    let label = |c| {
        report
            .script(c)
            .and_then(|s| s.chosen.as_ref())
            .map(|c| c.label.clone())
    };
    assert_eq!(
        label(CidCollection::Japan1).as_deref(),
        Some("NotoSansCJKjp-Regular.otf (add-on)")
    );
    assert_eq!(
        label(CidCollection::Korea1).as_deref(),
        Some("NotoSansCJKkr-Regular.otf (add-on)")
    );
    assert_eq!(
        label(CidCollection::Cns1).as_deref(),
        Some("NotoSerifTC-Regular.TTF (add-on)")
    );
    assert_eq!(label(CidCollection::Gb1), None);
    let chosen = report
        .script(CidCollection::Japan1)
        .unwrap()
        .chosen
        .clone()
        .unwrap();
    assert_eq!(
        (chosen.path, chosen.origin, chosen.bytes),
        (jp, CjkOrigin::AddOn, 8)
    );
}

#[test]
fn the_first_usable_file_by_name_wins_and_the_rest_are_reported() {
    let dir = TempDir::new("order");
    let tiny = dir.write("A-jp.otf", b"OT");
    let big = dir.write("B-jp.otf", &[0u8; 64]);
    dir.write("C-jp.otf", b"OTTOgood");
    dir.write("D-jp.otf", b"OTTOlate");
    let faces = CjkFaces::new(
        CjkSearch::new()
            .with_addon_dir(&dir.0)
            .with_max_face_bytes(16),
    );
    let face = faces.face(CidCollection::Japan1).unwrap();
    assert_eq!(face.label, "C-jp.otf (add-on)");
    let report = faces.report();
    let script = report.script(CidCollection::Japan1).unwrap();
    assert_eq!(
        script.skipped,
        vec![
            CjkSkipped {
                path: tiny,
                origin: CjkOrigin::AddOn,
                reason: CjkSkipReason::TooSmall { bytes: 2 },
            },
            CjkSkipped {
                path: big,
                origin: CjkOrigin::AddOn,
                reason: CjkSkipReason::TooLarge {
                    bytes: 64,
                    limit: 16
                },
            },
        ]
    );
    assert_eq!(faces.file_reads(), 1);
    assert_eq!(report.lines().len(), 3);
}

#[test]
fn a_file_over_the_default_cap_is_not_read() {
    let dir = TempDir::new("cap");
    let path = dir.0.join("Huge-kr.ttc");
    std::fs::File::create(&path)
        .unwrap()
        .set_len(MAX_FACE_BYTES + 1)
        .unwrap();
    let faces = addon(&dir);
    assert!(faces.face(CidCollection::Korea1).is_none());
    let report = faces.report();
    assert_eq!(
        report.script(CidCollection::Korea1).unwrap().skipped[0].reason,
        CjkSkipReason::TooLarge {
            bytes: MAX_FACE_BYTES + 1,
            limit: MAX_FACE_BYTES,
        }
    );
    assert_eq!(faces.file_reads(), 0);
}

#[test]
fn a_missing_add_on_folder_is_a_reported_miss() {
    let dir = TempDir::new("missing");
    let gone = dir.0.join("no-such-folder");
    let faces = CjkFaces::new(CjkSearch::new().with_addon_dir(&gone));
    assert!(faces.face(CidCollection::Gb1).is_none());
    let report = faces.report();
    assert_eq!(report.scripts.len(), 1);
    assert_eq!(
        report.scripts[0].skipped,
        vec![CjkSkipped {
            path: gone,
            origin: CjkOrigin::AddOn,
            reason: CjkSkipReason::Missing,
        }]
    );
    assert_eq!(report.lines()[0], "Adobe-GB1: no face found");
}

#[test]
fn system_names_are_tried_in_order_across_folders_after_the_add_on() {
    let addon_dir = TempDir::new("sys-addon");
    let first = TempDir::new("sys-a");
    let second = TempDir::new("sys-b");
    second.write("two.ttc", b"OTTOtwo!");
    second.write("one.ttc", b"OT");
    let search = CjkSearch::new()
        .with_addon_dir(&addon_dir.0)
        .with_system_dirs([first.0.clone(), second.0.clone()]);
    let mut state = State::default();
    let (face, report) = state.resolve(&search, CidCollection::Japan1, &["one.ttc", "two.ttc"]);
    assert_eq!(face.unwrap().label, "two.ttc (system)");
    assert_eq!(report.chosen.unwrap().origin, CjkOrigin::System);
    let tried: Vec<_> = report
        .skipped
        .iter()
        .map(|s| (s.path.clone(), s.reason))
        .collect();
    assert_eq!(
        tried,
        vec![
            (first.0.join("one.ttc"), CjkSkipReason::Missing),
            (
                second.0.join("one.ttc"),
                CjkSkipReason::TooSmall { bytes: 2 }
            ),
            (first.0.join("two.ttc"), CjkSkipReason::Missing),
        ]
    );

    // An add-on file for the collection is used before any system name.
    addon_dir.write("Any-jp.otf", b"OTTOaddn");
    let (face, _) =
        State::default().resolve(&search, CidCollection::Japan1, &["one.ttc", "two.ttc"]);
    assert_eq!(face.unwrap().label, "Any-jp.otf (add-on)");
}

#[test]
fn a_face_shared_by_two_environments_is_read_once() {
    let dir = TempDir::new("once");
    let path = dir.write("NotoSansSC-Regular.otf", b"OTTOsc!!");
    let faces = addon(&dir);
    let mut first = FontEnvironment::bundled();
    faces.attach(&mut first);
    assert_eq!(faces.file_reads(), 0);
    let a = first.cjk(CidCollection::Gb1).unwrap();
    assert_eq!(faces.file_reads(), 1);

    // The file is gone: a second environment, through a clone of the cache,
    // can only be served from memory.
    std::fs::remove_file(&path).unwrap();
    let mut second = FontEnvironment::bundled();
    faces.clone().attach(&mut second);
    let b = second.cjk(CidCollection::Gb1).unwrap();
    assert_eq!(a.label, b.label);
    assert_eq!(faces.file_reads(), 1);
    assert_eq!(faces.report().scripts.len(), 1);
}

#[test]
fn one_file_named_for_two_languages_is_read_once() {
    let dir = TempDir::new("two-langs");
    dir.write("Pan-jp-kr.otf", b"OTTOboth");
    let faces = addon(&dir);
    assert!(faces.face(CidCollection::Japan1).is_some());
    assert!(faces.face(CidCollection::Korea1).is_some());
    assert_eq!(faces.file_reads(), 1);
}

#[test]
fn the_eager_function_inserts_what_it_reports() {
    let dir = TempDir::new("eager");
    dir.write("NotoSansKR-Regular.otf", b"OTTOkr!!");
    let mut env = FontEnvironment::bundled();
    let report = attach_cjk_faces(&mut env, &CjkSearch::new().with_addon_dir(&dir.0));
    assert_eq!(report.scripts.len(), COLLECTIONS.len());
    assert_eq!(
        env.cjk(CidCollection::Korea1).map(|f| f.label).as_deref(),
        Some("NotoSansKR-Regular.otf (add-on)")
    );
    assert!(env.cjk(CidCollection::Japan1).is_none());
}

#[test]
fn the_cache_crosses_threads() {
    fn shareable<T: Send + Sync + Clone + 'static>() {}
    shareable::<CjkFaces>();
    shareable::<CjkSearch>();
    shareable::<CjkAttachReport>();
}
