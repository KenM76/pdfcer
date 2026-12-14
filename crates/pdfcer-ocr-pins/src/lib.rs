//! The OCR model files a shell may download on the operator's request: URL,
//! SHA-256 and local name per file, plus the licence a fetched copy carries
//! and the add-on manifest to write beside it.
//!
//! Plain data with no network code, so every shell fetches the same measured
//! bytes from one list (`pdfcer-fetch` does the fetching). A file is pinned by
//! hash because the same model's copies on different hosts differ; see
//! pdfcer-core's `assets/models/ocrs/PROVENANCE.md`. Hugging Face URLs
//! name a commit, not a branch, so a pin cannot move.
//!
//! Re-exported as `pdfcer_core::ocr::models`; no dependencies, so the list
//! is readable without the engine.
//!
//! Every set is a flat folder. Engines absent from the list, and why, are in
//! `docs/core-api/` under "Downloadable OCR models".

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::arithmetic_side_effects
)]

/// One downloadable model file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct PinnedModelFile {
    /// The exact HTTPS URL to fetch.
    pub url: &'static str,
    /// Lowercase hex SHA-256 the downloaded bytes must equal.
    pub sha256: &'static str,
    /// The name to write it under, inside [`FetchableModels::folder`]; a bare
    /// file name, never a path.
    pub file_name: &'static str,
}

/// One downloadable model set and the terms it comes under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct FetchableModels {
    /// The add-on name its manifest declares (`ocr --ocr-model NAME`);
    /// unique in [`FETCHABLE_MODELS`].
    pub name: &'static str,
    /// The engine name, as `ocr --ocr-engine` takes it.
    pub engine: &'static str,
    /// The sub-folder of a model root the files go in; add-on discovery finds
    /// it there by its manifest, and for `ocrs` it is also the folder
    /// pdfcer-core's `ocr::models::resolve_model_dir` looks in.
    pub folder: &'static str,
    /// Human-readable label, as the manifest's `label`.
    pub label: &'static str,
    /// Comma-separated language tags, as the manifest's `languages`; empty
    /// when the set does not state them.
    pub languages: &'static str,
    /// The set's own version, as the manifest's `version`.
    pub version: &'static str,
    /// Every file the engine needs, all of which must be fetched.
    pub files: &'static [PinnedModelFile],
    /// SPDX licence identifier of the files.
    pub licence: &'static str,
    /// Where the licence text is published.
    pub licence_url: &'static str,
    /// Who made the files.
    pub creator: &'static str,
    /// Where they come from.
    pub source: &'static str,
    /// What redistributing a fetched copy obliges, in one sentence.
    pub obligation: &'static str,
}

impl FetchableModels {
    /// The attribution a shell shows once the files are fetched: licence,
    /// creator, source and obligation in one line. A fetched copy has no
    /// `PROVENANCE.md` beside it to carry it.
    #[must_use]
    pub fn attribution(&self) -> String {
        format!(
            "licence {} <{}>, creator {}, source {}. {}",
            self.licence, self.licence_url, self.creator, self.source, self.obligation
        )
    }

    /// The `pdfcer-ocr-model.txt` (decision 182) to write into
    /// [`Self::folder`] once every file has been fetched and verified, so
    /// that `OcrModel::verify` can re-check the folder later exactly as it
    /// checks an installed add-on. It carries a `sha256` line per file and
    /// the [`Self::attribution`] as a comment.
    ///
    /// ```
    /// let set = pdfcer_ocr_pins::fetchable_model("ocrcer").ok_or("not pinned")?;
    /// let manifest = set.manifest();
    /// assert!(manifest.lines().any(|l| l == "name = ocrcer"));
    /// assert_eq!(manifest.lines().filter(|l| l.starts_with("sha256 = ")).count(), set.files.len());
    /// # Ok::<(), &str>(())
    /// ```
    #[must_use]
    pub fn manifest(&self) -> String {
        let mut text = format!(
            "# pdfcer OCR model add-on manifest (decision 182), written on download.\n\
             # {}\n\
             name = {}\nengine = {}\nlabel = \"{}\"\n",
            self.attribution(),
            self.name,
            self.engine,
            self.label
        );
        if !self.languages.is_empty() {
            text.push_str(&format!("languages = {}\n", self.languages));
        }
        text.push_str(&format!(
            "version = {}\nlicence = {}\n",
            self.version, self.licence
        ));
        for f in self.files {
            text.push_str(&format!("sha256 = {} {}\n", f.file_name, f.sha256));
        }
        text
    }
}

/// The `ocrs` engine's weights. The detection file is served from this
/// repository's own copy at a fixed commit: the author's S3 bucket now refuses
/// every request, and the Hugging Face copy does not work with `ocrs` 0.12.2.
/// The recognition file is fine on Hugging Face.
const OCRS: FetchableModels = FetchableModels {
    name: "ocrs",
    engine: "ocrs",
    folder: "ocrs",
    label: "ocrs (Latin script)",
    languages: "en",
    version: "1",
    files: &[
        PinnedModelFile {
            url: "https://raw.githubusercontent.com/KenM76/pdfcer/4db298dc6dfc384b81d6981a32fbe36e71893db0/crates/pdfcer-core/assets/models/ocrs/text-detection.rten",
            sha256: "f15cfb56bd02c4bf478a20343986504a1f01e1665c2b3a0ad66340f054b1b5ca",
            file_name: "text-detection.rten",
        },
        PinnedModelFile {
            url: "https://huggingface.co/robertknight/ocrs/resolve/main/text-rec-checkpoint-s52qdbqt.rten",
            sha256: "606d9a0414c6b73c99df75b707c11c70d1c8b12e1d4f900922e185fc37bfca65",
            file_name: "text-rec-checkpoint.rten",
        },
    ],
    licence: "CC-BY-SA-4.0",
    licence_url: "https://creativecommons.org/licenses/by-sa/4.0/",
    creator: "Robert Knight",
    source: "the ocrs project",
    obligation: "Redistributing these files carries that licence's attribution and share-alike terms",
};

/// PaddlePaddle's own PP-OCRv5 mobile exports with the Latin recogniser
/// (English and French), the set pdfcer-gui bundles. Taken as published: the
/// opset-7 recogniser is upgraded on load (`ocr::onnx_upgrade`) and the
/// dictionary is read from `inference.yml`.
const PADDLE_LATIN: FetchableModels = FetchableModels {
    name: "ppocrv5-latin",
    engine: "paddle",
    folder: "ppocrv5-latin",
    label: "PP-OCRv5 Latin (English, French)",
    languages: "en, fr",
    version: "5",
    files: &[
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx/resolve/e6f4fa85f00e168c862bc462aebca69eef9b3d3d/inference.onnx",
            sha256: "a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d",
            file_name: "det.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f/inference.onnx",
            sha256: "7888113072263cb471b93f66dd5e2ad70548dc526fa1ace760d0d973dd121498",
            file_name: "rec.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f/inference.yml",
            sha256: "0bbe984570f597af3638e50bdf2e8276f3ab26a61966096538b3b0d1849f5c84",
            file_name: "inference.yml",
        },
    ],
    licence: "Apache-2.0",
    licence_url: "https://www.apache.org/licenses/LICENSE-2.0",
    creator: "the PaddleOCR authors (PaddlePaddle)",
    source: "Hugging Face PaddlePaddle/PP-OCRv5_mobile_det_onnx and latin_PP-OCRv5_mobile_rec_onnx",
    obligation: "Redistributing these files carries that licence's copy-of-licence and notice terms",
};

/// The PP-OCRv4 Chinese + English set the pdfcer portable folder bundles,
/// byte-identical to `crates/pdfcer-core/assets/models/paddle/`; the
/// dictionary is embedded in `rec.onnx`.
const PADDLE_CH_EN: FetchableModels = FetchableModels {
    name: "ppocrv4-ch-en",
    engine: "paddle",
    folder: "ppocrv4-ch-en",
    label: "PP-OCRv4 Chinese + English",
    languages: "zh, en",
    version: "4",
    files: &[
        PinnedModelFile {
            url: "https://huggingface.co/SWHL/RapidOCR/resolve/1cfba2e90fc938db55889873735088de210cc173/PP-OCRv4/ch_PP-OCRv4_det_infer.onnx",
            sha256: "d2a7720d45a54257208b1e13e36a8479894cb74155a5efe29462512d42f49da9",
            file_name: "det.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/SWHL/RapidOCR/resolve/1cfba2e90fc938db55889873735088de210cc173/PP-OCRv4/ch_PP-OCRv4_rec_infer.onnx",
            sha256: "48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b",
            file_name: "rec.onnx",
        },
    ],
    licence: "Apache-2.0",
    licence_url: "https://www.apache.org/licenses/LICENSE-2.0",
    creator: "the PaddleOCR authors (PaddlePaddle), ONNX conversion by the RapidOCR authors",
    source: "Hugging Face SWHL/RapidOCR",
    obligation: "Redistributing these files carries that licence's copy-of-licence and notice terms",
};

/// OCRcer's recogniser, from its own release; the hash is the
/// `model-sha256` recorded in `vendor/ocrcer-core/VENDORED`, so the download
/// is the model the vendored reader was synced with.
const OCRCER: FetchableModels = FetchableModels {
    name: "ocrcer",
    engine: "ocrcer",
    folder: "ocrcer",
    label: "OCRcer v0.1.0 (Latin script)",
    languages: "",
    version: "0.1.0",
    files: &[PinnedModelFile {
        url: "https://github.com/KenM76/ocrcer/releases/download/v0.1.0/ocrcer.ocrw",
        sha256: "1aed06b27ca842fb1fe922849ac5929adf278c95a38bf3eda251ccc0adb5cd04",
        file_name: "ocrcer.ocrw",
    }],
    licence: "MIT",
    licence_url: "https://github.com/KenM76/ocrcer/blob/main/LICENSE",
    creator: "Ken Mantle (the OCRcer project)",
    source: "the OCRcer v0.1.0 release",
    obligation: "Redistributing this file carries that licence's copyright-notice term",
};

/// PaddlePaddle's own PP-OCRv6 tiny detector and recogniser, as published
/// (Apache-2.0). The recogniser's dictionary is read from its
/// `inference.yml`; the detector's `det.yml` supplies its post-processing
/// thresholds.
const PADDLE_V6_TINY: FetchableModels = FetchableModels {
    name: "ppocrv6-tiny",
    engine: "paddle",
    folder: "ppocrv6-tiny",
    label: "PP-OCRv6 tiny (multilingual)",
    languages: "",
    version: "6",
    files: &[
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c/inference.onnx",
            sha256: "193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8",
            file_name: "det.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c/inference.yml",
            sha256: "3ac018be6f97499a08faa3bbdeb33640968d9307f6736d152902747a9f259593",
            file_name: "det.yml",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx/resolve/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30/inference.onnx",
            sha256: "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6",
            file_name: "rec.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx/resolve/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30/inference.yml",
            sha256: "66170210bad538e83fff3c4a3867e547d6bf20b50d64b20347c4b913f3034ea1",
            file_name: "inference.yml",
        },
    ],
    licence: "Apache-2.0",
    licence_url: "https://www.apache.org/licenses/LICENSE-2.0",
    creator: "the PaddleOCR authors (PaddlePaddle)",
    source: "Hugging Face PaddlePaddle/PP-OCRv6_tiny_det_onnx and PP-OCRv6_tiny_rec_onnx",
    obligation: "Redistributing these files carries that licence's copy-of-licence and notice terms",
};

/// PaddlePaddle's own PP-OCRv6 small detector and recogniser, as published
/// (Apache-2.0). The recogniser's dictionary is read from its
/// `inference.yml`; the detector's `det.yml` supplies its post-processing
/// thresholds.
const PADDLE_V6_SMALL: FetchableModels = FetchableModels {
    name: "ppocrv6-small",
    engine: "paddle",
    folder: "ppocrv6-small",
    label: "PP-OCRv6 small (multilingual)",
    languages: "",
    version: "6",
    files: &[
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/28fe5895c24fd108c19eb3e8479f4ab385fbfc62/inference.onnx",
            sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
            file_name: "det.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_det_onnx/resolve/28fe5895c24fd108c19eb3e8479f4ab385fbfc62/inference.yml",
            sha256: "193f435274bf9f0b5f71a929bbfbcf148282df7e633b34e7c373e8f44741b516",
            file_name: "det.yml",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
            sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
            file_name: "rec.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.yml",
            sha256: "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1",
            file_name: "inference.yml",
        },
    ],
    licence: "Apache-2.0",
    licence_url: "https://www.apache.org/licenses/LICENSE-2.0",
    creator: "the PaddleOCR authors (PaddlePaddle)",
    source: "Hugging Face PaddlePaddle/PP-OCRv6_small_det_onnx and PP-OCRv6_small_rec_onnx",
    obligation: "Redistributing these files carries that licence's copy-of-licence and notice terms",
};

/// PaddlePaddle's own PP-OCRv6 medium detector and recogniser, as published
/// (Apache-2.0). The recogniser's dictionary is read from its
/// `inference.yml`; the detector's `det.yml` supplies its post-processing
/// thresholds.
const PADDLE_V6_MEDIUM: FetchableModels = FetchableModels {
    name: "ppocrv6-medium",
    engine: "paddle",
    folder: "ppocrv6-medium",
    label: "PP-OCRv6 medium (multilingual)",
    languages: "",
    version: "6",
    files: &[
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_medium_det_onnx/resolve/61323801669c338b7891481ec7bac61ce31b576a/inference.onnx",
            sha256: "eb13b44b25bb36f89528b68720af8a61d9cf381176107f465db1757b65d086e1",
            file_name: "det.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_medium_det_onnx/resolve/61323801669c338b7891481ec7bac61ce31b576a/inference.yml",
            sha256: "7298d5ead546584af2504d03355f881ac7a7bc0eb1e282d3e159277c1d0af871",
            file_name: "det.yml",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_medium_rec_onnx/resolve/50c7eacafc52fa7bcf4194e8cd08e46f8558504b/inference.onnx",
            sha256: "9c09abf0957f7968c7586464b7397b84ad2387a0497a351af40e9acc71b673ba",
            file_name: "rec.onnx",
        },
        PinnedModelFile {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_medium_rec_onnx/resolve/50c7eacafc52fa7bcf4194e8cd08e46f8558504b/inference.yml",
            sha256: "991b700facf5b50a7de193468207d5f4255b538dde0d312ae3b7c7a9b6873129",
            file_name: "inference.yml",
        },
    ],
    licence: "Apache-2.0",
    licence_url: "https://www.apache.org/licenses/LICENSE-2.0",
    creator: "the PaddleOCR authors (PaddlePaddle)",
    source: "Hugging Face PaddlePaddle/PP-OCRv6_medium_det_onnx and PP-OCRv6_medium_rec_onnx",
    obligation: "Redistributing these files carries that licence's copy-of-licence and notice terms",
};

/// Every downloadable model set, in the order a shell lists them. The first
/// set for an engine is the one [`fetchable_models`] answers.
pub const FETCHABLE_MODELS: &[FetchableModels] = &[
    OCRS,
    PADDLE_LATIN,
    PADDLE_CH_EN,
    PADDLE_V6_TINY,
    PADDLE_V6_SMALL,
    PADDLE_V6_MEDIUM,
    OCRCER,
];

/// The first downloadable model set for `engine` (`ocr --ocr-engine`
/// spelling), or `None` when that engine has none.
#[must_use]
pub fn fetchable_models(engine: &str) -> Option<&'static FetchableModels> {
    FETCHABLE_MODELS.iter().find(|m| m.engine == engine)
}

/// The downloadable model set whose manifest name is `name`, or `None`.
#[must_use]
pub fn fetchable_model(name: &str) -> Option<&'static FetchableModels> {
    FETCHABLE_MODELS.iter().find(|m| m.name == name)
}
