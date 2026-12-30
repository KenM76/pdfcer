//! CJK face discovery through the public API, the way a shell that builds a
//! fresh `FontEnvironment` per render uses it.

use std::path::PathBuf;

use pdfcer_host::cjk_fonts::{
    CjkFaces, CjkOrigin, CjkSearch, CjkSkipReason, addon_dir_in, attach_cjk_faces,
    system_candidates,
};
use pdfcer_render::{CidCollection, FontEnvironment};

/// A fresh application folder under the system temp folder, removed on drop.
struct AppDir(PathBuf);

impl AppDir {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("pdfcer-host-cjk-it-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(addon_dir_in(&dir)).expect("temp folder");
        Self(dir)
    }

    fn add_on(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = addon_dir_in(&self.0).join(name);
        std::fs::write(&path, bytes).expect("temp file");
        path
    }
}

impl Drop for AppDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn one_cache_serves_every_render_and_reads_each_file_once() {
    let app = AppDir::new("renders");
    let jp = app.add_on("NotoSansCJKjp-Regular.otf", b"OTTOjpjp");
    let faces = CjkFaces::new(CjkSearch::new().with_addon_dir(addon_dir_in(&app.0)));
    assert_eq!(faces.file_reads(), 0);

    let mut labels = Vec::new();
    for render in 0..3 {
        let mut env = FontEnvironment::bundled();
        faces.attach(&mut env);
        let face = env.cjk(CidCollection::Japan1).expect("the add-on face");
        labels.push(face.label);
        if render == 0 {
            // Later renders can only be served from the cache.
            std::fs::remove_file(&jp).expect("remove the face file");
        }
    }
    assert_eq!(labels, ["NotoSansCJKjp-Regular.otf (add-on)"; 3]);
    assert_eq!(faces.file_reads(), 1);

    let report = faces.report();
    let script = report.script(CidCollection::Japan1).expect("resolved");
    let chosen = script.chosen.as_ref().expect("chosen");
    assert_eq!(chosen.path, jp);
    assert_eq!(chosen.origin, CjkOrigin::AddOn);
    assert!(report.script(CidCollection::Korea1).is_none());
}

#[test]
fn an_over_cap_file_and_a_miss_are_reported_not_silent() {
    let app = AppDir::new("report");
    let big = app.add_on("NotoSansSC-Regular.otf", &[0u8; 32]);
    let search = CjkSearch::new()
        .with_addon_dir(addon_dir_in(&app.0))
        .with_max_face_bytes(8);
    let mut env = FontEnvironment::bundled();
    let report = attach_cjk_faces(&mut env, &search);

    assert!(env.cjk(CidCollection::Gb1).is_none());
    let sc = report.script(CidCollection::Gb1).expect("reported");
    assert!(sc.chosen.is_none());
    assert_eq!(sc.skipped.len(), 1);
    assert_eq!(sc.skipped[0].path, big);
    assert_eq!(
        sc.skipped[0].reason,
        CjkSkipReason::TooLarge {
            bytes: 32,
            limit: 8
        }
    );
    assert!(
        report
            .lines()
            .iter()
            .any(|l| l.contains("over the 8-byte limit"))
    );
}

#[test]
fn a_system_folder_serves_only_this_platforms_known_names() {
    let app = AppDir::new("system");
    let collection = CidCollection::Korea1;
    let names = system_candidates(collection);
    for name in names {
        std::fs::write(app.0.join(name), b"OTTOsyst").expect("temp file");
    }
    std::fs::write(app.0.join("unknown-kr.ttf"), b"OTTOnope").expect("temp file");
    let faces = CjkFaces::new(CjkSearch::new().with_system_dirs([app.0.clone()]));
    let label = faces.face(collection).map(|f| f.label);
    let expected = names.first().map(|name| format!("{name} (system)"));
    assert_eq!(label, expected);
}

#[test]
fn this_machines_search_never_fails_whatever_fonts_it_has() {
    let faces = CjkFaces::new(CjkSearch::for_this_machine());
    let report = faces.resolve_all();
    assert_eq!(report.scripts.len(), 4);
    for script in &report.scripts {
        let face = faces.face(script.collection);
        assert_eq!(
            face.map(|f| f.label),
            script.chosen.as_ref().map(|c| c.label.clone())
        );
    }
}
