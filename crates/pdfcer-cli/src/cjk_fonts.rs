//! Finding a face for text in a non-embedded Chinese, Japanese or Korean
//! font (decision 240). The engine never looks for fonts; this shell hands
//! it a lazy per-collection loader ([`attach`]) that tries, in order:
//!
//! 1. `<executable's folder>/fonts/cjk/`: the first `.otf`/`.ttf`/`.ttc`
//!    (by file name) whose name carries the collection's language marker
//!    (`jp`, `sc`, `tc`, `kr`, e.g. `NotoSansCJKjp-Regular.otf`,
//!    `NotoSansSC-Regular.otf`);
//! 2. a known font of the operating system's font folders (Windows only:
//!    MS Gothic / Yu Gothic, Microsoft YaHei / SimSun, Microsoft JhengHei /
//!    MingLiU, Malgun Gothic / Batang).
//!
//! A `.ttc` collection is read at its first face. The face actually used is
//! named in the render notes as `<font> -> <label>`; nothing found leaves the
//! engine's Latin floor, also disclosed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdfcer_render::{CidCollection, CjkFace, FontData, FontEnvironment};

/// The add-on folder, relative to the executable's folder.
const ADDON_DIR: &str = "fonts/cjk";

/// A font file larger than this is not read (the largest Windows CJK
/// collection is about 20 MB).
const MAX_FACE_BYTES: u64 = 64 * 1024 * 1024;

/// Install the lazy CJK face loader on `env`.
pub(crate) fn attach(env: &mut FontEnvironment) {
    let addon = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(ADDON_DIR)));
    env.set_cjk_loader(Arc::new(move |c| {
        addon
            .as_deref()
            .and_then(|dir| addon_face(dir, c))
            .or_else(|| system_face(c))
    }));
}

/// The language markers an add-on file name carries for `c`.
fn markers(c: CidCollection) -> &'static [&'static str] {
    match c {
        CidCollection::Japan1 => &["jp", "ja"],
        CidCollection::Gb1 => &["sc", "cn", "hans"],
        CidCollection::Cns1 => &["tc", "tw", "hk", "hant"],
        CidCollection::Korea1 => &["kr", "ko"],
        _ => &[],
    }
}

/// Whether the file stem `stem` names a face for `c`: one of its
/// non-alphanumeric-separated words is a marker, or ends in `cjk`, `sans`,
/// `serif` or `han` followed by a marker.
fn names_collection(stem: &str, c: CidCollection) -> bool {
    let stem = stem.to_ascii_lowercase();
    stem.split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|word| {
            markers(c).iter().any(|m| {
                word == *m
                    || ["cjk", "sans", "serif", "han"]
                        .iter()
                        .any(|p| word.ends_with(&format!("{p}{m}")))
            })
        })
}

fn addon_face(dir: &Path, c: CidCollection) -> Option<CjkFace> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| is_font_file(p))
        .filter(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| names_collection(s, c))
        })
        .collect();
    files.sort();
    files.iter().find_map(|p| read_face(p, "add-on"))
}

fn is_font_file(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["otf", "ttf", "ttc"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}

/// The OS font files tried for `c`, most preferred first.
fn system_candidates(c: CidCollection) -> &'static [&'static str] {
    if !cfg!(windows) {
        return &[];
    }
    match c {
        CidCollection::Japan1 => &["msgothic.ttc", "YuGothM.ttc", "msmincho.ttc"],
        CidCollection::Gb1 => &["msyh.ttc", "simsun.ttc", "simhei.ttf"],
        CidCollection::Cns1 => &["msjh.ttc", "mingliu.ttc"],
        CidCollection::Korea1 => &["malgun.ttf", "batang.ttc", "gulim.ttc"],
        _ => &[],
    }
}

fn system_face(c: CidCollection) -> Option<CjkFace> {
    let folders = crate::settings::system_font_folders();
    system_candidates(c).iter().find_map(|name| {
        folders
            .iter()
            .find_map(|dir| read_face(&dir.join(name), "system"))
    })
}

/// The face at `path`, labelled `<file name> (<origin>)`, when it is a
/// readable font of at most [`MAX_FACE_BYTES`].
fn read_face(path: &Path, origin: &str) -> Option<CjkFace> {
    let len = std::fs::metadata(path).ok()?.len();
    if !(4..=MAX_FACE_BYTES).contains(&len) {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let name = path.file_name()?.to_string_lossy();
    Some(CjkFace::new(
        format!("{name} ({origin})"),
        FontData::new(bytes),
    ))
}

/// The note for characters a substitute face (a CJK face or a bundled one)
/// had no glyph for; the face itself is named in the faces notes.
pub(crate) fn report_missing(d: &pdfcer_render::Diagnostics) {
    if d.glyphs_missing_from_substitute > 0 {
        eprintln!(
            "pdfcer: note: {} character(s) had no glyph in the substitute face drawing their font \
and were drawn as .notdef or omitted",
            d.glyphs_missing_from_substitute
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test assertions
mod tests {
    use super::*;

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
    fn add_on_folder_wins_and_is_labelled() {
        let dir = std::env::temp_dir().join(format!("pdfcer-cjk-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("NotoSansCJKkr-Regular.otf"), b"OTTOxxxx").unwrap();
        std::fs::write(dir.join("NotoSansCJKjp-Regular.otf"), b"OTTOyyyy").unwrap();
        let face = addon_face(&dir, CidCollection::Japan1).map(|f| f.label);
        assert_eq!(face.as_deref(), Some("NotoSansCJKjp-Regular.otf (add-on)"));
        assert!(addon_face(&dir, CidCollection::Gb1).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
