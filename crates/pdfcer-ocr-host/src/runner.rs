//! One entry point for every model kind: [`OcrRunner::load`] takes a
//! discovered model and returns a recogniser, in-process or program.

use pdfcer_core::ocr::addon_manifest::AddonKind;
use pdfcer_core::ocr::addons::{HeldFiles, MAX_VERIFY_BYTES, OcrModel, VerifyError};
use pdfcer_core::ocr::upscale::{Upscale, upscale_grey};
use pdfcer_core::ocr::{OcrPage, RecognizedWord};

use crate::dictionaries::Dictionaries;
use crate::program::{ProgramEngine, ProgramError, ProgramPolicy, program_status};
use crate::tesseract;

/// What every page is read with.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RunOptions {
    /// Language codes for engines that take them (Tesseract's `eng+deu`).
    /// In-process engines ignore it.
    pub languages: String,
    /// The raster's resolution, for engines that take it.
    pub dpi: f32,
    /// Whether program add-ons may run.
    pub policy: ProgramPolicy,
    /// Which word lists recognition may use; see [`Dictionaries`] for what
    /// each engine does with them.
    pub dictionaries: Dictionaries,
    /// Read the page region by region with the layout model
    /// (`paddle-vl` only; its add-on folder must hold `layout.onnx`).
    pub layout: bool,
    /// Enlarge each page raster before recognition; words are mapped back
    /// to the raster the caller passed. `None` reads it as given. Not for
    /// `paddle-vl`, which resizes every region to its model's own size.
    pub upscale: Option<Upscale>,
}

impl RunOptions {
    /// Options with [`ProgramPolicy::Allow`].
    #[must_use]
    pub fn new(languages: impl Into<String>, dpi: f32) -> Self {
        Self {
            languages: languages.into(),
            dpi,
            policy: ProgramPolicy::Allow,
            dictionaries: Dictionaries::default(),
            layout: false,
            upscale: None,
        }
    }

    /// These options reading by layout when `layout` is set.
    #[must_use]
    pub fn with_layout(mut self, layout: bool) -> Self {
        self.layout = layout;
        self
    }

    /// These options enlarging each page by `upscale` before recognition.
    #[must_use]
    pub fn with_upscale(mut self, upscale: Option<Upscale>) -> Self {
        self.upscale = upscale;
        self
    }

    /// These options with `dictionaries`.
    #[must_use]
    pub fn with_dictionaries(mut self, dictionaries: Dictionaries) -> Self {
        self.dictionaries = dictionaries;
        self
    }
}

/// Why a model cannot be loaded or run.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RunnerError {
    /// A data model for an engine this build lacks (or does not know).
    #[error("OCR model `{name}` is for the `{engine}` engine, which this build does not have")]
    EngineNotInBuild {
        /// The model.
        name: String,
        /// The engine token.
        engine: String,
    },
    /// A data model that lacks a file its engine needs.
    #[error("OCR model `{name}` in {folder} lacks one of {needs}")]
    MissingFile {
        /// The model.
        name: String,
        /// Its folder, for display.
        folder: String,
        /// The required files, comma-separated.
        needs: String,
    },
    /// A data model whose manifest lists no SHA-256 for files its engine
    /// reads.
    #[error(
        "OCR model `{name}`: its manifest lists no SHA-256 for {files}, which the engine reads; add them, or the files are not loaded"
    )]
    Unlisted {
        /// The model.
        name: String,
        /// The unlisted files, comma-separated.
        files: String,
    },
    /// A Tesseract add-on that is not `kind = program`.
    #[error(
        "OCR model `{name}` is for `tesseract`, which runs as a program; its manifest needs `kind = program`"
    )]
    NeedsProgramKind {
        /// The model.
        name: String,
    },
    /// A data model whose hashed files do not match.
    #[error(
        "OCR model `{name}` refused: {source}. Reinstall the add-on, or delete its folder to uninstall it"
    )]
    Verify {
        /// The model.
        name: String,
        /// The file at fault.
        #[source]
        source: VerifyError,
    },
    /// The engine cannot honour the requested word lists.
    #[error("OCR model `{name}` ({engine}) cannot use {requested}: {why}")]
    DictionariesUnsupported {
        /// The model.
        name: String,
        /// The engine token.
        engine: String,
        /// The request, as [`Dictionaries`] displays it.
        requested: String,
        /// Why not.
        why: &'static str,
    },
    /// Layout reading was asked of an engine without a layout model.
    #[error("OCR model `{name}` ({engine}) cannot read by layout; only `paddle-vl` can")]
    LayoutUnsupported {
        /// The model.
        name: String,
        /// The engine token.
        engine: String,
    },
    /// Upscaling was asked of an engine that resizes its own input.
    #[error("OCR model `{name}` ({engine}) resizes every region itself; upscaling does not apply")]
    UpscaleUnsupported {
        /// The model.
        name: String,
        /// The engine token.
        engine: String,
    },
    /// The page raster could not be enlarged.
    #[error("cannot upscale the page: {0}")]
    Upscale(#[from] pdfcer_core::ocr::upscale::UpscaleError),
    /// A program add-on refused or failed.
    #[error(transparent)]
    Program(#[from] ProgramError),
    /// The engine refused its model files or failed on a page.
    #[error("{0}")]
    Engine(String),
}

/// Whether `model` can run in this build under `policy`, without loading
/// it or hashing anything: the check a model list or drop-down makes.
///
/// # Errors
///
/// The [`RunnerError`] to show beside the model.
pub fn check_runnable(model: &OcrModel, policy: ProgramPolicy) -> Result<(), RunnerError> {
    if model.kind() == AddonKind::Program {
        program_status(model, policy).map_err(ProgramError::from)?;
        return Ok(());
    }
    if model.engine == tesseract::ENGINE {
        return Err(RunnerError::NeedsProgramKind {
            name: model.name.clone(),
        });
    }
    let needs = data_files(&model.engine).ok_or_else(|| RunnerError::EngineNotInBuild {
        name: model.name.clone(),
        engine: model.engine.clone(),
    })?;
    if !model.has_files(&needs) {
        return Err(RunnerError::MissingFile {
            name: model.name.clone(),
            folder: model.folder.display().to_string(),
            needs: needs.join(", "),
        });
    }
    check_listed(model, false)
}

/// With a manifest, every file the engine will read (with the layout model
/// when `layout`) must be listed with a SHA-256. A folder without one loads
/// unchecked, and [`OcrRunner::files_verified`] says 0.
fn check_listed(model: &OcrModel, layout: bool) -> Result<(), RunnerError> {
    if model.manifest.is_none() {
        return Ok(());
    }
    let mut reads = data_files(&model.engine).unwrap_or_default();
    reads.extend(
        optional_files(&model.engine, layout)
            .into_iter()
            .filter(|f| std::fs::symlink_metadata(model.file_path(f)).is_ok()),
    );
    let unlisted = model.unlisted(&reads);
    if unlisted.is_empty() {
        return Ok(());
    }
    Err(RunnerError::Unlisted {
        name: model.name.clone(),
        files: unlisted.join(", "),
    })
}

/// Files an engine reads when they are present.
fn optional_files(engine: &str, layout: bool) -> Vec<&'static str> {
    match engine {
        #[cfg(feature = "paddle")]
        "paddle" => {
            use pdfcer_core::ocr::engine_paddle::{DETECTION_CONFIG, DICTIONARY, INFERENCE_CONFIG};
            vec![DICTIONARY, INFERENCE_CONFIG, DETECTION_CONFIG]
        }
        #[cfg(feature = "ocr-vl")]
        "paddle-vl" if layout => vec![pdfcer_core::ocr::engine_layout::LAYOUT_MODEL],
        _ => {
            let _ = layout;
            Vec::new()
        }
    }
}

/// Whether `model` can honour `options`, without loading it or hashing
/// anything: the check an options dialog makes while the operator chooses.
/// [`OcrRunner::load`] makes it first, so the same sentence comes back
/// either way. It says nothing about the model itself; pair it with
/// [`check_runnable`].
///
/// - Data models: no engine takes user word lists, and `paddle-vl`'s
///   language model cannot be turned off.
/// - Program models: the requested languages' data and any user word files
///   must be readable.
/// - Layout reading needs the `paddle-vl` engine and the layout model
///   (`layout.onnx`) in its folder.
///
/// # Errors
///
/// [`RunnerError::DictionariesUnsupported`], [`RunnerError::LayoutUnsupported`],
/// [`RunnerError::MissingFile`] (no layout model) or [`RunnerError::Program`]
/// (missing language data, unreadable word file).
pub fn check_options(model: &OcrModel, options: &RunOptions) -> Result<(), RunnerError> {
    if model.kind() == AddonKind::Program {
        crate::program::check_program_options(model, options)?;
    } else {
        check_dictionaries(model, &options.dictionaries)?;
    }
    if model.engine == "paddle-vl" && options.upscale.is_some_and(|u| !u.is_identity()) {
        return Err(RunnerError::UpscaleUnsupported {
            name: model.name.clone(),
            engine: model.engine.clone(),
        });
    }
    if !options.layout {
        return Ok(());
    }
    if model.engine != "paddle-vl" {
        return Err(RunnerError::LayoutUnsupported {
            name: model.name.clone(),
            engine: model.engine.clone(),
        });
    }
    // Without `ocr-vl` the engine itself is absent: `check_runnable` says so.
    #[cfg(feature = "ocr-vl")]
    {
        use pdfcer_core::ocr::engine_layout::LAYOUT_MODEL;
        if !model.has_files(&[LAYOUT_MODEL]) {
            return Err(RunnerError::MissingFile {
                name: model.name.clone(),
                folder: model.folder.display().to_string(),
                needs: LAYOUT_MODEL.to_owned(),
            });
        }
    }
    Ok(())
}

/// Refuse word lists an in-process engine cannot honour: none of them takes
/// user words, and PaddleOCR-VL's language model cannot be turned off.
fn check_dictionaries(model: &OcrModel, dictionaries: &Dictionaries) -> Result<(), RunnerError> {
    let why = if !dictionaries.user_words().is_empty() {
        Some("this engine takes no word list")
    } else if !dictionaries.uses_builtin() && model.engine == "paddle-vl" {
        Some("its language model cannot be turned off")
    } else {
        None
    };
    match why {
        Some(why) => Err(RunnerError::DictionariesUnsupported {
            name: model.name.clone(),
            engine: model.engine.clone(),
            requested: dictionaries.to_string(),
            why,
        }),
        None => Ok(()),
    }
}

/// The files an in-process engine needs, or `None` when it is not built.
fn data_files(engine: &str) -> Option<Vec<&'static str>> {
    match engine {
        #[cfg(feature = "ocrs")]
        "ocrs" => {
            use pdfcer_core::ocr::engine_ocrs::{DETECTION_MODEL, RECOGNITION_MODEL};
            Some(vec![DETECTION_MODEL, RECOGNITION_MODEL])
        }
        #[cfg(feature = "ocrcer")]
        "ocrcer" => Some(vec![pdfcer_core::ocr::engine_ocrcer::MODEL_FILE]),
        #[cfg(feature = "paddle")]
        "paddle" => {
            use pdfcer_core::ocr::engine_paddle::{DETECTION_MODEL, RECOGNITION_MODEL};
            Some(vec![DETECTION_MODEL, RECOGNITION_MODEL])
        }
        #[cfg(feature = "ocr-vl")]
        "paddle-vl" => Some(pdfcer_core::ocr::engine_paddle_vl::REQUIRED_FILES.to_vec()),
        _ => None,
    }
}

/// A loaded recogniser for one model.
pub struct OcrRunner {
    inner: Inner,
    files_verified: usize,
    upscale: Option<Upscale>,
    /// [`RunOptions::dpi`], for a page read without one.
    #[cfg(feature = "ocr-vl")]
    dpi: Option<f32>,
}

enum Inner {
    Program(ProgramEngine),
    #[cfg(feature = "ocrs")]
    Ocrs(pdfcer_core::ocr::engine_ocrs::OcrsEngine),
    #[cfg(feature = "ocrcer")]
    Ocrcer(Box<pdfcer_core::ocr::engine_ocrcer::OcrcerEngine>),
    #[cfg(feature = "paddle")]
    Paddle(Box<pdfcer_core::ocr::engine_paddle::PaddleEngine>),
    /// The engine, its layout model when reading by layout, and the last
    /// page's reading, kept for the disclosure.
    #[cfg(feature = "ocr-vl")]
    PaddleVl(
        Box<pdfcer_core::ocr::engine_paddle_vl::PaddleVlEngine>,
        Option<Box<pdfcer_core::ocr::engine_layout::LayoutEngine>>,
        std::sync::Mutex<crate::disclosure::VlLast>,
    ),
}

impl std::fmt::Debug for OcrRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.inner {
            Inner::Program(p) => f.debug_tuple("OcrRunner").field(p).finish(),
            #[cfg(feature = "ocrs")]
            Inner::Ocrs(_) => f.write_str("OcrRunner(ocrs)"),
            #[cfg(feature = "ocrcer")]
            Inner::Ocrcer(_) => f.write_str("OcrRunner(ocrcer)"),
            #[cfg(feature = "paddle")]
            Inner::Paddle(_) => f.write_str("OcrRunner(paddle)"),
            #[cfg(feature = "ocr-vl")]
            Inner::PaddleVl(..) => f.write_str("OcrRunner(paddle-vl)"),
        }
    }
}

impl OcrRunner {
    /// Load `model`: hash its listed files through handles held open, load
    /// its engine in-process from those files, then check that none moved
    /// (see `pdfcer_core::ocr::addons::HeldFiles`); or prepare its program.
    ///
    /// # Errors
    ///
    /// [`RunnerError`] naming the refusal, the changed file or the engine's
    /// complaint.
    pub fn load(model: &OcrModel, options: &RunOptions) -> Result<Self, RunnerError> {
        // An option the engine cannot honour is the operator's to fix, so
        // it is reported before anything about the folder.
        check_options(model, options)?;
        check_runnable(model, options.policy)?;
        if model.kind() == AddonKind::Program {
            let engine = ProgramEngine::from_model(model, options)?;
            return Ok(Self {
                upscale: options.upscale,
                ..Self::from_program(engine)
            });
        }
        check_listed(model, options.layout)?;
        let refused = |source| RunnerError::Verify {
            name: model.name.clone(),
            source,
        };
        let mut held = model
            .hold_verified(&mut { MAX_VERIFY_BYTES }, true)
            .map_err(refused)?;
        let inner = load_data(model, options.layout, &mut held)?;
        held.recheck().map_err(refused)?;
        Ok(Self {
            inner,
            files_verified: held.len(),
            upscale: options.upscale,
            #[cfg(feature = "ocr-vl")]
            dpi: Some(options.dpi),
        })
    }

    /// Wrap a program prepared some other way (e.g.
    /// [`ProgramEngine::from_operator_folder`]).
    #[must_use]
    pub fn from_program(engine: ProgramEngine) -> Self {
        Self {
            inner: Inner::Program(engine),
            files_verified: 0,
            upscale: None,
            #[cfg(feature = "ocr-vl")]
            dpi: None,
        }
    }

    /// Enlarge each page by `upscale` before recognition, as
    /// [`RunOptions::upscale`] does for [`Self::load`].
    ///
    /// # Errors
    ///
    /// [`RunnerError::UpscaleUnsupported`] for `paddle-vl`.
    pub fn set_upscale(&mut self, upscale: Option<Upscale>) -> Result<(), RunnerError> {
        #[cfg(feature = "ocr-vl")]
        if matches!(self.inner, Inner::PaddleVl(..)) && upscale.is_some_and(|u| !u.is_identity()) {
            return Err(RunnerError::UpscaleUnsupported {
                name: "paddle-vl".to_owned(),
                engine: "paddle-vl".to_owned(),
            });
        }
        self.upscale = upscale;
        Ok(())
    }

    /// The enlargement applied before recognition, if any.
    #[must_use]
    pub fn upscale(&self) -> Option<Upscale> {
        self.upscale
    }

    /// How many of a data model's files [`OcrRunner::load`] checked against
    /// its manifest's SHA-256 lines; 0 for a bare folder or a program (whose
    /// hashed files are [`ProgramEngine::source`]'s to report).
    #[must_use]
    pub fn files_verified(&self) -> usize {
        self.files_verified
    }

    /// The program, when this runner starts one.
    #[must_use]
    pub fn as_program(&self) -> Option<&ProgramEngine> {
        match &self.inner {
            Inner::Program(p) => Some(p),
            // Unreachable when no in-process engine feature is enabled.
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }

    /// Recognise an 8-bit greyscale image (row-major, top-down). Words are
    /// in image pixels, y-down; `pdfcer_core::ocr::words_to_page_space_on`
    /// maps them onto the page.
    ///
    /// # Errors
    ///
    /// [`RunnerError::Program`], [`RunnerError::Engine`] or
    /// [`RunnerError::Upscale`].
    pub fn recognize(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<Vec<RecognizedWord>, RunnerError> {
        self.recognize_page(width, height, pixels, None)
            .map(|page| page.words)
    }

    /// [`Self::recognize`] for an image rasterised at `dpi`. A program engine
    /// is told `dpi` for this page instead of [`RunOptions`]' resolution;
    /// `paddle-vl` with layout reads tables at a fixed resolution
    /// (`vl_page::TABLE_DPI`) worked out from it. The other in-process
    /// engines ignore it.
    ///
    /// # Errors
    ///
    /// As [`Self::recognize`].
    pub fn recognize_at(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        dpi: f32,
    ) -> Result<Vec<RecognizedWord>, RunnerError> {
        self.recognize_page(width, height, pixels, Some(dpi))
            .map(|page| page.words)
    }

    /// [`Self::recognize`] (`dpi` `None`) or [`Self::recognize_at`] as an
    /// [`OcrPage`]: a program engine (Tesseract) fills `lines` and `blocks`
    /// with its own lines and paragraphs; every other engine leaves them
    /// empty, so the layer writer infers them. Words are image pixels,
    /// y-down; `pdfcer_core::ocr::words_to_page_space_on` keeps their order,
    /// so the indices stay valid after mapping.
    ///
    /// With an upscale set, the engine reads the enlarged raster (a program
    /// is told the resolution times the actual ratio) and the words come
    /// back in the caller's raster's pixels.
    ///
    /// # Errors
    ///
    /// As [`Self::recognize`].
    pub fn recognize_page(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        dpi: Option<f32>,
    ) -> Result<OcrPage, RunnerError> {
        let Some(upscale) = self.upscale.filter(|u| !u.is_identity()) else {
            return self.read_page(width, height, pixels, dpi);
        };
        let up = upscale_grey(width, height, pixels, upscale)?;
        #[allow(clippy::cast_possible_truncation)] // a ratio <= 4
        let ratio = up.scale_x as f32;
        let dpi = match self.as_program() {
            Some(p) => Some(dpi.unwrap_or_else(|| p.load_dpi()) * ratio),
            None => dpi.map(|d| d * ratio),
        };
        let mut page = self.read_page(up.width, up.height, &up.pixels, dpi)?;
        up.map_back(&mut page.words);
        Ok(page)
    }

    fn read_page(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        dpi: Option<f32>,
    ) -> Result<OcrPage, RunnerError> {
        if let Some(p) = self.as_program() {
            return Ok(p.recognize_page(width, height, pixels, dpi)?);
        }
        #[cfg(feature = "ocr-vl")]
        if let Inner::PaddleVl(e, layout, last) = &self.inner {
            return read_vl(
                e,
                layout.as_deref(),
                last,
                width,
                height,
                pixels,
                dpi.or(self.dpi),
            );
        }
        Ok(OcrPage {
            words: self.in_process(width, height, pixels)?,
            confidence_available: self.reports_confidence(),
            ..OcrPage::default()
        })
    }

    #[allow(unused_variables)] // every engine arm is feature-gated
    fn in_process(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<Vec<RecognizedWord>, RunnerError> {
        #[cfg(any(feature = "ocrs", feature = "ocrcer", feature = "paddle"))]
        use pdfcer_core::ocr::OcrEngine as _;
        match &self.inner {
            #[cfg(feature = "ocrs")]
            Inner::Ocrs(e) => e
                .recognize(width, height, pixels)
                .map_err(|e| RunnerError::Engine(e.to_string())),
            #[cfg(feature = "ocrcer")]
            Inner::Ocrcer(e) => e
                .recognize(width, height, pixels)
                .map_err(|e| RunnerError::Engine(e.to_string())),
            #[cfg(feature = "paddle")]
            Inner::Paddle(e) => e
                .recognize(width, height, pixels)
                .map_err(|e| RunnerError::Engine(e.to_string())),
            // Program and paddle-vl are read before this is reached.
            #[allow(unreachable_patterns)]
            _ => Err(RunnerError::Engine("no in-process engine".to_owned())),
        }
    }

    /// Which word lists recognition uses, for the run report: Tesseract's
    /// as requested, the in-process engines' none.
    #[must_use]
    pub fn dictionary_note(&self) -> String {
        match &self.inner {
            Inner::Program(p) => p.dictionary_note(),
            #[cfg(feature = "ocr-vl")]
            Inner::PaddleVl(..) => {
                "no word lists; the vision-language model's own language model applies".to_owned()
            }
            // Unreachable when no in-process engine feature is enabled.
            #[allow(unreachable_patterns)]
            _ => "no word lists (this engine reads characters only)".to_owned(),
        }
    }

    /// Whether the engine reports a per-word confidence.
    #[must_use]
    pub fn reports_confidence(&self) -> bool {
        #[cfg(any(feature = "ocrs", feature = "ocrcer", feature = "paddle"))]
        use pdfcer_core::ocr::OcrEngine as _;
        match &self.inner {
            // Tesseract's TSV has a `conf` column on every word row.
            Inner::Program(_) => true,
            #[cfg(feature = "ocrs")]
            Inner::Ocrs(e) => e.reports_confidence(),
            #[cfg(feature = "ocrcer")]
            Inner::Ocrcer(e) => e.reports_confidence(),
            #[cfg(feature = "paddle")]
            Inner::Paddle(e) => e.reports_confidence(),
            // The region's mean token probability, on every line.
            #[cfg(feature = "ocr-vl")]
            Inner::PaddleVl(..) => true,
        }
    }

    /// A line naming what the engine chose or inferred on the operator's
    /// behalf (rule 4), for the shell's report; `None` when there is
    /// nothing to disclose. PaddleOCR-VL's names the last page read.
    #[must_use]
    pub fn disclosure(&self) -> Option<String> {
        match &self.inner {
            #[cfg(feature = "paddle")]
            Inner::Paddle(e) => Some(crate::disclosure::paddle_disclosure(e)),
            #[cfg(feature = "ocr-vl")]
            Inner::PaddleVl(_, _, last) => {
                let last = last
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                Some(last.disclosure())
            }
            // Unreachable when neither engine feature is enabled.
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }

    /// The last page's layout reading, when this runner reads by layout and
    /// has read a page: every region found, its class, box and reading.
    #[cfg(feature = "ocr-vl")]
    #[must_use]
    pub fn last_layout(&self) -> Option<pdfcer_core::ocr::vl_page::LayoutReading> {
        match &self.inner {
            Inner::PaddleVl(_, _, last) => last
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .layout
                .clone(),
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }
}

/// One PaddleOCR-VL page: region by region when `layout` is loaded, else
/// the page's ink as one region. Keeps the reading for the disclosure.
#[cfg(feature = "ocr-vl")]
fn read_vl(
    e: &pdfcer_core::ocr::engine_paddle_vl::PaddleVlEngine,
    layout: Option<&pdfcer_core::ocr::engine_layout::LayoutEngine>,
    last: &std::sync::Mutex<crate::disclosure::VlLast>,
    width: u32,
    height: u32,
    pixels: &[u8],
    dpi: Option<f32>,
) -> Result<OcrPage, RunnerError> {
    use crate::disclosure::VlLast;
    let failed =
        |e: pdfcer_core::ocr::engine_paddle_vl::PaddleVlError| RunnerError::Engine(e.to_string());
    let (page, kept) = if let Some(layout) = layout {
        let read =
            pdfcer_core::ocr::vl_page::read_page_with_layout(e, layout, width, height, pixels, dpi)
                .map_err(failed)?;
        (read.page.clone(), VlLast::from_layout(read))
    } else {
        let reading = e.read_region(width, height, pixels).map_err(failed)?;
        let page = OcrPage {
            words: reading.lines.clone(),
            confidence_available: true,
            ..OcrPage::default()
        };
        (page, VlLast::from_region(reading))
    };
    *last
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = kept;
    Ok(page)
}

#[allow(clippy::unnecessary_wraps)] // every arm is compiled out in a lean build
fn load_data(model: &OcrModel, layout: bool, held: &mut HeldFiles) -> Result<Inner, RunnerError> {
    let failed = |e: &dyn std::fmt::Display| RunnerError::Engine(e.to_string());
    let dir = &model.folder;
    match model.engine.as_str() {
        #[cfg(feature = "ocrs")]
        "ocrs" => pdfcer_core::ocr::engine_ocrs::OcrsEngine::from_model_dir(dir)
            .map(Inner::Ocrs)
            .map_err(|e| failed(&e)),
        #[cfg(feature = "ocrcer")]
        "ocrcer" => {
            use pdfcer_core::ocr::engine_ocrcer::{MODEL_FILE, OcrcerEngine};
            let path = dir.join(MODEL_FILE);
            let bytes = if held.is_empty() {
                std::fs::read(&path).map_err(|e| failed(&format!("{}: {e}", path.display())))?
            } else {
                held.read(MODEL_FILE)
                    .map_err(|source| RunnerError::Verify {
                        name: model.name.clone(),
                        source,
                    })?
            };
            OcrcerEngine::from_bytes(&bytes)
                .map(|e| Inner::Ocrcer(Box::new(e)))
                .map_err(|e| {
                    failed(&format!(
                        "{}: not a usable OCRcer model: {e}",
                        path.display()
                    ))
                })
        }
        #[cfg(feature = "paddle")]
        "paddle" => pdfcer_core::ocr::engine_paddle::PaddleEngine::from_model_dir(dir)
            .map(|e| Inner::Paddle(Box::new(e)))
            .map_err(|e| failed(&e)),
        #[cfg(feature = "ocr-vl")]
        "paddle-vl" => {
            use pdfcer_core::ocr::{engine_layout::LayoutEngine, engine_paddle_vl::PaddleVlEngine};
            // The small layout model first, so its absence costs no VL load.
            let layout = layout
                .then(|| LayoutEngine::from_model_dir(dir).map(Box::new))
                .transpose()
                .map_err(|e| failed(&e))?;
            let engine = PaddleVlEngine::from_model_dir(dir).map_err(|e| failed(&e))?;
            Ok(Inner::PaddleVl(
                Box::new(engine),
                layout,
                std::sync::Mutex::default(),
            ))
        }
        _ => {
            let _ = (failed, dir, layout, held);
            Err(RunnerError::EngineNotInBuild {
                name: model.name.clone(),
                engine: model.engine.clone(),
            })
        }
    }
}
