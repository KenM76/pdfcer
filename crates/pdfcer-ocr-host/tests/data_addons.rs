//! In-process (data) add-ons: every file the engine reads is listed and
//! hashed (request X175).

#![cfg(feature = "ocrcer")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use pdfcer_core::ocr::addon_manifest::MANIFEST_FILE;
use pdfcer_core::ocr::addons::discover_ocr_models;
use pdfcer_core::ocr::engine_ocrcer::MODEL_FILE;
use pdfcer_ocr_host::{ProgramPolicy, RunnerError, check_runnable};

#[test]
fn a_manifest_that_omits_an_engine_file_is_refused() {
    let r = std::env::temp_dir().join(format!("pdfcer-ocr-data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    let dir = r.join("m");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(MODEL_FILE), b"not a model").unwrap();
    std::fs::write(dir.join(MANIFEST_FILE), "name = m\nengine = ocrcer\n").unwrap();
    let model = discover_ocr_models(&[r]).models.remove(0);
    let err = check_runnable(&model, ProgramPolicy::default()).unwrap_err();
    assert!(
        matches!(&err, RunnerError::Unlisted { files, .. } if files == MODEL_FILE),
        "{err}"
    );
}
