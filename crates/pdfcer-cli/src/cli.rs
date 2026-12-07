use super::*;

#[derive(Debug, Parser)]
#[command(
    name = "pdfcer",
    version,
    // `-V` stays the bare crate version, which is what a script parses;
    // `--version` is what a HUMAN reads and is where the provenance goes.
    long_version = build_banner(),
    about = "pdfcer command-line batch shell — scriptable PDF operations.",
    // WHY THIS SENTENCE CARRIES NO COUNT: it drifts. The count lives in
    // README.md, where `tools/check-clap-help.py` checks it against this
    // enum's own variants. A number here would be a second place to be wrong.
    long_about = "pdfcer is the command-line front end to the pdfcer PDF \
engine: a scriptable shell over page operations, text and vector editing, \
forms, annotations, signatures, encryption, redaction, OCR and rendering. \
Every subcommand listed below works today, within the limits its own \
description states. Run `pdfcer <COMMAND> --help` for \
one command's options. An `--output` may name the input file to edit it in \
place: every output is written to a temporary file and renamed over the \
destination, so a write that fails leaves the existing file as it was."
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Command,

    /// Password for an encrypted PDF (ISO 32000-1 §7.6). Either the user or
    /// the owner password opens the document.
    ///
    /// NOT NEEDED for most protected PDFs. A document with an empty user
    /// password — the common "permissions-only" PDF — opens with no password
    /// at all, because §7.6.3.1 requires a reader to try the empty one first
    /// and silently. Supply this only when pdfcer asks for it.
    ///
    /// SECURITY: a password on the command line is visible to every other
    /// process on the machine (`ps`, Task Manager) and is written to your
    /// shell's history file. Prefer --open-password-file, which is not.
    // Not `--password`: that is `add-text-field`'s mask flag (Table 228), and
    // clap panics at run time on a global/subcommand name collision.
    #[arg(long, global = true, value_name = "PASSWORD")]
    pub(crate) open_password: Option<String>,

    /// What to do with a file that contradicts itself or omits something the
    /// standard requires.
    ///
    /// A malformed file OPENS by default rather than being refused, and
    /// `inspect` prints every decision pdfcer made. Use this to take the other
    /// decision where there is one, or `refuse` to fail as pdfcer did before.
    #[arg(long, global = true, value_enum, default_value_t = OnMalformedArg::KeepLast)]
    pub(crate) on_malformed: OnMalformedArg,

    /// Read the PDF password from a file, or from standard input with `-`.
    ///
    /// The first line is used, with a trailing newline (and CR) stripped; a
    /// file with no newline is used whole. Nothing else in the file is read,
    /// so a one-line secrets file works unchanged.
    ///
    /// Preferred over --open-password: the value never appears in a process
    /// listing or a shell history file.
    #[arg(
        long,
        global = true,
        value_name = "PATH",
        conflicts_with = "open_password"
    )]
    pub(crate) open_password_file: Option<PathBuf>,

    /// Read settings from PATH, not pdfcer-settings.txt beside pdfcer.
    ///
    /// Without this flag, pdfcer reads pdfcer-settings.txt from the folder
    /// pdfcer.exe is in, if there is one. With neither, nothing is read: no
    /// system fonts are searched and refused text edits are not worked
    /// around. When a settings file is in use, pdfcer says so on stderr,
    /// once, naming the file and what it turns on.
    ///
    /// The file is plain text, one `key = value` per line. Blank lines and
    /// lines starting with # or ; are ignored, and a value may be in double
    /// quotes.
    ///
    ///   workarounds = always|offer   When a text edit is refused, apply the
    ///                                workaround (always) or refuse and name
    ///                                it (offer, the default).
    ///   system_fonts = on|off        Also search the system font folders
    ///                                (off by default). Windows: %WINDIR%\Fonts
    ///                                and %LOCALAPPDATA%\Microsoft\Windows\Fonts.
    ///                                macOS: /System/Library/Fonts,
    ///                                /Library/Fonts, ~/Library/Fonts. Linux:
    ///                                /usr/share/fonts, /usr/local/share/fonts,
    ///                                ~/.local/share/fonts, ~/.fonts.
    ///   font_folder = PATH           Another folder to search; repeat the
    ///                                line for more. A relative path is
    ///                                relative to the settings file; ~/ is
    ///                                your home folder.
    ///   font_file_limit = N          Stop searching after N font files
    ///                                (default 10000).
    ///   fallback_font = NAME|auto    edit-text's --fallback-font when
    ///                                neither it nor --fallback-font-file
    ///                                is given (none by default).
    ///
    /// Font folders are searched with their subfolders, up to 8 levels deep,
    /// and their fonts are used everywhere --font-dir fonts are, except by
    /// format-text --embed-styled-face, which still needs --font-dir. When
    /// two folders hold a font of the same name, a --font-dir wins over a
    /// font_folder, and a font_folder wins over a system folder. An unknown
    /// key or a bad value stops pdfcer with the line number, so a typo
    /// cannot be silently ignored.
    #[arg(
        long,
        global = true,
        value_name = "PATH",
        conflicts_with = "no_settings",
        verbatim_doc_comment
    )]
    pub(crate) settings: Option<PathBuf>,

    /// Ignore every settings file, so the output depends on the command
    /// line alone.
    #[arg(long, global = true)]
    pub(crate) no_settings: bool,

    /// Allow editing an RC4-encrypted PDF, saving the edit under its existing
    /// RC4 encryption.
    ///
    /// Without this, pdfcer refuses to edit an RC4 document. With it, the
    /// edit is appended under the document's own RC4 key, so existing
    /// signatures stay valid. Every such save prints a warning: RC4 is weak
    /// and deprecated in PDF 2.0, and each edited object is re-encrypted with
    /// the same keystream as its previous version. For real protection,
    /// re-encrypt with AES-256 (encrypt) instead, which invalidates existing
    /// signatures.
    #[arg(long, global = true)]
    pub(crate) allow_rc4_append: bool,
}

/// The password supplied by `--open-password` / `--open-password-file`,
/// resolved once.
///
/// # Why a process global rather than a threaded parameter
///
/// This is a genuinely process-wide option: it applies to every subcommand
/// that opens a document, and there are twenty-six such call sites. Threading
/// an `Option<&[u8]>` through all of them would change twenty-six function
/// signatures — and every future one — to carry a value that is constant for
/// the life of the process and that only two lines of code ever set. `clap`
/// models exactly this shape with `global = true`; this is its storage.
///
/// Written once, in [`run`], before any subcommand executes. `OnceLock`
/// rather than a mutable static so that ordering is enforced by the type
/// system: a read before the write yields `None`, which is the same answer as
/// "no password supplied" and therefore cannot produce a wrong decryption —
/// it can only produce a `PasswordRequired` the operator will understand.
pub(crate) static CLI_PASSWORD: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
/// `edit-text`/`edit-block-text --cid-font-program`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum CidProgramArg {
    /// Share the run's font program when it has no cmap table; otherwise
    /// embed a copy with only the cmap removed. Conforms to the standard.
    Strip,
    /// Always share the run's font program: the smallest file. When the
    /// program has a cmap table the result breaks the standard, and the
    /// report says so. A PDF/A document gets strip instead.
    Share,
    /// Never set characters through a new CID font over the run's program.
    Off,
}

impl From<CidProgramArg> for pdfcer_core::text_edit::CidFontProgram {
    fn from(arg: CidProgramArg) -> Self {
        match arg {
            CidProgramArg::Strip => Self::StripCmap,
            CidProgramArg::Share => Self::ShareStream,
            CidProgramArg::Off => Self::Off,
        }
    }
}

/// `format-text --decoration-metrics`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum DecorationMetricsArg {
    /// The embedded font's own underline and strikeout position and
    /// thickness, falling back to standard for a font without them.
    #[default]
    Font,
    /// The same fixed position and thickness for every font.
    Standard,
}

impl From<DecorationMetricsArg> for pdfcer_core::text_edit::decoration::DecorationMetrics {
    fn from(arg: DecorationMetricsArg) -> Self {
        match arg {
            DecorationMetricsArg::Font => Self::FontTables,
            DecorationMetricsArg::Standard => Self::Standard,
        }
    }
}

/// `preflight --report-format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum ReportFormatArg {
    /// Readable text grouped by rule.
    #[default]
    Text,
    /// One JSON object with the same verdict and findings.
    Json,
}

/// `extract-text --ocr-layer` and `export-docx --ocr-layer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum OcrLayerArg {
    /// All text.
    All,
    /// Only the text in a pdfcer OCR layer.
    Only,
    /// All text except a pdfcer OCR layer's.
    Without,
}

impl From<OcrLayerArg> for pdfcer_core::text_extract::OcrLayerFilter {
    fn from(arg: OcrLayerArg) -> Self {
        match arg {
            OcrLayerArg::All => Self::All,
            OcrLayerArg::Only => Self::OnlyOcrLayer,
            OcrLayerArg::Without => Self::WithoutOcrLayer,
        }
    }
}

/// `bates-stamp --position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum BatesPositionArg {
    /// Top edge, left.
    TopLeft,
    /// Top edge, centred.
    TopCenter,
    /// Top edge, right.
    TopRight,
    /// Bottom edge, left.
    BottomLeft,
    /// Bottom edge, centred.
    BottomCenter,
    /// Bottom edge, right.
    BottomRight,
}

/// `bates-stamp --name`: how an output file is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum BatesNameArg {
    /// The input's file name.
    Keep,
    /// The label range, e.g. ACME000001-ACME000004.pdf.
    Range,
    /// The input's stem, then the range, e.g. brief_ACME000001-ACME000004.pdf.
    KeepRange,
}

/// `insert-pages --labels`: what page labels the inserted pages get.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum InsertLabelsArg {
    /// The label each page showed in the source document.
    Source,
    /// Continue the numbering of the target page before the insertion
    /// point; the source's labels are dropped.
    Continue,
}

/// `delete-pages --labels`: what page labels the remaining pages show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum DeleteLabelsArg {
    /// Each section keeps its first page and numbers on through the pages
    /// that remain: deleting page 2 of 1 2 3 4 leaves 1 2 3.
    Renumber,
    /// Each remaining page keeps the label it showed: deleting page 2 of
    /// 1 2 3 4 leaves 1 3 4.
    Keep,
}

/// `reorder-pages --labels`: what page labels the pages show afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ReorderLabelsArg {
    /// Labels stay with page positions, so numbering stays in sequence.
    /// The label tree is not touched.
    Position,
    /// Each page carries the label it showed: moving page 3 of i ii 1 to
    /// the front shows 1 i ii.
    Follow,
}

/// `extract-pages --labels` / `split --labels`: what page labels the new
/// file's pages show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ExtractLabelsArg {
    /// Each page shows the label it showed in the input, so a chapter keeps
    /// its printed page numbers.
    Keep,
    /// Drop the input's labels; pages show their physical numbers.
    Drop,
}

/// `layer-edit --visible/--locked`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum OnOffArg {
    /// Turn it on.
    On,
    /// Turn it off.
    Off,
}

/// `export-docx/-xlsx/-ods --structure`: where blocks and tables come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum StructureArg {
    /// The file's structure tree when it covers at least half the text
    /// of the selected pages, else inferred from the page.
    Auto,
    /// The structure tree whenever the file has one.
    Tree,
    /// Always inferred from the page; the structure tree is ignored.
    Layout,
}

/// `export-xlsx --sheets`: which tables share a worksheet.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum SheetsArg {
    /// One worksheet per table.
    Table,
    /// One worksheet per page, its tables stacked.
    Page,
    /// Every table on one worksheet.
    Single,
}

/// `export-xlsx --numbers`: how digits and separators are read.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum NumbersArg {
    /// A number only when every locale reads it the same way.
    Auto,
    /// Comma groups thousands, point is the decimal: 1,234.56.
    Us,
    /// Point groups thousands, comma is the decimal: 1.234,56.
    European,
    /// Every cell stays text.
    Off,
}

/// `layer-edit --print/--export`: when the layer is printed or exported.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum LayerOutputArg {
    /// Only when the layer is visible (no usage entry).
    WhenVisible,
    /// Always, even when hidden.
    Always,
    /// Never, even when shown.
    Never,
}

/// `layer-edit --intent`.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum LayerIntentArg {
    /// A layer the viewer shows and hides (the default).
    View,
    /// A layer for authoring tools.
    Design,
    /// Both.
    Both,
}

/// `text-run-merge --fit`: how wide the merged run is.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum MergeFitArg {
    /// Scale the merged run so it spans from the first run's start to the
    /// last run's end.
    Span,
    /// Keep the first run's own horizontal scaling.
    Natural,
}

/// `set-page-size --crop`: whether a page's `/CropBox` moves with its new
/// sheet.
#[derive(Debug, Clone, Copy, Default, clap::ValueEnum)]
pub(crate) enum CropFollowArg {
    /// Leave the crop box alone. Growing a sheet then shows nothing new,
    /// because readers show the crop box clipped to the sheet.
    Keep,
    /// Move the crop box to the new sheet only where it showed the whole
    /// old sheet. A page cropped to a smaller region keeps its crop.
    #[default]
    WhenMatched,
    /// Move every crop box to the new sheet.
    Always,
}

/// What pdfcer does with a file that contradicts itself or omits something the
/// standard requires (`Pass 283.0`).
///
/// NAMED FOR THE CLASS, NOT FOR ONE MEMBER. The first cut called this
/// `--duplicate-keys`, and `strict` also turned off two unrelated recoveries —
/// a flag whose name understates what it governs, which is how an operator
/// ends up surprised by a setting they thought they understood.
#[derive(Debug, Clone, Copy, Default, clap::ValueEnum)]
pub(crate) enum OnMalformedArg {
    /// Open the file, and where one dictionary names a key twice keep the
    /// LAST value. The default — every other override-by-repetition in PDF is
    /// last-wins.
    #[default]
    KeepLast,
    /// Open the file, and keep the FIRST value for a duplicated key.
    KeepFirst,
    /// Refuse the file — a duplicated key, a missing /Length and a missing
    /// endobj are all fatal. For a caller whose job is to say whether a file
    /// is well-formed.
    Refuse,
}

impl OnMalformedArg {
    /// The core-side options this argument selects.
    pub(crate) fn to_load_options(self) -> pdfcer_core::document::LoadOptions {
        use pdfcer_core::parser::DuplicateKeyPolicy;
        match self {
            Self::KeepLast => pdfcer_core::document::LoadOptions::new(),
            Self::KeepFirst => pdfcer_core::document::LoadOptions::new()
                .with_duplicate_keys(DuplicateKeyPolicy::KeepFirst),
            Self::Refuse => pdfcer_core::document::LoadOptions::strict(),
        }
    }
}

/// The load options every subcommand's document open uses, set once from the
/// global flag before dispatch.
///
/// Same shape as [`CLI_PASSWORD`] and for the same reason: threading an
/// argument through ninety subcommands to serve one flag would be a bigger
/// change than the feature.
pub(crate) static CLI_LOAD_OPTIONS: std::sync::OnceLock<pdfcer_core::document::LoadOptions> =
    std::sync::OnceLock::new();

/// Set from `--allow-rc4-append` before dispatch; every document open
/// applies it (decision 190).
pub(crate) static CLI_RC4_APPEND: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Apply `--allow-rc4-append` to a freshly opened document.
fn with_rc4_policy(mut doc: pdfcer_core::document::Document) -> pdfcer_core::document::Document {
    if CLI_RC4_APPEND.load(std::sync::atomic::Ordering::Relaxed) {
        doc.set_rc4_append(pdfcer_core::writer::Rc4Append::Preserve);
    }
    doc
}

/// The load options in force, defaulting to the tolerant ones.
pub(crate) fn cli_load_options() -> pdfcer_core::document::LoadOptions {
    CLI_LOAD_OPTIONS
        .get()
        .copied()
        .unwrap_or_else(pdfcer_core::document::LoadOptions::new)
}

/// The password for opening encrypted documents, or `None` if none was given.
///
/// `None` is **not** the empty password. §7.6.3.1's silent empty-password
/// attempt happens inside `pdfcer-core` for every document regardless; `None`
/// means only that if that attempt fails there is nothing else to try.
pub(crate) fn cli_password() -> Option<&'static [u8]> {
    CLI_PASSWORD
        .get()
        .and_then(Option::as_ref)
        .map(Vec::as_slice)
}

/// Resolve `--open-password` / `--open-password-file` into [`CLI_PASSWORD`].
///
/// Returns an error string for an `--open-password-file` that cannot be read, since
/// silently proceeding without a password the operator explicitly supplied
/// would surface as "this document is password-protected" and send them
/// hunting for the wrong problem.
pub(crate) fn resolve_cli_password(
    password: Option<String>,
    password_file: Option<PathBuf>,
) -> Result<Option<Vec<u8>>, String> {
    if let Some(p) = password {
        return Ok(Some(p.into_bytes()));
    }
    let Some(path) = password_file else {
        return Ok(None);
    };

    let raw = if path.as_os_str() == "-" {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)
            .map_err(|e| format!("reading the password from stdin: {e}"))?;
        s
    } else {
        std::fs::read_to_string(&path)
            .map_err(|e| format!("reading the password file {}: {e}", path.display()))?
    };

    // First line only, newline stripped. A password file is conventionally one
    // line, and a trailing newline that every editor adds must not silently
    // become part of the password — that failure looks exactly like a wrong
    // password and is unusually hard to see.
    let line = raw.split('\n').next().unwrap_or("");
    let line = line.strip_suffix('\r').unwrap_or(line);
    Ok(Some(line.as_bytes().to_vec()))
}

/// Open a document at `path`, supplying the CLI password if one was given.
///
/// Every subcommand that reads a file goes through here rather than calling
/// [`Document::load`] directly, so `--open-password` reaches all of them and a new
/// subcommand cannot forget it. That is the affordance half of the capability:
/// `pdfcer-core` gained decryption, and a core capability no shell can reach is
/// not a feature yet.
pub(crate) fn open_document(
    path: &Path,
) -> Result<pdfcer_core::document::Document, pdfcer_core::document::DocError> {
    open_document_with(path, cli_password())
}

/// [`open_document`] with an explicit password, for a subcommand that opens
/// a second file under its own password (`compare --new-password-file`).
pub(crate) fn open_document_with(
    path: &Path,
    password: Option<&[u8]>,
) -> Result<pdfcer_core::document::Document, pdfcer_core::document::DocError> {
    pdfcer_core::document::Document::load_with_options(path, password, cli_load_options())
        .map(with_rc4_policy)
}

/// Parse a document from bytes, supplying the CLI password if one was given.
///
/// The `from_bytes` counterpart of [`open_document`], for the subcommands that
/// have already read the file (usually because they also need the raw bytes).
pub(crate) fn open_document_bytes(
    bytes: Vec<u8>,
) -> Result<pdfcer_core::document::Document, pdfcer_core::document::DocError> {
    pdfcer_core::document::Document::from_bytes_with_options(
        bytes,
        cli_password(),
        cli_load_options(),
    )
    .map(with_rc4_policy)
}

/// The planned subcommand surface. Only [`Command::Inspect`] is implemented
/// at Pass 0; the rest are stubs (see the module docs). Each variant's doc
/// comment is what `pdfcer --help` and `pdfcer <cmd> --help` show.
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Inspect a PDF: confirm the %PDF- header and print its declared version.
    ///
    /// With `--text-blocks`, instead recognise and dump the page's
    /// **editable text-block** structure (ISO 32000-1 §14.8):
    /// the derived Run→Line→Column→Block hierarchy, every inference counted
    /// and disclosed. Strictly READ-ONLY — nothing is written. Because an
    /// untagged content stream defines no word/line/paragraph/column/reading
    /// order (§14.8, S1-S9), the whole structure is a reviewable HINT, and
    /// the sourced-only text is reported unchanged alongside it.
    Inspect {
        /// Path to the PDF file to inspect.
        file: PathBuf,
        /// Recognise and dump the editable text-block structure instead of
        /// printing the version line (read-only; §14.8).
        #[arg(long)]
        text_blocks: bool,
        /// With `--text-blocks`: 1-based pages to analyse: `all`, `3`,
        /// `1-4`, `5,1-2`. Order is honoured. Ignored without
        /// `--text-blocks`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// With `--text-blocks`: emit a JSON document (full structure,
        /// per-line provenance, every diagnostic counter) instead of the
        /// human-readable report. Ignored without `--text-blocks`. Also
        /// selects JSON output for `--reflow-preview`.
        #[arg(long)]
        json: bool,
        /// Compute and dump a READ-ONLY within-block reflow PREVIEW for one
        /// recognised block (ISO 32000-1 §14.8):
        /// the auto-detected alignment, the greedy re-wrap's new break
        /// points and per-line origins, the new block box, and every
        /// disclosure. Strictly READ-ONLY — nothing is written, no content
        /// stream is mutated (`reflow` does that). Select the block with
        /// `--block` (and the page via `--pages`, first page used); tune the
        /// preview with `--width`/`--align`/`--leading`.
        #[arg(long)]
        reflow_preview: bool,
        /// With `--reflow-preview`: 0-based index of the block to preview on
        /// the selected page. Default `0`.
        #[arg(long, default_value_t = 0)]
        block: usize,
        /// With `--reflow-preview`: wrap width in points. Default = a table
        /// cell's inner width for a `table-cell` block, else the recognised
        /// block's own box width.
        #[arg(long)]
        width: Option<f64>,
        /// With `--reflow-preview`: alignment override — `left`, `right`,
        /// `center`, or `justified` (aliases `l`/`r`/`c`/`j`/`justify`/
        /// `centre`). Default = auto-detected from glyph x-positions.
        #[arg(long)]
        align: Option<String>,
        /// With `--reflow-preview`: leading (baseline-to-baseline) in points.
        /// Default = the block's measured baseline gap.
        #[arg(long)]
        leading: Option<f64>,

        /// List the form XObjects each page paints, with the object number
        /// `edit-text --target form:N` takes, the nesting depth, where its
        /// resources resolve, and HOW MANY PLACES IN THE DOCUMENT paint it
        /// (Pass 119.0).
        ///
        /// That last column is the one to read before a batch edit: a form
        /// XObject may legally be painted from several pages, so editing text
        /// inside one changes every place it appears. Honours `--pages`.
        #[arg(long)]
        forms: bool,

        /// Say whether each page composites in ink (a CMYK, Separation or
        /// DeviceN blending space) without rendering it, and where that
        /// space came from: `page_group` (the page declared it),
        /// `device_native` (it declared none; screen RGB) or `output_intent`
        /// (it declared none and pdfcer took it from the document's output
        /// intent, which is noted on stderr). Honours `--pages` and the
        /// `page_blend_space_source` setting, so the answer matches what
        /// `render-page` would do.
        #[arg(long)]
        ink: bool,
        /// Report, per page, whether it uses overprint:
        /// `page=N overprint=set|none effect=0|1`.
        ///
        /// `overprint=set` matches Acrobat's "Page has overprint": a graphics
        /// state turning overprint on was selected while the page was drawn
        /// (its content, forms, patterns and annotation appearances).
        /// `effect=1` is stricter: something painted under overprint left an
        /// ink below it showing, so the page prints differently if overprint
        /// is ignored. `DeviceCMYK` overprint at `/OPM 0` over process inks
        /// alone is `set` with `effect=0`. Draws each page once at low
        /// resolution. Honours `--pages`; exits 1 if a page cannot be drawn.
        #[arg(long)]
        overprint: bool,
    },

    /// Merge several PDFs into one, in argument order.
    ///
    /// Produces a brand-new document; every input is read and left
    /// untouched. Form fields whose fully-qualified names collide across
    /// inputs are auto-renamed with a `Doc<N>_` prefix, which is what
    /// stops same-named fields from becoming ONE logical field that
    /// fills every copy at once.
    ///
    /// A BOOKMARK THAT OPENS ANOTHER OF THESE FILES IS RE-POINTED at that
    /// file's pages inside the merged document, instead of being dropped.
    ///
    /// This is the table-of-contents case: one PDF whose bookmarks open the
    /// other PDFs in a folder, through a `/Launch` or `/GoToR` action
    /// (§12.6.4.5, §12.6.4.3). Merging destroys every one of those targets
    /// — the bookmark still says *open `chapter1.pdf`* and there is no
    /// longer a `chapter1.pdf` — so a naive merge discards every one of
    /// them, and the operator's own bookmark titles go with them.
    ///
    /// Matching is by file NAME, case-insensitively, ignoring directories.
    /// A bookmark naming a file that is NOT one of the inputs is still
    /// dropped: it is genuinely dead, and inventing a destination for it
    /// would be worse. Both counts are on the metrics line
    /// (`outline_relinked=`, `outline_dropped=`) and the re-pointing is
    /// also stated in prose, because matching a filename is an INFERENCE.
    ///
    /// Page labels (§12.4.2) are kept: every page shows the label it had in
    /// its own file, and label_ranges= counts the ranges written (0 = no
    /// input had labels, and none were written).
    ///
    /// PDF inputs only. Converting Word/Excel/images to PDF as part of a
    /// merge is a separate capability, not a flag on this one.
    Merge {
        /// Input PDFs, concatenated in the order given. At least two.
        inputs: Vec<PathBuf>,
        /// Output path for the merged PDF.
        #[arg(short, long)]
        output: PathBuf,
        /// Do not generate one top-level bookmark per source file.
        ///
        /// Generation is ON by default, matching Acrobat's documented
        /// Combine-Files default. The bookmark is named after the input
        /// file's stem.
        #[arg(long)]
        no_bookmarks: bool,
    },

    /// Split a PDF into several standalone files.
    ///
    /// Exactly one criterion may be given; `--every` is the default when
    /// none is. Nothing is written until every output name is known to be
    /// distinct and (unless `--force`) free.
    Split {
        /// Input PDF to split.
        input: PathBuf,
        /// Directory to write the parts into. Created if absent.
        #[arg(long)]
        out_dir: PathBuf,
        /// Fixed number of pages per output file.
        #[arg(long, default_value_t = 1, group = "criterion")]
        every: usize,
        /// Split AFTER these 1-based pages, e.g. `3,7,12`.
        #[arg(long, group = "criterion")]
        after: Option<String>,
        /// One output per top-level bookmark, breaking at the page each
        /// one targets. Nested bookmarks do not create boundaries.
        #[arg(long, group = "criterion")]
        bookmarks: bool,
        /// Output naming template. Placeholders: `{stem}` `{n}`
        /// `{start}` `{end}`; `{n}` is zero-padded to the part count so
        /// the files sort correctly.
        #[arg(long, default_value = pdfcer_core::pageops::split::DEFAULT_NAME_TEMPLATE)]
        name_template: String,
        /// Overwrite existing files in the output directory.
        #[arg(long)]
        force: bool,
        /// Page labels in each part. `keep` writes the ranges each part
        /// needs (label_ranges= on the metrics line); an input without
        /// labels gives parts without them either way.
        #[arg(long, value_enum, default_value_t = ExtractLabelsArg::Keep)]
        labels: ExtractLabelsArg,
    },

    /// Export a rectangle of one page as a one-page PDF, the way a viewer
    /// shows it.
    ///
    /// The output page's MediaBox and CropBox are the rectangle; no other
    /// page box extends past it. Content outside the rectangle is removed,
    /// not hidden, so it cannot be recovered from the file. At the edge, a
    /// glyph that crosses it is removed whole (the rest of its line does
    /// not move), a stroked path is cut back about one stroke width inside,
    /// a fill is cut exactly, and image samples outside are destroyed.
    /// Content wholly inside keeps its exact position.
    ///
    /// Annotations and form fields are flattened into the page unless
    /// `--no-annotations` removes them; ce dimensions count as annotations.
    /// Content on a hidden layer is removed; shown layers stay as plain
    /// content.
    ///
    /// Prints the output path, then lines `region:`, `layers:`,
    /// `annotations:`, `forms:` and `cut:` with `key=value` counts,
    /// `residuals=yes|no` (whether anything outside may survive, e.g. a path
    /// that could not be cut), and a `note:` line for each thing worth
    /// knowing. The input is never changed.
    ExtractRegion {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long)]
        page: u32,
        /// The rectangle `x0,y0,x1,y1` in default user space (points, origin
        /// at the page's lower left, before any /Rotate).
        #[arg(long, allow_hyphen_values = true)]
        rect: String,
        /// Remove annotations and form fields instead of flattening them.
        #[arg(long)]
        no_annotations: bool,
        /// Force a layer VISIBLE by `/Name`. Repeatable. Without either
        /// layer flag the document's default layer state is used.
        #[arg(long = "show-layer", value_name = "NAME")]
        show_layers: Vec<String>,
        /// Force a layer HIDDEN by `/Name`; its content is removed.
        /// Repeatable.
        #[arg(long = "hide-layer", value_name = "NAME")]
        hide_layers: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Extract pages into a new standalone PDF.
    ///
    /// The source is read and left untouched — use `delete-pages` on it
    /// afterwards for Acrobat's "extract and delete from original".
    /// Pages appear in the order given, so `--pages 5,1-2` is both a
    /// selection and an ordering.
    ExtractPages {
        /// Input PDF.
        input: PathBuf,
        /// Pages to extract, 1-based and inclusive, e.g. `3-7,9`.
        #[arg(long)]
        pages: String,
        /// Output path for the extracted pages.
        #[arg(short, long)]
        output: PathBuf,
        /// Page labels in the new file. `keep` writes the ranges it needs
        /// (label_ranges= on the metrics line); an input without labels
        /// gives a file without them either way.
        #[arg(long, value_enum, default_value_t = ExtractLabelsArg::Keep)]
        labels: ExtractLabelsArg,
    },

    /// Insert pages from another PDF into a target, producing a new file.
    InsertPages {
        /// The document being added to. Modified only when `--output` names it.
        input: PathBuf,
        /// The PDF to take pages from.
        #[arg(long)]
        source: PathBuf,
        /// Which of the source's pages to insert, 1-based. Defaults to
        /// all of them.
        #[arg(long, default_value = "all")]
        source_pages: String,
        /// Insert BEFORE this 1-based target page. `0` means "at the
        /// start"; a value past the end means "at the end".
        #[arg(long)]
        before: Option<usize>,
        /// Insert AFTER this 1-based target page. Mutually exclusive
        /// with `--before`; the default is to append at the end.
        #[arg(long, conflicts_with = "before")]
        after: Option<usize>,
        /// Page labels for the inserted pages. The target's own pages keep
        /// their labels either way. No label tree is written when neither
        /// file has one.
        #[arg(long, value_enum, default_value_t = InsertLabelsArg::Source)]
        labels: InsertLabelsArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
    },

    /// **Place a custom stamp's artwork on a page** — the placing half of
    /// stamp collections (§12.5.6.12).
    ///
    /// The stamp's page is imported as a form XObject and becomes a
    /// `/Stamp` annotation's appearance, which is what Acrobat writes: the
    /// artwork stays VECTOR, the page's own content stream is never
    /// touched, and the result is selectable, movable and deletable like
    /// any other annotation.
    ///
    /// Address the stamp either by its page in the collection
    /// (`--stamp-page`) or by the internal name the collection's name tree
    /// gives it (`--stamp`), which is what `stamp-list` prints.
    ///
    /// ⚠ A DYNAMIC stamp places its design-time text: its words come from
    /// AcroForm JavaScript that pdfcer does not author. `stamp-list` marks
    /// those, and this command says so when it places one.
    PlaceStamp {
        /// The document being stamped. Modified only when `--output` names it.
        input: PathBuf,
        /// The stamp collection PDF to take the artwork from.
        #[arg(long)]
        from: PathBuf,
        /// Which page of the collection holds the artwork, 1-based.
        #[arg(long, conflicts_with = "stamp")]
        stamp_page: Option<usize>,
        /// The stamp's internal name, as `stamp-list` prints it (with or
        /// without the leading `#` a dynamic stamp carries).
        #[arg(long)]
        stamp: Option<String>,
        /// Which page of the input to stamp, 1-based.
        #[arg(long)]
        page: usize,
        /// Where to put it: `x0,y0,x1,y1` in points, default user space.
        ///
        /// The artwork is scaled to fill this rectangle (§12.5.5), so a
        /// rectangle whose proportions differ from the stamp's squashes it
        /// — which the command reports rather than leaving you to notice.
        /// §12.5.5's mapping is anisotropic by definition, so that is the
        /// standard's behaviour rather than a pdfcer limit.
        #[arg(long, conflicts_with = "at")]
        rect: Option<String>,
        /// Place at the stamp's OWN size, lower-left corner at `x,y`.
        ///
        /// Acrobat's click-to-place behaviour: the artwork arrives at the
        /// size its author drew it, undistorted. Prefer this unless you have
        /// a box the stamp must fill.
        #[arg(long, value_name = "X,Y")]
        at: Option<String>,
        /// Draw the artwork in the page's CONTENT instead of as a `/Stamp`
        /// annotation: the same form XObject, invoked by a new content
        /// stream appended to the page (`q cm /Fx Do Q`).
        ///
        /// The page's existing content streams stay byte-identical, and the
        /// form keeps its own resources, so its fonts never collide with
        /// the page's. The result prints like the stamp but is no longer a
        /// comment: it cannot be selected, moved or flattened as one, and
        /// the output line names the new content stream (`content=N`)
        /// where a stamp names its annotation (`obj=N`).
        #[arg(long)]
        as_content: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Find content drawn outside the page** — off-canvas objects, per
    /// file and per page (`Pass 294.0`).
    ///
    /// A page box (`/CropBox`, or `/MediaBox` when there is none) is what a
    /// reader displays; a content stream may draw anywhere. Marks outside it
    /// are still IN THE FILE: they print on a larger sheet, they survive a
    /// page-box change, and text among them is still extractable and
    /// searchable. Moving something off the sheet is not deleting it.
    ///
    /// Takes files, folders, or both. A folder is scanned one level deep
    /// unless `--recursive`.
    ///
    /// **Every file and every page is scanned, always.** Finding something
    /// does not stop the scan, and neither does a file that will not open —
    /// that one is reported and the walk continues.
    ///
    /// The EXIT CODE is `0` when nothing was found and `1` when something
    /// was, so a script can branch on it (`if pdfcer scan-offpage … ; then`).
    /// That is a verdict delivered at the END of the run, not an early stop.
    ///
    /// For one log of everything in one pass:
    ///
    ///     pdfcer scan-offpage <folder> --recursive --detail -o report.txt
    ScanOffpage {
        /// PDFs and/or folders to scan.
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Descend into subfolders.
        #[arg(long, short)]
        recursive: bool,
        /// Ignored fringe in points. A border stroked exactly on the page
        /// edge overhangs by half its line width; reporting that would bury
        /// the real finding. Raising this does not find less — it looks less.
        #[arg(long, default_value_t = pdfcer_core::offpage::DEFAULT_TOLERANCE_PT)]
        tolerance: f64,
        /// Write the report here instead of to the screen.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// List every off-page object, not just the per-page counts.
        #[arg(long)]
        detail: bool,
        /// Print one line per affected FILE and nothing else — the form to
        /// pipe into a copy or a batch.
        #[arg(long, conflicts_with = "detail")]
        files_only: bool,
    },

    /// **Remove content drawn outside the page**, keeping the part that is on
    /// it (`Pass 294.0`, §12.5.6.23).
    ///
    /// Objects wholly off the page are cut away; objects crossing the edge are
    /// CUT AT THE EDGE, so what was on the sheet stays. That is redaction
    /// machinery, not a clip: the off-page bytes are removed from the content
    /// stream rather than hidden, which is the whole point — a clipped path is
    /// a path whose data survives.
    ///
    /// ⚠️ **Destructive and deliberate.** The removed content cannot be
    /// recovered from the output. Keep the input.
    RedactOffpage {
        /// PDFs and/or folders to clean.
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// How far beyond the marked bands the residual sweep may act. See
        /// `redact-apply --help`; the same sweep runs here.
        #[arg(long, value_enum, default_value_t = ResidualScopeArg::HiddenCarriers)]
        residual_scope: ResidualScopeArg,
        /// Descend into subfolders.
        #[arg(long, short)]
        recursive: bool,
        /// Output path, for a SINGLE input file.
        #[arg(short, long, conflicts_with = "out_dir")]
        output: Option<PathBuf>,
        /// Output folder, for a batch. The input tree's shape is preserved
        /// under it, so two drawings with the same file name in different
        /// product folders cannot overwrite each other.
        #[arg(long, conflicts_with = "output")]
        out_dir: Option<PathBuf>,
        /// Appended to each output's stem in a batch, before `.pdf`.
        #[arg(long, default_value = "-offpage")]
        suffix: String,
        /// Overwrite an output that already exists. Without this, an existing
        /// output is left alone and reported -- a re-run after a partial batch
        /// resumes rather than redoing.
        #[arg(long)]
        force: bool,
        /// Ignored fringe in points, as `scan-offpage`.
        #[arg(long, default_value_t = pdfcer_core::offpage::DEFAULT_TOLERANCE_PT)]
        tolerance: f64,
        /// Report what would be removed and write nothing.
        #[arg(long)]
        dry_run: bool,
    },

    /// Remove pages from a document.
    ///
    /// A page-tree splice: the pages leave the tree, ancestors' counts
    /// drop, and every object the removed pages owned exclusively is
    /// freed. Bookmarks and links that pointed at a removed page are
    /// reported, never silently repaired.
    ///
    /// NOT redaction. Under the default incremental save the removed
    /// pages' bytes remain in the file; deletion removes them from the
    /// document, not from the bytes.
    DeletePages {
        /// Input PDF.
        input: PathBuf,
        /// Pages to remove, 1-based and inclusive, e.g. `2,5-7`.
        #[arg(long)]
        pages: String,
        /// Page labels for the pages that remain. The document's label tree
        /// is rewritten either way; a document without one gets none.
        #[arg(long, value_enum, default_value_t = DeleteLabelsArg::Renumber)]
        labels: DeleteLabelsArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte (ARCHITECTURE.md §11.1).
        #[arg(long)]
        verify_undo: bool,
    },

    /// Put a document's pages in a new order.
    ///
    /// `--order` is the complete new sequence of 1-based page numbers —
    /// every page exactly once. A list that drops or repeats a page is
    /// refused, because that would be a delete or a duplicate wearing a
    /// reorder's name.
    ReorderPages {
        /// Input PDF.
        input: PathBuf,
        /// The new page order, e.g. `3,1,2` or `5-8,1-4`.
        #[arg(long)]
        order: String,
        /// Page labels after the move. `follow` rewrites the document's
        /// label tree; a document without one gets none.
        #[arg(long, value_enum, default_value_t = ReorderLabelsArg::Position)]
        labels: ReorderLabelsArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Rotate every page, or a selection, by a multiple of 90°.
    ///
    /// `--degrees` is a turn RELATIVE to each page's current rotation,
    /// which is how a rotate-right button behaves and what ISO 32000-1
    /// Table 30 ends up storing (an absolute `/Rotate`, computed as
    /// existing + increment). Pages at different rotations therefore stay
    /// different.
    Rotate {
        /// Input PDF.
        input: PathBuf,
        /// Rotation in degrees; a multiple of 90. Negative turns left.
        #[arg(long, allow_hyphen_values = true)]
        degrees: i32,
        /// Which pages to turn, 1-based. Defaults to all of them.
        #[arg(long, default_value = "all")]
        pages: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Set one page's rotation (ISO 32000-1 Table 30 `/Rotate`).
    ///
    /// Writes the entry on the page object itself, which overrides any
    /// value inherited from an ancestor page-tree node — so rotating one
    /// page never disturbs its siblings. By default the document is
    /// saved as an incremental update, leaving every prior byte (and
    /// therefore every existing signature) intact.
    RotatePage {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number to rotate.
        #[arg(long)]
        page: u32,
        /// Rotation in degrees; must be a multiple of 90. Negative and
        /// ≥360 values are accepted and normalized (Table 30 constrains
        /// only "a multiple of 90").
        #[arg(long, allow_hyphen_values = true)]
        degrees: i32,
        /// Treat `--degrees` as a turn relative to the page's current
        /// effective rotation rather than an absolute value.
        #[arg(long)]
        relative: bool,
        /// Output path. Naming the input replaces it; otherwise the input is not modified.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte (ARCHITECTURE.md §11.1). Costs one extra save.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Set one or more pages' sheet size (ISO 32000-1 §7.7.3.3
    /// `/MediaBox`).
    ///
    /// Writes the entry on each page object itself, which overrides any
    /// value inherited from an ancestor page-tree node — so resizing one
    /// page never disturbs its siblings (§7.7.3.4). Content is neither
    /// moved nor scaled: only the sheet boundary changes.
    ///
    /// Either `--size` (with optional `--landscape`) or an explicit
    /// `--width`/`--height` pair in points. `--size` accepts:
    /// `a0`…`a6`, `letter`, `legal`, `tabloid`, `executive`,
    /// `ansi-a`…`ansi-e`.
    SetPageSize {
        /// Input PDF.
        input: PathBuf,
        /// Which pages, 1-based: `3`, `1,4,7`, `2-5`, or `all`.
        #[arg(long, default_value = "1", value_name = "SPEC")]
        pages: String,
        /// A standard sheet size by name (`a1`, `ansi-d`, `letter`, …).
        #[arg(
            long,
            value_name = "NAME",
            required_unless_present = "width",
            conflicts_with_all = ["width", "height"]
        )]
        size: Option<String>,
        /// Use `--size` rotated to landscape (wider than tall) — the
        /// normal orientation for a drawing sheet.
        #[arg(long, requires = "size")]
        landscape: bool,
        /// Custom sheet width in points (1/72 inch). Requires `--height`.
        #[arg(long, requires = "height", value_name = "PT")]
        width: Option<f64>,
        /// Custom sheet height in points (1/72 inch). Requires `--width`.
        #[arg(long, requires = "width", value_name = "PT")]
        height: Option<f64>,
        /// Whether each page's crop box (the region readers show) moves
        /// with the new sheet.
        #[arg(long, value_enum, default_value_t = CropFollowArg::WhenMatched)]
        crop: CropFollowArg,
        /// Output path. Naming the input replaces it; otherwise the input is not modified.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte (ARCHITECTURE.md §11.1). Costs one extra save.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Set, reset or trim to content a page box on one or more pages —
    /// by default the crop box, the region every reader shows
    /// (ISO 32000-2 §14.11.2).
    ///
    /// Cropping hides content; it removes nothing. What lies outside the
    /// crop box is still in the file and comes back with `--reset`; to
    /// delete it, use `redact-mark --outside` and `redact-apply`.
    ///
    /// The entry is written on each page object, so siblings that inherit
    /// a shared crop box are untouched. `--box bleed|trim|art` edits that
    /// print-production box instead; with no entry it defaults to the
    /// crop box.
    ///
    /// Give one of:
    ///
    /// * `--rect x0,y0,x1,y1` in points (default user space);
    /// * `--reset` to remove the page's own entry (the crop box then
    ///   shows the whole sheet; the others follow the crop box);
    /// * `--remove-white-margins` to fit the box to what each page
    ///   paints, found on a 144 dpi render, grown by `--margin` points.
    ///   Each page's inferred rectangle is printed; a blank page is left
    ///   alone and noted.
    ///
    /// A rectangle reaching past the sheet is written as given and
    /// reported; readers use only the part on the sheet. A rectangle with
    /// no area, or entirely off the sheet, is refused.
    SetCropBox {
        /// Input PDF.
        input: PathBuf,
        /// Which pages, 1-based: `3`, `1,4,7`, `2-5`, or `all`.
        #[arg(long, default_value = "1", value_name = "SPEC")]
        pages: String,
        /// Only the odd-numbered pages of --pages.
        #[arg(long, conflicts_with = "even")]
        odd: bool,
        /// Only the even-numbered pages of --pages.
        #[arg(long)]
        even: bool,
        /// Which box to change.
        #[arg(long = "box", value_enum, default_value_t = PageBoxArg::Crop)]
        page_box: PageBoxArg,
        /// The rectangle `x0,y0,x1,y1` in points.
        #[arg(
            long,
            value_name = "X0,Y0,X1,Y1",
            allow_hyphen_values = true,
            required_unless_present_any = ["reset", "remove_white_margins"],
            conflicts_with_all = ["reset", "remove_white_margins"]
        )]
        rect: Option<String>,
        /// Remove the page's own entry for the box.
        #[arg(long, conflicts_with = "remove_white_margins")]
        reset: bool,
        /// Fit the box to each page's painted content.
        #[arg(long)]
        remove_white_margins: bool,
        /// Points of white kept around the content (default 0).
        #[arg(long, value_name = "PT", requires = "remove_white_margins")]
        margin: Option<f64>,
        /// Output path. Naming the input replaces it; otherwise the input is not modified.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte (ARCHITECTURE.md §11.1). Costs one extra save.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Scale pages' content onto a new sheet size.
    ///
    /// Each page's visible region is scaled uniformly and centred on the
    /// new sheet, and every page box becomes the new size. Annotations,
    /// measurement scales, viewports, article beads and every link or
    /// bookmark destination pointing at a scaled page move with the
    /// content. The page's own content streams are left byte-identical and
    /// wrapped in a scaling transform.
    ///
    /// The per-page scale factor, offset and mode are printed to stderr.
    ///
    /// Refused: a page carrying pdfcer-authored (ce) dimensions, whose
    /// model would no longer match the drawing.
    ///
    /// `--size` takes a sheet name (`a0`…`a6`, `letter`, `legal`,
    /// `tabloid`, `executive`, `ansi-a`…`ansi-e`) or `WIDTHxHEIGHT` in
    /// points, e.g. `595x842`.
    ScalePages {
        /// Input PDF.
        input: PathBuf,
        /// Which pages, 1-based: `3`, `1,4,7`, `2-5`, or `all`.
        #[arg(long, default_value = "all", value_name = "SPEC")]
        pages: String,
        /// Target sheet: a name (`a4`, `letter`, …) or `WIDTHxHEIGHT` in
        /// points.
        #[arg(long, value_name = "NAME|WxH")]
        size: String,
        /// `fit` leaves a margin; `fill` covers the sheet and crops.
        #[arg(long, value_enum, default_value_t = ScaleModeArg::Fit)]
        scale_mode: ScaleModeArg,
        /// `match` turns the target to each page's orientation (portrait
        /// stays portrait); `exact` uses it as given.
        #[arg(long, value_enum, default_value_t = ScaleOrientationArg::Match)]
        orientation: ScaleOrientationArg,
        /// Output path. Naming the input replaces it; otherwise the input is not modified.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte (ARCHITECTURE.md §11.1). Costs one extra save.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Set or remove document information entries (§14.3.3), keeping the
    /// XMP metadata packet in step.
    ///
    /// Creates an `/Info` dictionary if the file has none — the operator
    /// asked for the metadata by name, which is what distinguishes this
    /// from pdfcer stamping its own producer id (see `--producer`).
    ///
    /// Each edit is mirrored into the catalog's XMP packet in the same save:
    /// Title to dc:title, Author to dc:creator, Subject to dc:description,
    /// Keywords to pdf:Keywords, Creator to xmp:CreatorTool, and any other
    /// key to pdfx:KEY. A packet left alone is reported on stderr with the
    /// reason: --xmp off, a signed document, a custom key in a file claiming
    /// PDF/A-1, -2 or -3, a value XML cannot carry, or a packet that cannot
    /// be read. Dates are never set. Producer, CreationDate, ModDate and
    /// Trapped are refused with exit code 9.
    SetInfo {
        /// Input PDF.
        input: PathBuf,
        /// New `/Title`.
        #[arg(long)]
        title: Option<String>,
        /// New `/Author`.
        #[arg(long)]
        author: Option<String>,
        /// New `/Subject`.
        #[arg(long)]
        subject: Option<String>,
        /// New `/Keywords`.
        #[arg(long)]
        keywords: Option<String>,
        /// New `/Creator`: the program that made the original document.
        #[arg(long)]
        creator: Option<String>,
        /// Set any entry, standard or custom, as text. Repeatable.
        #[arg(long = "set", value_name = "KEY=VALUE", value_parser = parse_info_entry)]
        set: Vec<(String, String)>,
        /// Remove a field entirely. Repeatable. Removal is a distinct
        /// flag rather than "pass an empty string", because an empty
        /// title and an absent title are different things in the file
        /// and a script must be able to ask for either.
        #[arg(long = "clear", value_enum)]
        clear: Vec<InfoFieldArg>,
        /// Remove any entry by key. Repeatable. A key both set and removed
        /// is removed.
        #[arg(long = "remove", value_name = "KEY")]
        remove: Vec<String>,
        /// `sync` mirrors each edit into the XMP packet; `off` writes
        /// `/Info` only and reports the packet as skipped.
        #[arg(long, value_enum, default_value_t = XmpArg::Sync)]
        xmp: XmpArg,
        /// What to do with a signed document's packet. `leave` reports it
        /// as skipped; `update` rewrites it, which a validator may flag as
        /// a change after signing.
        #[arg(long, value_enum, default_value_t = XmpSignedArg::Leave)]
        xmp_signed: XmpSignedArg,
        /// What happens to a title's or subject's items in other languages
        /// when it is set.
        #[arg(long, value_enum, default_value_t = XmpLanguagesArg::ReplaceDuplicates)]
        xmp_languages: XmpLanguagesArg,
        /// How `/Author` becomes XMP author items. `split` writes one per
        /// `;`-separated name, except in a file claiming PDF/A-1.
        #[arg(long, value_enum, default_value_t = XmpAuthorsArg::Whole)]
        xmp_authors: XmpAuthorsArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// `/Producer` handling for `--mode full` (ignored otherwise).
        #[arg(long, value_enum, default_value_t = ProducerArg::Preserve)]
        producer: ProducerArg,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte (ARCHITECTURE.md §11.1). Costs one extra save.
        #[arg(long)]
        verify_undo: bool,
    },

    /// List every document information entry (§14.3.3) with its full value.
    ///
    /// One row per entry: the key, its kind (`text`, `name` or `other`) and
    /// the value with control characters escaped. A text value with bytes
    /// pdfcer could not decode is marked `(inexact)`.
    ListInfo {
        /// Input PDF.
        input: PathBuf,
        /// One JSON object instead of text rows.
        #[arg(long)]
        json: bool,
    },

    /// Add a geometric-markup annotation to a page (Pass 6.1, §12.5.6).
    ///
    /// Authors a fully-baked `/AP` appearance and patches the page's
    /// `/Annots` **without touching the page content stream**, saved
    /// incrementally by default so every prior byte (and signature) stays
    /// intact. The subtype selects which geometry flag is read:
    ///
    /// | `--type` | geometry flag | example |
    /// |---|---|---|
    /// | `square`, `circle` | `--rect x0,y0,x1,y1` | `--rect 72,72,300,200` |
    /// | `line` | `--line x0,y0,x1,y1` | `--line 72,100,300,100` |
    /// | `polygon`, `polyline` | `--points "x,y x,y …"` | `--points "72,72 200,72 140,180"` |
    /// | `ink` | `--strokes "x,y x,y \| x,y …"` | `--strokes "72,72 90,120 \| 200,80 230,140"` |
    /// | `highlight`, `underline`, `strikeout`, `squiggly` | `--quads "x1,y1,…,x8,y8 ; …"` or `--rect` (one marquee quad) | `--rect 72,90,300,110` |
    ///
    /// Refusals (all exit `9`, EDIT_REFUSED): an encrypted document, an
    /// enforced certification signature (DocMDP), a page out of range,
    /// empty geometry, or a malformed `/Annots`. A file pdfcer cannot open
    /// exits with the load error's own code (3/4).
    Annotate {
        /// Input PDF.
        input: PathBuf,
        /// Place what is added on this layer, named exactly as
        /// `list-layers` prints it. Refused (exit 9) when no layer has the
        /// name, or several do; pick one of those with `--layer-id`.
        #[arg(long, conflicts_with = "layer_id")]
        layer: Option<String>,
        /// Place what is added on the layer with this object number, the
        /// `id=` `list-layers` prints.
        #[arg(long)]
        layer_id: Option<u32>,
        /// Mark what is added as the hand signature for this signature
        /// field (its fully qualified name). The mark is ordinary page
        /// content, findable again with `list-hand-signatures`; no signature
        /// field or certificate signature is touched. Needs `--as-content`:
        /// a comment cannot carry the mark.
        #[arg(long, value_name = "FIELD", requires = "as_content")]
        hand_signature: Option<String>,
        /// The markup subtype to author.
        #[arg(long = "type", value_enum)]
        kind: AnnotKindArg,
        /// 1-based page number to annotate.
        #[arg(long)]
        page: u32,
        /// Rectangle `x0,y0,x1,y1` in default user space — for
        /// `square`/`circle`, and for a marquee text-markup (one quad).
        #[arg(long)]
        rect: Option<String>,
        /// Line `x0,y0,x1,y1` — for `line`.
        #[arg(long)]
        line: Option<String>,
        /// Vertices `x,y x,y …` — for `polygon`/`polyline`.
        #[arg(long)]
        points: Option<String>,
        /// Ink strokes `x,y x,y | x,y x,y` (`|` separates strokes) — for
        /// `ink`.
        #[arg(long)]
        strokes: Option<String>,
        /// Text-markup quads `x1,y1,…,x8,y8 ; …` (Z-order UL,UR,LL,LR) —
        /// overrides `--rect` for the text-markup subtypes.
        #[arg(long)]
        quads: Option<String>,
        /// The text to show — required for `freetext`, `text` (the note's
        /// popup body); optional for `stamp` (defaults to the stamp name).
        #[arg(long)]
        text: Option<String>,
        /// Standard-14 font `BaseFont` name for `freetext`/`stamp`
        /// (`Helvetica`, `Times-Roman`, `Courier`, …). Default `Helvetica`.
        #[arg(long, default_value = "Helvetica")]
        font: String,
        /// Font size in points for `freetext`. `0` = auto-size to the box
        /// height (a reviewable pdfcer heuristic — §12.7.3.3 mandates no
        /// formula). Default `12`.
        #[arg(long, default_value_t = 12.0)]
        size: f64,
        /// Justification for `freetext`: `left`, `center`, or `right`
        /// (`/Q` 0/1/2). Default `left`.
        #[arg(long, value_enum, default_value_t = QuadArg::Left)]
        quad: QuadArg,
        /// Wrap `freetext` to multiple lines within the box.
        #[arg(long)]
        multiline: bool,
        /// Sticky-note icon for `text`: `note` (default), `comment`,
        /// `key`, `help`, `newparagraph`, `paragraph`, `insert`.
        #[arg(long, value_enum, default_value_t = IconArg::Note)]
        icon: IconArg,
        /// Standard stamp name for `stamp` (`draft` default, `approved`,
        /// `confidential`, `final`, `experimental`, `expired`, …).
        #[arg(long, value_enum, default_value_t = StampArg::Draft)]
        stamp_name: StampArg,
        /// Stamp label size in points (default 12). Omit `--stamp-fit` and a
        /// label wider than `--rect` WIDENS the stamp rather than being cut.
        #[arg(long)]
        stamp_font_size: Option<f64>,
        /// What a stamp does when its label does not fit `--rect`:
        /// `grow` (default — widen the stamp), `shrink` (smaller text, same
        /// box), `clip` (cut the label).
        #[arg(long, value_enum, default_value_t = StampFitArg::Grow)]
        stamp_fit: StampFitArg,
        /// Stroke/mark colour as `RRGGBB` hex. Default is per-subtype
        /// (yellow for highlight, red otherwise).
        #[arg(long)]
        color: Option<String>,
        /// Interior fill colour as `RRGGBB` hex (`square`/`circle`/
        /// `polygon`; on `line`, fills closed arrowheads). Absent ⇒
        /// transparent interior.
        #[arg(long)]
        fill: Option<String>,
        /// Border/stroke width in points.
        #[arg(long, default_value_t = 1.0)]
        width: f64,
        /// Draw the border CLOUDY (`/BE << /S /C /I n >>`, ISO 32000-1
        /// §12.5.4 Table 167) at intensity `n` — a revision cloud.
        ///
        /// Valid on `square` and `polygon` only. **`n` is a continuous
        /// value in `0..=2`, not a choice of three**: Table 167 types it
        /// `number` and constrains it "in the range 0 to 2", so `1.5` is
        /// conformant and accepted.
        #[arg(long, value_name = "INTENSITY")]
        cloud: Option<f64>,
        /// Line endings at the start and end, `START,END`, each one of
        /// `none`, `square`, `circle`, `diamond`, `openarrow`,
        /// `closedarrow`, `butt`, `ropenarrow`, `rclosedarrow`, `slash`
        /// (`/LE`, ISO 32000-2 Table 179), or `open`/`closed` for short.
        ///
        /// `line` and `polyline` only. Absent: `open,open` on a line,
        /// `none,none` on a polyline. On a polyline the heads follow the
        /// first and last segments; `--fill` fills the closed shapes
        /// (square, circle, diamond and both closed arrows).
        #[arg(long, value_name = "START,END")]
        line_endings: Option<String>,
        /// Whole-annotation opacity `/CA`, `0.0`-`1.0` (ISO 32000-1
        /// §12.5.2 Table 164). Absent omits the key, which is the
        /// standard's default of fully opaque.
        ///
        /// Applied to the ANNOTATION as composited onto the page, not
        /// inside its appearance stream, so it never compounds with the
        /// appearance's own alpha. Valid for every subtype this
        /// subcommand authors -- Table 164 is the markup-annotation
        /// entry list, and a sticky note is a markup annotation exactly
        /// as a square is.
        ///
        /// Out of range is REFUSED, not clamped: authoring an opaque
        /// annotation and reporting success would hide the one thing the
        /// operator asked for.
        #[arg(long, value_name = "ALPHA")]
        opacity: Option<f64>,
        /// Draw the border DASHED: comma-separated on/off point lengths
        /// (`4,2` = 4 on, 2 off; `3` = the Table 166 default).
        ///
        /// A dashed revision cloud and a dashed leader are ordinary AEC
        /// markup. Omit for a solid border.
        ///
        /// Has no effect on a text markup (highlight, underline,
        /// strike-out, squiggly), which draws no `/BS` border.
        #[arg(long, value_name = "ON,OFF,...")]
        dash: Option<String>,
        /// Draw the shape as a highlighter: a borderless fill (a stroke for
        /// `ink`) in `--color`, default yellow, painted Multiply so the text
        /// beneath stays readable. For `square`, `circle`, `polygon` and
        /// `ink`; refused for every other type (`highlight` already is one).
        #[arg(long)]
        highlighter: bool,
        /// A `freetext` box's background as `RRGGBB` hex, painted under the
        /// text across the whole box. Absent leaves it transparent. Refused
        /// on every other type.
        #[arg(long, value_name = "RRGGBB")]
        background: Option<String>,
        /// The note text this annotation carries (`/Contents`, §12.5.2
        /// Table 164) — what a reviewer's comment panel shows as the comment
        /// (`Pass 150.0`).
        ///
        /// Geometric markup could be authored with a shape and a colour but
        /// no words. Every reviewer UI lists such an annotation with an empty
        /// body, which is a comment nobody can read.
        ///
        /// An empty string is accepted and is not the same as omitting this:
        /// it authors an annotation whose author and date are set and whose
        /// text is deliberately blank.
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// The note's author (`/T`) — §12.5.6.4 Table 170 defines it as
        /// *"the name of the person who created the annotation"*.
        ///
        /// Worth setting whenever `--note` is: an annotation with text and no
        /// author renders in every reviewer UI as a note from nobody, which
        /// reads as a broken panel rather than as an anonymous comment.
        /// `list-annotations` prints `author=none` beside it.
        #[arg(long, value_name = "NAME")]
        note_author: Option<String>,
        /// The note's modification date (`/M`), as a **PDF date string**
        /// (§7.9.4): `D:YYYYMMDDHHmmSS` with an optional `Z`/`+`/`-` offset.
        ///
        /// **pdfcer does not read a clock for you, and that is deliberate.**
        /// A wall-clock timestamp would make every authored annotation
        /// unreproducible — byte-identical output for identical input is an
        /// acceptance criterion across this project — and it would be a value
        /// pdfcer invented and wrote silently into your document. You know what
        /// "now" is; pass it.
        ///
        /// Malformed is REFUSED by name rather than written: the read side
        /// hands `/M` straight back as an opaque string, so a garbage date
        /// there looks authoritative and nothing downstream would report it.
        #[arg(long, value_name = "D:YYYYMMDDHHMMSS")]
        note_date: Option<String>,
        /// Draw the shape into the page's own content instead of adding a
        /// comment: it becomes an ordinary vector object beside the page's
        /// existing lines, which the object move, transform and delete
        /// commands then handle, and no comment list shows it.
        ///
        /// For the geometric types only (square, circle, line, polygon,
        /// polyline, ink, and the text-markup types); `freetext`, `text` and
        /// `stamp` are refused. `--opacity` is drawn through a graphics state.
        /// A note has nowhere to go in page content, so the note flags
        /// cannot be combined with this.
        ///
        /// Prints the index range of the new page objects.
        #[arg(long, conflicts_with_all = ["note", "note_author", "note_date"])]
        as_content: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Mark content for redaction (ISO 32000-1 §12.5.6.23, MARK phase).
    ///
    /// This is the non-destructive first phase: it authors reviewable
    /// `/Redact` annotations, saved into the document, that a later
    /// `redact-apply` turns into true removal. Nothing is removed here —
    /// the marks can be reviewed, moved, or deleted first. Give exactly
    /// one of `--rect`, `--search`, or `--pattern`.
    ///
    /// The saved marks are drawn as a RED OUTLINE, never a filled box, so
    /// a marked-but-unapplied document can never be mistaken for a redacted
    /// one. Verify with `list-redactions`, then run `redact-apply`.
    ///
    /// The summary line ends with `unreadable_codes=N type3_no_tounicode=N
    /// identity_no_tounicode=N`, as `find-text` prints them: the character
    /// codes the search could not read as text (so could not have matched),
    /// then the Type 3 and Identity fonts with no `/ToUnicode`. Non-zero
    /// means a search- or pattern-driven redaction may have missed content;
    /// the exit code is still 0 and a warning goes to stderr. `--rect` scans
    /// no text and reports zeros.
    RedactMark {
        /// Input PDF.
        input: PathBuf,
        /// Mark a single rectangle `x0,y0,x1,y1` (default user space) on
        /// `--page`.
        #[arg(long, group = "how")]
        rect: Option<String>,
        /// With `--rect`: mark everything on the page OUTSIDE the rectangle
        /// instead, so only the rectangle survives `redact-apply`. The
        /// outside reaches past the MediaBox to any content drawn beyond
        /// it, and ignores the crop box, so cropped-away content goes too.
        /// Content crossing the rectangle's edge is removed on apply.
        #[arg(long, requires = "rect")]
        outside: bool,
        /// Mark every occurrence of this exact text (search-and-redact).
        #[arg(long, group = "how")]
        search: Option<String>,
        /// Mark every match of a simple pattern: literal text where `#`
        /// matches any digit and `?` matches any single character (e.g.
        /// `###-##-####` for a US SSN).
        #[arg(long, group = "how")]
        pattern: Option<String>,
        /// Case-insensitive matching for `--search`/`--pattern` (ASCII).
        #[arg(long)]
        ignore_case: bool,
        /// 1-based page for `--rect` (ignored by search/pattern, which
        /// scan every page).
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Fill colour (`/IC`) applied to the region ON APPLY, as `RRGGBB`
        /// hex. Applies to `--rect`, `--search` and `--pattern` alike.
        ///
        /// OMITTING IT LEAVES THE REGION TRANSPARENT, not black: ISO
        /// 32000-1 Table 192 says an absent `/IC` leaves the interior
        /// transparent. Pass `--fill 000000` for a black box.
        #[arg(long)]
        fill: Option<String>,
        /// Overlay text (`/OverlayText`) drawn over the fill on apply,
        /// wrapped and clipped to the region. Applies to `--rect`,
        /// `--search` and `--pattern` alike.
        ///
        /// Base-14 Latin this build: a character with no WinAnsi code is
        /// drawn as `?` and counted in the `redact-apply` report.
        #[arg(long)]
        overlay_text: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
    },

    /// **Remove embedded font programs** — a DRY RUN unless `--apply`.
    ///
    /// The first destructive font operation. It strikes `/FontFile`,
    /// `/FontFile2` or `/FontFile3` from the `/FontDescriptor` (§9.9
    /// Table 126), leaving a font reference the reader satisfies by
    /// substitution, and frees the program's object.
    ///
    /// ONLY a font whose `list-fonts` verdict is `removable` may go.
    /// Every other font is refused **by name, with its reason printed** —
    /// never silently, never merely missing from the output. That is a
    /// deliberate divergence from Acrobat, which refuses the same fonts by
    /// leaving them out of its list with no explanation anywhere. Measured
    /// over 4,023 real files, refusal is the majority case by a wide margin:
    /// of 1,560 embedded fonts, 28.8 % removable, 53.6 % symbolic with a
    /// built-in encoding, 12.9 % glyph-index encoded, 4.4 % embedded CMap.
    ///
    /// APPEARANCE CHANGES. `/Widths` is preserved, so every glyph keeps
    /// its exact advance, but the substituted face's own shapes and widths
    /// are not those numbers. Text sits in the same places and looks
    /// different. This is a certainty, not a risk.
    ///
    /// BYTES ARE RECLAIMED BY `--mode full`, NOT by the default
    /// incremental save. An incremental update appends a revision; the
    /// freed program's bytes stay in the prior revision and the file gets
    /// LARGER. Both numbers are printed so the difference cannot be missed.
    ///
    /// By default the six-letter §9.6.4 subset tag is stripped from
    /// `/BaseFont` and `/FontName` together (Table 122 makes them equal by
    /// `shall`), because `ABCDEF+Arial` matches no installed font once the
    /// program is gone. `--keep-subset-tag` leaves both alone.
    ///
    /// A PDF/A-identified document is refused unless `--acknowledge-pdfa`:
    /// every part of ISO 19005 requires embedded fonts, so unembedding
    /// breaks the conformance the file claims about itself.
    ///
    /// WHICH FONTS IS REQUIRED — pass `--all-removable` to take every font
    /// whose verdict is `removable`, or name them individually with
    /// `--font`. There is no default: pdfcer does not guess at the scope of
    /// an edit, least of all a destructive one.
    // Same `required(true)` hazard as `embed-font` above, shipped in the same
    // Pass and found by checking whether that bug was a one-off. It was not:
    // `unembed-font <file>` parsed cleanly, selected nothing, and printed
    // `fonts=0 refused=0 unmatched=0` followed by "Every refusal is printed
    // above with its reason" — with nothing printed.
    #[command(group = clap::ArgGroup::new("which").required(true))]
    UnembedFont {
        /// Input PDF.
        input: PathBuf,
        /// A font to unembed, by `/BaseFont` or by its family name — both
        /// `ABCDEF+Arial` and `Arial` work. Repeatable. A name that matches
        /// nothing is reported and exits non-zero.
        #[arg(long, group = "which")]
        font: Vec<String>,
        /// Unembed every font whose verdict is `removable`.
        #[arg(long, group = "which")]
        all_removable: bool,
        /// Actually write the output. Without it this is a DRY RUN: the
        /// full report is printed and no file is written.
        ///
        /// Inverted from most tools on purpose, the same way `print`
        /// requires `--send`: this removes something the file cannot get
        /// back, so the default has to be the one that cannot surprise
        /// anybody.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Which save path to use. `full` is the one that actually
        /// reclaims the bytes — see the command description.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Verify that undoing the operation reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
        /// Leave the §9.6.4 subset tag on `/BaseFont` and `/FontName`.
        #[arg(long)]
        keep_subset_tag: bool,
        /// Proceed on a document that identifies itself as PDF/A.
        /// Unembedding breaks that conformance; this says you know.
        #[arg(long)]
        acknowledge_pdfa: bool,
    },

    /// **Embed the programs for fonts the document ALREADY NAMES** — a DRY
    /// RUN unless `--apply`.
    ///
    /// **It does not add a new font to the document.** This fills in the
    /// missing *program* for a face the PDF already references; it cannot
    /// introduce a typeface the file does not use. Nothing currently can —
    /// `format-text --set-font` selects only among the fonts a page already
    /// carries. The heading previously read *"add the font programs a
    /// document is missing"*, which is true and reads like the other thing.
    ///
    /// The constructive mirror of `unembed-font`, and the fix for the one
    /// thing every print-on-demand service rejects a book for: a font the
    /// PDF names but does not carry. `list-fonts` reports it as
    /// `not-embedded=N`; this drives that number down and prints what is
    /// left.
    ///
    /// THE SOURCE FONTS COME FROM `--font-dir`. pdfcer never goes looking
    /// on its own. Point it at a folder holding the faces — on Windows,
    /// `--font-dir C:\Windows\Fonts` — and every face there is matched
    /// against the document's font names. A font nothing answers to is
    /// reported BY NAME, with what would satisfy it.
    ///
    /// CHARACTER POSITIONS DO NOT MOVE. A PDF spaces text from its own
    /// `/Widths` array, never from the font program (§9.6.2.1 Table 111),
    /// and this command either leaves that array untouched or writes it from
    /// the Adobe Core-14 metrics a reader was already applying. What changes
    /// is the letterforms. That is a certainty in both directions: the
    /// layout is safe, and the shapes WILL differ where the face is not the
    /// original.
    ///
    /// EXACT vs SUBSTITUTE is printed per font. `exact` means the folder
    /// held the face the document names. `alias` means a metric-compatible
    /// stand-in was used (`Helvetica` → `Arial`). `bundled` means one of
    /// pdfcer's own substitute faces, which is off unless
    /// `--use-bundled-fonts` is passed.
    ///
    /// A font whose own licensing field says it may not be embedded is
    /// refused by name (§9.9). So are composite (CID) fonts, whose character
    /// codes are positions inside the specific program that is missing —
    /// no other face can stand in for one without drawing the wrong
    /// characters.
    ///
    /// The file gets BIGGER. Programs are compressed on the way in, and both
    /// save modes keep them.
    ///
    /// WHICH FONTS IS REQUIRED — pass `--all-missing` to take every font
    /// the document is missing, or name them individually with `--font`.
    /// There is no default: pdfcer does not guess at the scope of an edit.
    // `required(true)` IS LOAD-BEARING, not tidiness. `#[arg(group = "x")]`
    // makes a group that enforces mutual exclusion but is NOT required by
    // default, so "exactly one of these" silently means "zero or one of
    // these". With neither flag the selection parsed as an empty NAME LIST,
    // and the resulting no-op was invisible in every direction: an empty
    // name list selects no fonts, produces no `unmatched` rows (no name
    // failed to match), and under a non-`AllMissing` selection an unselected
    // font is deliberately not reported as a refusal. The operator got
    // `fonts=0 refused=0 unmatched=0` over a document with missing fonts and
    // a font folder that could resolve them — a shipped feature that read as
    // completely broken. Every pre-existing test passed `--all-missing` and
    // so could not see it (R151's shape). `unembed-font` had it too.
    #[command(group = clap::ArgGroup::new("which-embed").required(true))]
    EmbedFont {
        /// Input PDF.
        input: PathBuf,
        /// A font to embed into, by `/BaseFont` or family name — both
        /// `ABCDEF+Arial` and `Arial` work. Repeatable. A name that matches
        /// nothing is reported and exits non-zero.
        #[arg(long, group = "which-embed")]
        font: Vec<String>,
        /// Embed into every font the document does not carry a program for.
        #[arg(long, group = "which-embed")]
        all_missing: bool,
        /// A folder of font files to resolve the document's font names
        /// against. Repeatable; later folders win a duplicate name.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// Also offer pdfcer's own bundled standard-14 substitute faces when
        /// no supplied folder answers to a name.
        ///
        /// OFF by default, and not for a technical reason: the bundled
        /// faces are BSD-3-Clause (see `THIRD_PARTY_LICENSES.md`), and
        /// embedding one puts it inside a document you then distribute —
        /// which carries that licence's attribution condition with it.
        /// That is your decision to make, so pdfcer does not make it for you.
        #[arg(long)]
        use_bundled_fonts: bool,
        /// Actually write the output. Without it this is a DRY RUN: the full
        /// report is printed and no file is written.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Which save path to use. Both keep the embedded programs;
        /// `incremental` leaves the input revision byte-identical.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Verify that undoing the operation reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Apply redactions: TRULY REMOVE the marked content (§12.5.6.23).
    ///
    /// The one destructive, irreversible operation in pdfcer. It
    /// removes the covered glyphs from the content stream (advance-
    /// preserving, so surviving text stays put), CUTS vector paths at the
    /// region boundary (strokes against the region widened by their stroke
    /// width, fills to the region's complement; a path wholly inside is
    /// deleted), DESTROYS the covered
    /// samples of any image a region touches (decoded, cleared, re-encoded
    /// losslessly; an image a region contains entirely is removed outright;
    /// an image also painted elsewhere is copied so the other placements
    /// keep it), scrubs duplicating carriers (`/Info`, XMP), decomposes
    /// object streams so no removed object survives compressed, removes the
    /// marks, and writes a FORCED FULL REWRITE with no prior revision — so
    /// nothing is recoverable.
    ///
    /// It prints a REDACTION REPORT of exactly what was removed and which
    /// carriers were scrubbed or left. If any carrier could not be scrubbed
    /// (XFA, a tagged ActualText copy, an attachment, a malformed vector
    /// path that could not be cut), apply exits non-zero UNLESS you pass
    /// `--acknowledge-residuals` — there is no path
    /// where a partial redaction reads as complete. A mark over an image
    /// whose samples pdfcer cannot decode is RETAINED in the output (left
    /// unapplied, named in the report with its reason) while every other
    /// mark applies; only when no mark at all can be applied is the run
    /// refused.
    ///
    /// AFTER the surgery it runs a RESIDUAL SWEEP over every object in the
    /// file, looking for the redacted text surviving somewhere the marks did
    /// not cover -- a document-information entry, an XMP packet, a superseded
    /// content stream. `--residual-scope` governs how far that sweep may ACT;
    /// it never governs what it REPORTS. The default scrubs carriers you
    /// cannot see and leaves drawn page content alone, because removing an
    /// unmarked occurrence of a common word is destruction, not diligence.
    ///
    /// Before writing, an ABSENCE CHECK looks for each removed string (4+
    /// characters) in the output. Still drawn on a page: nothing is written
    /// and the run exits non-zero, unless you pass `--allow-drawn-survivors`
    /// (usually the same words outside the marked area). Found anywhere else,
    /// such as inside a font or an attachment, or not every stream could be
    /// read: the file is written but the run exits non-zero unless you pass
    /// `--acknowledge-unverified`. The `absence:` line says `verified` only
    /// when the text was found nowhere.
    RedactApply {
        /// Input PDF carrying `/Redact` marks.
        input: PathBuf,
        /// Output path for the redacted document.
        #[arg(short, long)]
        output: PathBuf,
        /// How far beyond the marked regions the residual sweep may act.
        /// Every match a narrower scope declines is still counted and named.
        #[arg(long, value_enum, default_value_t = ResidualScopeArg::HiddenCarriers)]
        residual_scope: ResidualScopeArg,
        /// Acknowledge disclosed, un-scrubbed carrier residuals and exit 0
        /// anyway (the removal itself always happens; this only governs the
        /// exit code for the disclosed residuals).
        #[arg(long)]
        acknowledge_residuals: bool,
        /// Write the output even though a removed string still occurs in
        /// drawn content (each one is listed). Without it nothing is written.
        #[arg(long)]
        allow_drawn_survivors: bool,
        /// Exit 0 even though the absence check could not say `verified`
        /// (the file is written either way).
        #[arg(long)]
        acknowledge_unverified: bool,
        /// Draw each mark's fill and overlay text even where the marked area
        /// lies outside the page. By default it is cut back to the page, and
        /// not drawn at all for an area wholly off the page, so removing
        /// off-page content does not leave boxes off the page.
        #[arg(long)]
        overlay_off_page: bool,
    },

    /// Encrypt a document with **AES-256 (`/R` 6)** and a user and/or owner
    /// password (`Pass 5.4`).
    ///
    /// Only AES-256 `/R` 6 is written — no RC4, no `/R` 2–5. An empty user
    /// password (omit `--user-password`) makes a permissions-only document that
    /// opens with no prompt but still carries the `/P` bits.
    ///
    /// Permissions default to ALL granted. Restrict with `--allow` (grant only
    /// the listed bits) and/or `--deny` (remove bits from the granted set).
    /// Bit names: `print`, `print-high-quality`, `modify-contents`, `copy`,
    /// `annotate`, `fill-forms`, `accessibility-extract`, `assemble`.
    ///
    /// PDF permissions are a request, not a lock — see the notice this prints.
    Encrypt {
        /// The document to encrypt.
        input: PathBuf,
        /// Where to write the encrypted document.
        output: PathBuf,
        /// The user password (opens the document; `/P`-limited). Omit for a
        /// permissions-only document. Prefer `--user-password-file`.
        #[arg(long)]
        user_password: Option<String>,
        /// Read the user password from a file (first line; `-` for stdin).
        #[arg(long, conflicts_with = "user_password")]
        user_password_file: Option<PathBuf>,
        /// The owner password (full access regardless of `/P`). Prefer
        /// `--owner-password-file`.
        #[arg(long)]
        owner_password: Option<String>,
        /// Read the owner password from a file (first line; `-` for stdin).
        #[arg(long, conflicts_with = "owner_password")]
        owner_password_file: Option<PathBuf>,
        /// Grant ONLY these permission bits (comma-separated or repeated).
        /// Default: all granted.
        #[arg(long, value_delimiter = ',')]
        allow: Vec<String>,
        /// Remove these permission bits from the granted set (comma-separated
        /// or repeated).
        #[arg(long, value_delimiter = ',')]
        deny: Vec<String>,
        /// Leave the `/Metadata` stream in clear (default: encrypt it too).
        #[arg(long)]
        no_encrypt_metadata: bool,
    },
    /// Re-key an ENCRYPTED document with a new permission set (and optionally
    /// new passwords), keeping AES-256 `/R` 6 (`Pass 5.4`).
    ///
    /// Owner-only: open the document with the OWNER password via
    /// `--open-password`/`--open-password-file`. `/P` is bound into the
    /// encryption at the byte level, so setting it re-derives the whole
    /// `/Encrypt` dictionary under a fresh key.
    SetPermissions {
        /// The encrypted document to re-key.
        input: PathBuf,
        /// Where to write the re-keyed document.
        output: PathBuf,
        /// The new user password (default: reuse via `--user-password`).
        #[arg(long)]
        user_password: Option<String>,
        /// Read the new user password from a file (first line; `-` for stdin).
        #[arg(long, conflicts_with = "user_password")]
        user_password_file: Option<PathBuf>,
        /// The new owner password.
        #[arg(long)]
        owner_password: Option<String>,
        /// Read the new owner password from a file (first line; `-` for stdin).
        #[arg(long, conflicts_with = "owner_password")]
        owner_password_file: Option<PathBuf>,
        /// Grant ONLY these permission bits. Default: all granted.
        #[arg(long, value_delimiter = ',')]
        allow: Vec<String>,
        /// Remove these permission bits from the granted set.
        #[arg(long, value_delimiter = ',')]
        deny: Vec<String>,
        /// Leave the `/Metadata` stream in clear (default: encrypt it too).
        #[arg(long)]
        no_encrypt_metadata: bool,
    },
    /// Remove encryption from a document (`Pass 5.4`).
    ///
    /// Owner-only: open the document with the OWNER password via
    /// `--open-password`/`--open-password-file`. The output is a plaintext
    /// document that opens with no password.
    RemoveEncryption {
        /// The encrypted document.
        input: PathBuf,
        /// Where to write the plaintext document.
        output: PathBuf,
    },
    /// List the trust anchors in an installed Acrobat/Reader trust store
    /// (`Pass 10.2`) — READ-ONLY.
    ///
    /// Adobe's downloaded AATL and EU Trusted Lists (EUTL) certificates live in
    /// `addressbook.acrodata` (a `%PPKLITE-` COS file). This reads that store
    /// and reports what it trusts, so you can see the anchor set BEFORE anything
    /// relies on it. It changes nothing and contacts no network.
    ///
    /// By default it auto-locates `%APPDATA%\Adobe\Acrobat\<track>\Security\
    /// addressbook.acrodata`; pass `--file` to point at a specific one.
    ///
    /// NOTE: pdfcer does not yet EVALUATE signatures against these anchors
    /// (that is a later, opt-in step); this subcommand only shows the store.
    /// Reading Adobe's own already-downloaded file is a local read of your
    /// file; whether relying on it fits Adobe's Reader licence is your call.
    TrustStoreList {
        /// Read a specific `addressbook.acrodata` instead of auto-locating.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Show only anchors from this list: `aatl`, `eutl`, `adbe`, or `all`
        /// (default `all`).
        #[arg(long, default_value = "all")]
        source: String,
        /// List every anchor's subject/issuer, not just the per-source counts.
        #[arg(long)]
        identities: bool,
    },
    /// List the `/Redact` marks awaiting apply in a document.
    ///
    /// Reports the count and per-page inventory computed from the
    /// document's own annotations (never a session counter), so a script
    /// can detect a marked-but-not-applied file before shipping it.
    ListRedactions {
        /// Input PDF.
        input: PathBuf,
    },

    /// Stamp Bates numbers across a batch of PDFs.
    ///
    /// Numbers run on from one file to the next in the order the files are
    /// given: three 4-page files starting at 1 get 1-4, 5-8 and 9-12. Each
    /// label is PREFIX, the number zero-padded to DIGITS, then SUFFIX, drawn
    /// in 10 pt Helvetica as page content, upright on the page as displayed,
    /// and marked as a Bates pagination artifact so text extraction can tell
    /// it from the page's own text.
    ///
    /// Every file is stamped in memory before any is written, so a refusal
    /// anywhere writes nothing. Outputs go to --out-dir and never replace an
    /// input. Each save appends a revision, leaving the original bytes intact.
    ///
    /// Refused (exit 9): a label character Helvetica cannot draw, a number
    /// wider than DIGITS, an encrypted or certified file. A signed file is
    /// stamped, and the effect on its signatures is stated on stderr.
    ///
    /// With --replace, Bates labels an earlier pdfcer bates-stamp put on the
    /// selected pages are removed first, so a renumbered set does not sit on
    /// top of the old one. Labels from any other producer are never touched.
    ///
    /// Prints `stamped <in> -> <out> pages= first= last= signature= removed=`
    /// per file (`removed` counts labels taken off by --replace), then
    /// `bates-stamp files= pages= first= last= next=`; `next` is the --start
    /// for a following batch.
    BatesStamp {
        /// Input PDFs, in numbering order.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Folder the stamped copies are written to.
        #[arg(long)]
        out_dir: PathBuf,
        /// The first number.
        #[arg(long, default_value_t = 1)]
        start: u64,
        /// Text before the number. May begin with `-`.
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        prefix: String,
        /// Text after the number. May begin with `-`.
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        suffix: String,
        /// Zero-padded width of the number, 1 to 15.
        #[arg(long, default_value_t = 6)]
        digits: u8,
        /// Where the label sits on the displayed page.
        #[arg(long, value_enum, default_value_t = BatesPositionArg::BottomRight)]
        position: BatesPositionArg,
        /// Distance from the page edges, in points.
        #[arg(long, default_value_t = 36.0)]
        margin: f64,
        /// Font size, in points.
        #[arg(long, default_value_t = 10.0)]
        size: f64,
        /// Pages to stamp in each file, 1-based: `all`, `3`, `1-4,7`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// How each output file is named.
        #[arg(long, value_enum, default_value_t = BatesNameArg::Keep)]
        name: BatesNameArg,
        /// Remove pdfcer Bates labels already on the selected pages first.
        #[arg(long)]
        replace: bool,
    },

    /// Remove the Bates numbers pdfcer bates-stamp added, across a batch.
    ///
    /// A label is recognised only by the exact content bates-stamp writes, so
    /// another producer's Bates numbers, and page text that merely looks like
    /// one, are left alone. The page's own content is kept verbatim. Each
    /// output keeps its input's file name, goes to --out-dir and never
    /// replaces an input; each save appends a revision, so the labels remain
    /// recoverable from the earlier revision. A file with no labels is
    /// written unchanged.
    ///
    /// Every file is processed in memory before any is written, so a refusal
    /// anywhere writes nothing. Refused (exit 9): an encrypted or certified
    /// file. A signed file is changed, and the effect on its signatures is
    /// stated on stderr.
    ///
    /// Prints `removed <in> -> <out> pages= labels= signature=` per file, then
    /// `bates-remove files= labels=`.
    BatesRemove {
        /// Input PDFs.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Folder the cleaned copies are written to.
        #[arg(long)]
        out_dir: PathBuf,
        /// Pages to clean in each file, 1-based: `all`, `3`, `1-4,7`.
        #[arg(long, default_value = "all")]
        pages: String,
    },

    /// Convert a PDF to PDF/A (conformance B), claimed only when it validates.
    ///
    /// The steps, each printed as a `step:` line: embed missing fonts (only
    /// with `--font-dir` or `--use-bundled-fonts`), remove every action
    /// PDF/A forbids (each removal is a `note:` line), keep or add an output
    /// intent, add a document ID, and write the claim into the XMP metadata.
    /// The saved bytes are then validated as `validate-pdfa` would. If they
    /// fail, the claim is not written and, unless `--write-partial`, nothing
    /// is saved.
    ///
    /// Form widgets with no appearance get one (pdfcer's own check box or
    /// button artwork, or an empty one), each disclosed as a `note:` line.
    ///
    /// Not converted yet, so still reported as failures: a radio button
    /// with no appearance and no on-state name, DeviceCMYK beside a non-CMYK output intent, and a
    /// dynamic XFA form, unless `--materialize-xfa`.
    ///
    /// Exit 0 when claimed; 18 when the claim was refused (with or without
    /// `--write-partial`); 9 for a signed input without `--allow-signed` or
    /// `--remove-signatures`, an encrypted input, a certified input without
    /// `--remove-signatures`, or an unreadable `--icc`.
    ToPdfa {
        /// Input PDF.
        input: PathBuf,
        /// PDF/A level: `1b`, `2b` or `3b`.
        #[arg(long, value_parser = parse_pdfa_level)]
        level: pdfcer_core::preflight::PdfaLevel,
        /// An RGB ICC profile (usually sRGB) for the output intent, used only
        /// when the document has none to share. pdfcer ships no profile, so
        /// without one a page painting device colour still fails.
        #[arg(long)]
        icc: Option<PathBuf>,
        /// At 2b and 3b, an RGB, CMYK or grey ICC profile installed as that
        /// family's default colour space when the document paints it and
        /// the output intent does not cover it (for example a CMYK profile
        /// for DeviceCMYK beside an sRGB intent). Repeatable. At 1b, where
        /// defaults do not count, a CMYK profile is instead the CMYK that
        /// DeviceCMYK is read as when converted to the intent (noted as
        /// inferred); RGB and grey ones are unused.
        #[arg(long = "default-icc", value_name = "ICC")]
        default_icc: Vec<PathBuf>,
        /// A folder searched for the programs of unembedded fonts.
        /// Repeatable; later folders win a duplicate name. Each font found
        /// is named on stderr.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// Also offer pdfcer's bundled standard-14 substitute faces for
        /// fonts no folder supplies. Each substitution is named on stderr.
        #[arg(long)]
        use_bundled_fonts: bool,
        /// Convert a signed PDF. The conversion invalidates its signatures,
        /// which is stated in the report.
        #[arg(long)]
        allow_signed: bool,
        /// Remove every signature first, so a signed PDF converts and the
        /// result is no longer signed. Each signed field keeps its
        /// appearance; the certification and usage rights go too. Each
        /// removal is listed. Also converts a certified PDF.
        #[arg(long)]
        remove_signatures: bool,
        /// Remove the attachments the level forbids: all of them at 1b,
        /// and at 2b each that is not itself a PDF/A-1 or -2 file. Each
        /// removal is listed. Without it they are kept and the claim is
        /// refused.
        #[arg(long)]
        remove_attachments: bool,
        /// Print one JSON object instead of report lines.
        #[arg(long)]
        json: bool,
        /// When the claim is refused, save the conversion without it.
        #[arg(long)]
        write_partial: bool,
        /// Claim only when every requirement was checked and passed. No
        /// level can reach that yet, so this always refuses today.
        #[arg(long)]
        require_conforms: bool,
        /// On a dynamic XFA form, first write its computed pages (as
        /// `xfa-materialize` does: field values drawn, not fillable, fonts
        /// embedded) so the form is converted rather than its placeholder
        /// page. The layout is pdfcer's and is stated in the report. A
        /// signed form also needs `--remove-signatures`. No effect on any
        /// other document.
        #[arg(long)]
        materialize_xfa: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },

    #[cfg(feature = "signing")]
    /// **Sign a PDF** with a PKCS#12 digital ID — PAdES B-B by default
    /// (`Pass 10.9`; ISO 32000-1 §12.8, ETSI EN 319 142-1).
    ///
    /// The signature is appended as an incremental update, so every byte of
    /// the input — and every signature already in it — is preserved; a second
    /// `sign` on the output adds a second signature and the first still
    /// verifies. The `.pfx`'s integrity MAC is checked first (a wrong
    /// `--password` fails there, by name), both PKCS#12 encryption eras are
    /// read, and the signer's certificate chain is embedded in the CMS. Before
    /// the file is written pdfcer re-reads it and verifies its own signature
    /// with `verify-signatures`' engine; a signature pdfcer cannot verify is
    /// never written.
    ///
    /// `--format`: `cades` (default) writes `/SubFilter /ETSI.CAdES.detached`
    /// (PAdES); `pkcs7` writes `adbe.pkcs7.detached` (the widest legacy
    /// reader support). Both are CMS, both detached, both carry the
    /// `signing-certificate-v2` attribute. `--algorithm` defaults to the key's
    /// own: RSA PKCS#1 v1.5 for an RSA key, ECDSA for an EC key; `rsa-pss` is
    /// the PAdES-preferred RSA scheme.
    ///
    /// `--signing-time` is the `/M` the signature claims, as a PDF date
    /// (`D:YYYYMMDDHHmmSSZ`). pdfcer's engine reads no clock; when the flag
    /// is absent THIS COMMAND derives the time from the system clock and
    /// PRINTS that it did (project rule 4 — a derived value is disclosed,
    /// never silent). `--reason`, `--location`, `--contact`, `--name` are the
    /// signer's own words, written verbatim.
    ///
    /// Invisible by default (`/Rect [0 0 0 0]`, nothing drawn). `--visible
    /// x0,y0,x1,y1` places a widget on `--page` showing a frame and, in
    /// Helvetica shrunk to fit, the signer's name, the date and
    /// `--reason`/`--location` when given; the lines are printed on success,
    /// and a box too small for them at 4 pt is refused by name.
    ///
    /// `--certify` (with `--mdp-level none|form-fill|annotate`) makes it a
    /// CERTIFICATION signature: the document's author signature, carrying
    /// the DocMDP permission every conforming reader enforces on later
    /// changes. It must be the first signature and there is one per
    /// document; both are refused by name. The level and its meaning are
    /// printed; `verify-signatures` reports them back.
    ///
    /// Refused by name, nothing written: a signing time that is not a PDF
    /// date; an encrypted document (the incremental writer cannot append to
    /// one yet); a document opened through cross-reference recovery; a
    /// certification signature whose `/DocMDP` permission is 1 (no changes);
    /// a colliding `--field-name`; a `--page` out of range; a CMS larger than
    /// `--reserve` bytes (default 12288 — raise it for a long chain).
    ///
    /// The level printed is `B-T` when `--tsa-url` embedded a signature
    /// time-stamp, else `B-B`: pdfcer embeds no revocation data yet, and
    /// never claims a level the material does not support. Exit 12 when the
    /// signature was refused, failed self-verification, or the time-stamp
    /// could not be obtained or verified (a requested B-T is never downgraded
    /// to B-B); 9 for a refused request; 3 for a file that cannot be read or
    /// written.
    Sign {
        /// Input PDF.
        input: PathBuf,
        /// PKCS#12 (`.p12`/`.pfx`) digital ID: private key + certificate chain.
        #[arg(long)]
        cert: PathBuf,
        /// The container's password. Empty if omitted.
        #[arg(long, default_value = "")]
        password: String,
        /// Output path for the signed PDF.
        #[arg(short, long)]
        output: PathBuf,
        /// `cades` (PAdES, default) or `pkcs7` (`adbe.pkcs7.detached`).
        #[arg(long, value_enum, default_value_t = SignFormatArg::Cades)]
        format: SignFormatArg,
        /// Signature algorithm; default is the key's own (RSA PKCS#1 v1.5 or
        /// ECDSA).
        #[arg(long, value_enum)]
        algorithm: Option<SignAlgorithmArg>,
        /// The claimed signing time as a PDF date (`D:20260905120000Z`).
        /// Derived from the system clock, and disclosed, when absent.
        #[arg(long)]
        signing_time: Option<String>,
        /// `/Name` — the signer's display name.
        #[arg(long)]
        name: Option<String>,
        /// `/Reason` — why the document is being signed.
        #[arg(long)]
        reason: Option<String>,
        /// `/Location` — where, in the signer's words.
        #[arg(long)]
        location: Option<String>,
        /// `/ContactInfo`.
        #[arg(long)]
        contact: Option<String>,
        /// RFC 3161 time-stamping authority URL (`http://` or `https://`):
        /// embed a signature time-stamp, making the signature PAdES B-T. The
        /// TSA's answer is verified (status, imprint, nonce, time-stamping
        /// certificate, signature) before it is embedded, and its time,
        /// authority, serial and policy are printed. The token shares
        /// `--reserve` with the signature; raise it for a long TSA chain.
        /// Needs a build with the `download` feature; refused by name
        /// otherwise.
        #[arg(long, value_name = "URL")]
        tsa_url: Option<String>,
        /// Make this a CERTIFICATION (author) signature (`Pass 10.12`, ISO
        /// 32000-1 §12.8.2.2): writes the `/DocMDP` transform and the
        /// catalog's `/Perms`, which every conforming reader enforces on
        /// later changes. Must be the document's FIRST signature, and a
        /// document carries only one — both refused by name. Level from
        /// `--mdp-level`; without it, the standard's default (`form-fill`,
        /// P=2), printed so the choice is never silent.
        #[arg(long)]
        certify: bool,
        /// What a certified document still permits (Table 254): `none`
        /// (P=1, any change invalidates), `form-fill` (P=2, form fill-in
        /// and signing — the default), `annotate` (P=3, also annotations).
        /// Implies `--certify`.
        #[arg(long, value_enum)]
        mdp_level: Option<MdpLevelArg>,
        /// The signature field's name; `Signature1`, `Signature2`, … when
        /// absent. Naming an EXISTING, empty `/FT /Sig` field signs INTO it
        /// (`Pass 10.13`): its own rectangle and page place the signature,
        /// a `/Lock` on it becomes a `/FieldMDP` lock, and its seed-value
        /// constraints (`/SV`) are enforced in full — a required one this
        /// request does not meet, or one pdfcer cannot evaluate, is refused
        /// by name. An already-signed field, a non-signature field, or
        /// `--visible` alongside an existing field are refused.
        #[arg(long)]
        field_name: Option<String>,
        /// Make the signature visible: the widget rectangle `x0,y0,x1,y1` in
        /// points on `--page`. The box shows a frame and, in Helvetica shrunk
        /// to fit, the signer's name, the date, and `--reason`/`--location`
        /// when given; a box too small for that text at 4 pt is refused by
        /// name (never clipped). The lines are printed on success.
        #[arg(long, allow_hyphen_values = true)]
        visible: Option<String>,
        /// 1-based page for `--visible`.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// An image (PNG, JPEG, GIF, BMP, TIFF) drawn in a visible
        /// signature's box beside the text: at the left of a wide box, at the
        /// top of a tall one, aspect ratio kept and taking at most half. The
        /// text still has to fit the rest at 4 pt or the signature is
        /// refused. Ignored, with a warning, for an invisible signature.
        #[arg(long, value_name = "FILE")]
        appearance_image: Option<PathBuf>,
        /// Bytes reserved for the signature blob.
        #[arg(long, default_value_t = 12 * 1024)]
        reserve: usize,
    },

    /// **List the document's bookmarks** (ISO 32000-1 §12.3.3).
    ///
    /// Reports the outline tree with each item's nesting level, its
    /// open/closed state, and where it points. Read-only.
    ListOutline {
        /// Input PDF.
        input: PathBuf,
        /// Print one line per bookmark with no indentation, for scripts
        /// that parse rather than read. `level=` is present either way.
        #[arg(long)]
        flat: bool,
        /// Emit JSON instead: one array of bookmark objects, each with
        /// `title`, `level`, and — when the bookmark opens another file —
        /// the `file` it names.
        ///
        /// For the case this was built for: a table-of-contents PDF whose
        /// bookmarks launch the other PDFs in a folder. `title` + `file`
        /// is the pair to read; everything else is context.
        #[arg(long, conflicts_with = "flat")]
        json: bool,
    },

    /// **Rename a bookmark** — its `/Title` (`Pass 157.0`).
    ///
    /// The commonest bookmark edit. Identify the item by its `n=` number from
    /// `list-outline`, which numbers every item in reading order.
    RenameBookmark {
        /// Input PDF.
        input: PathBuf,
        /// Which bookmark — the `n=` value `list-outline` prints, 1-based.
        #[arg(long)]
        n: usize,
        /// The new title.
        #[arg(long)]
        title: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Delete a bookmark and everything under it** (`Pass 157.0`).
    ///
    /// The subtree goes too, as Acrobat does — promoting orphaned children
    /// would silently reorganise a document's navigation, splicing a deleted
    /// chapter's sections into the top level.
    ///
    /// Relinks the sibling chain and fixes `/Count` on every open ancestor and
    /// on the root, which counts a different quantity (§12.3.3 Tables
    /// 152–153). The outline ROOT itself is refused by name.
    DeleteBookmark {
        /// Input PDF.
        input: PathBuf,
        /// Which bookmark — the `n=` value `list-outline` prints, 1-based.
        #[arg(long)]
        n: usize,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Move a bookmark** — reorder it among its siblings, or nest it under a
    /// different one (`Pass 161.0`).
    ///
    /// The bookmark's whole subtree travels with it, as Acrobat does: a
    /// chapter moved under a different part takes its sections along. Its
    /// destination is untouched — a move changes where a bookmark *sits*, not
    /// where it *goes*.
    ///
    /// Every bookmark is named by the `n=` number `list-outline` prints, so
    /// the two commands compose: read the tree, pick a row, pick a target.
    ///
    /// # Choosing the destination
    ///
    /// Exactly one of these:
    ///
    /// * `--before N` / `--after N` — land next to bookmark `N`, under
    ///   whatever parent `N` has. This is how you reorder.
    /// * `--under N` — become the LAST child of bookmark `N`, which is where
    ///   `add-bookmark` puts a new one. Add `--first` for the first child
    ///   instead.
    /// * `--to-top-level` — become a top-level bookmark, last; `--first`
    ///   makes it the first.
    ///
    /// # What it refuses, and why each one matters
    ///
    /// Moving a bookmark under one of its own descendants is **refused**: it
    /// would make the outline's `/Parent` chain a cycle, producing a file that
    /// still opens and that a reader without a depth guard walks forever.
    ///
    /// Moving a bookmark to where it already is is **not** an error — it
    /// reports `moved=0` and writes nothing, because a script rebuilding an
    /// outline issues redundant moves by construction.
    ///
    /// # `/Count` is maintained for you
    ///
    /// Every ancestor carries a count of the items visible beneath it, and the
    /// two branches of a move must be adjusted in opposite directions
    /// (§12.3.3 Tables 152–153). Moving a bookmark into a COLLAPSED parent
    /// hides it, so the counts above go DOWN even though nothing was deleted —
    /// that is correct, and `visible=` reports how many items moved.
    MoveBookmark {
        /// Input PDF.
        input: PathBuf,
        /// Which bookmark to move — the `n=` value `list-outline` prints,
        /// 1-based.
        #[arg(long)]
        n: usize,
        /// Land immediately before bookmark N, under N's parent.
        #[arg(long, group = "destination")]
        before: Option<usize>,
        /// Land immediately after bookmark N, under N's parent.
        #[arg(long, group = "destination")]
        after: Option<usize>,
        /// Become a child of bookmark N — last by default, first with
        /// `--first`.
        #[arg(long, group = "destination")]
        under: Option<usize>,
        /// Become a top-level bookmark — last by default, first with
        /// `--first`.
        #[arg(long, group = "destination")]
        to_top_level: bool,
        /// With `--under` or `--to-top-level`, land FIRST among the children
        /// rather than last.
        #[arg(long)]
        first: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Expand or collapse a bookmark** (`Pass 161.0`).
    ///
    /// A bookmark with children is stored open or closed, and the state
    /// survives a save — it is the sign of `/Count` (§12.3.3 Table 153), not a
    /// viewer preference. This sets it.
    ///
    /// # Why this is separate from `move-bookmark`
    ///
    /// Moving a bookmark into a collapsed parent leaves it hidden. Whether a
    /// tool should then expand that parent is a real two-answer question —
    /// revealing respects "I just put it there", preserving respects "I
    /// collapsed that on purpose" — and Acrobat's own behaviour could not be
    /// sourced either way. pdfcer ships both: the move preserves, and this
    /// expands. Run them together for reveal-on-move.
    ///
    /// A bookmark with no children has no expansion state and reports
    /// `changed=0` rather than failing, so a sweep over every row does not
    /// have to filter first.
    SetBookmarkOpen {
        /// Input PDF.
        input: PathBuf,
        /// Which bookmark — the `n=` value `list-outline` prints, 1-based.
        #[arg(long)]
        n: usize,
        /// Collapse it instead of expanding it.
        #[arg(long)]
        collapse: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Add a bookmark to the document outline** (ISO 32000-1 §12.3.3).
    ///
    /// Appends one item as the LAST child of its parent — the top level by
    /// default, or under an existing bookmark with `--under`.
    ///
    /// `--under` takes the `n=` number `list-outline` prints, so the two
    /// commands compose directly: read the tree, pick a row, nest under it.
    /// Depth-first document order, 1-based.
    ///
    /// # `/Count` is maintained for you, and that is the whole difficulty
    ///
    /// A bookmark is not just a dictionary: every ancestor carries a count
    /// of the items visible beneath it, and a viewer's panel disagrees with
    /// the file if those are wrong. pdfcer propagates them per §12.3.3,
    /// stopping at the first CLOSED ancestor because nothing below one is
    /// visible. Adding under a collapsed bookmark therefore leaves the
    /// document's total unchanged — correct, and worth knowing before you
    /// read the `root_count=` field and think it failed.
    AddBookmark {
        /// Input PDF.
        input: PathBuf,
        /// The bookmark's text.
        #[arg(long)]
        title: String,
        /// Destination page, 1-based. Omit for a heading — a bookmark with
        /// no destination is legal and common for a container row.
        #[arg(long)]
        page: Option<u32>,
        /// Scroll so this user-space Y coordinate is at the top of the
        /// window, instead of fitting the whole page. Requires `--page`.
        #[arg(long)]
        top: Option<f64>,
        /// Nest under the bookmark with this `n=` number from
        /// `list-outline`. Omit for a top-level bookmark.
        #[arg(long)]
        under: Option<usize>,
        /// Point at a NAMED destination instead of a page (§12.3.2.3).
        /// Mutually exclusive with `--page`. Define it first with
        /// `add-named-dest`; an undefined name is refused, because a
        /// bookmark that scrolls nowhere still looks like a working one.
        #[arg(long, conflicts_with_all = ["page", "top"])]
        dest_name: Option<String>,
        /// Output PDF.
        #[arg(long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Round-trip the undo stack before saving and report whether the
        /// document returned to its original bytes.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Register an existing widget annotation as a form field**
    /// (ISO 32000-1 §12.7.3).
    ///
    /// For controls that are drawn on a page but belong to no field — the
    /// state `insert-pages` leaves behind, because it copies the page and
    /// its annotations without merging the document-level `/AcroForm`.
    /// The widget keeps its geometry, appearance and value; only the
    /// registration is written.
    ///
    /// Addressed by the `page=`/`index=` pair `list-annotations` prints,
    /// because an unregistered widget has no name for `list-fields` to
    /// show.
    ///
    /// # Two widgets that look identical and are not
    ///
    /// §12.7.3.1 allows a field and its single widget to be ONE dictionary,
    /// and most producers take that option — such a widget carries its own
    /// `/T`, `/FT` and `/V`, and adopts losslessly. A widget that was a KID
    /// of a field (how a radio group is represented) carries none of those,
    /// and its `/Parent` did not survive the copy. It is refused unless you
    /// supply `--name`, because anything pdfcer chose would be a name the
    /// source never used.
    AdoptWidget {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED — the `index=`
        /// value `list-annotations` prints.
        #[arg(long)]
        index: usize,
        /// Field name. Omit to keep the widget's own `/T`. Required for a
        /// widget that has none, and the way to resolve a name collision.
        #[arg(long)]
        name: Option<String>,
        /// Report what would happen and write nothing — including the name
        /// the widget already carries, which is in the file rather than on
        /// screen, and whether the field will have a usable `/FT`. Skips
        /// `--output` entirely.
        #[arg(long, conflicts_with_all = ["output", "mode", "verify_undo"])]
        dry_run: bool,
        /// Output PDF. Required unless `--dry-run`.
        #[arg(long, required_unless_present = "dry_run")]
        output: Option<PathBuf>,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Round-trip the undo stack before saving and report whether the
        /// document returned to its original bytes.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Define a named destination** (ISO 32000-1 §12.3.2.3, §7.9.6).
    ///
    /// A named destination is a level of indirection: bookmarks and links
    /// refer to the NAME, and the name resolves to a page and view. That is
    /// what lets a document's internal links survive a page reorder — the
    /// name moves with the destination and nothing pointing at it has to be
    /// rewritten.
    ///
    /// Written into the PDF 1.2 `/Names` → `/Dests` name tree. A collision
    /// is checked against **both** namespaces (the tree and the legacy PDF
    /// 1.1 catalog `/Dests` dictionary) and refused, because the two have no
    /// defined precedence and a key in both is an anomaly.
    AddNamedDest {
        /// Input PDF.
        input: PathBuf,
        /// The destination name. Interpreted as bytes; §7.9.6 imposes no
        /// encoding on name-tree keys.
        #[arg(long)]
        name: String,
        /// Destination page, 1-based.
        #[arg(long)]
        page: u32,
        /// Scroll so this user-space Y coordinate is at the top of the
        /// window, instead of fitting the whole page.
        #[arg(long)]
        top: Option<f64>,
        /// Output PDF.
        #[arg(long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Round-trip the undo stack before saving and report whether the
        /// document returned to its original bytes.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Merge a whole document into this one**, preserving the session
    /// (ISO 32000-1 §12.7.3 for the form half).
    ///
    /// Unlike `insert-pages`, which builds a NEW document, this edits the
    /// input incrementally and carries the source's form fields across so
    /// they arrive **fillable** rather than as boxes nothing can fill.
    ///
    /// Field-name collisions are RENAMED (`Address` -> `Address_2`) and
    /// counted. §12.7.3.1 makes the fully qualified name a field's identity,
    /// so leaving a duplicate would make one field with two widgets, where
    /// filling either fills both.
    ///
    /// Page labels (§12.4.2) are carried so every page keeps the label it
    /// showed in its own document; `page_label_ranges` reports the ranges
    /// written (0 = neither document had labels).
    ///
    /// Layers (§8.11) are carried with their default visibility, order,
    /// radio groups and locks; `layers` counts them. A same-named layer
    /// arrives as its own layer. `layer_configs_dropped` counts the source's
    /// alternate layer configurations, which are not carried.
    MergeDocument {
        /// The document to merge INTO. Edited incrementally.
        input: PathBuf,
        /// The document to merge in. Every page of it comes across.
        #[arg(long)]
        source: PathBuf,
        /// Put the merged pages before this 1-based target page.
        #[arg(long, conflicts_with_all = ["after", "at_start"])]
        before: Option<usize>,
        /// Put the merged pages after this 1-based target page.
        #[arg(long, conflicts_with_all = ["before", "at_start"])]
        after: Option<usize>,
        /// Put the merged pages at the very front.
        #[arg(long, conflicts_with_all = ["before", "after"])]
        at_start: bool,
        /// Output PDF.
        #[arg(long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Round-trip the undo stack before saving and report whether the
        /// document returned to its original bytes.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Report what each signature COVERS** — not whether it is valid.
    ///
    /// This measures each signature's `/ByteRange` (§12.8.1) against the
    /// file's real length and reports what it protects, which answers a
    /// question a validity badge does not: was anything added beyond the
    /// signed range? It computes no digest; `verify-signatures` does.
    ///
    /// A signature can be cryptographically perfect over the first 40 KB
    /// of a 900 KB file.
    ListSignatures {
        /// Input PDF.
        input: PathBuf,
    },

    /// **Verify each signature's INTEGRITY and COVERAGE** — and say, in so
    /// many words, that trust is not checked (ISO 32000-1 §12.8, RFC 5652).
    ///
    /// For every signature field: the digest over the `/ByteRange` is
    /// recomputed and compared with what the signer signed, and the
    /// signature value is checked against the signer's own embedded
    /// certificate (RSA PKCS#1 v1.5 / RSASSA-PSS, ECDSA P-256 / P-384;
    /// SHA-1 / 256 / 384 / 512; `adbe.pkcs7.detached`,
    /// `ETSI.CAdES.detached`, `adbe.pkcs7.sha1`). Coverage says whether
    /// anything was appended after signing. Anything pdfcer cannot verify is
    /// reported BY NAME as unverifiable, never as valid or invalid.
    ///
    /// **`verified` is not `valid`.** No trust store, no chain, no
    /// revocation, no clock: the signer's name and dates are printed as the
    /// CLAIMS the certificate makes. Exit 0 only when every signature
    /// verified; 12 when any failed integrity; 13 when none failed but one
    /// or more could not be verified.
    ///
    /// Each certificate that names where its revocation status lives gets a
    /// `revocation-source:` line — its OCSP responder, CRL distribution
    /// point and issuer-certificate URIs (RFC 5280 §4.2.1.13, §4.2.2.1),
    /// exactly as the certificate states them. They are NOT fetched; they
    /// are what to fetch to check revocation yourself.
    ///
    /// A `revocation:` line gives what certificate revocation lists (RFC
    /// 5280 §5) and OCSP responses (RFC 6960) say about the signer's chain,
    /// checked at the signing time: those the document carries in its
    /// `/DSS`, plus any given with `--crl` or `--ocsp`. Each certificate up
    /// to the root must be covered by a CRL its issuer signed, or an OCSP
    /// response from its issuer or a responder the issuer authorised;
    /// `good`, `REVOKED` (with the date, the reason, whether that was before
    /// or after signing, and which CRL or OCSP response said so),
    /// `undetermined` (why), or `not checked` when there is no evidence. Any
    /// answer saying revoked wins. Revocation does not change the exit code.
    VerifySignatures {
        /// Input PDF.
        input: PathBuf,
        /// Evaluate signer TRUST against the trust store an installed
        /// Acrobat/Reader has downloaded (AATL + EU Trusted Lists), read from
        /// `%APPDATA%\\Adobe\\Acrobat\\<track>\\Security\\addressbook.acrodata`
        /// (`Pass 10.3`). OFF by default. ⚠ AT YOUR OWN RISK: it reads Adobe's
        /// own downloaded file (a local read), and whether relying on it fits
        /// the Adobe Reader licence is your call. A trusted result checks the
        /// signature chain, RFC 5280 CA/key-usage constraints, and certificate
        /// validity dates at the signing time; revocation is the separate
        /// `revocation:` line.
        #[arg(long = "trust-from-acrobat")]
        trust_from_acrobat: bool,
        /// A DER certificate revocation list to check the signer's chain
        /// against, in addition to any in the document. Repeatable. Fetch it
        /// yourself from a `revocation-source:` `crl=` location; pdfcer
        /// fetches nothing.
        #[arg(long = "crl", value_name = "FILE")]
        crl: Vec<PathBuf>,
        /// A DER OCSP response (an OCSPResponse, or a bare
        /// BasicOCSPResponse) to check the signer's chain against, in
        /// addition to any in the document. Repeatable. Fetch it yourself
        /// from a `revocation-source:` `ocsp=` responder; pdfcer fetches
        /// nothing.
        #[arg(long = "ocsp", value_name = "FILE")]
        ocsp: Vec<PathBuf>,
    },

    #[cfg(feature = "signing")]
    /// **Embed revocation evidence** so the signatures stay verifiable
    /// offline, years later — PAdES B-LT (ETSI EN 319 142-1 §5.4.2.2;
    /// ISO 32000-2 §12.8.4.3).
    ///
    /// Writes the certificates, CRLs and OCSP responses you give into the
    /// document's Document Security Store (`/DSS`), plus every certificate
    /// already inside each signature. pdfcer fetches nothing: get the files
    /// from the `revocation-source:` locations `verify-signatures` prints.
    ///
    /// Appended as an incremental update, so existing signatures keep
    /// verifying. Material already in `/DSS` is kept; a file byte-identical to
    /// one already there is skipped. A bare BasicOCSPResponse is wrapped into
    /// the OCSPResponse form the standard requires. No `/VRI` is written.
    ///
    /// Prints one `add-ltv` line with what was added, skipped, wrapped and
    /// carried forward, then each signature's `revocation:` verdict read back
    /// from the output. Exit 0 on success; 9 when refused (an unreadable or
    /// unsuccessful file, an unsigned document, a no-changes certification
    /// without the override, an encrypted document); 3 for a file that
    /// cannot be read or written.
    AddLtv {
        /// Input PDF (must carry at least one signature).
        input: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// A DER certificate revocation list. Repeatable.
        #[arg(long = "crl", value_name = "FILE")]
        crl: Vec<PathBuf>,
        /// A DER OCSP response (an OCSPResponse, or a bare
        /// BasicOCSPResponse). Must be `successful`. Repeatable.
        #[arg(long = "ocsp", value_name = "FILE")]
        ocsp: Vec<PathBuf>,
        /// A DER X.509 certificate — e.g. an issuer or OCSP responder
        /// certificate the signatures do not carry. Repeatable.
        #[arg(long = "cert", value_name = "FILE")]
        cert: Vec<PathBuf>,
        /// Do not copy the signatures' own certificates into `/DSS`.
        #[arg(long)]
        no_signature_certs: bool,
        /// Proceed on a document certified with no changes permitted
        /// (`/P 1`). The standard exempts this update from that restriction,
        /// but Acrobat is reported to treat it as a change and mark the
        /// certification broken, so it is refused by default.
        #[arg(long)]
        allow_under_no_changes_certification: bool,
    },

    #[cfg(feature = "signing")]
    /// **Create a self-signed digital ID** — a new key pair and certificate
    /// in a password-protected `.pfx` file that `sign --cert` accepts.
    ///
    /// The certificate is X.509 v3, signed with SHA-256, valid from now for
    /// `--years`. Its key usage is digital signature and non-repudiation
    /// (plus key encipherment with `--encryption`, RSA only); its extended
    /// key usage is e-mail protection and Adobe Authentic Documents, so
    /// Acrobat offers it for signing. The `.pfx` is protected with
    /// PBKDF2-SHA-256 and AES-256 and an HMAC-SHA-256 integrity check, the
    /// format current Windows, macOS and OpenSSL open.
    ///
    /// A self-signed ID proves only that the holder of this file signed:
    /// anyone can make one with any name. Others trust it only once they
    /// have checked its fingerprint with you — the printed `sha256` value.
    ///
    /// Prints one `create-digital-id` line (key, name, validity, usage,
    /// fingerprint, sizes) and a note. Exit 0 on success; 9 when a field or
    /// the password is refused (each by name); 3 when a file cannot be
    /// written; 1 when there is no random source or key generation fails.
    CreateDigitalId {
        /// The holder's name, as signatures will show it (`CN`). At most 64
        /// bytes.
        #[arg(long, value_name = "NAME")]
        name: String,
        /// Output path for the `.pfx` file.
        #[arg(short, long)]
        output: PathBuf,
        /// The password protecting the file. Required, not empty; characters
        /// beyond the Basic Multilingual Plane (emoji) are refused because
        /// the format cannot encode them.
        #[arg(long)]
        password: String,
        /// Organisation (`O`).
        #[arg(long, value_name = "TEXT")]
        organization: Option<String>,
        /// Organisational unit (`OU`).
        #[arg(long, value_name = "TEXT")]
        org_unit: Option<String>,
        /// E-mail address, written as the certificate's subject alternative
        /// name.
        #[arg(long, value_name = "ADDRESS")]
        email: Option<String>,
        /// Two-letter ISO 3166 country code (`C`), e.g. `CA`.
        #[arg(long, value_name = "CC")]
        country: Option<String>,
        /// Key type: `rsa2048` (what Acrobat creates; the default),
        /// `rsa3072`, or `p256` (ECDSA; smaller and faster, signing only).
        #[arg(long, value_enum, default_value_t = IdKeyArg::Rsa2048)]
        key: IdKeyArg,
        /// Also allow the key to decrypt documents encrypted to this
        /// certificate (adds key encipherment). RSA keys only.
        #[arg(long)]
        encryption: bool,
        /// Years of validity, 1 to 100.
        #[arg(long, default_value_t = 5)]
        years: u16,
        /// PBKDF2 iterations protecting the file, 1 to 600000 (Windows
        /// refuses more).
        #[arg(long, default_value_t = 600_000)]
        iterations: u32,
        /// Also write the certificate alone (DER `.cer`) here, for others
        /// to import as trusted.
        #[arg(long, value_name = "PATH")]
        cert_out: Option<PathBuf>,
    },

    #[cfg(feature = "signing")]
    /// **Add a document time-stamp** — the PAdES B-LTA archive stamp (ETSI
    /// EN 319 142-1 §5.4.3; ISO 32000-2 §12.8.5).
    ///
    /// Asks an RFC 3161 time-stamping authority to sign a hash of the whole
    /// file, and appends its answer as an invisible `/DocTimeStamp`
    /// signature. It proves the document, and everything already in it,
    /// existed at the authority's time. No digital ID is needed; there is no
    /// signer name, reason or location.
    ///
    /// For long-term archiving, run `add-ltv` first so the revocation
    /// evidence is inside what this stamp covers; the level is printed as
    /// `B-LTA` only when the input already has a signature and a `/DSS`,
    /// otherwise `none`. pdfcer does not check that the `/DSS` is complete
    /// for every signature, and says so.
    ///
    /// Appended as an incremental update, so existing signatures keep
    /// verifying; allowed on a certified document at any level (§12.8.5).
    /// The authority's answer is checked (status, imprint, nonce,
    /// time-stamping certificate, signature) and the output is verified by
    /// pdfcer before anything is written.
    ///
    /// Prints one `timestamp` line (field, byte range, level, prior
    /// signatures, `/DSS`), the authority's time, name, serial and policy,
    /// and every note. Exit 0 on success; 9 when refused (a taken field
    /// name, an encrypted document, a build without network support); 12
    /// when the authority's answer fails a check or does not fit
    /// `--reserve`; 3 for a file that cannot be read or written.
    Timestamp {
        /// Input PDF.
        input: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// RFC 3161 time-stamping authority URL (`http://` or `https://`).
        /// Needs a build with the `download` feature; refused by name
        /// otherwise.
        #[arg(long, value_name = "URL")]
        tsa_url: String,
        /// The new signature field's name. Default: the first free
        /// `SignatureN`. A name already in the form is refused.
        #[arg(long, value_name = "NAME")]
        field_name: Option<String>,
        /// The digest the authority signs.
        #[arg(long, value_enum, default_value_t = DocTimestampDigestArg::Sha256)]
        digest: DocTimestampDigestArg,
        /// Bytes reserved for the authority's token. Raise it for an
        /// authority that returns a long certificate chain.
        #[arg(long, default_value_t = 12288)]
        reserve: usize,
    },

    /// **List the hand signatures on a document's pages** — content marked
    /// for a signature field with `--hand-signature`.
    ///
    /// One line per mark still painting on the page: `page=` (1-based),
    /// `field=` (the signature field's name, quoted) and `bounds=` (the
    /// page-space extent, `llx,lly,urx,ury`) and `objects=` (the 0-based
    /// paint-order indices of the objects the mark holds, comma-separated —
    /// the numbering `list-objects` prints and `object-transform --objects`
    /// takes). A mark whose content was
    /// deleted is not listed. A field marked more than once is listed once
    /// per mark. Ends with a `total=` line.
    ///
    /// Read-only. Signature fields and certificate signatures are not read:
    /// a hand signature is page content, not a signature.
    ListHandSignatures {
        /// Input PDF.
        input: PathBuf,
        /// List only this 1-based page.
        #[arg(long)]
        page: Option<usize>,
    },

    /// **List a document's optional-content groups** — layers (§8.11).
    ///
    /// Reports each layer's name and whether a reader would DRAW it with
    /// no interaction, which is the fact a name cannot carry: a
    /// "Confidential" watermark layer that is off by default is a
    /// different document from one where it is on.
    ///
    /// Read-only. Toggling a layer is session state in a viewer with no
    /// file-format footprint unless explicitly saved, and pdfcer has no
    /// save path for it — so there is no toggle to offer here.
    ListLayers {
        /// Input PDF.
        input: PathBuf,
        /// Print the layers as the document's own panel tree (`/D /Order`,
        /// Table 101) instead of a flat list, one line per node indented
        /// two spaces per level:
        ///
        /// - `folder label="…"` is a named folder: a heading with no layer
        ///   of its own and nothing to show or hide;
        /// - `layer name=…` is a layer, with the same fields as the flat
        ///   list; its indented children are sublayers;
        /// - `group` is an unnamed grouping with no layer of its own.
        ///
        /// Layers the tree does not reach are printed after it at depth 0,
        /// flagged `not-in-order`. The summary line is unchanged.
        #[arg(long)]
        tree: bool,
    },

    /// **List a document's fonts** — what they are, what they cost, and
    /// which of them could safely have their embedded program removed
    /// (§9.5–9.10).
    ///
    /// One stable line per DISTINCT font object — a font referenced from
    /// forty pages is one row naming forty pages, not forty rows —
    /// followed by a document summary. Read-only; nothing is modified.
    ///
    /// Reports `/BaseFont` (and the family name when it carries a §9.6.4
    /// subset tag), the `/Subtype` and a composite font's descendant
    /// subtype, `/Encoding`, whether a program is embedded and under which
    /// descriptor key, **the program's byte size in this file**, whether
    /// `/ToUnicode` is present, the OpenType `fsType` permission bits where
    /// they can be read, and a removability verdict.
    ///
    /// The verdict is the point. For a `Type0` font on `Identity-H` the
    /// character codes in the content stream are glyph indices into that
    /// exact embedded program (§9.9 directs conforming writers to do
    /// this), so deleting the program leaves text no substitute font can
    /// draw. Each such font is named, with its reason, rather than being
    /// quietly left off a list.
    ///
    /// The summary line also states which font-bearing surfaces were
    /// searched and which were not.
    ListFonts {
        /// Input PDF.
        input: PathBuf,
        /// After each font, print the sentence explaining its verdict.
        ///
        /// Off by default so the one-line-per-font listing stays easy to
        /// parse and to scan. The distinct reasons present in the document
        /// are written to stderr regardless, so nothing is hidden by
        /// leaving this off — this flag only puts them next to the row
        /// they belong to.
        #[arg(long)]
        reasons: bool,
        /// Sort by embedded program size, largest first.
        ///
        /// The default order is first discovery, which is stable and
        /// diff-friendly. This is the order an operator asking "what is
        /// costing me the most" wants, and it is a separate question.
        #[arg(long)]
        by_size: bool,
    },

    /// **Which fonts would `format-text --set-font` ACCEPT for one run?**
    /// A read-only pre-flight (Pass 142.1). Writes nothing.
    ///
    /// `list-fonts` answers *"what font dictionaries does this document
    /// contain"*, keyed on the dictionary. This answers a different question
    /// that a shell offering a font control actually needs: **which strings
    /// will `--set-font` accept, for THIS run, on THIS page** — keyed the way
    /// `--set-font` matches. The two keys disagree whenever a page carries
    /// two `/Font` resources with the same `/BaseFont` (two independent
    /// subsets of one face), which is most pages that embed anything.
    ///
    /// Three things it reports that could not be computed from `list-fonts`:
    ///
    /// - **The selector that reaches each resource.** Normally the
    ///   `/BaseFont` with its §9.6.4 subset tag stripped; the resource key
    ///   instead when the `/BaseFont` is ambiguous on the page, because
    ///   `--set-font`'s name match reaches only one of the twins. The
    ///   `ambiguous` marker says which case it is.
    /// - **Whether the face can show THIS RUN's characters.** Acceptance is
    ///   per run, never per page: an `/Encoding /Differences` array that
    ///   reassigns one code makes a face unusable for text containing that
    ///   character and perfectly usable for text that does not. The refusal
    ///   printed is the one `--set-font` itself would print, verbatim.
    /// - **Whether a real Bold or Italic of the family would be ACCEPTED** —
    ///   accepted, not merely named `Bold`. A `real_bold=-` does NOT mean a
    ///   style control should be disabled: synthesis is one route, and
    ///   `--set-font Helvetica-Bold` is another that needs no embedding and
    ///   that this survey does not look for.
    ///
    /// Read-only: it opens the file, answers, and writes nothing.
    FontPreflight {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number the run is on.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Text to find within a single run on the page.
        ///
        /// Acceptance is computed against exactly these characters, because
        /// that is what `--set-font` re-encodes. Asking about a different
        /// substring can give a different answer, and legitimately so.
        ///
        /// May be **empty** when `--pin-span` is given, which means *"the
        /// whole pinned show operator"* — the same meaning `format-text` gives
        /// it, and by the same code, so a preview and a commit cannot describe
        /// different characters. Empty WITHOUT a pin is refused.
        #[arg(long, default_value = "")]
        find: String,
        /// Pin the operator by its **byte span**, as `START:LEN`, from
        /// `extract-text --json --spans`.
        ///
        /// With an empty `--find` this asks the question a shell actually has:
        /// *"for the operator I already located, which faces would
        /// `--set-font` accept?"* — without having to describe it.
        #[arg(long = "pin-span", value_name = "START:LEN")]
        pin_span: Option<String>,
        /// The text you are ABOUT TO WRITE (`Pass 142.2`). Every face is
        /// then tested against THESE characters instead of the located text
        /// — the question a chooser actually has when a character is missing
        /// from the run's own font. The standard-14 block is tested for the
        /// same text either way.
        #[arg(long, value_name = "TEXT")]
        candidate: Option<String>,
        /// Emit machine-readable JSON instead of the aligned listing.
        #[arg(long)]
        json: bool,
    },

    /// **List a document's embedded files** (§7.11.4, §12.5.6.15).
    ///
    /// Reports BOTH kinds — document-level `/Names /EmbeddedFiles` and
    /// page-level `/FileAttachment` annotations — in one list, each
    /// labelled by kind, because they behave differently on save and on
    /// page deletion but an operator asking what is in a file should not
    /// need to know that to get a complete answer.
    ///
    /// Names are reported RAW. An attachment name is attacker-controlled
    /// and may contain path separators or a right-to-left override that
    /// makes `gnp.exe` render as `exe.png`; a sanitised alternative is
    /// printed alongside when the two differ.
    ///
    /// Read-only: it never writes a file out.
    ListAttachments {
        /// Input PDF.
        input: PathBuf,
    },

    /// **Extract an embedded file** out of a PDF (§7.11.4).
    ///
    /// The counterpart to `list-attachments`, which could name an
    /// attachment but never get it out — `pdfcer_core` has been able to do
    /// this since attachments were first read; there was simply no way to
    /// ask for it from a shell.
    ///
    /// THE OUTPUT PATH IS YOURS, NOT THE DOCUMENT'S. An attachment's name
    /// is attacker-controlled and unconstrained by ISO 32000-1: it may be
    /// `..\..\Windows\System32\evil.exe`, may contain a NUL, or may use a
    /// right-to-left override so `gnp.exe` renders as `exe.png`. This command
    /// therefore takes an explicit `--output` and NEVER derives a path from
    /// the name in the file.
    ExtractAttachment {
        /// Input PDF.
        input: PathBuf,
        /// Which attachment, by the name `list-attachments` reports.
        #[arg(long)]
        name: String,
        /// Where to write the extracted bytes. Required, deliberately — see
        /// the command's own help for why the name in the document is not
        /// used.
        #[arg(long, short)]
        output: PathBuf,
        /// Also DETACH the file from the document, writing the result here —
        /// CUT (`Pass 173.0`).
        ///
        /// The extraction runs first, so an attachment whose bytes cannot be
        /// decoded is refused with nothing detached. That ordering matters
        /// more here than anywhere else: the embedded file is the ONLY copy
        /// of that data in the document, so a cut that carried nothing would
        /// destroy it with nothing on any page to hint it was ever there.
        #[arg(long, value_name = "OUTPUT.pdf")]
        cut: Option<PathBuf>,
        /// Save mode for `--cut`.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **List a PDF's page labels**: the number or name each page shows in a
    /// viewer's page box (i, ii, 1, 2, A-1), as opposed to its position.
    ///
    /// Prints one `range` line per range the document stores (`first=` its
    /// 1-based first page, `style=`, `prefix=`, `start=` the number that page
    /// shows), then one `page` line per page with its label, then
    /// `ranges=N pages=M`. A document with no labels has no `range` lines
    /// and its pages show 1, 2, 3.
    ///
    /// Read-only.
    PageLabels {
        /// Input PDF.
        input: PathBuf,
    },
    /// **Number pages**: set the labels a range of pages shows (i, ii, iii
    /// for front matter; A-1, A-2 for an appendix).
    ///
    /// Pages outside `--pages` keep the labels they show now; the page after
    /// the range carries on with the number it had. A document with no
    /// labels gains them, its other pages numbered 1, 2, 3 by position. The
    /// number of ranges the document then stores is printed as `ranges=`.
    SetPageLabels {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page or range, e.g. `3` or `1-4`.
        #[arg(long)]
        pages: String,
        /// Numbering style.
        #[arg(long, value_enum)]
        style: LabelStyleArg,
        /// The number the range's first page shows (1 or more).
        #[arg(long, default_value_t = 1)]
        start: u32,
        /// Text shown before every number, e.g. `A-`.
        #[arg(long, default_value = "")]
        prefix: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Remove a PDF's page labels**, so every page shows its position
    /// (1, 2, 3). A document with none is left unchanged, and says so.
    ClearPageLabels {
        /// Input PDF.
        input: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **List the 3D models embedded in a PDF** (U3D, PRC, STEP).
    ///
    /// Finds both carriers: `/3D` annotations (ISO 32000-1 §13.6) and 3D
    /// assets inside RichMedia annotations (ISO 32000-2 §13.7). One line per
    /// model: its index (for `3d-extract`), page, declared format, number of
    /// saved views, whether it has a poster image, when it goes live
    /// (`activate=XA` on a click, `PO` when the page opens, `PV` when it
    /// becomes visible; until then a viewer shows the poster), and where it lives
    /// (`stream`, `shared-stream` when several annotations use one model, or
    /// `richmedia` with the asset's file name as the document gives it).
    /// Under each model, one `view` line per saved view in file order: its
    /// index, name, and `default=yes` on the view the file names as the one
    /// to open on (none says `yes` when the file names none; a viewer then
    /// opens on the first).
    ///
    /// Read-only. Nothing is decoded or rendered.
    #[command(name = "3d-list")]
    ThreeDList {
        /// Input PDF.
        input: PathBuf,
    },

    /// **Extract one embedded 3D model** to a file, bytes unchanged.
    ///
    /// Writes the model exactly as the PDF stores it after undoing its
    /// compression, so a U3D, PRC or STEP viewer can open it. The output
    /// path is required: a RichMedia asset's name comes from the document and
    /// is never used as a path. If the bytes are a different format from the
    /// one the document declares, a `note:` line says so and the file is
    /// still written.
    #[command(name = "3d-extract")]
    ThreeDExtract {
        /// Input PDF.
        input: PathBuf,
        /// Which model, by the index `3d-list` prints.
        #[arg(long)]
        index: usize,
        /// Where to write the model's bytes.
        #[arg(long, short)]
        output: PathBuf,
    },

    /// **Export an embedded PRC model's triangles** as an STL or OBJ mesh.
    ///
    /// Decodes the model's tessellation (the triangles a CAD program saved
    /// for display) and assembles it: each part is written once per place
    /// the model's product tree puts it, moved, rotated and mirrored into
    /// position, so a bolt used eight times is written eight times.
    /// Coordinates are in the model's units. When the tree cannot be read
    /// (global fonts or fill patterns behind a reference coordinate system)
    /// a note says why and each mesh is written once, in
    /// its own coordinates, so parts may overlap. Meshes saved with PRC's
    /// compressed tessellation are rebuilt
    /// and written, and a note says so: the encoding is undocumented and
    /// pdfcer's reconstruction of it can drift slightly across a large
    /// mesh. A compressed mesh in a form pdfcer does not rebuild, and line
    /// (wire) and annotation (PMI) data, are counted but not written. A
    /// summary line reports what was found and written.
    ///
    /// Refuses a U3D model (not decoded yet) and a model with no triangles
    /// it can write. Exit 9 when refused, with the reason.
    #[command(name = "3d-mesh")]
    ThreeDMesh {
        /// Input PDF.
        input: PathBuf,
        /// Which model, by the index `3d-list` prints.
        #[arg(long)]
        index: usize,
        /// Where to write the mesh.
        #[arg(long, short)]
        output: PathBuf,
        /// The mesh format. Default: OBJ when `--output` ends in `.obj`
        /// (any case), otherwise STL.
        #[arg(long, value_enum)]
        format: Option<MeshFormat>,
        /// How far to go with a compressed part the file's numbers do not
        /// determine: `best` (default) writes one a best-fit search rebuilds
        /// and prints a note, `unique` leaves it out, `partial` also writes
        /// the triangles of an unrebuildable part that decoded before its
        /// numbers stopped fitting, `continue` keeps decoding past that
        /// point until the points run out. The last two print a note.
        #[arg(long, value_enum, default_value_t)]
        mesh_fit: MeshFitArg,
        /// Also write the parts the file stores hidden or suppressed
        /// (`3d-tree` lists them as `hidden` or `suppressed`).
        #[arg(long)]
        draw_hidden: bool,
    },

    /// **List a 3D model's assembly tree**: its parts and sub-assemblies.
    ///
    /// Prints every product occurrence of the PRC model, indented under its
    /// parent, with the visibility the file stores: `hidden` (its own
    /// graphics hide it), `suppressed`, or `not drawn` (a parent is hidden
    /// or suppressed). These are listed but left out of `3d-mesh` and
    /// `3d-render`. An occurrence with no name of its own shows its
    /// prototype's or part's, tagged `name from prototype` / `name from
    /// part`, and a note counts them; one with no name anywhere is listed as
    /// `occurrence F:I` (file structure, index). A summary line counts the
    /// nodes. `--json` prints one object per node instead, with
    /// `placements` as the `[start, end)` range of the drawn placements
    /// under it.
    ///
    /// Refuses a U3D model (not decoded yet). Exit 9 when refused, with the
    /// reason.
    #[command(name = "3d-tree")]
    ThreeDTree {
        /// Input PDF.
        input: PathBuf,
        /// Which model, by the index `3d-list` prints.
        #[arg(long)]
        index: usize,
        /// Print JSON instead of the indented tree.
        #[arg(long)]
        json: bool,
    },

    /// **Render a 3D model to a PNG or JPEG** from a camera, without a 3D
    /// viewer, or as a 360-degree panorama to look around in.
    ///
    /// Decodes and assembles the PRC model the way `3d-mesh` does, then
    /// draws it: each part, and each face styled on its own, in the colour
    /// its model tree gives it (grey when it has none, see-through parts
    /// blended), shaded by its angle to the camera, nearer surfaces hiding
    /// farther ones, textures painted where the model carries them, lit by
    /// the opening view's lighting scheme or `--lighting` (a note names
    /// it). Under artwork the model's own lights light it, one light line
    /// each; a model with none is lit from the camera. With no camera option, the model is seen from the direction and
    /// with the projection of the view the file opens on, fitted so the
    /// whole model fills the image; a `note: camera:` line says which view
    /// was used, or why none could be. `--view` picks a named direction
    /// instead; `--up` says which model axis is vertical for those views. `--eye` places the camera at a point instead, looking at
    /// `--target` (default: the model's centre). A summary line reports the
    /// camera used, so a view can be reproduced or adjusted.
    ///
    /// `--pick X,Y` reports the model point drawn at that image position:
    /// one `pick` line per `--pick`, with the mesh and triangle hit, the
    /// point and the face's outward normal in model units, and the distance
    /// from the camera, or `miss` when the background is drawn there.
    ///
    /// `--illuminance X,Y` reports the light arriving on the surface drawn
    /// at that image position, in lux when the model's lights state a
    /// physical strength and otherwise as a relative figure, with a note
    /// saying which and why.
    ///
    /// `--measure-surfaces X1,Y1,X2,Y2` measures between the surfaces
    /// drawn at two image positions: the distance between them when they
    /// are parallel within `--measure-parallel-tolerance`, the angle
    /// between them otherwise.
    ///
    /// `--measure-face X,Y` measures the whole face drawn at an image
    /// position: its area and perimeter, and the plane or cylinder fitted
    /// to it, with the cylinder's radius, diameter and axis.
    ///
    /// `--measure-edge X,Y` measures the model edge nearest an image
    /// position: its length, the distance between its ends, and the line
    /// or circle fitted to it (radius, diameter, centre). `--measure-vertex
    /// X,Y` reports the X, Y, Z of the nearest model vertex.
    ///
    /// `--measure-distance A B` measures between two entities, each
    /// `vertex:X,Y`, `edge:X,Y` or `face:X,Y`: the minimum and maximum
    /// distance and, between two centres, centre to centre.
    /// `--measure-project-onto screen|NX,NY,NZ` adds each figure's length
    /// in that plane and its part along the plane's normal, and each
    /// measured face's projected area on each side.
    /// `--measure-frame OX,OY,OZ,XX,XY,XZ,YX,YY,YZ` adds vertex and
    /// distance positions and deltas in that coordinate system.
    /// `--measure-units UNIT` (um, mm, cm, m, in, ft; default mm),
    /// `--measure-dual-units UNIT` and `--measure-decimals N` choose how
    /// lengths, areas and points are read out after the model-unit figures.
    ///
    /// `--360` draws the whole sphere around the camera as an
    /// equirectangular panorama (2048 x 1024 unless a size is given); a
    /// `.jpg` output carries the Google Photo Sphere (GPano) XMP tag, so
    /// photo viewers open it as a picture to look around in. A PNG carries
    /// no such tag and shows flat. Place the camera inside the model with
    /// `--eye` for a walk-through panorama.
    ///
    /// `--panorama DEG` draws only part of that sphere: DEG degrees across,
    /// `--panorama-vertical` (default 180, or `view` for `--fov`) down,
    /// centred on the view's heading, levelled or tilted with the view
    /// (`--panorama-tilt`), equirectangular or cylindrical
    /// (`--panorama-mapping`). Only the strip's pixels are drawn. An
    /// equirectangular `.jpg` carries the photo-sphere tag with its crop of
    /// the whole sphere; a cylindrical one is untagged.
    ///
    /// Refuses a U3D model, a model with no triangles, an image larger
    /// than 64 megapixels, and `--transparent` into a JPEG. Exit 9 when
    /// refused, with the reason.
    #[command(name = "3d-render")]
    ThreeDRender {
        /// Input PDF.
        input: PathBuf,
        /// Which model, by the index `3d-list` prints.
        #[arg(long)]
        index: usize,
        /// Where to write the picture: a JPEG when named `.jpg` or
        /// `.jpeg`, else a PNG.
        #[arg(long, short)]
        output: PathBuf,
        /// The named direction to look from. Default: the file's opening
        /// view, else iso.
        #[arg(long, value_enum)]
        view: Option<ThreeDView>,
        /// The model axis that points up in the named views. Default: z.
        #[arg(long, value_enum)]
        up: Option<Axis3>,
        /// Place the camera at X,Y,Z (model units) instead of a named view.
        #[arg(long, value_name = "X,Y,Z", value_parser = parse_point3, allow_hyphen_values = true)]
        eye: Option<[f64; 3]>,
        /// The point the camera looks at, X,Y,Z. Default: the model's centre.
        #[arg(long, value_name = "X,Y,Z", value_parser = parse_point3, allow_hyphen_values = true)]
        target: Option<[f64; 3]>,
        /// Parallel (orthographic) projection instead of perspective.
        #[arg(long, conflicts_with = "lens")]
        ortho: bool,
        /// A 360-degree panorama: the same as `--lens equirectangular`,
        /// 2048 x 1024 unless `--width` or `--height` is given.
        #[arg(long = "360", conflicts_with_all = ["lens", "ortho", "fov"])]
        sphere: bool,
        /// The lens: `flat` (default, perspective), or a fisheye,
        /// `equidistant` or `stereographic`, or `equirectangular`, the
        /// 360-degree panorama `--360` draws. Outside a fisheye's picture
        /// circle the background is drawn; `--pick` there is refused.
        #[arg(long, value_enum, default_value_t)]
        lens: LensArg,
        /// Field of view across the image's height, degrees. Default: 30
        /// for `flat`, which must stay below 180; 180 for a fisheye, which
        /// reaches 360 (`equidistant`) or below 360 (`stereographic`);
        /// exactly 360, the default, for `equirectangular`. With
        /// `--panorama-vertical view`, the panorama's vertical angle.
        #[arg(long, value_parser = parse_fov)]
        fov: Option<f64>,
        /// Image width, pixels. Default: 1024; for `--360`, twice the
        /// height (2048 when neither is given); for `--panorama`, the
        /// angles' ratio to the height (see there).
        #[arg(long)]
        width: Option<u32>,
        /// Image height, pixels. Default: 768; for `--360`, half the
        /// width (1024 when neither is given); for `--panorama`, the
        /// angles' ratio to the width (see there).
        #[arg(long)]
        height: Option<u32>,
        /// Leave the background transparent instead of white.
        #[arg(long)]
        transparent: bool,
        /// How a style's transparency combines with its material's alpha:
        /// `zero-unset` (default) lets the style's value win and reads a
        /// material alpha of 0 under a style with none as opaque, `style`
        /// lets the style's value win and draws that alpha of 0 invisible,
        /// `multiply` multiplies the two.
        #[arg(long, value_enum, default_value_t)]
        style_alpha: StyleAlphaArg,
        /// Which copies of a part an assembly's colour, visibility and
        /// position overrides reach: `subtree` (default) only the copies
        /// placed under the assembly that states them, `everywhere` every
        /// copy, `ignore` none. Transparent parts usually come from these.
        #[arg(long, value_enum, default_value_t)]
        entity_overrides: EntityOverridesArg,
        /// How far to go with a compressed part the file's numbers do not
        /// determine: `best` (default) draws one a best-fit search rebuilds
        /// and prints a note (a best fit uses every stored number, but the
        /// file may admit another shape, so a small detail can differ),
        /// `unique` leaves it out, `partial` also draws the triangles of an
        /// unrebuildable part that decoded before its numbers stopped
        /// fitting, `continue` keeps decoding past that point until the
        /// points run out. The last two print a note.
        #[arg(long, value_enum, default_value_t)]
        mesh_fit: MeshFitArg,
        /// Also draw the parts the file stores hidden or suppressed
        /// (`3d-tree` lists them as `hidden` or `suppressed`).
        #[arg(long)]
        draw_hidden: bool,
        /// Which end of a texture picture is its first row: `bottom`
        /// (default) or `top`. Try `top` if pictures draw upside down.
        #[arg(long, value_enum, default_value_t)]
        texture_origin: TextureOriginArg,
        /// How stored texture wrap modes are numbered: `zero` (default) or
        /// `one`. Try `one` if pictures clamp where they should tile.
        #[arg(long, value_enum, default_value_t)]
        texture_wrap_base: TextureWrapBaseArg,
        /// Which file list a texture's picture number counts in first:
        /// `structure` (default) or `header`. Try `header` if the wrong
        /// picture appears.
        #[arg(long, value_enum, default_value_t)]
        texture_pictures: TexturePicturesArg,
        /// The lighting scheme: `auto` (default) uses the scheme of the
        /// view the model opens on, else `artwork`.
        #[arg(long, value_enum, default_value_t)]
        lighting: RenderLightingArg,
        /// Which frame a scheme's light directions are in: `camera`
        /// (default) or `world`. The standard does not say.
        #[arg(long, value_enum, default_value_t)]
        light_frame: LightFrameArg,
        /// Draw without cast shadows. By default the key light casts them
        /// (the scheme's brightest light on the viewer's side, or, when
        /// every light is at the camera, a fixed light above-left that
        /// halves the shade where blocked), and so does every other
        /// directional light; `--shadow-casters` limits it to the key. A
        /// casting light behind a surface gives the side you see none of its
        /// light, so a sun does not light a room through a thin ceiling. With
        /// this flag every light lights both sides of every surface.
        #[arg(long)]
        no_shadows: bool,
        /// Draw without the shadows a model's own point and spot lights
        /// cast. By default each casts them in every direction it reaches;
        /// `--no-shadows` turns these off too.
        #[arg(long)]
        no_lamp_shadows: bool,
        /// Texels along each side of the cast-shadow map, 64 to 8192
        /// (default 2048); larger is sharper and slower.
        #[arg(long, default_value_t = 2048, value_parser = clap::value_parser!(u32).range(64..=8192))]
        shadow_map_size: u32,
        /// Texels along each side of a lamp shadow's six cube faces, 64 to
        /// 4096 (default 512); larger is sharper and slower.
        #[arg(long, default_value_t = 512, value_parser = clap::value_parser!(u32).range(64..=4096))]
        lamp_shadow_map_size: u32,
        /// Where a model's point and spot lights stop, for speed: `auto`
        /// (default; set for the model so no pixel changes), `off` (every
        /// lamp reaches everywhere), or the most light to leave out of any
        /// point, in 8-bit levels from 0 to 255, such as `4`: larger draws
        /// a model with many lamps faster, and darker far from them. Each
        /// lamp stops where it has faded to its share of that.
        #[arg(long, default_value = "auto", value_parser = parse_lamp_cut)]
        lamp_cut: LampCutArg,
        /// Width in pixels, 1 to 16 (default 1), of the lines drawn: a PRC
        /// model's wires, unlit in their own colours and hidden behind
        /// nearer surfaces.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=16))]
        line_width: u32,
        #[command(flatten)]
        mode: crate::threed_cmd::RenderModeArgs,
        #[command(flatten)]
        light: crate::threed_cmd::LightArgs,
        #[command(flatten)]
        meter: crate::threed_cmd::MeterArgs,
        #[command(flatten)]
        panorama: Box<crate::threed_cmd::PanoramaArgs>,
        #[command(flatten)]
        surface: crate::threed_cmd::SurfaceArgs,
        /// Draw without ambient occlusion. By default creases, corners and
        /// contacts are darkened by how much nearby surface rises around
        /// them, read from the depth of the finished picture; an unlit
        /// scheme has none.
        #[arg(long)]
        no_ambient_occlusion: bool,
        /// With artwork lighting, add the light at the camera to the
        /// model's own lights, for a model whose lights leave the side
        /// facing the viewer dark. A model without lights always has it.
        #[arg(long)]
        artwork_headlight: bool,
        /// With artwork lighting, draw a model that has no lights of its
        /// own with no lamp light instead of the light at the camera:
        /// surfaces show only what they emit.
        #[arg(long)]
        dark_without_lights: bool,
        /// With artwork lighting, light the model with its own lights even
        /// when the view it opens on carries lights of its own. By default
        /// that view's lights are used in their place, as when the model
        /// opens; every view's lights are listed either way.
        #[arg(long)]
        no_view_lights: bool,
        /// Which way a scheme's light directions point, for shadows:
        /// `towards` the light (default) or the way the light is
        /// `emitted`. The standard does not say.
        #[arg(long, value_enum, default_value_t)]
        light_sense: LightSenseArg,
        /// Where the shadow-casting light is: `scheme` (default), one of
        /// the scheme's lights, so with `--light-frame camera` the shadow
        /// turns with the view; or `sun`, fixed above the model on the
        /// `--up` axis, so the shadow stays in one place on the model from
        /// every camera and halves the shade where blocked; or
        /// `sun-negative`, the same sun for a model whose up is minus the
        /// `--up` axis.
        #[arg(long, value_enum, default_value_t)]
        shadow_light: ShadowLightArg,
        /// Which directional lights cast shadows: `every` (default), up to
        /// 16, each shadow taking only its own light, or `key`, the one
        /// `--shadow-light` names. Each further light costs about one more
        /// shadow map; past 16 the rest light without a shadow, and the
        /// shadows note says how many.
        #[arg(long, value_enum, default_value_t)]
        shadow_casters: ShadowCastersArg,
        /// How translucent and cut-out surfaces cast shadows: `transmit`
        /// (default), a shadow as dark as the surface is opaque, so 40%
        /// glass lets 60% of the light through; `cutout`, solid where the
        /// alpha (colour times texture) reaches `--shadow-cutoff`, none
        /// elsewhere; or `opaque`, only wholly opaque surfaces cast.
        #[arg(long, value_enum, default_value_t)]
        shadow_alpha: ShadowAlphaArg,
        /// The alpha, 0 to 1 (default 0.5, glTF's), from which a surface
        /// casts a full shadow under `--shadow-alpha cutout`.
        #[arg(long, default_value_t = 0.5, value_parser = parse_alpha_cutoff)]
        shadow_cutoff: f64,
        /// How a material's stored shininess becomes the sharpness of its
        /// highlight: `auto` (default) reads 0 to 1 as a fraction of 128
        /// and a larger number as the exponent itself; `exponent` always
        /// as the exponent; `fraction` always as a fraction of 128. The
        /// standard does not say. Try another if highlights look too
        /// broad or too pinpoint.
        #[arg(long, value_enum, default_value_t)]
        shininess_scale: ShininessScaleArg,
        /// Threads to draw with; 0 (default) uses every core. The image is
        /// the same at any count.
        #[arg(long, default_value_t = 0)]
        threads: usize,
        /// Report the model point under image position X,Y (pixels from
        /// the top-left corner, y down; pixel 0's centre is 0.5).
        /// Repeatable.
        #[arg(long, value_name = "X,Y", value_parser = parse_point2, allow_hyphen_values = true)]
        pick: Vec<[f64; 2]>,
        /// Report the image position model point X,Y,Z is drawn at, the
        /// inverse of `--pick`. A position past the edge is outside the
        /// picture; `not drawn` means nothing is drawn for it, such as behind
        /// the camera. Repeatable.
        #[arg(long, value_name = "X,Y,Z", value_parser = parse_point3, allow_hyphen_values = true)]
        project: Vec<[f64; 3]>,
    },

    /// **Embed a 3D model** (U3D or PRC) in a region of a page, as a 3D
    /// annotation a 3D-capable reader lets you rotate and zoom.
    ///
    /// A U3D or PRC model is stored unchanged; a glTF model (`.gltf` /
    /// `.glb`) is converted to PRC first, as `3d-convert` does, and its
    /// `note:` / `inferred:` lines are printed. The format is read from the
    /// file's signature (or a glTF extension) unless `--format` states it; a
    /// STEP file is refused (the standard does not allow STEP in a 3D
    /// annotation). The region shows a
    /// poster until the model activates, and the poster is what prints and
    /// what readers without 3D support show: `--poster` supplies an image
    /// (PNG, JPEG, ...); otherwise pdfcer draws a PRC model from above its
    /// front-right corner (z up, perspective, white background) and prints an
    /// `inferred:` line saying so. A U3D model, a PRC model pdfcer cannot
    /// mesh, or `--placeholder-poster` gets a frame with a cube instead, and a
    /// `note:` line says why. The summary's `poster=` is `supplied:WxH`,
    /// `rendered:WxH` or `placeholder`. A `note:` line says when the
    /// document's PDF version is older than the format; pdfcer does not change
    /// the version. A DRY RUN unless `--apply`.
    #[command(name = "3d-embed")]
    ThreeDEmbed {
        /// Input PDF.
        input: PathBuf,
        /// The `.u3d`, `.prc`, `.gltf` or `.glb` model to embed.
        #[arg(long)]
        model: PathBuf,
        /// 1-based page number.
        #[arg(long)]
        page: u32,
        /// Region `x0,y0,x1,y1` in default user space.
        #[arg(long)]
        rect: String,
        /// The model's format: `auto` (default, from the file's signature or
        /// a glTF extension), `u3d`, `prc` or `gltf`. A stated format the
        /// signature contradicts is refused.
        #[arg(long, value_enum, default_value_t = ThreeDFormatArg::Auto)]
        format: ThreeDFormatArg,
        /// glTF only: `linear` (default) reads base colours as glTF defines
        /// them and encodes them to sRGB; `as-stored` uses them unchanged.
        #[arg(long, value_enum, default_value_t)]
        gltf_colours: GltfColoursArg,
        /// glTF only: `z` (default) turns glTF's +Y up to +Z up; `as-stored`
        /// keeps the file's axes.
        #[arg(long, value_enum, default_value_t)]
        gltf_up: GltfUpArg,
        /// glTF only: `bake` (default) multiplies an occlusion map into the
        /// base-colour texture; `drop` leaves it out. See `3d-convert`.
        #[arg(long, value_enum, default_value_t)]
        gltf_occlusion: GltfOcclusionArg,
        /// glTF only: what becomes of the lights the file carries
        /// (KHR_lights_punctual). exposure (default) scales them all by one
        /// factor, metered over the model's surfaces like a camera's
        /// automatic exposure, so the median lit surface gets 80%, and adds
        /// a 20% ambient light, saying so; normalise instead scales them so
        /// together they light the model's centre to 80% (dim when many
        /// lamps are spread through a building); stored keeps their physical values; drop leaves them
        /// out, with a note line.
        #[arg(long, value_enum, default_value_t)]
        gltf_lights: GltfLightsArg,
        /// glTF only: fill (default) adds the 20% ambient light exposure
        /// and normalise bring; none leaves it out, so the model is lit by
        /// its own lamps alone at the same scale. The lamps keep their
        /// stored candela or lux either way, so `3d-render --illuminance`
        /// reads the same. Ignored by stored and drop.
        #[arg(long, value_enum, default_value_t)]
        gltf_ambient: GltfAmbientArg,
        /// glTF only, repeatable: add a light to the converted model, in
        /// its coordinates after the up-axis turn. ambient, point:X,Y,Z,
        /// directional:DX,DY,DZ (the way the light travels) or
        /// spot:X,Y,Z:DX,DY,DZ:DEGREES (half-angle), each optionally
        /// followed by :RRGGBB and :INTENSITY (default white, 1). Added
        /// lights do not fade with distance and are not scaled.
        #[arg(long = "light", value_parser = crate::threed_cmd::parse_light)]
        light: Vec<crate::threed_cmd::LightArg>,
        /// The lighting of the view the model opens on. auto (default)
        /// writes a view lit by cad for a model converted from glTF with
        /// no lights, which draws black in Acrobat without one, and writes
        /// no view for any other model, whose own lights apply. Any other
        /// value writes a default view with that scheme.
        #[arg(long, value_enum, default_value_t)]
        lighting: ThreeDLightingArg,
        /// Poster image, fitted inside the region with its aspect ratio kept.
        #[arg(long, value_name = "IMAGE")]
        poster: Option<PathBuf>,
        /// Draw the frame-and-cube placeholder instead of rendering a poster
        /// from the model. Ignored with `--poster`.
        #[arg(long)]
        placeholder_poster: bool,
        /// When the model activates: `click` (default), `page-open` or
        /// `page-visible`.
        #[arg(long, value_enum, default_value_t = ThreeDActivateArg::Click)]
        activate: ThreeDActivateArg,
        /// Description a reader shows for the region (`/Contents`).
        #[arg(long)]
        desc: Option<String>,
        /// Placeholder poster colour as `RRGGBB` hex. Default dark grey.
        #[arg(long)]
        color: Option<String>,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Convert a glTF model to PRC**, the format a 3D PDF embeds.
    ///
    /// Reads a `.gltf` (with its buffers, embedded or in files beside it) or
    /// a `.glb`. The node tree, with its names and placements, becomes the
    /// PRC model tree; triangles, normals, each material's colour and
    /// opacity, and its PNG or JPEG base-colour texture carry over, so a
    /// transparent material stays see-through.
    ///
    /// PRC has no occlusion map, the texture some models carry to darken
    /// their own corners and creases, so by default it is multiplied into
    /// the base-colour texture (a texture is made from the base colour when
    /// there is none); it then darkens direct light as well as ambient, and
    /// an `inferred:` line says so. `--gltf-occlusion drop` leaves it out.
    /// An alpha-masked material with a texture is cut out by the texture's
    /// alpha; without one it is drawn wholly opaque or wholly invisible. Both
    /// are `inferred:` lines.
    ///
    /// Normal, metallic-roughness and emissive maps, points, lines, skins and
    /// morph targets do not carry over, and each loss is a `note:` line. A
    /// buffer URI that is absolute or leaves the model's folder is refused.
    /// Exit 9 when the file cannot be converted, with the reason; `3d-embed`
    /// takes a glTF model directly.
    #[command(name = "3d-convert")]
    ThreeDConvert {
        /// The `.gltf` or `.glb` model.
        input: PathBuf,
        /// Where to write the `.prc` stream.
        #[arg(long, short)]
        output: PathBuf,
        /// `linear` (default) reads base colours as glTF defines them and
        /// encodes them to sRGB; `as-stored` uses them unchanged.
        #[arg(long, value_enum, default_value_t)]
        gltf_colours: GltfColoursArg,
        /// `z` (default) turns glTF's +Y up to +Z up; `as-stored` keeps the
        /// file's axes.
        #[arg(long, value_enum, default_value_t)]
        gltf_up: GltfUpArg,
        /// `bake` (default) multiplies an occlusion map into the base-colour
        /// texture; `drop` leaves it out, with a `note:` line.
        #[arg(long, value_enum, default_value_t)]
        gltf_occlusion: GltfOcclusionArg,
        /// glTF only: what becomes of the lights the file carries
        /// (KHR_lights_punctual). exposure (default) scales them all by one
        /// factor, metered over the model's surfaces like a camera's
        /// automatic exposure, so the median lit surface gets 80%, and adds
        /// a 20% ambient light, saying so; normalise instead scales them so
        /// together they light the model's centre to 80% (dim when many
        /// lamps are spread through a building); stored keeps their physical values; drop leaves them
        /// out, with a note line.
        #[arg(long, value_enum, default_value_t)]
        gltf_lights: GltfLightsArg,
        /// glTF only: fill (default) adds the 20% ambient light exposure
        /// and normalise bring; none leaves it out, so the model is lit by
        /// its own lamps alone at the same scale. The lamps keep their
        /// stored candela or lux either way, so `3d-render --illuminance`
        /// reads the same. Ignored by stored and drop.
        #[arg(long, value_enum, default_value_t)]
        gltf_ambient: GltfAmbientArg,
        /// glTF only, repeatable: add a light to the converted model, in
        /// its coordinates after the up-axis turn. ambient, point:X,Y,Z,
        /// directional:DX,DY,DZ (the way the light travels) or
        /// spot:X,Y,Z:DX,DY,DZ:DEGREES (half-angle), each optionally
        /// followed by :RRGGBB and :INTENSITY (default white, 1). Added
        /// lights do not fade with distance and are not scaled.
        #[arg(long = "light", value_parser = crate::threed_cmd::parse_light)]
        light: Vec<crate::threed_cmd::LightArg>,
    },

    /// **Replace a 3D annotation's poster** with an image (PNG, JPEG, ...).
    ///
    /// The poster is what the region shows until the model activates, what
    /// prints, and what readers without 3D support show. `--index` is the
    /// number `3d-list` prints; a RichMedia model has no 3D poster and is
    /// refused. The image is fitted inside the region with its aspect ratio
    /// kept; the model, its views and every other key are left as they are.
    /// A DRY RUN unless `--apply`.
    #[command(name = "3d-poster")]
    ThreeDPoster {
        /// Input PDF.
        input: PathBuf,
        /// Which 3D artwork, as numbered by `3d-list`.
        #[arg(long)]
        index: usize,
        /// The poster image.
        #[arg(long, value_name = "IMAGE")]
        image: PathBuf,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Write named views into a 3D annotation**, so a 3D reader lists them
    /// and opens on one.
    ///
    /// Each `--view` (`iso`, `front`, `back`, `left`, `right`, `top`,
    /// `bottom`) is fitted to the model exactly as `3d-render` fits it, with
    /// `--up` the model's vertical axis, and written under its name (`Iso`,
    /// `Front`, ...). The views REPLACE the annotation's existing ones; the
    /// reader opens on `--default` (else the first). `--clear` removes every
    /// view so the reader opens on the model's own. Needs a PRC model pdfcer
    /// can mesh (except `--clear`). A `note:` line says when an orthographic
    /// view's scale is pdfcer's reading, or when the 3D data is shared with
    /// other annotations, which then get the same views.
    ///
    /// Each `--measure` adds a linear measurement between two model points to
    /// every view, drawn facing that view's camera and labelled `--units`.
    /// The value is the straight-line distance in model units, written as
    /// is; a reader shows it rather than measuring again. Measurements are a
    /// PDF 2.0 feature, which a `note:` line says. A DRY RUN unless
    /// `--apply`.
    ///
    /// `--measure-perpendicular`, `--measure-angle`, `--measure-radius` and
    /// `--note` add the other kinds the same way: each value is computed from
    /// the points given and written as is.
    #[command(name = "3d-views")]
    ThreeDViews {
        /// Input PDF.
        input: PathBuf,
        /// Which 3D artwork, as numbered by `3d-list`.
        #[arg(long)]
        index: usize,
        /// A named view to write; repeat for several, in list order.
        #[arg(long = "view", value_enum, required_unless_present = "clear")]
        views: Vec<ThreeDView>,
        /// The model axis that points up. Default: z.
        #[arg(long, value_enum, default_value_t)]
        up: Axis3,
        /// Parallel (orthographic) views instead of perspective.
        #[arg(long)]
        ortho: bool,
        /// The view the reader opens on. Default: the first `--view`.
        #[arg(long, value_enum)]
        default: Option<ThreeDView>,
        #[command(flatten)]
        measures: ThreeDMeasureArgs,
        /// Remove every view instead.
        #[arg(long, conflicts_with_all = ["views", "default", "ortho", "measures",
              "perpendiculars", "angles", "radii", "notes"])]
        clear: bool,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Change the measurements of one saved view of a 3D annotation**
    /// (ISO 32000-2 §13.6.7.3), keeping everything else in that view and
    /// every other view.
    ///
    /// `--view` is the index `3d-list` prints on the `view` line, and
    /// `--remove` the index on a `measure` line. Removals happen first, then
    /// additions go on the end, facing the view's camera. `--clear` removes
    /// all the measurements pdfcer can read; an entry it cannot read always
    /// stays, and a `note:` line says so. Measurements are a PDF 2.0 feature,
    /// which a `note:` line also says. A DRY RUN unless `--apply`.
    #[command(name = "3d-view-measures")]
    ThreeDViewMeasures {
        /// Input PDF.
        input: PathBuf,
        /// Which 3D artwork, as numbered by `3d-list`.
        #[arg(long)]
        index: usize,
        /// Which saved view of it, as numbered by `3d-list`.
        #[arg(long)]
        view: usize,
        #[command(flatten)]
        measures: ThreeDMeasureArgs,
        /// Remove the measurement `3d-list` numbers this; repeat for several.
        #[arg(long, value_name = "I")]
        remove: Vec<usize>,
        /// Remove every measurement pdfcer can read before adding any.
        #[arg(long, conflicts_with = "remove")]
        clear: bool,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Attach a file to a PDF** as a document-level embedded file
    /// (§7.11.4.1, `/Names /EmbeddedFiles`).
    ///
    /// A DRY RUN unless `--apply`, matching every other mutating command
    /// here.
    ///
    /// ⚠️ Attaching does not encrypt or protect the file. It travels with
    /// the PDF and anyone who can open the PDF can extract it.
    AttachFile {
        /// Input PDF.
        input: PathBuf,
        /// The file to embed.
        #[arg(long)]
        file: PathBuf,
        /// The name to file it under. Defaults to the source file's own
        /// name.
        #[arg(long)]
        name: Option<String>,
        /// Optional description, shown beside the name in a reader's
        /// attachments pane (`/Desc`, Table 44).
        #[arg(long)]
        desc: Option<String>,
        /// The file's date, written verbatim as its `/ModDate` and
        /// `/CreationDate` (e.g. `D:20261128120000Z`). pdfcer reads no clock;
        /// without this flag the file carries no date.
        #[arg(long, value_name = "PDF-DATE")]
        modified: Option<String>,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Attach a file to a page** as a file attachment annotation: an icon
    /// the reader can open to get the file (§12.5.6.15).
    ///
    /// The file belongs to the icon: it is not added to the document's
    /// attachment list, and deleting the icon removes it. `list-attachments`
    /// and `extract-attachment` still see it. A DRY RUN unless `--apply`.
    ///
    /// ⚠️ Attaching does not encrypt or protect the file.
    AttachFileAnnotation {
        /// Input PDF.
        input: PathBuf,
        /// The file to embed.
        #[arg(long)]
        file: PathBuf,
        /// The name to file it under. Defaults to the source file's own
        /// name.
        #[arg(long)]
        name: Option<String>,
        /// 1-based page number to place the icon on.
        #[arg(long)]
        page: u32,
        /// Icon rectangle `x0,y0,x1,y1` in default user space.
        #[arg(long)]
        rect: String,
        /// Icon: `push-pin` (default), `paperclip`, `graph`, `tag`. The
        /// drawing is pdfcer's own.
        #[arg(long, value_enum, default_value_t = AttachIconArg::PushPin)]
        icon: AttachIconArg,
        /// Icon colour as `RRGGBB` hex. Default mid-blue.
        #[arg(long)]
        color: Option<String>,
        /// Description a reader shows for the attachment (`/Contents`).
        #[arg(long)]
        desc: Option<String>,
        /// Who attached it (`/T`). Needs `--desc`.
        #[arg(long, requires = "desc")]
        author: Option<String>,
        /// The date, written verbatim as the annotation's `/M` and the file's
        /// `/ModDate` and `/CreationDate` (e.g. `D:20261128120000Z`). Needs
        /// `--desc`. pdfcer reads no clock.
        #[arg(long, value_name = "PDF-DATE", requires = "desc")]
        modified: Option<String>,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Embed a video or audio clip** that plays in a region of a page
    /// (a screen annotation, §12.5.6.18, with a rendition action, §13.2).
    ///
    /// The clip's MIME type is taken from `--content-type`, or inferred from
    /// the file extension and printed. Whether a reader can play the clip
    /// depends on the reader: the standard requires no codec. The region
    /// shows a frame with a play symbol when the clip is not playing. A DRY
    /// RUN unless `--apply`.
    AddScreen {
        /// Input PDF.
        input: PathBuf,
        /// The media file to embed (e.g. `.mp4`, `.mp3`).
        #[arg(long)]
        file: PathBuf,
        /// 1-based page number.
        #[arg(long)]
        page: u32,
        /// Play region `x0,y0,x1,y1` in default user space.
        #[arg(long)]
        rect: String,
        /// MIME type, e.g. `video/mp4`. Default: inferred from the extension
        /// (mp4, m4v, mov, webm, avi, mp3, m4a, aac, wav, ogg); any other
        /// extension needs this flag.
        #[arg(long, value_name = "MIME")]
        content_type: Option<String>,
        /// Title of the region (`/T`).
        #[arg(long)]
        title: Option<String>,
        /// Description a reader shows for the region (`/Contents`).
        #[arg(long)]
        desc: Option<String>,
        /// What starts playback: `click` (default) or `page-open`.
        #[arg(long, value_enum, default_value_t = ScreenTriggerArg::Click)]
        trigger: ScreenTriggerArg,
        /// Whether a player may copy the clip to a temporary file: `access`
        /// (default), `always`, or `never` (the standard's own default, which
        /// stops some players from playing it).
        #[arg(long, value_enum, default_value_t = MediaTempArg::Access)]
        temp: MediaTempArg,
        /// Frame colour as `RRGGBB` hex. Default dark grey.
        #[arg(long)]
        color: Option<String>,
        /// Opacity `/CA`, `0.0`-`1.0`. Out of range is refused, not clamped.
        #[arg(long, value_name = "ALPHA")]
        opacity: Option<f64>,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Attach a sound clip** to a page: a speaker or microphone icon that
    /// plays a WAV recording (§12.5.6.16, §13.3).
    ///
    /// PCM (8/16/24/32-bit), µ-law and A-law WAV are embedded sample-exact;
    /// float WAV is converted to 16-bit. Every conversion is printed. Sound
    /// annotations are deprecated in PDF 2.0 and many modern readers do not
    /// play them. A DRY RUN unless `--apply`.
    AddSound {
        /// Input PDF.
        input: PathBuf,
        /// The WAV file to embed.
        #[arg(long)]
        file: PathBuf,
        /// 1-based page number to place the icon on.
        #[arg(long)]
        page: u32,
        /// Icon rectangle `x0,y0,x1,y1` in default user space.
        #[arg(long)]
        rect: String,
        /// Icon: `speaker` (default) or `mic`. The drawing is pdfcer's own.
        #[arg(long, value_enum, default_value_t = SoundIconArg::Speaker)]
        icon: SoundIconArg,
        /// Icon colour as `RRGGBB` hex. Default mid-blue.
        #[arg(long)]
        color: Option<String>,
        /// Description a reader shows for the clip (`/Contents`).
        #[arg(long)]
        desc: Option<String>,
        /// Who recorded it (`/T`). Needs `--desc`.
        #[arg(long, requires = "desc")]
        author: Option<String>,
        /// Sample rate: `native` keeps the recording's rate (default);
        /// `spec` resamples to 11,025 or 22,050 Hz, the rates PDF 1.7 names
        /// as portable.
        #[arg(long, value_enum, default_value_t = SoundRateArg::Native)]
        rate: SoundRateArg,
        /// Average a recording with more than two channels to mono. Without
        /// it such a file is refused: a PDF sound holds at most stereo.
        #[arg(long)]
        downmix: bool,
        /// Opacity `/CA`, `0.0`-`1.0`. Out of range is refused, not clamped.
        #[arg(long, value_name = "ALPHA")]
        opacity: Option<f64>,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Mark where text goes** with a caret annotation (§12.5.6.11) — or,
    /// with `--strike`, propose REPLACING text: a caret plus a strikeout over
    /// the old words, grouped so a reader treats them as one comment.
    ///
    /// Advisory only: the page's text is not changed. `--text` is the text
    /// to insert (or the replacement). A DRY RUN unless `--apply`.
    AddCaret {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long)]
        page: u32,
        /// Caret rectangle `x0,y0,x1,y1` in default user space.
        #[arg(long)]
        rect: String,
        /// The text to insert, or the replacement text with `--strike`.
        #[arg(long)]
        text: Option<String>,
        /// Who made the edit (`/T`). Needs `--text`.
        #[arg(long, requires = "text")]
        author: Option<String>,
        /// Draw a new-paragraph symbol (¶) with the caret (`/Sy /P`).
        #[arg(long)]
        paragraph: bool,
        /// Strike out the text being replaced: a rectangle
        /// `x0,y0,x1,y1`, repeatable (one per line of text). Makes this a
        /// Replace Text edit.
        #[arg(long, value_name = "RECT")]
        strike: Vec<String>,
        /// Colour as `RRGGBB` hex, for the caret and the strikeout. Default
        /// mid-blue.
        #[arg(long)]
        color: Option<String>,
        /// Opacity `/CA`, `0.0`-`1.0`. Out of range is refused, not clamped.
        #[arg(long, value_name = "ALPHA")]
        opacity: Option<f64>,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Remove a document-level attachment** from a PDF (§7.11.4.1).
    ///
    /// Removes the name-tree entry, the file specification AND the embedded
    /// stream — not merely the entry, which would hide the attachment from
    /// every reader while leaving its bytes fully present.
    ///
    /// ⚠️ NOT a redaction. Under the default incremental save every prior
    /// revision remains in the file by design (§7.5.6) — that is what keeps
    /// existing signatures valid — so the bytes stay recoverable from the
    /// earlier revision. Use `--mode full` when the point of removing it was
    /// that it should not be in the file at all.
    DetachFile {
        /// Input PDF.
        input: PathBuf,
        /// Which attachment, by the name `list-attachments` reports.
        #[arg(long)]
        name: String,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use. `full` is the one that does not leave the
        /// removed bytes in a prior revision.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// List every place the document carries metadata or hidden information.
    ///
    /// One row per item: its id (what `remove-metadata --item` takes), kind,
    /// size in bytes, where it is and a short preview. Kinds: `info` (one per
    /// document information key), `document-xmp`, `object-xmp`, `pieceinfo`,
    /// `thumbnail`, `javascript`, `attachment`, `comment`, `hidden-layer`,
    /// `form-data`, `earlier-revisions`, `document-id`. Read-only.
    ListMetadata {
        /// Input PDF.
        input: PathBuf,
        /// One JSON object instead of text rows.
        #[arg(long)]
        json: bool,
    },

    /// Remove metadata and hidden information listed by `list-metadata`.
    ///
    /// Choose items with `--item ID` (repeatable), `--kind KIND`
    /// (repeatable), or `--all`. Comments, attachments, hidden layers and
    /// their content, and form values go as `delete-annotation`,
    /// `detach-file`, `delete-layer` and `reset-form` would remove them; form
    /// fields go back to their default value, which is reported. The file
    /// identifier is replaced with a fresh random one unless
    /// `--document-id remove`. Ids that name nothing and items that could not
    /// be removed are printed, and make the exit code 9.
    ///
    /// The save is a FULL rewrite by default, with object streams holding a
    /// changed object unpacked, so nothing removed stays in the file and the
    /// earlier revisions go too. `/Producer` is left as it is. `--mode
    /// incremental` keeps everything in the earlier revision, and says so.
    /// Does a DRY RUN unless `--apply` is given.
    RemoveMetadata {
        /// Input PDF.
        input: PathBuf,
        /// An item id, as `list-metadata` prints it.
        #[arg(long = "item", value_name = "ID")]
        items: Vec<String>,
        /// Every item of this kind.
        #[arg(long = "kind", value_name = "KIND")]
        kinds: Vec<String>,
        /// Every item.
        #[arg(long)]
        all: bool,
        /// `regenerate` (default) or `remove` the file identifier.
        #[arg(long, value_enum, default_value_t = DocumentIdArg::Regenerate)]
        document_id: DocumentIdArg,
        /// Actually write the output. Without it this is a DRY RUN.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Which save path to use. `full` is the one that leaves nothing
        /// removed in the file.
        #[arg(long, value_enum, default_value_t = SaveMode::Full)]
        mode: SaveMode,
    },
    /// Write an N-up, booklet or poster PDF, as vectors, without printing.
    Impose(crate::print_direct::impose_cmd::ImposeArgs),
    /// **Send pages to a printer.** Does a DRY RUN unless `--send` is given.
    ///
    /// Without `--send` it reports what printing this document WOULD do,
    /// without printing: it resolves the printer, reads its resolution and
    /// printable area, and places every selected page onto the sheet —
    /// reporting the scale, the offset, and whether content would fall off
    /// the edge.
    ///
    /// Acrobat clips an oversized page silently. This names the pages
    /// that would lose content, so a scripted caller can refuse before
    /// paper is consumed rather than discover it afterwards.
    ///
    /// Every step runs either way — the device is opened, its resolution
    /// and printable area are read, placement is computed and the pages
    /// are rasterised. `--send` is the only thing that starts a job.
    ///
    /// That default is inverted from most tools on purpose: printing is
    /// irreversible, consumes paper, and occupies a device other people
    /// may share.
    Print {
        /// Input PDF(s). Several print one after another; a file that
        /// fails is named and the rest still print, and the exit code is
        /// that of the first failure.
        #[arg(required = true, num_args = 1..)]
        input: Vec<PathBuf>,
        /// Printer name, as `list-printers` reports it. Defaults to the
        /// system default printer.
        ///
        /// An `ipp://` or `ipps://` URI prints to that network printer
        /// directly, with no driver: the PDF itself is sent, and the
        /// printer lays it out. Off Windows a name is a CUPS queue, printed
        /// through `lp`. On both routes the options that need pdfcer to
        /// compose the sheets (`--n-up`, `--booklet`, `--poster`,
        /// `--paper`, `--scale-percent` and similar) are refused by name;
        /// header, footer and `--marks` still apply. `ipps://` needs a
        /// build with the `download` feature. Exit 17 when the printer
        /// cannot be reached or `lp` is missing. To send the PDF to an
        /// installed Windows printer instead, see --pdf-direct.
        #[arg(long)]
        printer: Option<String>,
        /// How the page is sized onto the sheet [default: fit, or actual
        /// when the document's print settings ask for it].
        #[arg(long, value_enum)]
        scale: Option<PrintScaleArg>,
        /// An explicit percentage, where 100 is actual size. OVERRIDES
        /// `--scale` when given.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=1000))]
        scale_percent: Option<u32>,
        /// 1-based pages: `all`, `3`, `1-4`, `5,1-2` [default: all, or the
        /// document's own print range].
        #[arg(long)]
        pages: Option<String>,
        /// **Actually print.** Without this the command stops before
        /// starting the job and reports what it would have done.
        #[arg(long)]
        send: bool,
        /// Cap the rendering resolution, in DPI.
        ///
        /// A memory decision, not a quality one: an A4 page at 600 DPI is
        /// 4960x7016 px, about 139 MB at RGBA for a single page. The cap
        /// is disclosed on stderr whenever it binds, because it is pdfcer
        /// choosing a number the operator did not.
        #[arg(long, default_value_t = 300, value_parser = clap::value_parser!(u32).range(36..=2400))]
        max_dpi: u32,
        /// Write the job to a FILE instead of the printer's own port.
        ///
        /// What GDI's `lpszOutput` does. Most PDF writers sit on a
        /// `PORTPROMPT:` port and pop a Save dialog; this bypasses it,
        /// which makes them scriptable — and is a real capability rather
        /// than only a testing device.
        #[arg(long, value_name = "PATH")]
        to_file: Option<PathBuf>,
        /// How many copies [default: 1, or the document's own count].
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=999))]
        copies: Option<u16>,
        /// Print each page's copies together (1,1,2,2) rather than whole
        /// documents in order (1,2,1,2).
        #[arg(long)]
        uncollated: bool,
        /// Print only odd or only even DOCUMENT page numbers, within
        /// whatever `--pages` selected.
        #[arg(long, value_enum, default_value_t = SubsetArg::All)]
        subset: SubsetArg,
        /// Print the sequence back to front.
        #[arg(long)]
        reverse: bool,
        /// Sheet orientation. `auto` decides from the page's own shape.
        #[arg(long, value_enum, default_value_t = OrientationArg::Auto)]
        orientation: OrientationArg,
        /// Two-sided printing, if the device supports it. Never
        /// simulated: a printer that cannot duplex will print
        /// single-sided and `list-printers` says which can.
        ///
        /// [default: simplex, or the document's own duplex setting]
        #[arg(long, value_enum)]
        duplex: Option<DuplexArg>,
        /// Ask the driver to choose the input tray from each page's
        /// size rather than using its default tray. Also on when the
        /// document's print settings ask for it.
        #[arg(long)]
        pick_tray: bool,
        /// Ignore the print settings the document carries (scaling, page
        /// range, copies, duplex, tray choice), including an actual-size
        /// setting the document marks as required.
        ///
        /// Without this, each setting the document carries is used for
        /// any option not given here and reported on stderr.
        #[arg(long)]
        ignore_document_presets: bool,
        /// Print in colour, as composite grey, or with every mark that is
        /// not white in solid black. Changes the printed copy only.
        #[arg(long, value_enum, default_value_t = crate::print_output::ColorArg::Color)]
        color: crate::print_output::ColorArg,
        /// Convert the printed copy into this printer ICC profile: a
        /// profile file, or the name of an installed profile as
        /// `list-icc-profiles` reports it.
        ///
        /// For a printer whose driver does not manage colour. RGB and grey
        /// output or display profiles only; a CMYK profile is refused here
        /// and belongs in `--proof-profile`. Applied after `--color`, and
        /// every sheet prints as an image.
        #[arg(long, value_name = "PROFILE")]
        printer_profile: Option<String>,
        /// The rendering intent for `--printer-profile`. Not with
        /// `--proof-profile`, whose printer step is relative colorimetric
        /// (absolute with `--simulate-paper`).
        #[arg(
            long,
            value_enum,
            default_value_t = crate::print_icc::PrinterIntentArg::Relative,
            requires = "printer_profile",
            conflicts_with = "proof_profile"
        )]
        printer_intent: crate::print_icc::PrinterIntentArg,
        /// Turn off black point compensation for `--printer-profile`. With
        /// it on (the default) the darkest greys stay distinct on a
        /// printer whose black is not fully black.
        #[arg(long, requires = "printer_profile", conflicts_with = "proof_profile")]
        no_printer_bpc: bool,
        /// Proof print: make this printer show how the pages will look in
        /// another output condition, most often a CMYK press and paper. A
        /// profile file or an installed profile's name; RGB, grey or CMYK,
        /// output or display class.
        ///
        /// The printed copy is converted into this profile, then into
        /// `--printer-profile` (or sRGB, without one). Colours the press
        /// cannot reach print as it would print them. Every sheet prints as
        /// an image.
        #[arg(long, value_name = "PROFILE")]
        proof_profile: Option<String>,
        /// The rendering intent from the document into `--proof-profile`.
        #[arg(
            long,
            value_enum,
            default_value_t = crate::print_icc::PrinterIntentArg::Relative,
            requires = "proof_profile"
        )]
        proof_intent: crate::print_icc::PrinterIntentArg,
        /// Turn off black point compensation into `--proof-profile`.
        #[arg(long, requires = "proof_profile")]
        no_proof_bpc: bool,
        /// Print the proof's paper tint and its black as the press would
        /// show them, rather than as this printer's paper white and black.
        #[arg(long, requires = "proof_profile")]
        simulate_paper: bool,
        /// A line printed at the top of every page. `{page}` becomes the
        /// page number and `{pages}` the page count. Printed copy only; the
        /// file is not changed. Helvetica, so Latin-1 characters only.
        #[arg(long, value_name = "TEXT")]
        header: Option<String>,
        /// Where along the top edge `--header` sits.
        #[arg(long, value_enum, default_value_t = crate::print_output::AlignArg::Center)]
        header_align: crate::print_output::AlignArg,
        /// A line printed at the bottom of every page, e.g. "Page {page}
        /// of {pages}". Same rules as `--header`.
        #[arg(long, value_name = "TEXT")]
        footer: Option<String>,
        /// Where along the bottom edge `--footer` sits.
        #[arg(long, value_enum, default_value_t = crate::print_output::AlignArg::Center)]
        footer_align: crate::print_output::AlignArg,
        /// Printer's marks, comma-separated: `trim` (crop marks), `bleed`,
        /// `registration`, `color-bars`, `info` (file name and page), or
        /// `all`. The page grows past its trim box to make room, so
        /// `--scale fit` prints it a little smaller; the page content is
        /// cut to its bleed box. Printed copy only.
        #[arg(long, value_enum, value_delimiter = ',', value_name = "MARK,...")]
        marks: Vec<crate::print_output::MarkArg>,
        /// Print one grey plate per ink (Cyan, Magenta, Yellow, Black, then
        /// each spot colour) instead of the composite page, each labelled
        /// with its ink. A plate's grey approximates its ink density. One
        /// page per sheet: not with `--n-up`, `--booklet` or `--poster`.
        #[arg(long, conflicts_with_all = ["n_up", "booklet", "poster"])]
        separations: bool,
        /// Send every page as an image. By default a page with nothing
        /// semi-transparent goes to the printer as vector graphics (sharper
        /// lines and text, smaller jobs), and any other page as an image;
        /// stderr says which each page used. Use this when a printer
        /// mis-draws vector pages.
        #[arg(long)]
        print_as_image: bool,
        /// Send semi-transparent paint, blend modes, transparency groups
        /// and overprint over flat colours to the printer as opaque vector
        /// shapes, each in the colour the page shows there over the paper,
        /// so such a page still prints as vector graphics. What cannot be
        /// resolved (over an image or gradient, under a soft mask, a spot
        /// ink, too complex) is sent as the page's own pixels in a small
        /// box. stderr counts both per page.
        #[arg(long, conflicts_with = "print_as_image")]
        vector_transparency: bool,
        /// Send smooth shadings (axial, radial, mesh) to the printer as
        /// many small vector triangles, each blended between its corner
        /// colours, instead of pixels, so such a page still prints as
        /// vector graphics. Within 1/255 of the on-screen colours and a
        /// quarter pixel of their edges; a see-through or very complex
        /// shading stays pixels. stderr counts both per page.
        #[arg(long, conflicts_with = "print_as_image")]
        vector_shadings: bool,
        /// Staple the printed copy. Checked against what the printer
        /// offers (`list-finishing`); one it does not offer is refused, not
        /// dropped.
        #[arg(long, value_enum, value_name = "POSITION")]
        staple: Option<crate::print_finishing::StapleArg>,
        /// Hole-punch the printed copy along this edge.
        #[arg(long, value_enum, value_name = "EDGE")]
        punch: Option<crate::print_finishing::EdgeArg>,
        /// How many holes `--punch` makes, 2 to 4. Network printers and
        /// CUPS only: Windows print settings carry no hole count. Without
        /// it the printer's own count is used.
        #[arg(long, requires = "punch", value_parser = clap::value_parser!(u8).range(2..=4))]
        punch_holes: Option<u8>,
        /// Fold the printed copy. Network printers and CUPS only: Windows
        /// print settings have no fold types.
        #[arg(long, value_enum, value_name = "FOLD")]
        fold: Option<crate::print_finishing::FoldArg>,
        /// The output bin, by the name `list-finishing` reports.
        #[arg(long, value_name = "NAME")]
        output_bin: Option<String>,
        /// How shape, clip and image edges are smoothed. auto (the default)
        /// is seamless below 300 DPI and hard edges at 300 DPI and above.
        /// seamless keeps edges smooth with no seam where shapes touch
        /// (about 16x the work); on smooths each shape separately, as
        /// Acrobat does, and can leave faint seams; off draws hard edges.
        /// The file is not changed.
        #[arg(long, value_enum, value_name = "WHEN", default_value_t = crate::print_output::EdgeAaArg::Auto)]
        edge_antialiasing: crate::print_output::EdgeAaArg,
        /// Send the PDF itself to a Windows printer that reads PDF, instead
        /// of printing it through the driver. off (the default) always uses
        /// the driver. auto asks the printer and sends the PDF when it
        /// reads PDF, and otherwise prints through the driver and says why.
        /// on sends the PDF or refuses: exit 9 when the printer has no
        /// network address, does not read PDF, or an option needs the
        /// driver; exit 17 when it does not answer.
        ///
        /// The printer is found from its port: a printer address, a TCP/IP
        /// port's host, or a WSD device's address, asked at
        /// ipp://host/ipp/print. Only auto and on contact the printer, and
        /// a dry run asks it but sends nothing.
        ///
        /// N-up, booklet, poster, a paper choice and a percentage scale are
        /// laid out by pdfcer into a new PDF that is sent and printed at
        /// actual size. Header, footer and marks still apply. Options only
        /// the driver can honour (to-file, pick-tray, printer-config,
        /// print-as-image, separations, line-width, black-only colour,
        /// colour profiles, comments other than document) keep the job on
        /// the driver. The report line says route=pdf-direct or, after a
        /// fallback, route=driver with the reason.
        #[arg(long, value_enum, value_name = "WHEN", default_value_t = crate::print_direct::PdfDirectArg::Off)]
        pdf_direct: crate::print_direct::PdfDirectArg,
        /// Which sheet to print on: a form ID or a form NAME, as
        /// `list-paper-sizes` reports them.
        ///
        /// A name is matched case-insensitively — exactly first, then as
        /// a unique prefix — and the ID pdfcer settled on is printed,
        /// because choosing a form from a name is pdfcer inferring
        /// something the operator did not type.
        #[arg(long, value_name = "ID-OR-NAME", conflicts_with = "paper_size")]
        paper: Option<String>,
        /// Print on a custom sheet, `WIDTHxHEIGHT` in PDF points.
        ///
        /// The driver's own unit is tenths of a millimetre, so the
        /// request is rounded; the sheet that will actually be fed is
        /// printed. Sizes past the DEVMODE ceiling of about 3.28 m are
        /// refused rather than clamped.
        #[arg(long, value_name = "WxH")]
        paper_size: Option<String>,
        /// Print with driver settings saved by `printer-properties`.
        ///
        /// Everything in the file applies except the members pdfcer sets
        /// itself — orientation, duplex, tray and paper still come from
        /// the flags above, so a saved configuration adds the settings
        /// pdfcer has no flag for rather than overriding the ones it has.
        #[arg(long, value_name = "PATH")]
        printer_config: Option<PathBuf>,
        /// Which annotation classes print. Within them an annotation still
        /// answers to its own flags: one set not to print stays off the
        /// paper, and one hidden on screen but set to print comes out.
        #[arg(long, value_enum, default_value_t = CommentsArg::Document)]
        comments: CommentsArg,
        /// Print several pages per sheet (2, 4, 6, 9, 16, …).
        ///
        /// The grid is chosen to place the first page as large as
        /// possible, rotation included — so 2-up on a portrait page
        /// turns the pages and stacks them, which is what fits.
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(2..=1024))]
        n_up: Option<u32>,
        /// Draw a border around each page's cell when using `--n-up`.
        #[arg(long)]
        n_up_border: bool,
        /// Impose as a folded booklet: two page-halves per sheet face,
        /// remapped so the fold reads in order.
        ///
        /// Pages are padded to a multiple of four with blanks, and the
        /// blanks SCATTER across sheets rather than grouping at the end
        /// — that is what a fold requires, and grouping them produces a
        /// booklet with a blank leaf in the middle.
        #[arg(long)]
        booklet: bool,
        /// Tile ONE oversized page across MANY sheets, to be taped
        /// together. The inverse of N-up.
        ///
        /// Mutually exclusive with `--n-up` and `--booklet`: all three
        /// change the shape of the job, and no two of them compose.
        #[arg(long)]
        poster: bool,
        /// Magnification applied before tiling, where 1.0 is 100%. This
        /// decides how big the assembled poster is, and therefore how many
        /// sheets it takes.
        #[arg(long, default_value_t = 1.0)]
        poster_scale: f64,
        /// Shared border in POINTS, duplicated onto adjacent tiles so the
        /// sheets can be aligned and taped without a gap at the seam.
        ///
        /// No default is invented: no source gives Acrobat's, so pdfcer
        /// leaves it at zero and lets the operator choose.
        #[arg(long, default_value_t = 0.0)]
        poster_overlap: f64,
        /// Tile only pages larger than the printable area; pages that
        /// already fit print normally in the same job.
        #[arg(long)]
        poster_large_only: bool,
        /// Refuse a poster needing more sheets than this.
        #[arg(long, default_value_t = pdfcer_print::imposition::DEFAULT_MAX_TILES)]
        poster_max_tiles: u32,
        /// Which edge the booklet is bound on.
        #[arg(long, value_enum, default_value_t = BindingArg::Left)]
        binding: BindingArg,
        /// Print one face of each sheet, for a printer without duplex.
        #[arg(long, value_enum, default_value_t = BookletSubsetArg::BothSides)]
        booklet_subset: BookletSubsetArg,
        /// Print every line at one width, in millimetres.
        ///
        /// Thin lines are thickened and thick lines thinned, so a drawing
        /// prints with one pen. Fills and text are unchanged. Without this
        /// flag every line prints at the width the file declares.
        #[arg(long, value_name = "MM", value_parser = parse_line_width_mm)]
        line_width: Option<f64>,
        /// Draw cut marks on each poster sheet, in a strip along the top and
        /// left edges.
        ///
        /// The strip costs printable area, so a poster can need more sheets.
        #[arg(long, requires = "poster")]
        poster_cut_marks: bool,
        /// Print a label on each poster sheet naming the file and the
        /// tile's row and column, in a strip along the top edge.
        #[arg(long, requires = "poster")]
        poster_labels: bool,
    },

    /// **Report what a print WOULD do**, without printing anything
    /// (`Pass 138.0`).
    ///
    /// Resolves the printer, reads its resolution and printable area, and
    /// places every selected page onto the sheet — exactly as a real print
    /// would — then reports the result instead of spooling it. There is
    /// deliberately no flag here that starts a job.
    ///
    /// # The clip report is the point
    ///
    /// Acrobat clips an oversized page SILENTLY. pdfcer names the pages that
    /// would lose content and reflects it in the exit code, so a scripted
    /// caller can refuse to print rather than discover the loss on paper.
    PrintPreview {
        /// Input PDF.
        input: PathBuf,
        /// Printer name, as `list-printers` reports it. Defaults to the
        /// system default printer.
        #[arg(long)]
        printer: Option<String>,
        /// How the page is sized onto the sheet.
        #[arg(long, value_enum, default_value_t = PrintScaleArg::Fit)]
        scale: PrintScaleArg,
        /// An explicit percentage, where 100 is actual size. OVERRIDES
        /// `--scale` when given.
        ///
        /// Reader accepts a free-form 1–1000% rather than a set of
        /// presets, so this is a number and not another enum value.
        /// Overriding rather than conflicting: `--scale` has a default,
        /// so making the two mutually exclusive would force every
        /// percentage caller to also pass a scale word they do not mean.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=1000))]
        scale_percent: Option<u32>,
        /// 1-based pages: `all`, `3`, `1-4`, `5,1-2`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// Sheet orientation, exactly as `print` takes it. `auto`
        /// decides from the first page's own shape.
        ///
        /// It is here because orientation TURNS THE SHEET: the printable
        /// area a landscape job is placed on is the device's own,
        /// transposed. A preview that ignored it would report a scale the
        /// real print would not use, which is the one thing a preview
        /// must not do.
        #[arg(long, value_enum, default_value_t = OrientationArg::Auto)]
        orientation: OrientationArg,
        /// Which sheet to plan against: a form ID or NAME, exactly as
        /// `print` takes it.
        ///
        /// Here for the same reason `--orientation` is: paper CHANGES
        /// THE SHEET, so the printable area a page is placed on is a
        /// different rectangle. A preview that ignored it would report a
        /// scale the real print would not use.
        #[arg(long, value_name = "ID-OR-NAME", conflicts_with = "paper_size")]
        paper: Option<String>,
        /// Plan against a custom sheet, `WIDTHxHEIGHT` in PDF points.
        #[arg(long, value_name = "WxH")]
        paper_size: Option<String>,
    },

    /// **List the paper sizes a printer offers** (Windows only).
    ///
    /// The forms the DRIVER enumerates, with the ID `print --paper`
    /// takes and the sheet size in PDF points. Read-only; it starts no
    /// job and opens no document.
    ///
    /// The size is the PHYSICAL sheet, not the printable area — the
    /// hardware's unprintable margins are smaller than the sheet and are
    /// reported by `print-preview` instead, because they depend on the
    /// job's orientation and this list does not.
    ListPaperSizes {
        /// Printer name, as `list-printers` reports it. Defaults to the
        /// system default printer.
        #[arg(long)]
        printer: Option<String>,
    },

    /// **List the finishing a printer offers**: the staple positions,
    /// punch edges and hole counts, folds and output bins `print` can ask
    /// for. A Windows printer is asked through its driver; a network
    /// printer (`ipp://` URI) or CUPS queue through IPP.
    ListFinishing {
        /// Printer name or `ipp://` URI. Defaults to the system default
        /// printer.
        #[arg(long)]
        printer: Option<String>,
    },

    /// **Open the printer driver's own properties dialog** (Windows only).
    ///
    /// The settings a generic API cannot model — media type, output bin,
    /// stapling, quality, the whole vendor-specific half — live behind
    /// the driver's own dialog, and this is the route to it. What the
    /// dialog returns is a driver `DEVMODE`, which `--save` writes to a
    /// file for `print --printer-config` to use.
    ///
    /// # It opens a window
    ///
    /// The one subcommand in `pdfcer` that does. That is deliberate
    /// rather than accidental: the dialog is the driver's, pdfcer cannot
    /// reproduce it, and a capability the GUI could reach and the CLI
    /// could not would be the same boundary error in the other
    /// direction. Pressing Cancel is not a failure — it reports
    /// `changed=0` and exits 0.
    PrinterProperties {
        /// Printer name, as `list-printers` reports it. Defaults to the
        /// system default printer.
        #[arg(long)]
        printer: Option<String>,
        /// Write the resulting configuration here, for
        /// `print --printer-config`.
        ///
        /// Without it the dialog still opens and the result is still
        /// summarised, but nothing is kept — which is a legitimate way
        /// to read what a device is currently set to.
        #[arg(long, value_name = "PATH")]
        save: Option<PathBuf>,
        /// Open the dialog on a configuration saved earlier rather than
        /// on the device's current settings.
        #[arg(long, value_name = "PATH")]
        from: Option<PathBuf>,
        /// **Do not open the dialog** — read the device's current
        /// settings and report or save them as they stand.
        ///
        /// The scriptable half. A command that always opens a modal
        /// window cannot run from a batch file, cannot run over a remote
        /// session with no desktop, and cannot be tested without a
        /// person to click it — so the capture and the editing are
        /// separable, and only the editing needs the operator.
        #[arg(long, conflicts_with = "from")]
        no_dialog: bool,
    },

    /// **List the printers this machine can reach** (Windows only).
    ///
    /// Read-only. It queries the print spooler and reports nothing else;
    /// it does not open a document and cannot start a print job.
    ///
    /// Each line gives the name, driver, port and whether it is the
    /// default. Reading driver and port can take about a minute per
    /// printer that is installed but unreachable (a WSD printer on another
    /// network); `--names-only` skips them and answers at once.
    ListPrinters {
        /// List names and the default only, without asking the spooler for
        /// any printer's driver or port, so an unreachable printer cannot
        /// delay the answer.
        #[arg(long)]
        names_only: bool,
    },

    /// **List the ICC profiles installed on this machine** that
    /// `print --printer-profile` or `--proof-profile` can name.
    ///
    /// Read-only. Reads the operating system's colour profile folders and
    /// one level of subfolders; files that are not ICC profiles are
    /// skipped. Each line gives the profile's name, colour space, device
    /// class, whether it can be printed into (`printable=1`: RGB or grey,
    /// output or display class), whether it can be proofed (`proof=1`:
    /// those, and CMYK output profiles) and its path, sorted by name.
    ListIccProfiles {
        /// List every installed profile, including those `print` cannot
        /// use (input, link and abstract profiles).
        #[arg(long)]
        all: bool,
    },

    /// **Find text in a document's pages**, reporting where each hit is.
    ///
    /// Reports the page and the on-page bounding box of every occurrence,
    /// so a hit can be pointed at rather than merely counted. The
    /// geometry is the SAME scan `mark-redaction --search` uses, so what
    /// this finds and what that would cover cannot disagree.
    ///
    /// Searches **page content text only** — not form-field values,
    /// annotation contents, bookmarks or attachments. And matching is per
    /// text run, so a phrase the producer split across runs (at a kerning
    /// pair or a style change) is not found. Both limits are real and
    /// stated rather than left to be discovered.
    ///
    /// Changes nothing and gates on nothing: an encrypted or certified
    /// document is still searchable, because reading is not what a
    /// signature restricts.
    FindText {
        /// Input PDF.
        input: PathBuf,
        /// The text to find.
        #[arg(long)]
        needle: String,
        /// Match regardless of case.
        #[arg(long)]
        ignore_case: bool,
    },

    /// Extract a document's text content (ISO 32000-1 §9.10).
    ///
    /// Prints what the file actually says, plus the word spaces and line
    /// breaks pdfcer had to DERIVE from glyph geometry — because outside
    /// a Tagged PDF the standard guarantees neither (§14.8.2.5, and the
    /// negative results S1–S9). `--json` splits the two apart run by
    /// run, so a caller that wants only the sourced characters can have
    /// exactly those.
    ///
    /// Diagnostics are never optional and never silent: how many
    /// character codes came from each rung of the §9.10.2 ladder, how
    /// many fell through it to U+FFFD, which fonts carry no recoverable
    /// Unicode at all, and how many spaces and line breaks pdfcer
    /// invented.
    ExtractText {
        /// Input PDF.
        input: PathBuf,
        /// 1-based pages to extract: `all`, `3`, `1-4`, `5,1-2`.
        ///
        /// Order is honoured, so `--pages 3,1` extracts page 3 first.
        #[arg(long, default_value = "all")]
        pages: String,
        /// Write the text here instead of to stdout.
        ///
        /// When this is given, stdout carries the machine-readable
        /// result line instead of the text — so a script can capture the
        /// counters without parsing them out of the document's prose.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Emit a JSON document instead of plain text.
        ///
        /// The JSON exposes the sourced/derived split per run, the
        /// §9.10.2 ladder rung per glyph, and every diagnostic counter.
        #[arg(long)]
        json: bool,
        /// Include artifact content (running heads, folios, watermarks)
        /// in the extracted text.
        ///
        /// Off by default, which is a POLICY choice and not a
        /// conformance one: §14.8.2.2 states no `shall` requiring a
        /// reader to exclude artifacts — every reader-side verb there is
        /// `may`/`can`/`probably should`. Artifact runs appear in
        /// `--json` output either way, flagged.
        #[arg(long)]
        include_artifacts: bool,
        /// Also emit each glyph's **show-operator byte span** (`--json`
        /// only): `op_start`, `op_len`, and the `stream` those index.
        ///
        /// This is the pin `format-text --pin-span` takes, and without it
        /// there is no way to obtain one from outside the library — which is
        /// why a consuming project had to reconstruct a `find` string from a
        /// run's text instead, and got it wrong three times (`Pass 145.0`).
        ///
        /// Off by default because it turns on provenance capture, which
        /// costs memory per glyph and changes nothing else. An absent field
        /// means "not captured", which a zero could not.
        #[arg(long, requires = "json")]
        spans: bool,
        /// Measure where words break from each page: the gap between the
        /// page's letter spacing and its word spacing. A page where no such
        /// gap shows keeps the `word_gap_ratio` setting. `--json` reports
        /// the threshold each page used and whether it was measured.
        #[arg(long)]
        auto_word_gap: bool,
        /// Which text to take: `all`, `only` the OCR layer pdfcer wrote, or
        /// `without` it. Invisible text another tool wrote is not part of a
        /// pdfcer OCR layer, so `without` keeps it.
        #[arg(long, value_enum, default_value = "all")]
        ocr_layer: OcrLayerArg,
    },

    /// Read a tagged PDF's structure tree: headings, paragraphs, lists,
    /// tables and figures in reading order, with their text.
    ///
    /// Each element's type is shown after role mapping (a producer's own
    /// name such as `Heading1` becomes `H1`), with the producer's name in
    /// parentheses when they differ. Text comes from the marked content the
    /// element points at, or from its `/ActualText`.
    ///
    /// The result line counts what does not add up: content the tree points
    /// at that the page never marks (`named_not_declared`), marked content no
    /// element owns (`declared_unclaimed`), and types no role map reaches a
    /// standard name for (`non_standard`). An untagged file prints nothing
    /// and reports `struct_tree=false`; it is not an error.
    ExtractTags {
        /// Input PDF.
        input: PathBuf,
        /// Write the tree here instead of to stdout.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Emit JSON: every element's type, raw type, namespace, page,
        /// boxes, text, `/Alt`, `/ActualText`, `/Lang`, table spans and
        /// headers, list numbering and kids (MCIDs with their runs,
        /// annotation references).
        #[arg(long)]
        json: bool,
        /// Also report each element's painted bounds, one box per page:
        /// everything its content paints (text, filled and stroked paths,
        /// images, shadings), cut to the clip. A table cell with no text
        /// still gets its rectangle. Elements with none are named on stderr
        /// with a reason (`page_unresolved`, `mcid_not_found`,
        /// `nothing_painted`, `no_content`) and counted by `painted_*` keys
        /// on the result line.
        #[arg(long)]
        painted_bounds: bool,
    },

    /// Name the structure element whose content paints at a page point.
    ///
    /// The topmost paint at the point wins (later content covers earlier;
    /// a tagged annotation covers the page). With nothing painted exactly
    /// there, the nearest paint within `--tolerance` is named and the line
    /// says `exact=false`. Prints one line:
    /// `tag-at <file> page=<n> x=<x> y=<y> element=<i>|none type=<type>
    /// exact=<bool> distance=<d> untagged=<bool> incomplete=<bool>`.
    /// `untagged=true` means the paint there belongs to no element;
    /// `incomplete=true` means the page could not be read in full, so later
    /// paint may be missing. `element` is the index in `extract-tags
    /// --json`'s element list. Fills follow their winding rule, strokes
    /// cover half their width, clips are taken as their bounding boxes.
    TagAt {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long)]
        page: usize,
        /// X in default user space (points from the page origin).
        #[arg(long, allow_negative_numbers = true)]
        x: f64,
        /// Y in default user space (points from the page origin, upward).
        #[arg(long, allow_negative_numbers = true)]
        y: f64,
        /// How far, in points, to look for the nearest paint when none is
        /// exactly under the point.
        #[arg(long, default_value_t = 0.0)]
        tolerance: f64,
    },

    /// Infer an untagged page's layout: blocks in reading order, each
    /// classed as a heading (with level), paragraph, list item, caption,
    /// running header, running footer or page number, with columns,
    /// alignment and first-line indent.
    ///
    /// Everything here is inferred from geometry and typography, except a
    /// block the file itself tags as a header or footer artifact (shown as
    /// `tagged`). Running text is found by repetition across pages, not by
    /// position alone, so a one-page file has none unless it is tagged.
    ///
    /// The result line counts every inference by kind, and how many runs
    /// were left out (vertical text, watermarks), so a script can tell a
    /// confident layout from a guess.
    ExtractLayout {
        /// Input PDF.
        input: PathBuf,
        /// Write the layout here instead of to stdout.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Emit JSON: per page, the columns, the lines (text, box, size,
        /// weight, run indices) and the blocks (kind, level or marker,
        /// source, line indices, box, column, alignment, indent).
        #[arg(long)]
        json: bool,
    },

    /// Find tables: each table's grid of rows and columns, its cells
    /// (with row and column spans for merged cells) and each cell's text.
    ///
    /// A "ruled" table is found from drawn rules: stroked lines, stroked
    /// rectangles and thin filled bars. White rules and a lone box (a
    /// frame) are not tables. An "aligned" table is found in the remaining
    /// text: at least three consecutive rows whose columns are separated
    /// by gaps of at least one font size. Prose set in columns (long
    /// cells) and blocks with a column only one row uses are rejected and
    /// counted. The first row is reported as a header when its text is
    /// bold, it is shaded, the rule under it is heavier, or (aligned
    /// tables) it is the only row with a rule under it; the header line
    /// says which.
    ///
    /// Everything here is inferred. The result line counts each table,
    /// merged cell and header guess, so a script can disclose them.
    ExtractTables {
        /// Input PDF.
        input: PathBuf,
        /// Write the tables here instead of to stdout.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Emit JSON: per table, the page, box, header evidence, row and
        /// column bands, and the cells (row, col, spans, box, text, and
        /// the [run, glyph] indices of their glyphs in `extract-text
        /// --json` order).
        #[arg(long)]
        json: bool,
        /// 1-based pages to read: `all`, `3`, `1-4`, `5,1-2`. Order is
        /// honoured; only these pages are read, and the counts cover only
        /// them.
        #[arg(long, default_value = "all")]
        pages: String,
    },

    /// Write the document's tables to an Excel workbook (.xlsx).
    ///
    /// Tables are found exactly as `extract-tables` finds them. Each cell
    /// becomes a cell; a merged cell becomes a merged range with its text
    /// in the top-left; a header row is bold; a cell with several lines
    /// wraps.
    ///
    /// A cell becomes a number only when its value is certain. Under the
    /// default `--numbers auto`, `1,234` and `1.234` stay text because
    /// their value depends on the country that printed them; the result
    /// line counts them as `ambiguous_numbers`, and `--numbers us` or
    /// `--numbers european` decides. A leading zero (`007`) or more than
    /// 15 digits always stays text.
    ///
    /// The result line repeats `extract-tables`' counts (every table,
    /// merged cell and header row is inferred) and adds what the workbook
    /// holds and anything dropped.
    ///
    /// A tagged PDF's own `Table` elements are used instead of detection
    /// when its structure tree covers at least half the text of the
    /// selected pages (`--structure auto`, the default); `--structure
    /// tree` uses any tree, `--structure layout` always detects. A tree with no tables gives no
    /// tables. The result line ends with `structure=tree|layout`, the
    /// reason for falling back (`structure_fallback=none|disabled|no-tree|
    /// no-text-claimed|low-coverage`), the fraction of text the tree
    /// covers, and what the tree could not carry.
    ExportXlsx {
        /// Input PDF.
        input: PathBuf,
        /// Output workbook.
        #[arg(short, long)]
        output: PathBuf,
        /// One worksheet per table, per page, or one for all.
        #[arg(long, value_enum, default_value = "table")]
        sheets: SheetsArg,
        /// How numbers are read.
        #[arg(long, value_enum, default_value = "auto")]
        numbers: NumbersArg,
        /// Where tables and blocks come from: the file's own tags
        /// (structure tree) or pdfcer's inference. See the command help.
        #[arg(long, value_enum, default_value = "auto")]
        structure: StructureArg,
        /// 1-based pages to read: `all`, `3`, `1-4`, `5,1-2`. Order is
        /// honoured; only these pages are read, and the counts cover only
        /// them.
        #[arg(long, default_value = "all")]
        pages: String,
    },

    /// Write the document's tables to an OpenDocument spreadsheet (.ods),
    /// for LibreOffice Calc.
    ///
    /// The same tables, sheets and number rule as `export-xlsx`: a cell is
    /// a number here exactly when it is one there. A cell's lines, tabs and
    /// repeated spaces are kept. The result line is `export-xlsx`'s without
    /// `cells_truncated` (an ODF cell has no length limit). `--structure`
    /// and the `structure` counts are `export-xlsx`'s.
    ExportOds {
        /// Input PDF.
        input: PathBuf,
        /// Output spreadsheet.
        #[arg(short, long)]
        output: PathBuf,
        /// One sheet per table, per page, or one for all.
        #[arg(long, value_enum, default_value = "table")]
        sheets: SheetsArg,
        /// How numbers are read.
        #[arg(long, value_enum, default_value = "auto")]
        numbers: NumbersArg,
        /// Where tables and blocks come from: the file's own tags
        /// (structure tree) or pdfcer's inference. See the command help.
        #[arg(long, value_enum, default_value = "auto")]
        structure: StructureArg,
        /// 1-based pages to read: `all`, `3`, `1-4`, `5,1-2`. Order is
        /// honoured; only these pages are read, and the counts cover only
        /// them.
        #[arg(long, default_value = "all")]
        pages: String,
    },

    /// Write the document's text to a Word document (.docx).
    ///
    /// The text flows: one Word paragraph per block of text, in reading
    /// order, columns one after another, a page break between PDF pages.
    /// Headings become Heading 1 to 6, list items keep their bullet or
    /// number with a hanging indent, captions use the Caption style, and
    /// paragraphs keep their alignment and first-line indent. Text repeated
    /// at the top or bottom of the pages becomes the Word page header or
    /// footer, written once; a page number becomes a live page-number
    /// field. Tables found as `extract-tables` finds them become Word
    /// tables.
    ///
    /// On an untagged file every block kind is inferred. On a tagged file
    /// whose structure tree covers at least half the selected pages' text
    /// (`--structure auto`, the default) headings, paragraphs, list items, captions and
    /// tables come from its tags instead, in the tags' order; text the tree
    /// does not own keeps its inferred block. `--structure tree` uses any
    /// tree, `--structure layout` ignores it.
    ///
    /// The result line counts what was written, the running text moved to
    /// the header and footer, any header or footer variant left out
    /// (alternating odd and even headers keep the first), and text the
    /// layout could not place (text not running left to right as
    /// displayed). It ends with the source used (`structure=tree|layout`),
    /// why the tree was not used (`structure_fallback`), the fraction of
    /// text it covers, and what it could not carry: elements of a
    /// non-standard type made paragraphs, untyped content made paragraphs,
    /// tables nested in a cell, content in a table outside any cell, and
    /// references to content that does not exist.
    ExportDocx {
        /// Input PDF.
        input: PathBuf,
        /// Output document.
        #[arg(short, long)]
        output: PathBuf,
        /// Run the pages together, with no page break between them.
        #[arg(long)]
        no_page_breaks: bool,
        /// Leave tables as paragraphs of text.
        #[arg(long)]
        no_tables: bool,
        /// Which text to take: `all`, `only` the OCR layer pdfcer wrote, or
        /// `without` it. Invisible text another tool wrote is not part of a
        /// pdfcer OCR layer, so `without` keeps it.
        #[arg(long, value_enum, default_value = "all")]
        ocr_layer: OcrLayerArg,
        /// Where tables and blocks come from: the file's own tags
        /// (structure tree) or pdfcer's inference. See the command help.
        #[arg(long, value_enum, default_value = "auto")]
        structure: StructureArg,
        /// 1-based pages to read: `all`, `3`, `1-4`, `5,1-2`. Order is
        /// honoured; only these pages are read, and the counts cover only
        /// them. Running headers and footers are found among these pages
        /// alone, so a single page has none.
        #[arg(long, default_value = "all")]
        pages: String,
    },

    /// **Download an OCR model set**, verified against a pinned SHA-256
    /// before anything is written.
    ///
    /// # When you need this
    ///
    /// The `ocrs` weights normally ship **inside the portable folder** at
    /// `models/ocrs`, so OCR works with no network at all. This fetches them
    /// for a build that does not carry them, or fetches another set:
    ///
    /// - `ocrs` — the ocrs engine's weights (CC-BY-SA-4.0).
    /// - `ppocrv5-latin` — PaddleOCR PP-OCRv5, Latin script (English,
    ///   French) (Apache-2.0).
    /// - `ppocrv4-ch-en` — PaddleOCR PP-OCRv4, Chinese and English
    ///   (Apache-2.0); the set the portable folder bundles.
    /// - `ocrcer` — the OCRcer recogniser (MIT).
    ///
    /// Once every file verifies, a `pdfcer-ocr-model.txt` manifest naming
    /// each file's SHA-256 is written beside them, so `ocr-models --verify`
    /// re-checks the folder later and `ocr --ocr-model NAME` selects it. The
    /// licence and creator are printed to stderr.
    ///
    /// # What it will not do
    ///
    /// It refuses to write a file whose SHA-256 does not match the pinned
    /// one, and refuses **without leaving a partial file behind**. That is a
    /// supply-chain control, not a corruption check: a truncated download and
    /// a substituted file are indistinguishable to a caller, so both are
    /// refused identically. There is no mirror fallback and no retry against
    /// a different URL — a pinned artefact has one source, and silently
    /// reaching for a second is how you end up running the copy nobody
    /// measured.
    ///
    /// Nothing here runs on a timer, at startup, or in the background.
    FetchOcrModels {
        /// Which set to download.
        #[arg(
            long,
            default_value = "ocrs",
            value_parser = clap::builder::PossibleValuesParser::new(
                pdfcer_core::ocr::models::FETCHABLE_MODELS.iter().map(|m| m.name)
            )
        )]
        model: String,
        /// Where to write them. Defaults to `models/NAME` beside this
        /// executable, where `ocr` and `ocr-models` look first.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// **List the OCR models this pdfcer can find**, one line each.
    ///
    /// Searches `models/` beside this executable, then each `ocr_folder`
    /// line of the settings file, then each `--ocr-folder`. An add-on is a
    /// folder holding its model files and a `pdfcer-ocr-model.txt` manifest;
    /// a plain folder named `ocrs`, `ocrcer` or `paddle` counts too. Install
    /// an add-on by dropping its folder in; uninstall it by deleting the
    /// folder.
    ///
    /// An add-on is `kind=data` (model files an engine inside pdfcer reads)
    /// or `kind=program` (it carries an engine program, such as Tesseract,
    /// that pdfcer runs). A program add-on runs only when its manifest gives
    /// the program's SHA-256; every hashed file is re-checked before each
    /// run, and only the named program file is started.
    ///
    /// stdout, one line per model:
    /// `ocr-model NAME engine=E in-build=yes|no|unknown-engine
    /// kind=data|program [program="FILE"] runnable=yes|no label="…"
    /// languages=a,b licence=L version=V folder="…"`. `in-build=no` means
    /// this build was compiled without that engine; `runnable=no` gives its
    /// reason on stderr. Skipped folders, bad manifests and a name found
    /// twice are reported on stderr.
    ///
    /// Reads folder listings and manifests only; runs nothing. No network.
    OcrModels {
        /// Another folder to search. Repeatable; searched last.
        #[arg(long)]
        ocr_folder: Vec<PathBuf>,
        /// Report program add-ons as not runnable, as the settings key
        /// `ocr_program_addons = refuse` does.
        #[arg(long)]
        refuse_ocr_programs: bool,
        /// Also hash every file a manifest lists and compare it with the
        /// manifest's SHA-256; adds `verified=N` (files checked) or
        /// `verified=FAILED`, and exits 1 on any mismatch.
        #[arg(long)]
        verify: bool,
    },
    /// **Show where a page breaks an ink coverage limit**: total area
    /// coverage above a percentage, or rich black.
    ///
    /// Renders the page in ink, as `render-page --separation-preview` does,
    /// and flags each pixel whose inks as they land on the sheet (after
    /// overprint, transparency and spot inks) break the rule:
    ///
    /// - `--tac P`: the sum of every plate (C, M, Y, K and each spot ink)
    ///   is above P percent; exactly P is not flagged.
    /// - `--rich-black P`: black is at least P percent and cyan, magenta or
    ///   yellow is present (0.1% or more). Spot inks never make black rich.
    ///
    /// Give either rule or both; both are checked in one render. Tints are
    /// compared in tenths of a percent, rounded. A plate left off with
    /// `--hide-ink` counts as no ink. Prints one line per rule,
    /// `coverage-warning page=N rule=… flagged=PIXELS of=PIXELS percent=…`,
    /// `--tac` first. With one rule, `-o` also writes its mask as a PNG,
    /// white where flagged and black elsewhere, the same size as
    /// `render-page` at the same scale; with both, `-o` is refused (exit 9).
    /// Edges are not antialiased.
    CoverageWarning {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Device pixels per PDF unit (1.0 = 72 DPI).
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        /// Flag total area coverage above this percentage.
        #[arg(long, value_name = "PERCENT", required_unless_present = "rich_black")]
        tac: Option<u16>,
        /// Flag rich black: black at or above this percentage with any
        /// cyan, magenta or yellow.
        #[arg(long, value_name = "PERCENT")]
        rich_black: Option<u16>,
        /// Only this part of the page, as `x0,y0,x1,y1` in PDF units (the
        /// same as `render-page --region`).
        #[arg(long, value_name = "X0,Y0,X1,Y1")]
        region: Option<String>,
        /// Leave this ink's plate off (repeatable); its ink counts as none.
        #[arg(long, value_name = "NAME")]
        hide_ink: Vec<String>,
        /// Also write the mask as a PNG here.
        #[arg(long, short)]
        output: Option<PathBuf>,
    },
    /// **Measure total area coverage**: the most ink any point of each page
    /// carries, and where it goes over a limit.
    ///
    /// Each page is composited in ink at `--ppi` (as `coverage-warning`
    /// does, every plate shown, edges not antialiased) and each pixel's
    /// coverage is the sum of C, M, Y, K and every spot ink as they land on
    /// the sheet, after overprint and transparency. A pixel is over when its
    /// sum is strictly above `--limit`. Per page it prints
    /// `tac page=N max=PERCENT over=PIXELS of=PIXELS area=SQ_IN ppi=P limit=L`
    /// and then one `tac-region page=N rect=X0,Y0,X1,Y1 max=PERCENT
    /// pixels=N merged=M` per connected over-limit area, largest first, in
    /// PDF units of the unrotated page; past `--max-regions` the rest are
    /// bounded together in one region whose `merged` says how many it holds.
    ///
    /// What was only estimated prints as `tac-caveat page=N "…"` (RGB or Lab
    /// paint and images reach ink through the renderer's estimate, not an
    /// ICC conversion; run `convert-colours` to the output profile first for
    /// the press figure) and what could not be counted as `tac-not-measured
    /// page=N "…"`. Exits 18 when any page is over the limit or had content
    /// not measured, 0 otherwise. A profile rule `"check":
    /// "total-area-coverage"` runs the same measurement inside `preflight`.
    Tac {
        /// Input PDF.
        input: PathBuf,
        /// Pages: `all`, or a list like `1,3-5`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// The limit, in percent (300 is three solid plates).
        #[arg(long, value_name = "PERCENT")]
        limit: f64,
        /// Resolution measured at, 9 to 600 pixels per inch.
        #[arg(long, default_value_t = 150.0)]
        ppi: f64,
        /// Report at most this many regions per page.
        #[arg(long, default_value_t = 8)]
        max_regions: usize,
    },
    /// **List the rendering presets** pdfcer holds for the PDF subset
    /// standards (PDF/X, PDF/A, PDF/UA), and what each one would set.
    ///
    /// Prints, per standard, every setting it states, the value, and **where
    /// that value comes from** — `sourced`, `implied`, `best-effort` or
    /// `not applicable`. That last column is the point: a preset labelled
    /// with an ISO number is a claim about a standard, and a claim without a
    /// provenance is an opinion wearing a committee's name.
    ListStandards {
        /// Show only this standard.
        #[arg(long)]
        standard: Option<String>,
    },
    /// **Recognise the text in a scanned page** and add it as an
    /// invisible, selectable layer (ISO 32000-1 §9.3.6, Table 106 mode 3).
    ///
    /// # What this does to the page, which is nothing
    ///
    /// The recognised words are drawn in text rendering mode **3** —
    /// *"neither fill nor stroke text (invisible)"* — on top of the scan,
    /// which is left **byte-identical**. The saved file therefore looks
    /// EXACTLY like the input at every zoom and on every printer, and
    /// `find-text`, `extract-text` and any viewer's copy/search now work on
    /// it. This is the "sandwich" OCRmyPDF popularised and the one Acrobat
    /// produces.
    ///
    /// **So there is nothing to LOOK at afterwards, and that is success,
    /// not failure.** An OCR layer you can see is a defect. To check it
    /// worked, search the output rather than looking at it:
    /// `pdfcer find-text out.pdf --needle <a word on the page>`.
    ///
    /// # It is a guess, and it says so
    ///
    /// Every word is an inference (project rule 4). The word count, the
    /// engine's confidence support, where the models came from and every
    /// word that had to be substituted or dropped are all reported on
    /// stderr. The `ocrs` engine reports **no per-word confidence at all**,
    /// and that is stated rather than presented as a clean bill of health.
    Ocr {
        /// The PDF to read. Modified only by `--in-place` or an `--output` naming it.
        input: PathBuf,
        /// 1-based page number to recognise.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Where to write the result. The input is left untouched unless this names it.
        ///
        /// Mutually exclusive with `--in-place`, and exactly one of the two
        /// is required.
        #[arg(long, short = 'o')]
        output: Option<PathBuf>,
        /// **Write the recognised layer back over the input file.**
        ///
        /// # Why this exists
        ///
        /// The operator's question, relayed from the GUI project: *"Why do I
        /// have to save a copy instead of just go back into my pdf and save
        /// over it?"* Six OCR tools were surveyed and **zero of six** force a
        /// Save-As on the open-document path. Requiring `--output` made
        /// recognition the one pdfcer operation that could not touch the file
        /// you pointed it at.
        ///
        /// # What is different about it, beyond the destination
        ///
        /// This routes through `EditSession::add_ocr_layer` — the layer is an
        /// **undoable edit** planned against the session, not a one-shot
        /// rewrite of an immutable document. On this one-shot CLI invocation
        /// there is nothing to undo it with, so the visible difference is
        /// only the destination; the reason to prefer it is that the *same*
        /// verb is what a GUI holding an open document uses, so the two
        /// shells cannot drift into producing different files from the same
        /// input.
        ///
        /// The write is **incremental** (`ARCHITECTURE.md` §5): every byte
        /// of the original stays where it was and a new revision is appended,
        /// so the scan itself is not re-encoded and the original content is
        /// still in the file. That is round-trip fidelity, and it is **not**
        /// redaction — if you needed the original page gone, this is not the
        /// verb.
        #[arg(long, conflicts_with = "output")]
        in_place: bool,
        /// Rasterisation resolution, dots per inch.
        ///
        /// DPI rather than `render-page`'s `--scale`, deliberately: OCR is
        /// the one place in this CLI where the operator's own unit is the
        /// right one, because scanner output is described in DPI and
        /// recognisers are tuned against it.
        ///
        /// More is not better with `ocrs`: it resizes each page to a fixed
        /// model input, so past about 200 dpi text gets smaller relative to
        /// the model, not larger. On a CAD sheet, recognition was flat from
        /// 72 to 200 dpi (54–57 %) and fell to 35 % at 300.
        ///
        /// Raise it for genuinely small text; lower it for speed. Both are
        /// cheap to try — the flag exists because no single value is right.
        #[arg(long, default_value_t = 150.0)]
        dpi: f32,
        /// Which recogniser reads the page: `paddle` (the default), `ocrs`,
        /// `ocrcer`, `paddle-vl` or `tesseract`.
        ///
        /// Only `paddle`'s models ship in the portable folder. `ocrs`,
        /// `ocrcer` and `tesseract` each come as an add-on zip published
        /// beside it (`...-ocr-addon-<name>.zip`): unzip it into `models/`
        /// to install, delete the folder to uninstall.
        ///
        /// `ocrcer` is the OCRcer engine (MIT, pure Rust), in every standard
        /// build; one compiled with `--no-default-features` and without the
        /// `ocrcer` feature refuses it by name. It reports a per-word confidence;
        /// `ocrs` reports none. Its model is one file, `ocrcer.ocrw`, which
        /// its add-on zip installs as `models/ocrcer`; elsewhere, copy it
        /// from the OCRcer project (`model/out/ocrcer.ocrw`) into
        /// `models/ocrcer` beside this executable, or name its folder with
        /// `--model-dir`.
        ///
        /// `paddle` runs PaddleOCR (PP-OCR) models exported to ONNX, in every
        /// standard build. It reports a per-word confidence. The portable
        /// package ships PP-OCRv4 (Chinese and English, Apache-2.0) in
        /// `models/paddle`. For another language, replace `rec.onnx` with
        /// that language's PP-OCR recognition model and add its `dict.txt`
        /// if the model does not embed one. PaddlePaddle's own exports load
        /// as downloaded, including the older-format (opset 7) PP-OCRv5
        /// recognisers. Which dictionary was used is printed. Boxes are upright rectangles, so a steeply skewed scan
        /// reads better deskewed first.
        ///
        /// `paddle-vl` runs PaddleOCR-VL, a vision-language model
        /// (Apache-2.0), in every standard build. Nothing ships: build its
        /// add-on folder with `tools/build-paddle-vl-addon.py` from a local
        /// copy of the onnx-community/PaddleOCR-VL-1.5-ONNX export (about
        /// 1.2 GB). It reads the page's ink as one region and writes one box
        /// per line, placed from the ink rather than reported by the model.
        /// The report says how the lines were placed and warns when the
        /// token ceiling cut the text short. Expect seconds per page.
        ///
        /// `tesseract` runs the Tesseract program (Apache-2.0) from a
        /// program add-on: its add-on zip installs as
        /// `models/tesseract`, holding `tesseract.exe`, a `tessdata` folder
        /// of language files and a manifest with their SHA-256. Every hashed
        /// file is re-checked before each page and a changed one is refused
        /// by name; which program ran is printed. It reads 100+ languages
        /// (see `--ocr-lang`) and reports a per-word confidence. A stock
        /// Tesseract install has no manifest: `--model-dir` can still name
        /// its folder, and the program there runs as named, unhashed.
        ///
        /// The first model found for the engine is used (see `--ocr-folder`
        /// for the search order); `--ocr-model` picks a specific one.
        #[arg(long, value_enum)]
        ocr_engine: Option<OcrEngineArg>,
        /// Use the installed OCR model with this name.
        ///
        /// Names come from each add-on folder's `pdfcer-ocr-model.txt`, or
        /// are the engine's name for a plain `ocrs`/`ocrcer`/`paddle`
        /// folder; `pdfcer ocr-models` lists them. The model's
        /// manifest says which engine runs it, so `--ocr-engine` may be
        /// omitted; given, it must agree.
        #[arg(long, conflicts_with = "model_dir")]
        ocr_model: Option<String>,
        /// Another folder to search for OCR model add-ons. Repeatable.
        ///
        /// Searched in this order, first match winning: `models/` beside
        /// this executable, each `ocr_folder` line of the settings file, then
        /// each `--ocr-folder` in the order given. Each add-on is a
        /// sub-folder holding its model files and a `pdfcer-ocr-model.txt`
        /// manifest; deleting the sub-folder uninstalls it. A name found
        /// twice keeps the first and says so.
        #[arg(long)]
        ocr_folder: Vec<PathBuf>,
        /// Directory holding the selected engine's model files.
        ///
        /// When omitted, the add-on folders are searched (see
        /// `--ocr-folder`); a plain folder named after the engine works, as
        /// `models/<engine>` beside this executable always has —
        /// `models/ocrs` (two `.rten` files, shipped in the portable
        /// package), `models/ocrcer` (`ocrcer.ocrw`, shipped),
        /// `models/paddle` (`det.onnx`, `rec.onnx`, shipped) or
        /// `models/tesseract` (`tesseract.exe`, `tessdata` and a manifest),
        /// or a stock Tesseract install's folder, which runs unhashed. A
        /// path given here that lacks the engine's files is REPORTED,
        /// never quietly replaced by the bundled copy — running a different
        /// model from the one you named is the sneaky half of rule 4.
        #[arg(long)]
        model_dir: Option<PathBuf>,
        /// Languages for `--ocr-engine tesseract`, joined by `+`: `eng`,
        /// `deu`, `eng+fra`, `jpn`.
        ///
        /// Each needs `<code>.traineddata` in the engine's `tessdata` folder;
        /// a missing one is refused by name. Ignored by the other engines,
        /// which have no language choice.
        #[arg(long, default_value = "eng")]
        ocr_lang: String,
        /// Read words from their letters alone, without the engine's
        /// built-in word lists.
        ///
        /// Better for part numbers, grid labels and codes a dictionary would
        /// "correct". Tesseract is run with load_system_dawg=0 and
        /// load_freq_dawg=0. The engines inside pdfcer use no word list
        /// anyway; PaddleOCR-VL refuses, as its language model cannot be
        /// turned off.
        #[arg(long)]
        no_dictionaries: bool,
        /// A UTF-8 word file, one word per line, added to the word lists
        /// (repeatable).
        ///
        /// For a project's vocabulary. Only Tesseract takes one; the other
        /// engines refuse rather than ignore it.
        #[arg(long, value_name = "FILE")]
        user_words: Vec<PathBuf>,
        /// Never run an OCR program (Tesseract): refuse instead, as the
        /// settings key `ocr_program_addons = refuse` does. Engines inside
        /// pdfcer are unaffected.
        #[arg(long)]
        refuse_ocr_programs: bool,
        /// Print each recognised word and its page-space rectangle.
        ///
        /// The way to check POSITION rather than content: a layer can be
        /// perfectly recognised and land in the wrong place, and no word
        /// count can tell you so.
        #[arg(long)]
        words: bool,
        /// Write the exact greyscale image handed to the recogniser, as a PNG.
        ///
        /// # Why this is a shipped flag and not a debug print
        ///
        /// When OCR returns nonsense there are two suspects and they need
        /// completely different fixes: the recogniser cannot read the page,
        /// or the page it was given is not the page you think. Nothing in
        /// the output distinguishes them - garbage words look identical
        /// either way - and every other diagnostic here describes what came
        /// OUT.
        ///
        /// This is the only way to see what went IN. It is the buffer
        /// itself, after rasterisation and after the RGBA-to-luma
        /// conversion, not a re-render that might differ.
        #[arg(long)]
        dump_image: Option<PathBuf>,
        /// What to do when the page already carries an OCR layer pdfcer wrote.
        ///
        /// Layers are recognised by the marked-content tag pdfcer wraps them
        /// in. Invisible text written by other software carries no such tag
        /// and is never touched by any of these.
        #[arg(long, value_enum, default_value_t = ExistingOcrArg::Replace)]
        existing: ExistingOcrArg,
        /// Read the page region by region, as PaddleOCR-VL's own pipeline
        /// does (`--ocr-engine paddle-vl` only).
        ///
        /// The PP-DocLayoutV3 layout model (`layout.onnx` in the add-on
        /// folder) finds the page's regions in reading order: text, titles,
        /// captions, tables, formulas, charts, seals, headers, footers and
        /// pictures. Each is read with its own task: a table as a cell grid,
        /// a formula as LaTeX (written without its `\[ \]` delimiters), a
        /// picture not at all. One `region` line per region is printed on
        /// stdout: `index class group score rect read`, the rect in page
        /// space and `read` one of `yes`, `no` (a picture), `table-ruled`
        /// (cells placed on the table's drawn ruling lines), `table-gutters`
        /// (placed on the blank gaps between its columns or rows) or
        /// `table-grid`.
        ///
        /// Inferred, and said so on stderr: the model reports a table's
        /// structure but not its cell boxes. Cells are placed on the table's
        /// drawn ruling lines when there is exactly one line per cell edge,
        /// else on the blank gutters between its cells when exactly that
        /// many stand out; otherwise (`table-grid`) on an even grid over
        /// the table, where text may be off its printed cell. With no region found, the whole
        /// page is read as one.
        #[arg(long)]
        layout: bool,
        /// With `--layout`, put each region group's text on its own layer:
        /// "OCR text: table", "OCR text: title" and so on, one per group on
        /// the page, so a viewer can show or hide tables, headers or body
        /// text separately.
        ///
        /// A layer of that name already in the file is reused, so pages
        /// read one by one share one layer per group. Routes through the
        /// same edit as `--in-place`, so either destination works.
        #[arg(long, requires = "layout")]
        region_layers: bool,
        /// Enlarge the page image by this factor (1 to 4) before the engine
        /// reads it; the words are mapped back, so the text layer lands in
        /// the same place either way.
        ///
        /// For scans whose text is too small for the engine: faxes and
        /// 50-75 dpi scans with sharp edges. Render at the scan's own
        /// resolution (`--dpi`) and enlarge with this. On a 50 dpi scan,
        /// `--dpi 50 --upscale 3` read 96 % of words with `tesseract` where
        /// `--dpi 50` read 26 %. Raising `--dpi` also enlarges the scan, with
        /// the cheaper filter `--magnify` picks.
        ///
        /// It invents no detail: on a scan that is already blurred it
        /// spreads the blur and can cost words (`ocrs` and `tesseract` both
        /// lost some on a blurred 75 dpi page). Off unless given. `paddle`
        /// shrinks pages above 2000 pixels on the long side for detection,
        /// so a large factor buys it little; `paddle-vl` refuses it.
        #[arg(long, value_name = "FACTOR")]
        upscale: Option<f32>,
        /// How `--upscale` interpolates: `bicubic` (the default) or
        /// `lanczos`, sharper with more ringing. Bicubic was as good or
        /// better in most measured cases.
        #[arg(long, value_name = "FILTER", requires = "upscale")]
        upscale_filter: Option<pdfcer_core::ocr::upscale::UpscaleFilter>,
        /// How the page render enlarges a scan when `--dpi` is above the
        /// scan's own resolution: `smooth` (the default, bilinear) or
        /// `point-sample`, which repeats pixels into square blocks as a
        /// viewer does. An image that asks for smoothing (`/Interpolate`)
        /// is smoothed either way.
        ///
        /// On a sharp 50 dpi page read with `ocrs` at `--dpi 150`,
        /// `point-sample` read 42.6 % of words.
        #[arg(long, value_name = "FILTER", default_value = "smooth")]
        magnify: pdfcer_core::settings::MagnifyFilter,
        /// What to write: `searchable` (the default) adds invisible text over
        /// the unchanged scan; `editable` replaces each recognised word in the
        /// scan with visible, editable text.
        ///
        /// `editable` erases the word's ink from the image, fills it with the
        /// paper colour around it, and writes the word in its measured ink
        /// colour in Helvetica, at its place and size. The image is
        /// re-encoded (see `--image-codec`); an image another page also draws
        /// is copied first, so that page keeps the original. Words it cannot
        /// convert safely — below `--min-confidence`, over two images, on a
        /// busy background, or a character Helvetica lacks — stay in the
        /// image with invisible text over them, and are counted on stderr as
        /// suspects with their reasons. A page converted this way cannot be
        /// recognised again or have its layer removed: the scanned words are
        /// gone.
        #[arg(long, value_enum, default_value_t = OcrOutputArg::Searchable)]
        output_type: OcrOutputArg,
        /// With `--output-type editable`: the lowest engine confidence, in
        /// percent, at which a word becomes visible text (default 50). An
        /// engine reporting no confidence converts every word; the count is
        /// printed.
        #[arg(long, value_name = "PERCENT", value_parser = clap::value_parser!(u8).range(0..=100))]
        min_confidence: Option<u8>,
        /// With `--output-type editable`: how the erased image is encoded.
        /// `match` (the default) keeps a JPEG scan JPEG and writes anything
        /// else as Flate; `flate` is always lossless.
        #[arg(long, value_enum, value_name = "CODEC")]
        image_codec: Option<EditableCodecArg>,
    },
    /// **List the stamps in an Acrobat-compatible stamp collection**
    /// (`Pass 288.0`).
    ///
    /// A stamp collection is an ordinary PDF: one file per category, one page
    /// per stamp, names in the catalog's `/Names` -> `/Pages` tree as
    /// `internal=display`. Reads Acrobat's own shipped collections and
    /// pdfcer's alike.
    StampList {
        /// The stamp collection PDF.
        input: PathBuf,
    },
    /// **Name a PDF's pages as stamps, making it a collection Acrobat can
    /// read** (`Pass 288.0`).
    ///
    /// Page 1 becomes the first `--stamp`, page 2 the second, and so on. A
    /// `--stamp` past the last page is skipped and reported rather than
    /// written, because a name pointing at no page is a stamp that appears in
    /// a picker and then draws nothing.
    StampPack {
        /// The PDF whose pages are the stamp artwork.
        input: PathBuf,
        /// The category name, written to `/Info` `/Title` — the heading a
        /// picker groups these stamps under.
        #[arg(long)]
        category: String,
        /// One per page, in page order, as `Internal=Display` or just
        /// `Display`. Repeat the flag.
        #[arg(long = "stamp", required_unless_present = "stamps_from")]
        stamps: Vec<String>,
        /// Read the names from a text file instead — one per line, in page
        /// order, same `Internal=Display` or `Display` form. Blank lines and
        /// lines beginning `#` are skipped.
        ///
        /// For a downloaded artwork sheet this is the only practical route:
        /// they run to a hundred pages or more, and repeating `--stamp` that
        /// many times is not a command anybody types twice.
        #[arg(long, conflicts_with = "stamps")]
        stamps_from: Option<PathBuf>,
        /// Where to write the collection.
        #[arg(long, short)]
        output: PathBuf,
    },
    /// **Rasterise one page to a PNG** (ISO 32000-1 §8, §9).
    ///
    /// Interprets the page's content stream and writes the result at the
    /// requested scale. `--page` is 1-based, matching how every reader and
    /// every human numbers pages.
    ///
    /// # Fidelity is reported, never assumed
    ///
    /// One machine-readable line on stdout always; a human-readable
    /// expansion on stderr ONLY when the render was less than fully
    /// faithful — substituted fonts, unsupported constructs, clamped
    /// geometry. A clean render writes nothing to stderr, so a non-empty
    /// stderr is a real signal and `2>/dev/null` is never needed.
    ///
    /// # No system fonts are discovered unless a settings file asks
    ///
    /// The default render is deterministic: a batch job whose output
    /// depends on which fonts the runner happens to have installed is not one
    /// anyone can trust. `--font-dir` is the explicit, disclosed opt-in, and
    /// glyphs drawn from a supplied face are counted separately from
    /// substituted ones. A settings file (see `--settings`) can add font
    /// folders or the OS font folders; it is named on stderr whenever it is
    /// read, and `--no-settings` ignores it.
    RenderPage {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number to render.
        ///
        // A flag rather than a positional: rendering page 1 is the common
        // case, so it gets a default, and a defaulted positional in front of
        // `-o` reads badly at a shell prompt.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Device pixels per PDF user-space unit. 1.0 ≈ 72 DPI; for a
        /// target resolution use `scale = dpi / 72` (150 DPI ≈ 2.0833).
        ///
        /// Scale, not DPI, is the knob `pdfcer-render` actually takes
        /// (`render_page(doc, page, scale)`), and passing the engine's
        /// own unit keeps the CLI from inventing a second one that has
        /// to be kept in sync.
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        /// Render with the **preset for a PDF subset standard** —
        /// `pdf-x4`, `pdf-a2`, `pdf-ua`… (`list-standards` shows them all).
        ///
        /// # What this does, and the much larger thing it does not
        ///
        /// It applies a named bundle of render settings on top of your saved
        /// ones, for this invocation only. Nothing is written to your
        /// settings file.
        ///
        /// **It does not make the output conformant and does not check
        /// whether the input is.** A control carrying an ISO number invites
        /// exactly that reading, so the preset says otherwise on stderr every
        /// time it is used, along with which of its values are sourced to the
        /// standard and which are pdfcer's own judgement where the standard is
        /// silent — which, for most of these axes, is most of them.
        #[arg(long)]
        standard: Option<String>,
        /// Override `overprint_zero_tint_scope` for this render only:
        /// `device_cmyk_only` (the default), `grey_as_k_only` (the default
        /// up to v0.24.0) or `all_process_spaces`.
        ///
        /// # What this exposes, and it is a DIVERGENCE, not an ambiguity
        ///
        /// ISO 32000-1 §8.6.7 scopes `OPM 1`'s zero-tint rule to a
        /// `DeviceCMYK` source. A `DeviceGray` fill under `/OP true` either
        /// replaces a PROCESS backdrop (the literal reading, the default) or
        /// preserves its C, M and Y (`grey_as_k_only`: convert grey to K-only
        /// CMYK first, then apply the rule). A SPOT backdrop survives under
        /// every value: Table 149 puts any process space × spot colorant ×
        /// `OP true` at `c_b`, and pdfcer keeps spot inks on their own plane.
        ///
        /// The literal reading is the default because it measures better:
        /// 0 FAIL / 43 pass over the whole print-conformance sweep, against
        /// 2 FAIL under `grey_as_k_only`, the two being grey-over-process
        /// cells whose reference render the literal reading matches exactly.
        /// Choose `grey_as_k_only` to reproduce a pre-v0.25.0 render.
        ///
        /// CALLING THIS AN AMBIGUITY WOULD BE WRONG under **ISO 32000-1**:
        /// §8.6.7's next sentence excludes *"conversions from some other
        /// colour space"* by name, and Tables 148/149 tabulate *"any process
        /// colour space"* and give it `OPM 0` behaviour. ISO 32000-**2**
        /// deletes both of those supports, so the question really is open
        /// there — the edition matters. The default is ISO 32000-1 to the
        /// letter.
        ///
        /// Like `--standard`, this is applied OVER the saved settings and is
        /// **never written back**: one diagnostic render must not silently
        /// change how every later render behaves.
        #[arg(long)]
        overprint_zero_tint_scope: Option<String>,
        /// Override `spot_colorant_device_model` for this render only
        /// (`OP-A7`): `simulate_separations` (default) or
        /// `alternate_space_substitution`.
        ///
        /// **Which output device the page is rendered FOR**, and the
        /// standard genuinely offers both.
        ///
        /// ISO 32000-1 §8.6.6.4 *requires* a reader to substitute a
        /// `Separation`'s alternate colour space when the device has no
        /// colorant of that name — which a screen never does. ISO 32000-2
        /// §10.8.3 *permits* simulating a device that does have it. The two
        /// render a spot backdrop under overprint differently: the composite
        /// model knocks it out, the simulated one preserves it. Both are
        /// conformant.
        ///
        /// Use `alternate_space_substitution` to reproduce what a composite
        /// viewer shows, including Adobe Acrobat's default view — which is
        /// the setting to reach for when comparing pdfcer against another
        /// engine's screenshot.
        ///
        /// Applied OVER the saved settings and **never written back**, like
        /// `--overprint-zero-tint-scope` above.
        #[arg(long)]
        spot_colorant_device_model: Option<String>,
        /// Render only a **region** of the page, as
        /// `llx,lly,urx,ury` in PDF user-space points.
        ///
        /// # Why this exists, and why it is the flag that makes deep zoom
        /// possible
        ///
        /// Without it, magnifying a page means rasterising the WHOLE page
        /// at that scale, and the raster grows with the SQUARE of the
        /// zoom: a US-Letter page at 1600 % is 9,792 x 12,672 px, which is
        /// 124 M pixels and roughly half a gigabyte of RGBA before any
        /// compositing buffer is allocated on top of it. That is what
        /// makes a whole-page renderer feel like it has a zoom ceiling,
        /// and the ceiling is spatial rather than numerical.
        ///
        /// With it, the cost is the size of what you are LOOKING at, not
        /// the size of the page it sits on. Measured on a suite page at a
        /// 401x301 pt region: **95 ms at 1x and 87 ms at 32x** -- flat,
        /// because the pixel count never changes.
        ///
        /// # Where the real ceiling is, and WHICH ceiling
        ///
        /// There are **two**, and they differ by four orders of magnitude.
        ///
        /// **The VIEWPORT's ceiling — one trillion percent.** A region's
        /// device geometry is derived in `f64` with the region's origin
        /// subtracted BEFORE narrowing (`Pass 74.2`), so a requested
        /// 800x600 viewport comes back at 800x600 out to a scale of
        /// `1e10`. That is a claim about the RECTANGLE: its size, its
        /// shape, and the arithmetic that computes it.
        ///
        /// **The CONTENT's ceiling — about a hundred times lower**, and
        /// it is the one a viewer meets first when a page carries small
        /// geometry. Two `f32` limits sit under the drawing itself, both
        /// measured on `tools/gen-scale-demo`:
        ///
        /// - **Path coordinates.** A point near `x = 540` has an `f32`
        ///   spacing of `6.1e-5 pt`, i.e. **21.5 um**. Anything smaller
        ///   than that written as an absolute page coordinate is
        ///   quantised away, whatever the scale.
        /// - **The placement matrix.** A `cm` carrying a page coordinate
        ///   leaves the CTM's translation as the difference of two large
        ///   nearly-equal `f32` values, so content DRIFTS by roughly
        ///   `page_x * scale / 16,700,000` pixels — about 5 px at a scale
        ///   of `1.6e5`, ~400 px at `8e6`, and past the viewport entirely
        ///   above `5e6`. Equivalently, the content's device position is
        ///   quantised: at `8.1e6` it moves in ~500 px steps, so nudging
        ///   `--region` by less than that does nothing at all.
        ///
        /// ⇒ `--region` will hand you a correctly-sized viewport far past
        /// the point where what is inside it stops being correctly placed.
        /// The second half is addressed by the `f64` trick above, carried
        /// through content-stream `cm` concatenation.
        ///
        /// The older `examples/zoom_ceiling.rs` measurement — `f32`
        /// transform error against a bar 2,999.7373 pt from the origin,
        /// under one device pixel out past **20,000x** — is a THIRD
        /// quantity again, the rasteriser's own error at a fixed
        /// coordinate, and is kept for what it is rather than as "the"
        /// ceiling.
        ///
        /// # Coordinates
        ///
        /// PDF user space, so the same numbers a `/MediaBox` or a
        /// `/BBox` uses: origin bottom-left, y increasing upward. The
        /// region is intersected with the page box; a region entirely
        /// outside it is an error rather than a blank image, because a
        /// blank image is indistinguishable from a page that is genuinely
        /// blank there. Negative coordinates are accepted.
        // `allow_hyphen_values`: a /MediaBox may have a negative origin, and
        // without it `--region -760,-437,840,562` parses as an unknown flag.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        region: Option<String>,
        /// Output PNG path.
        #[arg(short, long)]
        output: PathBuf,
        /// Do not paint annotation appearances (markup, stamps, form-field
        /// widgets — ISO 32000-1 §12.5). Annotations are painted by
        /// default, matching what a reader shows; this flag reproduces the
        /// pre-6.0 content-only raster (for A/B comparison, or a document
        /// whose annotations you want excluded). The annotation *counters*
        /// on the result line are reported either way, so a suppressed
        /// render still discloses how many annotations the page carries.
        #[arg(long)]
        no_annotations: bool,
        /// Skip geometry smaller than half a device pixel, trading a
        /// little fidelity for speed at low zoom.
        ///
        /// OFF by default, because it is LOSSY: a form that small is not
        /// invisible, it contributes anti-aliased coverage, and a page
        /// carrying hundreds of them looks measurably lighter without
        /// them. pdfcer does not trade fidelity for speed on its own
        /// account -- the exact `/BBox` cull is always on
        /// and needs no flag; this is the inexact one, so it is yours to
        /// ask for.
        ///
        /// Worth it when a page holds a great deal of detail far below
        /// the resolution you are viewing it at -- a CAD sheet or a map at
        /// page-fit zoom. Measured on the gen-scale-demo banana, whole
        /// page: 1 468 ms -> 108 ms, with ZERO pixels different, because
        /// at that zoom the dropped objects are 1/70th of a pixel each.
        ///
        /// The loss shows up in between, not at the bottom: on the same
        /// page in a 1 pt window it changes 18 of 400 pixels at 20x and 82
        /// of 3 600 at 60x, by up to a quarter of a channel. Largest
        /// exactly where the speed-up is smallest.
        ///
        /// `subpixel_culled` on the result line reports how many objects
        /// were dropped, and is printed whether or not the flag is set --
        /// so a raster always carries the count of what it left out.
        #[arg(long)]
        fast_subpixel: bool,
        /// Override the memory ceiling on the PRINT-COLOUR blending
        /// buffer for this render, e.g. `1gib`, `512mb`, `268435456`,
        /// `default`, or `0` to refuse it entirely.
        ///
        /// A page whose group declares a CMYK blending space is composited
        /// in a four-colorant buffer at 20 bytes per pixel, so the cost
        /// grows with the SQUARE of `--scale`. Above the ceiling pdfcer
        /// composites on screen instead and says so
        /// (`cmyk_buffer_refused=1`), which is why the same page can come
        /// out with slightly different colours at different scales.
        ///
        /// Without this flag the operator's `max_cmyk_buffer_bytes`
        /// setting applies, and without that, pdfcer's built-in ceiling.
        /// There is deliberately NO UPPER LIMIT -- a ceiling this machine
        /// cannot honour falls back and discloses it rather than crashing.
        #[arg(long, value_name = "SIZE")]
        max_cmyk_buffer_bytes: Option<String>,
        /// Memory one image may use while it is decoded and drawn, for this
        /// run only: `8gib`, `512mb`, `1073741824`, or `auto`.
        ///
        /// `auto` (the default, also the `max_image_memory` setting's
        /// default) is half this machine's physical memory. An image
        /// predicted to need more is left out of the raster, and a note
        /// says how many bytes it needed against how many were allowed.
        /// Raise this to draw it.
        #[arg(long, value_name = "SIZE")]
        max_image_memory: Option<String>,
        /// Strict mode: refuse any image with more than N pixels, even when
        /// memory would allow it. `off` (the default) means memory alone
        /// decides. Overrides the `max_image_pixels` setting for this run.
        #[arg(long, value_name = "N")]
        max_image_pixels: Option<String>,
        /// **Report the INK at one device pixel**, as `X,Y` — origin
        /// top-left, the same numbers an image editor shows. Prints one
        /// extra `ink-probe:` line; changes no pixel of the output.
        ///
        /// # What it answers that the PNG cannot
        ///
        /// The PNG is sRGB. It is the OUTPUT of pdfcer's colour pipeline,
        /// so every question about what happened inside that pipeline is
        /// unanswerable from it — and two very different ink states can
        /// flatten to the same sRGB triple.
        ///
        /// A page destined for ink is composited in a four-colorant
        /// buffer and converted to sRGB at the very end. This probe reads
        /// that buffer IMMEDIATELY BEFORE the conversion, which splits a
        /// colour error into the half that happened while compositing and
        /// the half that happened while converting. For a single opaque
        /// paint on an empty page a correct composite is the identity on
        /// its operand, so an operand that arrives unchanged and a colour
        /// that is still wrong convicts the conversion.
        ///
        /// # When there is no ink to report
        ///
        /// Most pages are not composited in ink — only those whose
        /// blending colour space is subtractive, and not those where the
        /// buffer exceeded `--max-cmyk-buffer-bytes`. Both cases report
        /// `source=screen-srgb` and NO colorant values, rather than
        /// manufacturing four numbers by running the sRGB result
        /// backwards. That reconstruction is a different quantity and
        /// would be indistinguishable from a measurement.
        ///
        /// # Out of range is a report, not a refusal
        ///
        /// The raster's size is not known until `--scale`, `--region` and
        /// the page's own box have been resolved, so a coordinate cannot
        /// be validated when it is parsed. One outside the raster prints
        /// `source=out-of-range` and the page still renders: a diagnostic
        /// must not destroy the output it was asked about.
        #[arg(long, value_name = "X,Y")]
        probe_ink: Option<String>,
        /// Directory of font files to supply for the document's
        /// NON-embedded fonts. Repeatable. pdfcer walks each
        /// directory, registers every readable `.ttf`/`.otf`/`.ttc`/`.cff`/
        /// `.pfb` face under its advertised name(s) AND its filename stem,
        /// and draws a non-embedded font from a supplied face whose name
        /// matches the PDF's `/BaseFont` (e.g. `Calibri.ttf` covers a
        /// document that references `Calibri` or `ABCDEF+Calibri` without
        /// embedding it). Without this flag pdfcer uses its bundled Base-14
        /// substitutes — the deterministic default.
        ///
        /// Supplied fonts improve glyph SHAPES only: positions still come
        /// from the PDF's own `/Widths`, so layout is
        /// identical with or without `--font-dir`. Renders that use a
        /// supplied face are machine-dependent by definition and are
        /// disclosed separately (`supplied=` on the result line); they are
        /// outside pdfcer's same-input-same-pixels guarantee.
        /// Unreadable, oversized, or unparseable files are skipped and
        /// noted on stderr, never fatal.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// Force an optional-content layer (OCG) VISIBLE, by its `/Name`
        /// (ISO 32000-1 §8.11). Repeatable.
        ///
        /// Overrides the document's own default configuration
        /// (`/OCProperties /D`) for this render only — nothing is
        /// written. Use `list-layers` to see the names and which state
        /// the document itself asks for.
        ///
        /// A name that matches no layer is a NOTE on stderr, not a
        /// failure: a batch that renders a hundred drawings must not
        /// abort because one of them lacks a "Grid" layer, and silently
        /// ignoring it would let a typo produce a hundred wrong rasters
        /// with no sign anything was wrong.
        ///
        /// If a name is given to BOTH flags, that is refused rather than
        /// resolved by flag order — the operator asked for two things
        /// and pdfcer cannot know which was meant.
        #[arg(long = "show-layer", value_name = "NAME")]
        show_layers: Vec<String>,
        /// Force an optional-content layer HIDDEN, by its `/Name`.
        /// Repeatable. See `--show-layer`.
        #[arg(long = "hide-layer", value_name = "NAME")]
        hide_layers: Vec<String>,
        /// Render the state a PRINTING or aggregating application would
        /// use: the `/D` default configuration alone, with `/AS` usage
        /// application dictionaries **not** applied (ISO 32000-1
        /// §8.11.4.5).
        ///
        /// Without this flag `render-page` behaves as a viewer and
        /// applies `View`-event usage at `--scale`, so a layer banded to
        /// a magnification range appears or disappears with it. With it,
        /// magnification is irrelevant and you get the state the
        /// document opens in.
        ///
        /// §8.11.4.5 NOTE 2 names this exact affordance: viewers "may
        /// also provide users with an option to view documents in this
        /// state … \[permitting\] an accurate preview of the content as it
        /// will appear when placed into an aggregating application or
        /// sent to a stand-alone printing system."
        #[arg(long)]
        print_state: bool,
        /// Leave one annotation out of the raster, by the 0-based `index=`
        /// `list-annotations` prints for this page. Repeatable.
        ///
        /// For previewing an edit to that annotation: render without it,
        /// then draw the edited version over the result. Nothing is
        /// written. An omitted annotation is counted as out of scope on
        /// the result line. An index past the end of the page's
        /// annotations is refused.
        #[arg(long = "omit-annotation", value_name = "INDEX")]
        omit_annotations: Vec<usize>,
        /// Paint invisible text (text rendering modes 3 and 7, such as an
        /// OCR text layer) filled in this `RRGGBB` colour instead of not at
        /// all, to show where it lies. The file is not changed.
        #[arg(long, value_name = "RRGGBB", value_parser = parse_hex_rgb)]
        invisible_text: Option<[u8; 3]>,
        /// With `--invisible-text`, paint only the invisible text, on a
        /// transparent background: no paths, images, visible text or
        /// annotations. For laying the text layer over another render.
        #[arg(long, requires = "invisible_text")]
        invisible_text_only: bool,
        /// Draw overprinting marks as ordinary knockouts instead of
        /// simulating overprint, as a viewer with Overprint Preview off
        /// shows them. The file is not changed.
        #[arg(long)]
        no_overprint_preview: bool,
        /// Composite the page in ink as a press prints it and list its
        /// inks (process and spot) on stderr. A page that normally
        /// composites on screen is composited in ink, and the note says so.
        #[arg(long)]
        separation_preview: bool,
        /// Leave this ink's plate off (repeatable; implies
        /// --separation-preview). Names match exactly as the file spells
        /// them; the process inks are Cyan, Magenta, Yellow and Black.
        #[arg(long, value_name = "NAME")]
        hide_ink: Vec<String>,
        /// Show the ink as this CMYK output (printer) ICC profile prints it
        /// (implies --separation-preview). Colour that is not CMYK separates
        /// into this profile's ink; spot inks are shown as without it. A
        /// profile that is not a CMYK output profile is refused. If black
        /// point compensation cannot be applied to it, stderr says so.
        #[arg(long, value_name = "ICC")]
        soft_proof: Option<PathBuf>,
        /// With --soft-proof: show the paper's white as the profile measured
        /// it (absolute colorimetric). Implies --simulate-black-ink.
        #[arg(long, requires = "soft_proof")]
        simulate_paper: bool,
        /// With --soft-proof: show the press's black as the profile measured
        /// it, without black point compensation.
        #[arg(long, requires = "soft_proof")]
        simulate_black_ink: bool,
        /// What to show for a markup annotation (Ink, Highlight, Underline,
        /// StrikeOut, Squiggly, Square, Circle, Polygon, PolyLine, Line,
        /// FreeText)
        /// that has no stored appearance: `from-geometry` draws it from its
        /// own points and colours; `blank` leaves it out. A measurement
        /// line, a missing colour or bad geometry is always left blank, and
        /// stderr says why. The file is not changed.
        #[arg(long, value_enum, default_value_t)]
        markup_without_ap: crate::viewer_preview::MarkupWithoutApArg,
        /// What a text box's colour paints when it has no stored appearance
        /// and no interior colour: fill (as Acrobat reads it) fills the box;
        /// border draws the outline, as pdfcer writes its own text boxes.
        /// The standard does not say. Without the flag, the settings file's
        /// `free_text_c` is used (fill if unset). The file is not changed.
        #[arg(long, value_enum)]
        free_text_c: Option<crate::viewer_preview::FreeTextCArg>,
        /// What to show for a form field with no stored appearance: `draw`
        /// draws it from its value and field settings; `blank` leaves it
        /// out. The file is not changed.
        #[arg(long, value_enum, default_value_t)]
        widgets_without_ap: crate::viewer_preview::WidgetsWithoutApArg,
        /// What to show for a text or choice field when the form says its
        /// stored appearances may be stale (`/NeedAppearances true`):
        /// `honour` draws the field from its value, as a viewer does;
        /// `as-stored` shows the stored drawing. Buttons and signatures keep
        /// their stored drawing either way. The file is not changed.
        #[arg(long, value_enum, default_value_t)]
        need_appearances: crate::viewer_preview::NeedAppearancesArg,
        /// Which of each form field's drawings to show: normal (the default),
        /// rollover (pointer over it) or down (mouse button held on it). A
        /// field with no drawing for that state shows its normal one, and the
        /// count is reported as annots_state_fallback. A push button with no
        /// stored drawing is drawn pressed, with its down caption. The file
        /// is not changed.
        #[arg(long, value_enum, default_value_t)]
        widget_state: crate::viewer_preview::WidgetStateArg,
        /// How shape, clip and image edges are smoothed. auto (the default)
        /// is seamless below 300 DPI and hard edges at 300 DPI and above.
        /// seamless keeps edges smooth with no seam where shapes touch
        /// (about 16x the work); on smooths each shape separately, as
        /// Acrobat does, and can leave faint seams; off draws hard edges.
        /// The file is not changed.
        #[arg(long, value_enum, value_name = "WHEN", default_value_t = crate::print_output::EdgeAaArg::Auto)]
        edge_antialiasing: crate::print_output::EdgeAaArg,
        /// Keep the numbers of a calibrated (ICC-tagged) CMYK colour as the
        /// ink when the page is composited in ink, instead of converting
        /// them from their own profile to the output intent. A print-shop
        /// policy: 100% magenta stays 100% magenta. Off by default.
        #[arg(long)]
        preserve_calibrated_cmyk: bool,
        /// What to draw for a dynamic XFA form, whose stored pages are a
        /// placeholder: layout draws the page pdfcer computes from the form's
        /// template and data, as XFA viewers do, and --page counts computed
        /// pages; shell draws the stored placeholder page. Other files are
        /// unaffected. The computed page is disclosed on stderr.
        #[arg(long, value_enum, default_value_t)]
        dynamic_xfa: crate::xfa_page::DynamicXfaArg,
    },

    /// Export page(s) as PNG, JPEG or SVG files — with REAL transparency
    /// for PNG and SVG (`Pass 248.0`, `Pass 248.1`).
    ///
    /// One file per page. `--dpi` sets the pixel density (150 by default,
    /// Acrobat's own export default) and is written INTO the file (PNG
    /// `pHYs`, JFIF density), so Word, PowerPoint and LibreOffice place the
    /// image at the page's physical size rather than at 96 DPI — four times
    /// too large for a 300 DPI export, which is the first thing anyone
    /// pasting a page into a slide would otherwise have to fix.
    ///
    /// `--transparent` keeps the page group's own alpha (ISO 32000-1
    /// §11.4.7: the page IS an isolated transparency group, and the white
    /// paper is a final composite this flag declines). A pixel nothing
    /// painted is see-through; a `/ca 0.5` fill is half so. **Acrobat cannot
    /// do this** — its Export-To-Image flattens onto an opaque background in
    /// every format with no transparency option, so this is a parity-plus.
    ///
    /// JPEG has no alpha channel, so `--transparent` with `--format jpeg` is
    /// REFUSED by name rather than silently flattened: a white-backed JPEG
    /// looks exactly like the export succeeding. `--background #rrggbb`
    /// chooses the colour a JPEG (or a non-transparent PNG) is flattened
    /// onto; the default is white.
    ///
    /// Everything `render-page` honours — `--font-dir`, `--show-layer`/
    /// `--hide-layer`, `--standard`, `--no-annotations`, the overprint and
    /// spot-colorant settings, the colorant-buffer ceiling — is honoured here
    /// through the SAME resolver, so the two verbs cannot disagree about how
    /// a page looks. The stable stdout line carries `render-page`'s complete
    /// counter set after its own prefix, for the same reason.
    ExportImage {
        /// Input PDF.
        input: PathBuf,
        /// 1-based pages to export: `all`, `3`, `1-4`, `5,1-2`. Default `1`.
        /// Selecting more than one page needs `--output-dir`.
        #[arg(long, default_value = "1")]
        pages: String,
        /// Output format: `png`, `jpeg` (`jpg`), `jxl` (JPEG XL, lossless
        /// unless `--jxl-distance` is given), `svg` (vector — transparent by
        /// default, with `--dpi` governing only what must be embedded as
        /// raster inside it) or `emf` (Windows metafile).
        #[arg(long, value_enum, default_value_t = ImageFormatArg::Png)]
        format: ImageFormatArg,
        /// Pixel density. The render scale is `dpi / 72`; the value is also
        /// written into the file so it opens at physical size elsewhere.
        #[arg(long, default_value_t = 150.0)]
        dpi: f32,
        /// Keep the page's transparency instead of compositing it onto
        /// white (PNG and JPEG XL — refused for JPEG, which has no alpha).
        #[arg(long)]
        transparent: bool,
        /// JPEG quality, 1–100 (default 90; at 90 and above the encoder
        /// stops subsampling chroma, which keeps coloured line art crisp).
        /// Ignored for PNG and JPEG XL.
        #[arg(long, default_value_t = 90)]
        quality: u8,
        /// Make a JPEG XL lossy at this Butteraugli distance (0.1–25; 1.0
        /// is visually lossless, larger is smaller and coarser). Without
        /// it the file is lossless. The result line reports `max_error=`,
        /// the largest per-sample difference from the page (0–255).
        /// `--format jxl` only.
        #[arg(long, value_name = "D")]
        jxl_distance: Option<f32>,
        /// Opaque background colour (`#rrggbb`) that transparency is
        /// flattened onto. Default white. Cannot be combined with
        /// `--transparent`.
        #[arg(long, value_name = "#RRGGBB", conflicts_with = "transparent")]
        background: Option<String>,
        /// Output file, single-page mode. The extension is yours; the
        /// format comes from `--format`.
        #[arg(short, long, conflicts_with = "output_dir")]
        output: Option<PathBuf>,
        /// Existing directory to write one file per page into, named
        /// `<stem>_p<n>.<ext>` (`png`, `jpg`, `jxl`, `svg` or `emf`, from
        /// `--format`) with `<n>` zero-padded to the widest page
        /// number in the run so the files sort in page order — the same
        /// naming `export-dxf --pages` uses.
        #[arg(long, conflicts_with = "output")]
        output_dir: Option<PathBuf>,
        /// Render with the preset for a PDF subset standard (`pdf-x4`,
        /// `pdf-a2`, `pdf-ua`…; `list-standards` lists them). Applied over
        /// your saved settings for this run only; see `render-page
        /// --standard` for what it does and does not claim.
        #[arg(long)]
        standard: Option<String>,
        /// Override `overprint_zero_tint_scope` for this run only. See
        /// `render-page --overprint-zero-tint-scope`.
        #[arg(long)]
        overprint_zero_tint_scope: Option<String>,
        /// Override `spot_colorant_device_model` for this run only. See
        /// `render-page --spot-colorant-device-model`.
        #[arg(long)]
        spot_colorant_device_model: Option<String>,
        /// Do not paint annotation appearances (markup, stamps, form-field
        /// widgets — ISO 32000-1 §12.5). Painted by default, matching what
        /// a reader shows. The annotation counters on the result line are
        /// reported either way.
        #[arg(long)]
        no_annotations: bool,
        /// Drop sub-pixel geometry (LOSSY; see `render-page --fast-subpixel`).
        /// `subpixel_culled=` on the result line says how much was dropped.
        #[arg(long)]
        fast_subpixel: bool,
        /// Override the `max_cmyk_buffer_bytes` setting for this run only
        /// (`64MiB`, `1.5G`…). See `render-page --max-cmyk-buffer-bytes`.
        #[arg(long, value_name = "SIZE")]
        max_cmyk_buffer_bytes: Option<String>,
        /// Memory one image may use, for this run only (`8gib`, `auto`). See
        /// `render-page --max-image-memory`.
        #[arg(long, value_name = "SIZE")]
        max_image_memory: Option<String>,
        /// Refuse any image with more than N pixels (`off` by default). See
        /// `render-page --max-image-pixels`.
        #[arg(long, value_name = "N")]
        max_image_pixels: Option<String>,
        /// Directory of font files to supply for the document's NON-embedded
        /// fonts. Repeatable. See `render-page --font-dir`.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// Force an optional-content layer VISIBLE, by its `/Name`
        /// (ISO 32000-1 §8.11). Repeatable. See `render-page --show-layer`.
        #[arg(long = "show-layer", value_name = "NAME")]
        show_layers: Vec<String>,
        /// Force an optional-content layer HIDDEN, by its `/Name`.
        /// Repeatable. See `render-page --hide-layer`.
        #[arg(long = "hide-layer", value_name = "NAME")]
        hide_layers: Vec<String>,
        /// Export the state a PRINTING application would use: `/AS` usage
        /// dictionaries NOT applied (ISO 32000-1 §8.11.4.5). See
        /// `render-page --print-state`.
        #[arg(long)]
        print_state: bool,
        /// SVG only: how text is written. `outlines` (default) draws every
        /// glyph as a path, which looks the same in every program. `keep`
        /// writes each line it can as real, selectable text in a subset
        /// copy of the PDF's own font embedded in the SVG; lines it cannot
        /// keep stay outlines and are counted on an `svg-text:` line.
        /// Browsers show kept text exactly; Word and Inkscape show it in a
        /// substitute font.
        #[arg(long, value_enum, default_value_t = SvgTextArg::Outlines)]
        svg_text: SvgTextArg,
        /// SVG only: write each blended mark (a highlight) as the pixels it
        /// makes over what lies under it, for a program that ignores SVG
        /// blend modes (Word). Without it a highlight pasted into Word
        /// hides the text it marks. Browsers and Inkscape blend natively,
        /// so it is off by default. EMF always does this.
        #[arg(long)]
        flatten_blends: bool,
        /// SVG (with `--flatten-blends`) and EMF: write every flattened blend (a highlight) as pixels. By default a
        /// highlight that looks the same moved beneath the text (black ink
        /// on white paper) stays an editable vector shape; only one over
        /// coloured ink becomes pixels. Counted as `blends_underlaid=`.
        #[arg(long)]
        raster_blends: bool,
        /// EMF only: write each region the metafile could only approximate
        /// (an overprint over other ink, a non-isolated group, a blend
        /// inside a group, blending in a CMYK page group) as the page
        /// raster's own pixels over the smallest box that holds it.
        /// Everything else stays vector. Counted on an `emf-patches:` line.
        #[arg(long)]
        patch_approximations: bool,
        /// EMF only: write semi-transparent paint, blend modes,
        /// transparency groups and overprint over flat colours as opaque
        /// vector shapes, each filled with the colour the page shows there
        /// over the paper, instead of bitmaps. A soft mask whose content is
        /// flat colour is resolved the same way. What lies over an image or
        /// gradient, under a mask holding one, under a spot ink, or is too
        /// complex, is written as the page's own pixels as
        /// `--patch-approximations` does (implied). Counted on an
        /// `emf-vector:` line, and why each patch was not flat on an
        /// `emf-vector-not-flat:` line.
        #[arg(long)]
        vector_transparency: bool,
        /// EMF only: write smooth shadings (axial, radial, mesh) as small
        /// triangles each blended between its corner colours, instead of
        /// bitmaps: within 1/255 of the page raster's colours and a quarter
        /// pixel of its edges. A see-through shading, or one needing more
        /// than 200 000 triangles, stays a bitmap. Independent of
        /// `--vector-transparency`. Counted on an `emf-shadings:` line.
        #[arg(long)]
        vector_shadings: bool,
        /// EMF only, with `--patch-approximations` or
        /// `--vector-transparency`: make a soft-masked layer (a drop
        /// shadow) pixels only where its mask shows, not over its whole
        /// box, and paint over it or over an image pixels only where the
        /// two overlap
        /// (`split=` on the `emf-vector:` line). Smaller bitmaps, but text
        /// that leaves a bitmap is drawn by the program opening the EMF,
        /// which may not smooth its edges, so at the same resolution it
        /// can look rougher than the pixels did.
        #[arg(long)]
        tight_mask_patches: bool,
        /// EMF only: how text is written. `outlines` (default) draws every
        /// glyph as a path. `keep` writes each line it can as real text in
        /// the INSTALLED font of the same name, each character pinned to
        /// its PDF position; an EMF cannot carry the font, so a machine
        /// without it shows a substitute. Lines it cannot keep stay
        /// outlines and are counted on an `emf-text:` line.
        #[arg(long, value_enum, default_value_t = SvgTextArg::Outlines)]
        emf_text: SvgTextArg,
        /// EMF only: write one metafile per separation plate instead of
        /// one for the page, each named `<name>_<ink>.emf`: Cyan, Magenta,
        /// Yellow, Black, then each spot ink. Every object is a grey path
        /// at its tint on the plates it inks; a knockout is a white path
        /// and an overprint is left off. Images, shadings, soft masks and
        /// transparency become pixel patches, counted per plate on each
        /// plate's line. A page that cannot be composited in ink writes its
        /// ordinary metafile and says so.
        #[arg(long)]
        emf_plates: bool,
        /// As --emf-plates, but refuse a page whose plates would need any
        /// pixel patch, naming the plate and the reason. Nothing of that
        /// page is written.
        #[arg(long)]
        emf_plates_strict: bool,
        /// Draw overprinting marks as ordinary knockouts instead of
        /// simulating overprint, as a viewer with Overprint Preview off
        /// shows them. The file is not changed.
        #[arg(long)]
        no_overprint_preview: bool,
        /// Composite the page in ink as a press prints it and list its
        /// inks (process and spot) on stderr. A page that normally
        /// composites on screen is composited in ink, and the note says so.
        #[arg(long)]
        separation_preview: bool,
        /// Leave this ink's plate off (repeatable; implies
        /// --separation-preview). Names match exactly as the file spells
        /// them; the process inks are Cyan, Magenta, Yellow and Black.
        #[arg(long, value_name = "NAME")]
        hide_ink: Vec<String>,
        /// Show the ink as this CMYK output (printer) ICC profile prints it
        /// (implies --separation-preview). Colour that is not CMYK separates
        /// into this profile's ink; spot inks are shown as without it. A
        /// profile that is not a CMYK output profile is refused. If black
        /// point compensation cannot be applied to it, stderr says so.
        #[arg(long, value_name = "ICC")]
        soft_proof: Option<PathBuf>,
        /// With --soft-proof: show the paper's white as the profile measured
        /// it (absolute colorimetric). Implies --simulate-black-ink.
        #[arg(long, requires = "soft_proof")]
        simulate_paper: bool,
        /// With --soft-proof: show the press's black as the profile measured
        /// it, without black point compensation.
        #[arg(long, requires = "soft_proof")]
        simulate_black_ink: bool,
        /// What to show for a markup annotation (Ink, Highlight, Underline,
        /// StrikeOut, Squiggly, Square, Circle, Polygon, PolyLine, Line,
        /// FreeText)
        /// that has no stored appearance: `from-geometry` draws it from its
        /// own points and colours; `blank` leaves it out. A measurement
        /// line, a missing colour or bad geometry is always left blank, and
        /// stderr says why. The file is not changed.
        #[arg(long, value_enum, default_value_t)]
        markup_without_ap: crate::viewer_preview::MarkupWithoutApArg,
        /// What a text box's colour paints when it has no stored appearance
        /// and no interior colour: fill (as Acrobat reads it) fills the box;
        /// border draws the outline, as pdfcer writes its own text boxes.
        /// The standard does not say. Without the flag, the settings file's
        /// `free_text_c` is used (fill if unset). The file is not changed.
        #[arg(long, value_enum)]
        free_text_c: Option<crate::viewer_preview::FreeTextCArg>,
        /// What to show for a form field with no stored appearance: `draw`
        /// draws it from its value and field settings; `blank` leaves it
        /// out. The file is not changed.
        #[arg(long, value_enum, default_value_t)]
        widgets_without_ap: crate::viewer_preview::WidgetsWithoutApArg,
        /// What to show for a text or choice field when the form says its
        /// stored appearances may be stale (`/NeedAppearances true`):
        /// `honour` draws the field from its value, as a viewer does;
        /// `as-stored` shows the stored drawing. Buttons and signatures keep
        /// their stored drawing either way. The file is not changed.
        #[arg(long, value_enum, default_value_t)]
        need_appearances: crate::viewer_preview::NeedAppearancesArg,
        /// Which of each form field's drawings to show: normal (the default),
        /// rollover (pointer over it) or down (mouse button held on it). A
        /// field with no drawing for that state shows its normal one, and the
        /// count is reported as annots_state_fallback. A push button with no
        /// stored drawing is drawn pressed, with its down caption. The file
        /// is not changed.
        #[arg(long, value_enum, default_value_t)]
        widget_state: crate::viewer_preview::WidgetStateArg,
        /// How shape, clip and image edges are smoothed. auto (the default)
        /// is seamless below 300 DPI and hard edges at 300 DPI and above.
        /// seamless keeps edges smooth with no seam where shapes touch
        /// (about 16x the work); on smooths each shape separately, as
        /// Acrobat does, and can leave faint seams; off draws hard edges.
        /// The file is not changed.
        #[arg(long, value_enum, value_name = "WHEN", default_value_t = crate::print_output::EdgeAaArg::Auto)]
        edge_antialiasing: crate::print_output::EdgeAaArg,
        /// Keep the numbers of a calibrated (ICC-tagged) CMYK colour as the
        /// ink when the page is composited in ink, instead of converting
        /// them from their own profile to the output intent. A print-shop
        /// policy: 100% magenta stays 100% magenta. Off by default.
        #[arg(long)]
        preserve_calibrated_cmyk: bool,
    },

    /// Copy pages' text to the OS clipboard as FORMATTED paragraphs, so a
    /// paste into Word keeps bold, italic, sizes, font families, colours
    /// and paragraph breaks. Windows only in this build; `-o` works
    /// everywhere.
    ///
    /// Paragraphs are the recognised text blocks the editor uses; within one,
    /// a wrapped line joins with a space and a hard break stays a line
    /// break. One transaction places `HTML Format`, `Rich Text Format` and
    /// plain text. The result line counts what was inferred or dropped:
    /// weights read from a font name, glyphs with no family, and glyphs in
    /// a colour space the copy does not carry (they paste black).
    CopyText {
        /// Input PDF.
        input: PathBuf,
        /// 1-based pages: `all`, `3`, `1-4`, `5,1-2`.
        #[arg(long, default_value = "1")]
        pages: String,
        /// Write one format to this file instead of the clipboard.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// The format `-o` writes.
        #[arg(long, value_enum, default_value_t = RichFormat::Html, requires = "output")]
        format: RichFormat,
    },

    /// Copy a page to the OS clipboard so it pastes as EDITABLE VECTORS into
    /// Word, PowerPoint, Excel and Inkscape, and as an alpha raster
    /// everywhere else (`Pass 248.2`). Windows only in this build.
    ///
    /// One transaction places, in this order: `image/svg+xml` (the SVG
    /// `export-image --format svg` writes, which Microsoft 365 and Inkscape
    /// read as vectors), `PNG` (with real transparency, at `--dpi`),
    /// `CF_DIBV5` (for readers older than the PNG convention),
    /// `CF_ENHMETAFILE` (a Windows metafile, the vector form LibreOffice
    /// and older Windows applications read), and `application/pdf` (the
    /// page as a one-page PDF, which Inkscape can import). A reader takes the first format it knows, so a paste into
    /// Word is vectors, a paste into Paint is pixels, and neither needs a
    /// switch. See docs/clipboard-interop-survey.md for who reads what.
    ///
    /// Everything `export-image` discloses is printed here too: the counter
    /// line, the `svg:` line, and the notes naming what is raster or
    /// approximated inside the vector payload.
    CopyPage {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Resolution of the raster payloads and of anything embedded as
        /// raster inside the SVG.
        #[arg(long, default_value_t = 150.0)]
        dpi: f32,
        /// Do not place the SVG (vector) payload.
        #[arg(long)]
        no_svg: bool,
        /// Do not place the EMF (Windows metafile) payload -- the vector
        /// form LibreOffice 24.x and legacy Win32 applications read.
        #[arg(long)]
        no_emf: bool,
        /// Do not place the PNG / DIB (raster) payloads.
        #[arg(long)]
        no_raster: bool,
        /// Do not place the one-page PDF payload.
        #[arg(long)]
        no_pdf: bool,
        /// Opaque background colour (`#rrggbb`) for every payload; the
        /// default keeps the page's transparency.
        #[arg(long, value_name = "#RRGGBB")]
        background: Option<String>,
        /// Do not paint annotation appearances (ISO 32000-1 §12.5).
        #[arg(long)]
        no_annotations: bool,
        /// Directory of font files for NON-embedded fonts.
        /// Repeatable. See `render-page --font-dir`.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// Force a layer VISIBLE by `/Name`. Repeatable.
        #[arg(long = "show-layer", value_name = "NAME")]
        show_layers: Vec<String>,
        /// Force a layer HIDDEN by `/Name`. Repeatable.
        #[arg(long = "hide-layer", value_name = "NAME")]
        hide_layers: Vec<String>,
        /// Write every flattened blend (a highlight) as pixels. By default a
        /// highlight that looks the same moved beneath the text (black ink
        /// on white paper) stays an editable vector shape; only one over
        /// coloured ink becomes pixels. Counted as `blends_underlaid=`.
        #[arg(long)]
        raster_blends: bool,
    },

    /// List a document's annotations per page (ISO 32000-1 §12.5).
    ///
    /// Read-only inventory: for each page, every `/Annots` entry with its
    /// subtype, rectangle, flags, and whether pdfcer would paint its
    /// appearance, refuse it by name (no `/AP`, unresolved `/AS`,
    /// degenerate placement), or suppress it (Hidden/NoView/Popup). This
    /// is the windowless companion to `render-page`'s annotation counters
    /// — it says *which* annotations are which, where the counters say
    /// *how many*. Emits the locale-invariant stable-line format; nothing
    /// is modified.
    ///
    /// `rich_note=` is the comment's rich-text version (`/RC`, an XHTML
    /// fragment, read from a string or a stream) and `default_style=` its
    /// default style (`/DS`, CSS text). Both are quoted, or `none` when the
    /// file has no such key. `note=` and `rich_note=` can disagree when a
    /// tool updated one and not the other; both are printed as found.
    ///
    /// A review status (set by `set-review-state` or another reviewer) is a
    /// separate reply annotation: `in_reply_to=` is the object number of the
    /// comment it answers, `state=` the status (`"Accepted"`, `"Marked"`...)
    /// and `state_model=` its model (`"Review"` or `"Marked"`). Each is
    /// `none` when absent.
    ListAnnotations {
        /// Input PDF.
        input: PathBuf,
        /// 1-based pages to inventory: `all`, `3`, `1-4`, `5,1-2`.
        #[arg(long, default_value = "all")]
        pages: String,
    },

    /// **Print the order a reader tabs through a page's annotations**
    /// (ISO 32000-1 §12.5.1; ISO 32000-2 §12.5.1 for `/A` and `/W`).
    ///
    /// `list-annotations` says what is on the page and where. This says
    /// **what order a reader visits it in** — which is a different
    /// question with a different answer, because a page can declare that
    /// its tab order comes from geometry or from its structure tree, in
    /// which case the order `/Annots` lists is not the order anything is
    /// visited in.
    ///
    /// One `page-order` line per page, then one `tab` line per annotation
    /// in visit order, then a `skipped` line for each annotation a reader
    /// does not tab to, then a `note` line for everything pdfcer had to
    /// infer. Read-only; nothing is modified.
    ///
    /// # The `basis` column is the one to read
    ///
    /// It says where the order came from, and the six answers are not
    /// interchangeable:
    ///
    /// - `stated-array` — `/Tabs /A`: the file states this order outright.
    ///   Nothing was inferred, and there are no `note` lines.
    /// - `stated-widget` — `/Tabs /W`: form fields in array order first.
    ///   What follows them is **contested inside ISO 32000-2 itself**; the
    ///   `note` line names which reading was applied and the
    ///   `widget_tab_tail` setting chooses it.
    /// - `row` / `column` — `/Tabs /R` or `/C`: **computed from where the
    ///   annotations sit on the page**, because the file says to derive it
    ///   and does not list it. The standard defines no grouping rule, so
    ///   the `note` line states pdfcer's.
    /// - `array-convention` — `/Tabs` absent, or a value outside the
    ///   standard's closed set. The file states no order at all; this is
    ///   the array order used as a convention, and the `note` line says so.
    /// - `not-derived` — `/Tabs /S`: the order lives in the document's
    ///   structure tree, which pdfcer does not read. **No `tab` lines are
    ///   printed for that page**, deliberately: a fall back to array order
    ///   would be indistinguishable from an answer.
    ///
    /// `derived=1` marks the three bases pdfcer computed rather than read.
    /// It cannot tell `stated-array` from `not-derived` — both are `0` —
    /// which is what `basis` is for.
    ///
    /// # What is skipped, and why it is printed rather than dropped
    ///
    /// `why=hidden` and `why=no-view` are read off §12.5.3, which says such
    /// an annotation shall not *"interact with the user"*; `why=trap-net`
    /// and `why=popup` are pdfcer's reading, argued in the core docs. A
    /// `NoView` annotation that also sets `ToggleNoView` stays in the
    /// sequence — under ISO 32000-2 that bit makes it appear *when
    /// selected*, and tabbing to it is what selects it.
    ///
    /// # Exit codes
    ///
    /// `0` success; `3`/`4` unreadable / not-a-PDF; `1` for a structural
    /// failure or an out-of-range `--pages` selection.
    TabOrder {
        /// Input PDF.
        input: PathBuf,
        /// 1-based pages to report: `all`, `3`, `1-4`, `5,1-2`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// Row/column grouping tolerance in points, overriding the
        /// `tab_row_tolerance` setting for this run. The standard defines
        /// none; see the setting's own comment in `settings.txt`.
        #[arg(long)]
        row_tolerance: Option<f64>,
    },

    /// **List every clickable link and where it goes** (ISO 32000-1
    /// §12.5.6.5, Table 173).
    ///
    /// `list-annotations` says a `/Link` is *there* and prints
    /// `action=GoTo`; it deliberately stops at the action's type. This
    /// resolves the destination behind it — through a `/GoTo` action's
    /// `/D`, a direct `/Dest`, either §12.3.2.3 named-destination
    /// namespace, and any `<< /D … >>` wrapper — so a script can dump a
    /// document's table of contents, or find the links a page delete left
    /// pointing at nothing.
    ///
    /// One line per link. `dest=` is the resolution, and only
    /// `dest=page` is a jump this document can perform:
    ///
    /// - `dest=page target=<1-based> view=<Fit|FitH|FitR|XYZ|…>` — resolved.
    /// - `dest=unmapped target=<obj> …` — named an object that is not a
    ///   page in this document's tree; the usual residue of a page delete.
    /// - `dest=named name="…"` — a name neither namespace defines.
    /// - `dest=remote file="…"` — `/GoToR`, a page of ANOTHER file.
    ///   Never resolved against this document's names, by design.
    /// - `dest=action action=<URI|Launch|JavaScript|…>` — not a
    ///   navigation at all. **Recognised and disclosed, never executed.**
    ///
    /// A trailing `links-without-destination=<n>` summary line counts
    /// `/Link` annotations carrying neither `/Dest` nor `/A` — links the
    /// operator can see and can never follow. It is printed even when
    /// zero, so that "no broken links" and "this tool did not check" stay
    /// distinguishable.
    ///
    /// `/Widget` pushbuttons that carry a `/GoTo` are **not** listed: a
    /// widget is a form control first, and activating one has form-side
    /// consequences a link has none of. Read-only; nothing is modified.
    ListLinks {
        /// Input PDF.
        input: PathBuf,
        /// 1-based pages to inventory: `all`, `3`, `1-4`, `5,1-2`.
        #[arg(long, default_value = "all")]
        pages: String,
    },

    /// **Print one object's internal structure** (ISO 32000-1 §7.3).
    ///
    /// Shows the object exactly as pdfcer parsed it, whether it sits at a byte
    /// offset in the file or compressed inside an object stream (§7.5.7) —
    /// which is the case `grep` cannot reach and which is why this exists.
    ///
    /// Indirect references are expanded to `--depth` levels. Cycles are
    /// detected and marked rather than followed: a page's `/Parent` points back
    /// at its `/Pages` node, so a realistic dump revisits objects immediately
    /// and that is normal, not malformed.
    ///
    /// Read-only. Writes nothing, and the output is a REPORT, not PDF syntax —
    /// do not feed it back to a parser.
    DumpObject {
        /// Input PDF.
        input: PathBuf,
        /// Object number to print.
        #[arg(long)]
        id: u32,
        /// Generation number (§7.3.10). Almost always 0.
        #[arg(long, default_value_t = 0)]
        generation: u16,
        /// How many levels of indirect reference to expand.
        ///
        /// `0` prints references as `N G R` without following them. This is
        /// REFERENCE depth, not container nesting: a deeply nested direct
        /// dictionary prints in full at 0, because it is all one object.
        #[arg(long, default_value_t = 1)]
        depth: usize,
        /// Whether to include stream data, and in what form.
        ///
        /// `decoded` runs every filter in `/Filter`; `raw` shows the bytes as
        /// stored, which is what you want when the FILTER is under suspicion.
        /// A stream that will not decode reports its filter error in place and
        /// the dump continues.
        #[arg(long, value_enum, default_value_t = StreamDump::Omit)]
        streams: StreamDump,
        /// Ceiling on bytes shown per stream. Truncation is always disclosed.
        ///
        /// Applied AFTER decoding, because the decoded size is the one that can
        /// explode: a small stream can inflate enormously, and a ceiling on the
        /// encoded size would not catch it.
        #[arg(long, default_value_t = 4096)]
        max_stream_bytes: usize,
    },

    /// **Walk and print a document's object graph** from a chosen root.
    ///
    /// Breadth of the walk is bounded by `--max-objects`, and hitting that
    /// ceiling is REPORTED rather than left to look like completeness.
    ///
    /// Read-only.
    DumpStructure {
        /// Input PDF.
        input: PathBuf,
        /// Where to start: `catalog`, `page:<n>` (1-based), or `<num>[,<gen>]`.
        #[arg(long, default_value = "catalog")]
        root: String,
        /// Ceiling on how many distinct objects the walk will print.
        #[arg(long, default_value_t = 256)]
        max_objects: usize,
        /// Whether to include stream data, and in what form.
        #[arg(long, value_enum, default_value_t = StreamDump::Omit)]
        streams: StreamDump,
        /// Ceiling on bytes shown per stream. Truncation is disclosed.
        #[arg(long, default_value_t = 1024)]
        max_stream_bytes: usize,
    },

    /// **Export a PDF's internals to an editable form** (`Pass 194.0`).
    ///
    /// Writes a **valid PDF** with object streams expanded, stream data decoded
    /// and `/Filter` dropped, and a classic cross-reference table — the form
    /// qpdf calls QDF. Open it in a text editor, change what you like, then
    /// compile it back with `import-structure`.
    ///
    /// It is deliberately NOT byte-identical to the input: it is a full
    /// rewrite. Only the compile-back is minimal-diff.
    ///
    /// Refuses an encrypted document rather than writing its decrypted
    /// contents to disk.
    ExportStructure {
        /// Input PDF.
        input: PathBuf,
        /// Where to write the editable PDF.
        #[arg(long, short)]
        output: PathBuf,
    },

    /// **Compile an edited export back**, appending only what changed
    /// (`Pass 194.0`).
    ///
    /// Diffs the edited export against the ORIGINAL and, by default, writes a
    /// §7.5.6 **incremental update**: the original bytes are left as an
    /// untouched prefix and only the objects you actually changed are appended.
    ///
    /// That is the half qpdf does not have — its own issue tracker lists
    /// incremental updates and digital-signature support as unimplemented, so
    /// every qpdf round trip rewrites the file and invalidates every signature
    /// in it. Here, a signature over a byte range you did not edit stays valid;
    /// only editing an object a signature covers breaks it, which no
    /// implementation can avoid.
    ///
    /// Streams are compared SEMANTICALLY — same decoded payload, ignoring
    /// `/Filter`, `/DecodeParms` and `/Length` — because the export decoded
    /// them and the original is compressed. Without that, every stream in the
    /// document would look edited.
    ImportStructure {
        /// The ORIGINAL PDF the export came from.
        input: PathBuf,
        /// The edited export.
        #[arg(long)]
        edited: PathBuf,
        /// Where to write the result.
        #[arg(long, short)]
        output: PathBuf,
        /// Write a full rewrite instead of an incremental update.
        ///
        /// Destroys every existing signature (§12.8.1) and renumbers nothing,
        /// but produces a single-revision file. The default is incremental
        /// precisely because it does not.
        #[arg(long)]
        full: bool,
        /// Report what would change and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Compile an export taken from a different state of INPUT.
        ///
        /// Every export records a fingerprint of the content it was taken
        /// from. When INPUT has changed since, compiling the old export would
        /// revert those changes, so it is refused unless this is passed.
        #[arg(long)]
        allow_stale_base: bool,
    },

    /// **Inventory every object, and report the file's physical layout.**
    ///
    /// Two things a page-level view cannot show. Per object: where it actually
    /// lives (a byte offset, or a slot inside a named object stream), its
    /// `/Type` and `/Subtype`, and **what references it**. Per file: the
    /// cross-reference style (table, stream, or hybrid), which objects are
    /// compressed inside which container, linearization, encryption, and
    /// whether the cross-reference table had to be rebuilt by scanning.
    ///
    /// The reverse-reference column is the one Acrobat has no equivalent for,
    /// and it answers the questions operators actually ask — *what still points
    /// at this?* An object nothing references is listed under `unreferenced`;
    /// that is **not** by itself a defect, because an incremental update leaves
    /// superseded objects behind by design (§7.5.6).
    ///
    /// Read-only.
    ListObjects {
        /// Input PDF.
        input: PathBuf,
        /// Only list objects whose `/Type` matches this name (e.g. `Page`,
        /// `Font`, `ExtGState`). Case-sensitive, as PDF names are.
        #[arg(long)]
        filter_type: Option<String>,
        /// Print only the file-layout summary, not the per-object rows.
        #[arg(long)]
        layout_only: bool,
        /// Also list objects nothing references.
        #[arg(long)]
        show_unreferenced: bool,
    },

    /// **Show where a PDF's bytes go** (Pass 616.0).
    ///
    /// Every byte of the file is attributed to exactly one category: content
    /// streams, images, fonts, form XObjects, annotations, bookmarks, metadata,
    /// embedded files, the cross-reference, bytes an incremental update left
    /// behind (`superseded`), objects nothing references, and so on. The
    /// categories always add up to the file size.
    ///
    /// Below the categories come the largest objects, and every image with its
    /// pixel size, colour space, filters and **effective resolution** where page
    /// content draws it (ppi). That resolution is what decides whether an image
    /// can be downsampled without visible loss.
    ///
    /// Objects compressed inside an object stream get a share of the
    /// container's bytes in proportion to their decoded size.
    ///
    /// Read-only. With `--diff`, compares two files category by category, for
    /// example a file before and after `optimize`.
    AuditSpace {
        /// Input PDF.
        input: PathBuf,
        /// Compare against this PDF and print the change per category.
        #[arg(long, value_name = "OTHER")]
        diff: Option<PathBuf>,
        /// How many of the largest objects to list (0 for none).
        #[arg(long, default_value_t = 20)]
        top: usize,
        /// Print JSON instead of the text report.
        #[arg(long)]
        json: bool,
    },

    /// Compare the text of two PDFs: what was inserted, deleted or replaced
    /// (Pass 645.0).
    ///
    /// Reads each file's text (the chosen pages, in order, as one stream of
    /// words, so text that reflowed onto another page is not a change) and
    /// prints each difference with its page numbers and words. Running heads,
    /// page numbers and watermarks marked as artifacts are skipped unless
    /// --artifacts. Images, drawings and comments are not compared.
    ///
    /// Words are pdfcer's split of the extracted text. A very large rewrite
    /// that exceeds the work limit is reported as one replacement, and the
    /// report says so.
    ///
    /// --open-password applies to both files; --new-password-file overrides
    /// it for NEW. A file whose permissions forbid copying its text is
    /// refused (exit 9).
    ///
    /// Exit codes: 0 compared (identical or not); 16 with --exit-code when
    /// the text differs.
    ///
    /// Examples:
    ///   pdfcer compare v1.pdf v2.pdf
    ///   pdfcer compare v1.pdf v2.pdf --pages-old 2-5 --pages-new 3-6
    ///   pdfcer compare v1.pdf v2.pdf --formatting --json
    #[command(verbatim_doc_comment)]
    Compare {
        #[command(flatten)]
        args: CompareArgs,
    },

    /// Make a PDF smaller (Pass 616.1).
    ///
    /// Plans every change, performs it in memory, and writes a new file only
    /// if it is strictly smaller than the input or removes something you
    /// asked to remove (clean-up, `--discard`); otherwise nothing is written
    /// and the exit code is 14. Objects no setting selects are copied
    /// byte-identical. Every rewritten stream, every skip and its reason, and
    /// the per-category size change are reported; an `images:` table gives
    /// each image's page, pixels, ppi, format and bytes before and after.
    ///
    /// What happens to each stream comes from, highest first: an `--object`
    /// override, the last matching `--rule`, the profile's rules, the
    /// default (`--streams`, else the preset's).
    ///
    /// Signed documents are refused (exit 9) unless `--invalidate-signatures`;
    /// encrypted ones are refused outright. XMP metadata, object streams and
    /// cross-reference streams are never rewritten.
    ///
    /// Examples:
    ///   pdfcer optimize in.pdf -o out.pdf
    ///   pdfcer optimize in.pdf --dry-run --rule "category=fonts action=leave"
    ///   pdfcer optimize in.pdf -o out.pdf --profile mine.toml --object "12=leave"
    ///   pdfcer optimize --preset screen --write-profile mine.toml
    #[command(verbatim_doc_comment)]
    Optimize {
        #[command(flatten)]
        args: OptimizeArgs,
    },

    /// List a PDF's interactive-form (AcroForm) fields (Pass 7).
    ///
    /// Prints one stable, locale-invariant line per terminal field —
    /// fully-qualified name, type, flags, value, widget count, and whether
    /// a baked `/AP` is present — followed by a document-level summary line
    /// with the form disclosures (`/NeedAppearances`, `/SigFlags`, `/CO`
    /// calculation-order length, XFA presence, fields carrying `/AA`
    /// JavaScript). Read-only; authors nothing.
    ///
    /// `action=`, last on each field line, is what a push button does when
    /// pressed, read from its first widget: `none`, an action pdfcer can also
    /// set with `set-button-action` (`ResetForm`, `SubmitForm`, `GoTo`,
    /// `Hide`, `Show`, `Named`, `URI`), `unmodelled:TYPE` for one of those
    /// types in a form pdfcer does not decode, or `foreign:TYPE` for a type
    /// pdfcer never writes, such as `foreign:JavaScript`. It is `-` for every
    /// other kind of field.
    ListFields {
        /// Input PDF.
        input: PathBuf,
        /// Only list fillable fields (skip read-only, pushbuttons,
        /// signatures).
        #[arg(long)]
        fillable_only: bool,
        /// For each RICH-TEXT field, also print its formatting run by run.
        ///
        /// A rich-text field's row shows `rich=<n>runs`, which says the
        /// field HAS formatting without saying what it is. This prints the
        /// text of each run and the style resolved for it from `/RV` and
        /// `/DS` together (§12.7.3.4) — which is the question an operator
        /// asks before deciding whether a downgrade is acceptable.
        ///
        /// Off by default: it is several lines per field, and on a form of
        /// any size that would bury the one-line-per-field listing the rest
        /// of this command exists to give.
        #[arg(long)]
        rich_text: bool,
        /// Print one line per WIDGET under each field: its rectangle, border,
        /// visibility, raw annotation flags and appearance state.
        ///
        /// Separate from the field row because these are properties of the
        /// **box**, not of the field, and a field may carry several widgets
        /// with different ones. A single field-level `border=` column would be
        /// a lie the moment a field has two widgets — which is the normal case
        /// for a radio group and common for a field repeated across pages.
        ///
        /// `border=-` means **the file states no border**, not "solid 1 pt".
        /// The distinction is the whole point: a control seeded from a default
        /// would show a border the document does not contain, and the
        /// operator's first press would write that invention in.
        ///
        /// `border_dash=6,2` is the dash array the file states; `-` when it
        /// states none, including a dashed border with no array (which draws
        /// the default 3-on, 3-off).
        ///
        /// `visibility=other` means the widget's `/F` flags are legal but are
        /// not one of the four combinations pdfcer can set. `flags=` carries the
        /// raw word either way, so nothing is hidden by the mapping.
        #[arg(long)]
        widgets: bool,
    },

    /// Print the pages pdfcer lays out from a dynamic XFA form's template.
    ///
    /// A dynamic XFA form stores one placeholder page; its real pages exist
    /// only once an XFA processor lays the template out. This prints that
    /// layout, read-only. Values from the form's data are merged into
    /// fields bound with an explicit data reference (bind match="dataRef")
    /// and into named fields, exclusion groups and subforms with the default
    /// binding, which match data of the same name. A subform with
    /// bind match="none" and a nameless one are not a data scope: what they
    /// hold matches the enclosing data. A named subform with an occur
    /// element repeats once per matching data group, between its min and
    /// max; each copy is an item of its own, and later paths shift.
    ///
    ///   page index=N name="..." width= height= page_area= content_areas= items=
    ///   item page=N kind= name="..." path= x= y= w= h= area= background= visible= [fragment=OFFSET/HEIGHT] [rotate=DEG] [value="..."]
    ///   widget path= kind=text multiline= [max-chars=N]
    ///   widget path= kind=numeric | kind=date | kind=other ui=TAG
    ///   widget path= kind=check on="..." off="..." [neutral="..."] [group=PATH]
    ///   widget path= kind=choice open= text-entry= items=N [item="DISPLAY":"SAVE" ...]
    ///   warning kind= path= [target= | attribute= | strategy= | ref="..."]
    ///   data unfilled=N unbound-values=N
    ///   xfa-layout pages= items= warnings=
    ///
    /// A widget line follows each field's item line and says what entry it
    /// takes. The on, off and item save values are what xfa-fill --set
    /// writes to select them; a check box with group= is a radio button,
    /// set by giving the group's path its on value. open is user-control or
    /// on-entry for a drop-down, always or multi-select for a shown list.
    ///
    /// The data line appears when the form has data: unfilled counts the
    /// fields that looked for a value and found none, unbound-values the
    /// data values no field took.
    ///
    /// fragment= marks one piece of a container split across content
    /// areas: OFFSET is where the piece starts down the whole container
    /// and HEIGHT the whole container's height. A tall multi-line text
    /// field (or a draw with keep intact="none") splits between its lines.
    ///
    /// rotate= is a draw's or field's turn, counter-clockwise in degrees;
    /// x, y, w and h are then the turned extent.
    ///
    /// Units are points; x and y run from the page's top-left corner,
    /// y downward. path is the item's position in the template as child
    /// indexes, for example 0.2.1. area is the index of the content area the
    /// item flowed into, or - for page background. Each warning line names
    /// something the template left open or that did not fit, for example
    /// content-overflow (placed past the bottom of its area) or
    /// content-discarded (the page areas ran out). value is printed for a
    /// field or exclusion group that took a value from the data. A data
    /// reference that bound nothing is a warning, and the field keeps its
    /// template value: data-ref-unresolved (no such data),
    /// data-ref-wrong-type (a group where a value is needed, or the
    /// reverse), data-ref-unsupported (SOM syntax not resolved yet, such as
    /// .. or #class) or data-ref-too-long. data-name-wrong-type with name=
    /// says a same-named data node was skipped because it is a group where
    /// a value is needed, or the reverse. data-name-mixed-global says a
    /// match="global" field shares a value that a normally bound field also
    /// uses, which XFA leaves unsupported; the value is still shown.
    ///
    /// With --png-dir it also draws each page to an image and prints:
    ///
    ///   rendered page=N file=... width= height=
    ///   paint-note page=N kind= path=
    ///   xfa-render pages= notes=
    ///
    /// Borders, fills, plain value text, check boxes and radio buttons, and
    /// left, right, top or bottom captions are drawn so far, text in the
    /// nearest standard PDF font.
    /// Each paint-note names something left out or approximated:
    /// content-not-drawn (an inline or rich caption, rich text or a
    /// non-text widget), stroke-drawn-solid (a stroke style XFA does not
    /// name), shape-defaulted (a line slope, arc angle or edge cap XFA does
    /// not name, drawn with its default), rotate-adjusted (a rotation not a
    /// multiple of 90, or on a subform), stroke-approximated (a 3-D edge drawn as a plain line), fill-not-drawn
    /// (gradient, pattern or stipple), corner-inverted-inferred, open-break-drawn-closed,
    /// colour-defaulted, font-substituted (typeface drawn in Courier,
    /// Helvetica or Times), text-approximated (a character shown as ?, a
    /// word too wide, justify drawn left, or lines clipped), image-not-drawn,
    /// image-transparency-flattened.
    ///
    /// A note on stderr says these pages are computed, not stored in the
    /// file. The PDF is never changed. Exits 1 when the file has no XFA
    /// template, it cannot be laid out, or an image cannot be written.
    #[command(verbatim_doc_comment)]
    XfaLayout {
        /// Input PDF.
        input: PathBuf,
        /// What to do with a coordinate that resolves below zero: keep it,
        /// even off the page, or clamp it to zero.
        #[arg(long, value_enum, default_value_t)]
        negative_coordinates: NegativeCoordinatesArg,
        /// When a page break splits nested subforms, which of them lay an
        /// overflow leader and trailer: only the innermost, or each one that
        /// names its own.
        #[arg(long, value_enum, default_value_t)]
        nested_overflow: NestedOverflowArg,
        /// How keep with next or previous by page is laid: on one page, as
        /// XFA 3.3 defines it, or ignored, as Adobe's processor does.
        #[arg(long, value_enum, default_value_t)]
        page_area_keep: PageAreaKeepArg,
        #[command(flatten)]
        merge: XfaMergeFlags,
        #[command(flatten)]
        views: XfaViewFlags,
        /// Also draw each computed page to page-NNN.png in this folder
        /// (created if missing). Borders, fills, plain text, captions and
        /// images only; everything not drawn exactly is listed as a
        /// paint-note line. An image link is looked up only in the file's
        /// XFAImages tree, never on disk or the network.
        #[arg(long, value_name = "DIR")]
        png_dir: Option<PathBuf>,
        /// Pixels per point for --png-dir images (1.0 is 72 dpi).
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        /// Where an even-handed border edge sits for --png-dir: centred on
        /// the border line, as the XFA grammar says, or inside it, as the
        /// XFA spec's drawing chapter shows.
        #[arg(long, value_enum, default_value_t)]
        edge_placement: EdgePlacementArg,
        /// What a border with no fill element paints for --png-dir: nothing,
        /// as the XFA grammar says, or white, as an XFA spec note says.
        #[arg(long, value_enum, default_value_t)]
        missing_fill: MissingFillArg,
        /// The weight of text whose font names none, for --png-dir: normal,
        /// as the XFA grammar says, or bold, as an XFA spec chapter says.
        #[arg(long, value_enum, default_value_t)]
        font_weight: FontWeightArg,
        /// The font of a caption that names none, for --png-dir: the XFA
        /// font defaults (Courier 10pt), as the grammar says, or the
        /// field's own font.
        #[arg(long, value_enum, default_value_t)]
        caption_font: CaptionFontArg,
        /// Where an image smaller than its box sits, for --png-dir: at the
        /// box's top-left corner, or where the box's paragraph alignment
        /// puts it (the XFA spec does not say).
        #[arg(long, value_enum, default_value_t)]
        image_placement: ImagePlacementArg,
        /// Whether an image larger than its box is cut off at the box's
        /// edges (as Acrobat does) or drawn whole, for --png-dir.
        #[arg(long, value_enum, default_value_t)]
        image_overflow: ImageOverflowArg,
        /// The resolution assumed for an image that records none. It sets
        /// that image's natural size: the size a growable field or draw
        /// holding it is laid at, and the size it is drawn at in --png-dir.
        #[arg(long, default_value_t = 72, value_parser = clap::value_parser!(u16).range(1..))]
        image_dpi: u16,
        /// How a lowered, raised, etched or embossed border edge is drawn,
        /// for --png-dir: as grey bevel bands, or as a plain line of the
        /// edge's thickness and colour (the XFA spec gives only the look).
        #[arg(long, value_enum, default_value_t)]
        three_d_stroke: ThreeDStrokeArg,
        /// How wide a check box's or radio button's caption is when its
        /// reserve is zero, negative or absent, for --png-dir: just wide
        /// enough for its text, or everything but the box, which then sits
        /// against the far edge.
        #[arg(long, value_enum, default_value_t)]
        check_caption: CheckCaptionArg,
        /// The outline of a square check box whose border names no edge,
        /// for --png-dir: the default thin black edge, as viewers draw
        /// it, or none, as the XFA specification reads.
        #[arg(long, value_enum, default_value_t)]
        check_edge: CheckEdgeArg,
        /// Which presentation --png-dir paints: screen, as a viewer shows
        /// the form (drop-down list buttons, signature field borders), or
        /// paper, as it prints (neither).
        #[arg(long, value_enum, default_value_t)]
        medium: MediumArg,
        /// How --png-dir shows a number whose display picture has fewer
        /// decimal places than the value: rounded half up, rounded half to
        /// even, or truncated. The XFA spec does not say.
        #[arg(long, value_enum, default_value_t)]
        picture_rounding: PictureRoundingArg,
        /// A draw's or field's rotate that is not a multiple of 90 degrees
        /// (the XFA spec allows no other): ignored, or turned to the
        /// nearest multiple. Listed as rotate-adjusted either way.
        #[arg(long, value_enum, default_value_t)]
        odd_rotate: OddRotateArg,
        /// Whether a subform that lays its contents in rows (lr-tb or
        /// rl-tb) may continue on the next page when it does not fit, as a
        /// top-to-bottom one does, or moves there whole. The same choice
        /// applies to content under a root subform that lays in rows. The
        /// XFA spec says both.
        #[arg(long, value_enum, default_value_t)]
        tiled_split: TiledSplitArg,
        /// How tall a cell of a table row is when it lays its own contents
        /// top to bottom or in rows and also declares a height: as tall as
        /// its contents, or the declared height. The XFA spec does not say.
        #[arg(long, value_enum, default_value_t)]
        table_cell_height: TableCellHeightArg,
        /// How long the dashes and gaps of a dashed or dotted edge are, for
        /// --png-dir: multiples of the edge's thickness, or the fixed
        /// lengths Acrobat draws (the XFA spec names no lengths).
        #[arg(long, value_enum, default_value_t)]
        dash_lengths: DashLengthsArg,
        /// The ends of a dashed edge's dashes and dots, for --png-dir:
        /// square, projecting half the thickness, or round.
        #[arg(long, value_enum, default_value_t)]
        dash_caps: DashCapsArg,
        /// How big a circular arc is, for --png-dir: the circle inscribed in
        /// its box, or a radius of the box's smaller side.
        #[arg(long, value_enum, default_value_t)]
        arc_circle: ArcCircleArg,
        /// How a filled arc of less than a full turn is closed, for
        /// --png-dir: through the centre (a pie slice) or straight between
        /// its ends (a chord).
        #[arg(long, value_enum, default_value_t)]
        arc_fill: ArcFillArg,
        /// How a stippled fill is drawn, for --png-dir: as viewers do (a
        /// rate of 25, 50 or 75 percent over white, any other rate solid),
        /// or as the XFA spec says (the rate's percentage over the fill
        /// colour).
        #[arg(long, value_enum, default_value_t)]
        stipple: StippleArg,
        /// A folder of font files to set the form's typefaces in.
        /// Repeatable. A typeface matches a face whose family name it is
        /// (case, spaces and hyphens ignored); one with no match is drawn
        /// in a standard-14 face and said so on stderr.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
    },

    /// Write a dynamic XFA form's pages into the file and save.
    ///
    /// Lays the form out from its template and data, as render-page and
    /// xfa-layout do at their default settings, replaces the placeholder
    /// pages the file stores with those pages, and removes the XFA form.
    /// The result opens the same in any PDF viewer, XFA engine or not.
    /// Field values are drawn into the pages: the result is not fillable,
    /// unless --fillable is given.
    /// A usage-rights signature, which signed the removed form, is removed.
    ///
    /// Output: one paint-note line per thing not drawn as declared, one
    /// field-note line per thing a fillable field could not carry
    /// (kind=script|picture|flat:WIDGET|split|neutral), one warning line
    /// per layout warning, then
    ///
    ///   xfa-materialize FILE pages=N replaced=N images=N fields_dropped=N
    ///     usage_rights_removed=0|1 signatures_removed=N notes=N warnings=N
    ///     mode=M -> OUT; ... fields_written=N
    ///
    /// stderr says the pages are pdfcer's layout. Exits 1 when the file is
    /// not a dynamic XFA form (a static one's pages are already the
    /// document), or carries a signature or certification, which new pages
    /// would break, unless --remove-signatures is given.
    #[command(verbatim_doc_comment)]
    XfaMaterialize {
        /// Input PDF.
        input: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing reproduces the input file byte for byte.
        #[arg(long)]
        verify_undo: bool,
        /// Remove the form's signatures and certification instead of
        /// refusing. The saved file is no longer signed.
        #[arg(long)]
        remove_signatures: bool,
        /// Keep the fields fillable: each field's value becomes a form
        /// field drawn as the flat page would draw it, named by its
        /// full template path, instance numbers included. Fields bound to
        /// one data value share one form field. Image, button and barcode fields, and a
        /// field split across pages, stay drawn on the page.
        #[arg(long)]
        fillable: bool,
        /// A folder of font files to set the form's typefaces in.
        /// Repeatable. A typeface matches a face whose family name it is
        /// (case, spaces and hyphens ignored); one with no match is drawn
        /// in a standard-14 face and said so on stderr.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// Whether a --font-dir face is embedded whole in the saved file, or
        /// referenced by name only (smaller, but drawn right only where
        /// that font is installed). A face whose licence forbids
        /// embedding is referenced either way, and said so on stderr.
        #[arg(long, value_enum, default_value_t)]
        font_embedding: crate::xfa_page::FontEmbeddingArg,
    },

    /// Write a value into an XFA form field and save.
    ///
    /// Each --set PATH=VALUE names a field (or exclusion group) by its
    /// template path, the path= that xfa-layout prints, and writes VALUE
    /// into the form data the field is bound to. Other fields bound to the
    /// same data show the value too; they are listed. Only that data text
    /// changes; the rest of the XFA form is kept byte for byte, and the
    /// save is incremental by default.
    ///
    /// Output, one line per --set, then a summary:
    ///
    ///   xfa-set path=P data=D stream=N shared_with=P,P|-
    ///   xfa-fill FILE sets=N mode=M -> OUT; changed= objects= ...
    ///
    /// VALUE is written as given (XML-escaped), with no picture-clause
    /// formatting. Exits 1 when a path is not bound to a data value (a
    /// field with no data node yet is refused), the file has no XFA form,
    /// or the XDP is UTF-16.
    #[command(verbatim_doc_comment)]
    XfaFill {
        /// Input PDF.
        input: PathBuf,
        /// A field assignment PATH=VALUE, PATH dotted (0.1.2). A field on
        /// a page area that keeps a value per page takes the page
        /// instance after @, counted from 0 (0.1.2@3=VALUE). Repeatable.
        #[arg(long = "set", value_name = "PATH=VALUE", required = true)]
        sets: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the fill reproduces the input file byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
        /// What filling a field with no data node does: create the node
        /// (as XFA re-normalization does; a match="global" field's goes
        /// under the record, shared by every copy) and print created=, or
        /// refuse.
        #[arg(long, value_enum, default_value_t)]
        data_creation: DataCreationArg,
        #[command(flatten)]
        merge: XfaMergeFlags,
    },

    /// **Create a new text form field** (§12.7.2 + §12.5.6.19).
    ///
    /// Writes a merged field/widget dictionary, registers it in the
    /// document's `/AcroForm` `/Fields` (creating the `/AcroForm` if the
    /// document has none), adds it to the page's `/Annots`, and bakes an
    /// appearance — all additively, leaving every existing byte in place.
    ///
    /// Defaults match Acrobat's documented creation floor: Helvetica at size
    /// 0 (auto-size), black, thin solid border. The field is immediately
    /// fillable with `fill-field`.
    ///
    /// Refused by name on a document carrying an XFA layer (pdfcer can write
    /// the AcroForm half but not the XFA half, and one-sided is worse than
    /// neither), when the name is already used by a field of a DIFFERENT
    /// type, and when the name belongs to a group that contains other fields.
    /// The same name and the SAME type is not a refusal — it merges.
    AddTextField {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name — also how `fill-field` and
        /// `list-fields` refer to it.
        ///
        /// A PERIOD SEPARATES LEVELS (§12.7.3.2): `Personal.Address.Zip`
        /// creates the group `Personal`, the group `Personal.Address`, and
        /// the field `Zip` inside it — reusing any of those that already
        /// exist. A name segment may not itself contain a period, so a
        /// leading, trailing or doubled one is refused rather than guessed at.
        ///
        /// REUSING AN EXISTING NAME OF THE SAME TYPE MERGES: a second widget
        /// is attached to the same field rather than a second field created.
        /// One value, two places to see and edit it — which is how a check box
        /// appears on every page of a form. A different type under the same
        /// name is refused, and so is a name that belongs to a group.
        #[arg(long)]
        name: String,
        /// 1-based page number to place the field on.
        #[arg(long)]
        page: usize,
        /// The field rectangle in PDF user space, `llx,lly,urx,ury`.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// Initial value. Omitted leaves the field empty.
        #[arg(long)]
        value: Option<String>,
        /// `/MaxLen` — maximum character count.
        #[arg(long)]
        max_len: Option<i64>,
        /// `/TU`, the accessibility name a screen reader announces.
        #[arg(long)]
        tooltip: Option<String>,
        /// Explicitly DECLINE an accessibility name.
        ///
        /// Exactly one of `--tooltip` / `--no-tooltip` is required. Omitting
        /// both is an error, never a silent default: for a form field, `/TU`
        /// — not the tag tree — is what a screen reader announces, so a
        /// missing one is invisible to the person creating the field and
        /// load-bearing for the person who cannot see the form. Declining is
        /// a legitimate answer; it just has to be an ANSWER, and it is
        /// reported back in the operation's disclosures.
        #[arg(long, conflicts_with = "tooltip")]
        no_tooltip: bool,
        /// Accept multiple lines (`/Ff` bit 13).
        #[arg(long)]
        multiline: bool,
        /// Mark the field read-only (`/Ff` bit 1).
        #[arg(long)]
        read_only: bool,
        /// Mark the field required at submit time (`/Ff` bit 2).
        #[arg(long)]
        required: bool,
        /// Echo the value as bullets (`/Ff` bit 14).
        ///
        /// pdfcer writes the flag; the obscuring is a viewer behaviour.
        #[arg(long)]
        password: bool,
        /// Lay the value out in equally-spaced cells (`/Ff` bit 25).
        ///
        /// REFUSED unless `--max-len` is given and neither `--multiline` nor
        /// `--password` is set. Table 228 bit 25 permits comb "only if" those
        /// hold, and a file that breaks the rule has no defined rendering —
        /// two viewers may legitimately draw it differently.
        #[arg(long)]
        comb: bool,
        /// Border line style (§12.5.4 Table 166).
        #[arg(long, value_enum, default_value_t = BorderArg::Solid)]
        border: BorderArg,
        /// Border width in points. Zero means no border.
        #[arg(long, default_value_t = 1.0)]
        border_width: f64,
        /// `/MK` `/BG` -- the widget's BACKGROUND (fill) colour, PAINTED
        /// into the appearance at creation, not merely recorded.
        ///
        /// Accepts `none` (Table 189's empty array, which STATES no colour
        /// and is not the same as the key being absent), one number for
        /// DeviceGray, three for DeviceRGB or four for DeviceCMYK, comma
        /// separated, each 0-1. CMYK is written as CMYK, never converted.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        background: Option<String>,
        /// `/MK` `/BC` -- the widget's BORDER COLOUR, painted into the
        /// appearance at creation. Same spelling as `--background`; `none`
        /// leaves a text or choice field with no frame.
        ///
        /// Not `--border` or `--border-width`, which are `/BS` (Table 166) --
        /// the border's style and width. Different dictionaries.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        border_color: Option<String>,
        #[command(flatten)]
        style: FieldStyleArgs,
        /// Where the widget is visible (§12.5.3 Table 165).
        #[arg(long, value_enum, default_value_t = VisibilityArg::Visible)]
        visibility: VisibilityArg,
        /// Pre-fill this field's properties from an existing field.
        ///
        /// Copies only NON-BOOLEAN, TYPE-MATCHED data — `--max-len` for a
        /// text field, the option list for a choice field, the on-state for
        /// a check box. A radio template copies nothing.
        ///
        /// Yes/no properties are never copied, and that is deliberate: these
        /// are presence flags, so a copied `--multiline` could be added but
        /// never turned off, and a single-line field could not be made from
        /// a multiline template. The accessibility name is never copied
        /// either — deciding it is the whole point of requiring
        /// `--tooltip`/`--no-tooltip`, and inheriting someone else's answer
        /// is not deciding.
        ///
        /// Anything given explicitly wins; this only fills gaps. When the
        /// template contributes nothing, it says so rather than silently
        /// doing nothing.
        #[arg(long, value_name = "FIELD")]
        defaults_from: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the add reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Copy a form field onto a portable clip file (`Pass 167.0`).
    ///
    /// The clip carries everything the field IS — type, flags, value, default
    /// value, appearance string, quadding, options, length limit, actions,
    /// accessibility name, every widget's rectangle, `/MK` colours, border
    /// style, appearance streams, and the `/AcroForm` `/DR` font its `/DA`
    /// names — minus its identity (`/T`, `/Parent`, `/Kids`), which
    /// `paste-field` supplies.
    ///
    /// This is the batch half of the gesture Acrobat has no command-line form
    /// of at all: copy one field from a template drawing, then stamp it onto
    /// two hundred others in a loop.
    ///
    /// REFUSED for a field with no widget annotation (a value-only field has
    /// nothing to place), and for a SIGNED signature field — a signature
    /// covers a byte range of the document it was made in (§12.7.4.5), so
    /// only its "signed by" artwork could travel, into a file nobody signed.
    /// An UNSIGNED signature field copies normally.
    CopyField {
        /// Input PDF.
        input: PathBuf,
        /// The fully-qualified name of the field to copy, as `list-fields`
        /// prints it.
        #[arg(long)]
        name: String,
        /// Where to write the clip.
        ///
        /// A private, versioned binary format — not a PDF. `paste-field`
        /// reads it, and `inspect-field-clip` says what is in it.
        #[arg(short, long)]
        output: PathBuf,
        /// Also remove the field from the document, writing the result here —
        /// CUT (`Pass 168.0`).
        ///
        /// Deletes every widget, the field dictionary, its `/AcroForm`
        /// registration and any grouping node it leaves empty, as ONE undo
        /// entry with the copy. The clip is written first, so a field that
        /// cannot be carried is refused with nothing deleted — which matters
        /// most for a SIGNED signature field, where a cut that carried
        /// nothing would have deleted a signature and left you holding an
        /// empty clipboard.
        #[arg(long, value_name = "OUTPUT.pdf")]
        cut: Option<PathBuf>,
        /// Save mode for `--cut`.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Say what a clip file carries, without pasting it (`Pass 167.0`).
    ///
    /// The question a script wants answered BEFORE it stamps two hundred
    /// files: does this clip bring a calculation with it, does it bring a
    /// value, does it bring a font, and how many widgets will land.
    InspectFieldClip {
        /// The clip file written by `copy-field`.
        clip: PathBuf,
    },

    /// Paste a copied form field onto a page (`Pass 167.0`).
    ///
    /// TWO PASTES, and they are different on purpose — the operator's own
    /// ruling, on two different keys in the GUI and two different flags here:
    ///
    /// * `--as-new <NAME>` — a NEW, INDEPENDENT field. Its own name, its own
    ///   value. Refused when the name is already taken; never auto-suffixed,
    ///   because an engine-invented `Name_2` is a name nobody chose.
    ///
    /// * `--as-widget-of <NAME>` — ANOTHER WIDGET of a field that already
    ///   exists here. One field, two places to see and edit it, one shared
    ///   value (§12.7.3.2). Refused when that field is not in this document;
    ///   it never falls back to `--as-new`, because the difference is
    ///   invisible on the page and shows up only when somebody types in one
    ///   and the other does not follow.
    ///
    /// `--as-widget-of` is the HIGHER-FIDELITY route, which is the
    /// counter-intuitive part: it does not touch the field object at all, so
    /// the font, colour, alignment, default value and actions are the
    /// original's exactly.
    ///
    /// Everything the paste dropped, renamed, translated or reused is printed
    /// to stderr. Read it: an inert calculation and a reused accessibility
    /// name are both invisible in the file.
    PasteField {
        /// Input PDF — the document the field is pasted INTO.
        input: PathBuf,
        /// The clip file written by `copy-field`.
        #[arg(long)]
        clip: PathBuf,
        /// 1-based page number to place the field on.
        #[arg(long)]
        page: usize,
        /// Where to place it, in PDF user space, `llx,lly,urx,ury`.
        ///
        /// For a single-widget field this rectangle is used verbatim. For a
        /// MULTI-widget field (a radio group) the group is moved as a unit so
        /// its first widget's lower-left corner lands on this rectangle's —
        /// each button keeps its own size and its distance from the others,
        /// because that spacing is part of what the group means. The
        /// rectangle's size is then ignored, and the command says so.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// Paste as a NEW, INDEPENDENT field with this fully-qualified name.
        ///
        /// A period separates levels (§12.7.3.2) and any missing grouping
        /// ancestors are created, exactly as `add-text-field` does.
        #[arg(long, value_name = "NAME", conflicts_with = "as_widget_of")]
        as_new: Option<String>,
        /// Paste as ANOTHER WIDGET of the field already named this.
        ///
        /// One field, one value, two places on the page. Refused when no
        /// field here bears the name, and refused on a type mismatch.
        #[arg(long, value_name = "NAME", conflicts_with = "as_new")]
        as_widget_of: Option<String>,
        /// Also carry the copied field's VALUE (`--as-new` only).
        ///
        /// Off by default: a value is CONTENT. A "Revision" field arriving
        /// pre-filled with the source drawing's revision is a wrong answer
        /// that looks like a right one. The DEFAULT value (`/DV`) travels
        /// either way, so Reset Form still restores the right thing.
        #[arg(long)]
        copy_value: bool,
        /// Also carry the copied field's ACTIONS (`--as-new` only).
        ///
        /// Off by default: an action is BEHAVIOUR, and a calculation that
        /// refers to fields this document does not have arrives inert with
        /// nothing on screen to show it. When carried, a calculate action is
        /// appended to `/AcroForm /CO` (§12.7.2 Table 218 requires that array
        /// once any field has one). pdfcer never EXECUTES a script either way.
        #[arg(long)]
        copy_actions: bool,
        /// `/TU`, the accessibility name a screen reader announces
        /// (`--as-new` only).
        #[arg(long)]
        tooltip: Option<String>,
        /// Reuse the COPIED field's accessibility name (`--as-new` only).
        ///
        /// A legitimate explicit answer — you are copying your own field. It
        /// is reported, because two fields announcing themselves identically
        /// to a screen reader is invisible to a sighted operator.
        #[arg(long, conflicts_with_all = ["tooltip", "no_tooltip"])]
        carry_tooltip: bool,
        /// Explicitly DECLINE an accessibility name.
        ///
        /// Exactly one of `--tooltip` / `--carry-tooltip` / `--no-tooltip` is
        /// required with `--as-new`. Omitting all three is an error, never a
        /// silent default: for a form field, `/TU` — not the tag tree — is
        /// what a screen reader announces.
        #[arg(long, conflicts_with = "tooltip")]
        no_tooltip: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the paste reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Copy several form fields onto ONE clip file (`Pass 587.0`).
    ///
    /// Like `copy-field`, for a selection: the fields share one copy of
    /// anything they both use (a font, an appearance), and their layout
    /// travels with them. `paste-fields` reads the file. Refused, with
    /// nothing written, if any one field could not be copied by
    /// `copy-field`.
    CopyFields {
        /// Input PDF.
        input: PathBuf,
        /// A field's fully-qualified name, as `list-fields` prints it. Repeat
        /// for each field; a name given twice is copied once.
        #[arg(long = "name", required = true)]
        names: Vec<String>,
        /// Where to write the clip (a private binary format, not a PDF).
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Paste a `copy-fields` clip onto a page, all or nothing (`Pass 587.0`).
    ///
    /// The selection is moved as a unit so the lower-left corner of its
    /// bounding box lands on `--at`; every field keeps its size and its
    /// distance from the others.
    ///
    /// * `--as-new` — every field becomes a NEW, INDEPENDENT field. Name
    ///   them with one `--name` per field, in copy order; otherwise pdfcer
    ///   keeps the copied name when it is free and else continues its
    ///   trailing number (`Text1` -> `Text2`, `Drawn By` -> `Drawn By2`), or
    ///   appends `_2`, `_3`, … with `--underscore-names`. Each renamed field
    ///   is reported. With
    ///   `--copy-actions`, a calculation naming another copied field is
    ///   pointed at that field's copy.
    /// * `--as-widgets` — every copied widget becomes another widget of the
    ///   field with the same name here. A radio button whose on-state is
    ///   taken gets a fresh one.
    ///
    /// With `--place` instead of `--page`/`--at`, each field lands on its
    /// own page: give one `--place PAGE:DX,DY` per field, in copy order, and
    /// that field moves DX,DY points from where it was copied onto that
    /// 1-based page. Anything the fields share is still pasted once.
    ///
    /// If any field is refused, nothing is written. Every disclosure is
    /// printed to stderr, once; one `name=` token per field goes to stdout.
    PasteFields {
        /// Input PDF — the document the fields are pasted INTO.
        input: PathBuf,
        /// The clip file written by `copy-fields`.
        #[arg(long)]
        clip: PathBuf,
        /// 1-based page number to place the fields on.
        #[arg(long, required_unless_present = "place", requires = "at")]
        page: Option<usize>,
        /// Where the selection's lower-left corner lands, `x,y` in PDF user
        /// space.
        #[arg(
            long,
            value_name = "X,Y",
            allow_hyphen_values = true,
            requires = "page"
        )]
        at: Option<String>,
        /// One field's 1-based page and offset in points from where it was
        /// copied; repeat once per field, in copy order.
        #[arg(
            long,
            value_name = "PAGE:DX,DY",
            allow_hyphen_values = true,
            conflicts_with_all = ["page", "at"]
        )]
        place: Vec<String>,
        /// Paste as NEW, INDEPENDENT fields.
        #[arg(long, conflicts_with = "as_widgets")]
        as_new: bool,
        /// Paste as more widgets of the same-named fields already here.
        #[arg(long)]
        as_widgets: bool,
        /// Also carry each field's VALUE (`--as-new` only).
        #[arg(long, requires = "as_new")]
        copy_value: bool,
        /// Also carry each field's ACTIONS (`--as-new` only). pdfcer never
        /// runs a script.
        #[arg(long, requires = "as_new")]
        copy_actions: bool,
        /// Reuse each copied field's accessibility name (`--as-new` only).
        #[arg(long, conflicts_with = "no_tooltip", requires = "as_new")]
        carry_tooltip: bool,
        /// Explicitly decline accessibility names (`--as-new` only). One of
        /// `--carry-tooltip` / `--no-tooltip` is required with `--as-new`.
        #[arg(long, requires = "as_new")]
        no_tooltip: bool,
        /// The name for one copy (`--as-new` only); repeat once per field,
        /// in copy order. Each must be free here.
        #[arg(long = "name", value_name = "NAME", requires = "as_new")]
        names: Vec<String>,
        /// Rename a taken copied name with `_2`, `_3`, … instead of
        /// continuing its number (`--as-new` only).
        #[arg(long, requires = "as_new", conflicts_with = "names")]
        underscore_names: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the paste reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Copy whole pages** to a clipboard file, and with `--cut` remove them
    /// too (`Pass 171.0`).
    ///
    /// THE CLIP IS A PDF. Not a private payload — a real, openable document
    /// containing exactly the copied pages. Open it, mail it, or hand it to
    /// `page-paste`.
    ///
    /// Everything the pages reach travels: content, resources, fonts, images,
    /// annotations, and the form fields whose widgets are ENTIRELY on the
    /// copied pages. A field straddling a copied and an uncopied page is
    /// dropped and counted, because half a field is not a field.
    ///
    /// Document-level structures do not: the outline, named destinations,
    /// page labels, optional-content groups. `page-paste` reports what that
    /// cost on arrival, because it is the destination that decides the damage.
    PageCopy {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page numbers to copy, comma-separated (`1,3,5`).
        #[arg(long, value_name = "N,N,N")]
        pages: String,
        /// Where to write the clip — a PDF.
        #[arg(long)]
        clip: PathBuf,
        /// Also remove the copied pages, writing the result here — CUT.
        ///
        /// The copy runs first, so a page set that cannot be carried is
        /// refused with nothing deleted. REFUSED when it would remove every
        /// page: a document with no pages is not a document, and the failure
        /// would not be an error but a file that opens to nothing.
        #[arg(long, value_name = "OUTPUT.pdf")]
        cut: Option<PathBuf>,
        /// Save mode for `--cut`.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Paste whole pages** from a clipboard file into a document
    /// (`Pass 171.0`).
    ///
    /// Form fields whose boxes are all on the pasted pages come with them and
    /// stay fillable (fields_carried); one whose name is already used here is
    /// renamed with a numeric suffix (fields_renamed).
    ///
    /// READ THE COUNTERS. Two of them are invisible in the result.
    ///
    /// orphaned_widgets is the one that bites: a field with boxes on pages
    /// that were not pasted is not copied (fields_split), but its pasted
    /// boxes still arrive. They draw like fields and nothing can fill them.
    /// orphaned_unrecoverable is the subset that cannot even be adopted into
    /// a field afterwards, because the box carries no name or type of its
    /// own.
    PagePaste {
        /// Input PDF — the document the pages are pasted INTO.
        input: PathBuf,
        /// The clip file written by `page-copy`.
        #[arg(long)]
        clip: PathBuf,
        /// Where to put them: `start`, `end`, `before:N` or `after:N`
        /// (1-based).
        #[arg(long, default_value = "end")]
        at: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Copy a bookmark and everything under it** to a clipboard file, and
    /// with `--cut` remove it too (`Pass 172.0`).
    ///
    /// ACROBAT CANNOT DO THIS BETWEEN TWO FILES AT ALL. Adobe's own
    /// documentation says bookmarks "can't be copied directly … from one file
    /// to another"; it offers cut and paste within a document and nothing
    /// between two.
    ///
    /// The clip carries the whole subtree — titles, destinations INCLUDING
    /// the zoom and scroll position, open state, colour and style flags.
    ///
    /// Use `list-outline` to find the object number of the bookmark to copy.
    BookmarkCopy {
        /// Input PDF.
        input: PathBuf,
        /// The bookmark's object number, as `list-outline` prints it.
        #[arg(long, value_name = "N")]
        item: u32,
        /// Where to write the clip.
        #[arg(long)]
        clip: PathBuf,
        /// Also remove the bookmark and its descendants, writing the result
        /// here — CUT. The copy runs first, so a subtree that cannot be
        /// carried is refused with nothing deleted.
        #[arg(long, value_name = "OUTPUT.pdf")]
        cut: Option<PathBuf>,
        /// Save mode for `--cut`.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Paste a bookmark subtree** from a clipboard file (`Pass 172.0`).
    ///
    /// A DESTINATION NAMING A PAGE THIS DOCUMENT DOES NOT HAVE IS DROPPED,
    /// not clamped to the last page. A bookmark that navigates confidently to
    /// the wrong place is worse than one that plainly does not navigate, and
    /// §12.3.3 permits an item with no destination. The count is printed.
    BookmarkPaste {
        /// Input PDF — the document the bookmarks are pasted INTO.
        input: PathBuf,
        /// The clip file written by `bookmark-copy`.
        #[arg(long)]
        clip: PathBuf,
        /// Become the last child of this bookmark's object number. Omit for a
        /// top-level bookmark.
        #[arg(long, value_name = "N")]
        under: Option<u32>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Author a new check box (ISO 32000-1 §12.7.4.2).
    ///
    /// Both appearance states are written at creation, so the box is
    /// immediately usable by `set-button-state` and immediately correct in a
    /// viewer — there is no `/NeedAppearances` fallback involved.
    AddCheckBox {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name — also how `fill-field` and
        /// `list-fields` refer to it.
        ///
        /// A PERIOD SEPARATES LEVELS (§12.7.3.2): `Personal.Address.Zip`
        /// creates the group `Personal`, the group `Personal.Address`, and
        /// the field `Zip` inside it — reusing any of those that already
        /// exist. A name segment may not itself contain a period, so a
        /// leading, trailing or doubled one is refused rather than guessed at.
        ///
        /// REUSING AN EXISTING NAME OF THE SAME TYPE MERGES: a second widget
        /// is attached to the same field rather than a second field created.
        /// One value, two places to see and edit it — which is how a check box
        /// appears on every page of a form. A different type under the same
        /// name is refused, and so is a name that belongs to a group.
        #[arg(long)]
        name: String,
        /// 1-based page number to place the box on.
        #[arg(long)]
        page: usize,
        /// The field rectangle in PDF user space, `llx,lly,urx,ury`.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// The ON state's name — the value this box exports when ticked.
        ///
        /// `Off` is reserved for the unticked state (§12.7.4.2.3) and is
        /// refused here. Override it when the form's submitted data needs a
        /// particular value, e.g. `--on-state Red`.
        #[arg(long, default_value = "Yes")]
        on_state: String,
        /// Create the box already ticked.
        #[arg(long)]
        checked: bool,
        /// `/TU`, the accessibility name a screen reader announces.
        #[arg(long)]
        tooltip: Option<String>,
        /// Explicitly DECLINE an accessibility name.
        ///
        /// Exactly one of `--tooltip` / `--no-tooltip` is required. Omitting
        /// both is an error, never a silent default: for a form field, `/TU`
        /// — not the tag tree — is what a screen reader announces, so a
        /// missing one is invisible to the person creating the field and
        /// load-bearing for the person who cannot see the form. Declining is
        /// a legitimate answer; it just has to be an ANSWER, and it is
        /// reported back in the operation's disclosures.
        #[arg(long, conflicts_with = "tooltip")]
        no_tooltip: bool,
        /// Mark the field read-only (`/Ff` bit 1).
        #[arg(long)]
        read_only: bool,
        /// Mark the field required at submit time (`/Ff` bit 2).
        #[arg(long)]
        required: bool,
        /// Pre-fill this field's properties from an existing field.
        ///
        /// Copies only NON-BOOLEAN, TYPE-MATCHED data — `--max-len` for a
        /// text field, the option list for a choice field, the on-state for
        /// a check box. A radio template copies nothing.
        ///
        /// Yes/no properties are never copied, and that is deliberate: these
        /// are presence flags, so a copied `--multiline` could be added but
        /// never turned off, and a single-line field could not be made from
        /// a multiline template. The accessibility name is never copied
        /// either — deciding it is the whole point of requiring
        /// `--tooltip`/`--no-tooltip`, and inheriting someone else's answer
        /// is not deciding.
        ///
        /// Anything given explicitly wins; this only fills gaps. When the
        /// template contributes nothing, it says so rather than silently
        /// doing nothing.
        #[arg(long, value_name = "FIELD")]
        defaults_from: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the add reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
        /// Border line style (§12.5.4 Table 166).
        #[arg(long, value_enum, default_value_t = BorderArg::Solid)]
        border: BorderArg,
        /// Border width in points. Zero means no border.
        #[arg(long, default_value_t = 1.0)]
        border_width: f64,
        /// `/MK` `/BG` -- the widget's BACKGROUND (fill) colour, PAINTED
        /// into the appearance at creation, not merely recorded.
        ///
        /// Accepts `none` (Table 189's empty array, which STATES no colour
        /// and is not the same as the key being absent), one number for
        /// DeviceGray, three for DeviceRGB or four for DeviceCMYK, comma
        /// separated, each 0-1. CMYK is written as CMYK, never converted.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        background: Option<String>,
        /// `/MK` `/BC` -- the widget's BORDER COLOUR, painted into the
        /// appearance at creation. Same spelling as `--background`; `none`
        /// leaves a text or choice field with no frame.
        ///
        /// Not `--border` or `--border-width`, which are `/BS` (Table 166) --
        /// the border's style and width. Different dictionaries.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        border_color: Option<String>,
        /// Where the widget is visible (§12.5.3 Table 165).
        #[arg(long, value_enum, default_value_t = VisibilityArg::Visible)]
        visibility: VisibilityArg,
        /// Which glyph the box draws when ON: check, cross, star, circle,
        /// square or diamond. Default `check`.
        ///
        /// These are Acrobat's six. pdfcer draws each as VECTOR ARTWORK and
        /// also records the choice in `/MK /CA` as the ZapfDingbats character
        /// Acrobat stores, so another editor reads back which style you
        /// picked.
        ///
        /// Drawing rather than setting a ZapfDingbats font is deliberate:
        /// Acrobat's own appearance depends on resolving that font at display
        /// time and has a long-standing bug failing to, leaving the box
        /// blank. Paths need no font and no substitution.
        #[arg(long, value_name = "check|cross|star|circle|square|diamond")]
        check_style: Option<String>,
    },

    /// Author one member of a radio group (ISO 32000-1 §12.7.4.2.1).
    ///
    /// ONE CALL PER MEMBER, not per group. Repeat with the same `--name` and
    /// a different `--export-value` to build the group up; the second call
    /// merges a widget into the field the first created, exactly as a check
    /// box repeated across pages does. There is no `add-radio-group` verb,
    /// because there is no moment at which pdfcer could know you were
    /// finished — a one-member group is a legitimate intermediate state.
    ///
    /// Both appearance states are written per member, so the group is
    /// immediately usable by `set-button-state` and correct in a viewer.
    AddRadioButton {
        /// Input PDF.
        input: PathBuf,
        /// The GROUP's fully-qualified name — shared by every member, and how
        /// `set-button-state` and `list-fields` refer to it.
        ///
        /// A PERIOD SEPARATES LEVELS (§12.7.3.2): `Personal.Contact.Method`
        /// creates the groups `Personal` and `Personal.Contact` and the field
        /// `Method` inside it — reusing any that already exist.
        ///
        /// REUSING THIS NAME IS HOW A GROUP IS BUILT: each call adds a member.
        /// A check box or a text field under the same name is refused — a
        /// check box and a radio are both `/FT /Btn` and would otherwise
        /// merge into one field whose widgets disagree about whether they
        /// toggle independently or exclusively.
        #[arg(long)]
        name: String,
        /// 1-based page number to place this member on.
        ///
        /// Members may sit on DIFFERENT pages; the group is one field
        /// regardless.
        #[arg(long)]
        page: usize,
        /// This member's rectangle in PDF user space, `llx,lly,urx,ury`.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// This member's export value — its identity within the group.
        ///
        /// It is simultaneously the `/AP /N` key, the `/AS` when this member
        /// is chosen, and the `/V` the group takes (§12.7.4.2.1). Members are
        /// told apart by it and nothing else, so two members may not share
        /// one unless `--radios-in-unison` says they select together.
        ///
        /// `Off` is reserved for the unselected state (§12.7.4.2.3).
        #[arg(long)]
        export_value: String,
        /// Make this member the group's initial selection.
        #[arg(long)]
        selected: bool,
        /// `/TU`, the accessibility name a screen reader announces.
        #[arg(long)]
        tooltip: Option<String>,
        /// Explicitly DECLINE an accessibility name.
        ///
        /// Exactly one of `--tooltip` / `--no-tooltip` is required.
        #[arg(long, conflicts_with = "tooltip")]
        no_tooltip: bool,
        /// `/Ff` bit 15 — once a member is chosen, clicking it again does not
        /// clear the group.
        ///
        /// Only the call that CREATES the group decides this; a later member
        /// passing a different value is told its flag was ignored rather than
        /// silently rewriting how the existing members behave.
        #[arg(long)]
        no_toggle_to_off: bool,
        /// `/Ff` bit 26 — members sharing an export value turn on together.
        ///
        /// This is also what permits a duplicate `--export-value`, which is
        /// otherwise refused. Only the creating call decides it.
        #[arg(long)]
        radios_in_unison: bool,
        /// Mark the field read-only (`/Ff` bit 1).
        #[arg(long)]
        read_only: bool,
        /// Mark the field required at submit time (`/Ff` bit 2).
        #[arg(long)]
        required: bool,
        /// Pre-fill this field's properties from an existing field.
        ///
        /// Copies only NON-BOOLEAN, TYPE-MATCHED data — `--max-len` for a
        /// text field, the option list for a choice field, the on-state for
        /// a check box. A radio template copies nothing.
        ///
        /// Yes/no properties are never copied, and that is deliberate: these
        /// are presence flags, so a copied `--multiline` could be added but
        /// never turned off, and a single-line field could not be made from
        /// a multiline template. The accessibility name is never copied
        /// either — deciding it is the whole point of requiring
        /// `--tooltip`/`--no-tooltip`, and inheriting someone else's answer
        /// is not deciding.
        ///
        /// Anything given explicitly wins; this only fills gaps. When the
        /// template contributes nothing, it says so rather than silently
        /// doing nothing.
        #[arg(long, value_name = "FIELD")]
        defaults_from: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the add reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
        /// Border line style (§12.5.4 Table 166).
        #[arg(long, value_enum, default_value_t = BorderArg::Solid)]
        border: BorderArg,
        /// Border width in points. Zero means no border.
        #[arg(long, default_value_t = 1.0)]
        border_width: f64,
        /// `/MK` `/BG` -- the widget's BACKGROUND (fill) colour, PAINTED
        /// into the appearance at creation, not merely recorded.
        ///
        /// Accepts `none` (Table 189's empty array, which STATES no colour
        /// and is not the same as the key being absent), one number for
        /// DeviceGray, three for DeviceRGB or four for DeviceCMYK, comma
        /// separated, each 0-1. CMYK is written as CMYK, never converted.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        background: Option<String>,
        /// `/MK` `/BC` -- the widget's BORDER COLOUR, painted into the
        /// appearance at creation. Same spelling as `--background`; `none`
        /// leaves a text or choice field with no frame.
        ///
        /// Not `--border` or `--border-width`, which are `/BS` (Table 166) --
        /// the border's style and width. Different dictionaries.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        border_color: Option<String>,
        /// Where the widget is visible (§12.5.3 Table 165).
        #[arg(long, value_enum, default_value_t = VisibilityArg::Visible)]
        visibility: VisibilityArg,
        /// The mark drawn inside the ring when this member is chosen: check,
        /// cross, star, circle, square or diamond. Default `circle`, the
        /// centre dot.
        ///
        /// Any style but `circle` is recorded in `/MK /CA`, as
        /// `add-check-box --check-style` does, so a resize redraws it.
        #[arg(long, value_name = "check|cross|star|circle|square|diamond")]
        check_style: Option<String>,
    },

    /// Delete a form field entirely (ISO 32000-1 §12.7.3).
    ///
    /// Removes every widget from its page, the field dictionary, its
    /// `/AcroForm /Fields` registration, and any grouping node left childless
    /// — a named node owning nothing still occupies its slot in the
    /// fully-qualified-name space and would refuse a later field wanting the
    /// name.
    ///
    /// To remove ONE member of a radio group rather than the group, use
    /// `delete-widget`.
    DeleteField {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the deletion reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Delete a grouping node and every field beneath it** (§12.7.3.2).
    ///
    /// `delete-field` names ONE terminal. This names an interior node of the
    /// field tree — `Personal`, not `Personal.Name` — and removes the whole
    /// subtree: every terminal under it however deep, all their widgets, and
    /// the intermediate nodes themselves.
    ///
    /// **It removes fields you did not name**, which is why it will not run
    /// without `--yes`. Run it without that flag first: it prints exactly
    /// which terminals would go and exits without writing. That listing is
    /// the point of the command — a subtree is precisely the thing an
    /// operator cannot see the inside of before deleting it.
    ///
    /// A terminal field's name is REFUSED here rather than quietly treated
    /// as a one-field delete: the two commands remove different amounts, and
    /// guessing which you meant is how a mistyped name becomes silent data
    /// loss. Use `delete-field` for a terminal.
    DeleteFieldGroup {
        /// Input PDF.
        input: PathBuf,
        /// The grouping node's fully-qualified name — the dotted prefix
        /// `list-fields` shows on the terminals beneath it.
        #[arg(long)]
        name: String,
        /// Output path. Not written unless `--yes` is given.
        #[arg(short, long)]
        output: PathBuf,
        /// Actually perform the deletion. Without it, the affected fields
        /// are listed and nothing is written.
        #[arg(long)]
        yes: bool,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the deletion reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Rename a form field** (ISO 32000-1 §12.7.3.2).
    ///
    /// `--to` is a **partial** name — the one path segment this field
    /// contributes — not a fully-qualified one. Renaming `Address.City` to
    /// `Town` gives `Address.Town`; the field keeps its place in the tree,
    /// and this verb deliberately cannot re-parent it.
    ///
    /// RENAMING A GROUP RENAMES EVERYTHING UNDER IT. §12.7.3.2 builds a
    /// fully-qualified name by appending each node's partial name walking
    /// down, so renaming `Address` re-derives `Address.City` as
    /// `Location.City` — without writing to `City` at all. The output line
    /// reports `descendants_renamed` for exactly this reason: a one-field
    /// request can rename six. Button actions naming any of them are
    /// REPAIRED and counted (`action_targets_retargeted`); an FDF or a
    /// JavaScript naming them is not, and stops matching.
    ///
    /// A rename onto a name something else already holds is REFUSED, not
    /// merged — unlike `add-*`, which merges a same-type name because the
    /// caller asked for a field of that name. Here they asked for an
    /// existing field to take a new one, and fusing two identities is not
    /// something the request describes.
    RenameField {
        /// Input PDF.
        input: PathBuf,
        /// The field's current fully-qualified name, as `list-fields`
        /// reports it.
        #[arg(long)]
        name: String,
        /// The new PARTIAL name — one segment, no periods.
        #[arg(long = "to")]
        to: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the rename reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Write a note onto an annotation that already exists** —
    /// `/Contents`, and optionally `/T` (author) and `/M` (date).
    ///
    /// The counterpart of `set-markup-style`, which does this shape for
    /// colour, width and opacity.
    ///
    /// # Why this exists
    ///
    /// A note could previously only be written at the moment an annotation
    /// was CREATED (`annotate --note`), and a geometric markup has no
    /// text-entry moment: a cloud or a highlight is authored from geometry
    /// alone. Commenting a shape you already drew, or fixing a typo in a
    /// comment, had no route at all.
    ///
    /// # What it leaves alone
    ///
    /// Omitting `--note-author` or `--note-date` leaves any existing author
    /// and date UNTOUCHED. Correcting a typo does not un-sign a comment.
    /// Use `--clear` to remove all three.
    ///
    /// The previous note text is PRINTED when this replaces one — those
    /// words leave no trace on the page, unlike a restyle where the shape
    /// still shows.
    SetMarkupNote {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED — the `index=`
        /// value `list-annotations` prints.
        #[arg(long)]
        index: usize,
        /// The note text (`/Contents`). Required unless `--clear`.
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// Author (`/T`). Omit to leave any existing author alone.
        #[arg(long, value_name = "NAME")]
        note_author: Option<String>,
        /// Modification date (`/M`) as a §7.9.4 string, e.g.
        /// `D:20260828120000Z`. Omit to leave any existing date alone —
        /// pdfcer does not read a clock, deliberately.
        #[arg(long, value_name = "D:YYYYMMDDHHmmSSZ")]
        note_date: Option<String>,
        /// Remove the note entirely — `/Contents`, `/T` and `/M`.
        ///
        /// A distinct act from an empty `--note ""`: an empty comment is a
        /// comment, and the saved bytes tell the two apart.
        #[arg(long, conflicts_with_all = ["note", "note_author", "note_date"])]
        clear: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Fade any annotation** — set or remove its constant opacity `/CA`
    /// (ISO 32000-2 §12.5.2 Table 166).
    ///
    /// Works on every annotation type, including notes, stamps, carets,
    /// attachments, sounds, media and links. Only the dictionary changes; the
    /// annotation's drawing is not redrawn. A value outside 0 to 1 is clamped
    /// and the clamp is reported.
    SetAnnotOpacity {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED.
        #[arg(long)]
        index: usize,
        /// Opacity from 0 (invisible) to 1 (opaque).
        #[arg(long, value_name = "ALPHA", required_unless_present = "clear")]
        opacity: Option<f64>,
        /// Remove `/CA`, making the annotation fully opaque.
        #[arg(long, conflicts_with = "opacity")]
        clear: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Recolour a caret, file attachment, sound or media mark** —
    /// writes `/C` and redraws its icon in the new colour.
    ///
    /// The icon name, the attached file or clip and every other entry are
    /// kept. An icon another program drew is refused (exit 9) unless
    /// `--redraw-as-plain`, which replaces it with pdfcer's drawing.
    SetMarkerColor {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED.
        #[arg(long)]
        index: usize,
        /// Colour as `RRGGBB` hex.
        #[arg(long, value_name = "RRGGBB")]
        color: String,
        /// Redraw an icon another program drew, instead of refusing.
        #[arg(long)]
        redraw_as_plain: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Re-span a highlight, underline, strike-out or squiggly** — replace
    /// its `/QuadPoints` so it covers different text, and re-bake its
    /// appearance (ISO 32000-1 §12.5.6.10).
    ///
    /// Colour, opacity, the comment, replies and the object id are kept.
    /// Give the new coverage as `--quads` (one quad per line of text, the
    /// boxes `find-text` reports suit `--rect`) or `--rect` for one quad. A
    /// locked annotation (`/F` bit 8) is refused.
    RespanMarkup {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED.
        #[arg(long)]
        index: usize,
        /// New quads `x1,y1,…,x8,y8 ; …` in points, each corner order
        /// upper-left, upper-right, lower-left, lower-right.
        #[arg(long, conflicts_with = "rect", allow_hyphen_values = true)]
        quads: Option<String>,
        /// One quad covering `llx,lly,urx,ury`.
        #[arg(long, allow_hyphen_values = true)]
        rect: Option<String>,
        /// A `/M` modification date to stamp, verbatim (e.g.
        /// `D:20261007120000Z`). Without it `/M` is left as it was.
        #[arg(long)]
        modified: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Replace an image's pixels** with another picture file, keeping
    /// where it is drawn, its size, rotation and stacking order.
    ///
    /// `--object` is the 0-based index `object-list` prints. The new picture
    /// fills the old image's area: by default it keeps its own shape and is
    /// centred in that area; `--stretch` fills the area exactly. Only this
    /// placement changes; the old image stays in the file (an incremental
    /// save keeps its bytes; `redact-apply` removes content).
    ReplaceImage {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long)]
        page: usize,
        /// 0-based page object index of the image to replace.
        #[arg(long)]
        object: usize,
        /// The new picture: PNG, JPEG, BMP, TIFF, GIF or JPEG XL.
        #[arg(long, value_name = "FILE")]
        image: PathBuf,
        /// Fill the old image's area exactly, distorting the new picture if
        /// its shape differs.
        #[arg(long)]
        stretch: bool,
        /// How the picture's samples are stored; as for `add-image`.
        #[arg(long, value_enum, default_value_t = CompressionArg::Passthrough)]
        compression: CompressionArg,
        /// Encoder quality for `--compression jpeg`, 1-100.
        #[arg(long, default_value_t = 85, value_parser = clap::value_parser!(u8).range(1..=100))]
        quality: u8,
        /// Memory one image may use while it is imported, for this run
        /// only: `8gib`, `512mb`, `1073741824`, or `auto`.
        ///
        /// `auto` (the default, also the `max_image_memory` setting's
        /// default) is half this machine's physical memory. A picture whose
        /// decoded samples plus their re-encoded stream would need more is
        /// refused before the document is touched. The `max_image_pixels`
        /// setting, when on, also applies.
        #[arg(long, value_name = "SIZE")]
        max_image_memory: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Straighten scanned pages**: measure each page's skew and rotate its
    /// scan image to correct it.
    ///
    /// On each page in `--pages` the largest image is taken as the scan
    /// (or `--object`, the 0-based index `object-list` prints). Its skew is
    /// measured from the lines of text and rules in it; a page whose skew is
    /// below `--min-angle`, or measured with confidence below
    /// `--min-confidence`, is left alone. A corrected image is a new image
    /// of the same size, drawn in the same place and stored as
    /// `--encoding` says; the uncovered corners take the scan's background
    /// colour. The old image is deleted when nothing else draws it.
    /// Without `--output` or `--in-place` nothing is written: each page's
    /// measurement is printed and the command stops (a dry run).
    ///
    /// One line per page: `page N object I: skew=+1.20 confidence=0.84:
    /// corrected ...` or `... skipped (reason)`; a corrected line shows the
    /// old and new stream sizes. Re-encoding a JPEG is lossy, and a note on
    /// standard error says so with the quality used. Refused, with exit
    /// code 9: inline images, and images with a soft mask or mask.
    Deskew {
        /// Input PDF.
        input: PathBuf,
        /// Pages to straighten: `all`, or a list like `1,3-5`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// 0-based page object index of the image, on every page listed,
        /// instead of each page's largest image.
        #[arg(long)]
        object: Option<usize>,
        /// Rotate by this many degrees instead of measuring: positive
        /// straightens content that rises to the right.
        #[arg(long, allow_hyphen_values = true)]
        angle: Option<f64>,
        /// Leave pages measured as skewed by less than this, in degrees.
        #[arg(long, default_value_t = 0.05)]
        min_angle: f64,
        /// Leave pages whose measurement confidence (0 to 1) is below this.
        #[arg(long, default_value_t = 0.2)]
        min_confidence: f64,
        /// How the straightened image is stored.
        #[arg(long, value_enum, default_value_t = DeskewEncodingArg::SameFamily)]
        encoding: DeskewEncodingArg,
        /// JPEG quality for `--encoding dct`, 1-100.
        #[arg(long, default_value_t = 90, value_parser = clap::value_parser!(u8).range(1..=100))]
        quality: u8,
        /// Output path. Without it, only report (dry run).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Enlarge scanned pictures**: resample each page's scan image to
    /// more pixels, keeping its colour space and bit depth.
    ///
    /// On each page in `--pages` the largest image is taken as the scan
    /// (or `--object`, the 0-based index `object-list` prints). It is
    /// replaced by a new, losslessly compressed image `--factor` times as
    /// many pixels on each side, drawn at the same place and size, so the
    /// page looks the same size. Every colour channel is interpolated; a
    /// black-and-white scan stays black-and-white, and an indexed-colour
    /// image copies its nearest pixel. No detail is added: this helps a
    /// reader or recogniser that needs more pixels, and costs file size.
    /// Without `--output` or `--in-place` nothing is written: each page's
    /// chosen image is printed and the command stops (a dry run).
    ///
    /// One line per page: `page N object I: 1240x1754 -> 2480x3508:
    /// enlarged image_obj= replaced= stream_bytes=A->B` or `... skipped
    /// (reason)`. Refused, with exit code 9 when `--object` names it:
    /// inline images, images with a soft mask or mask, and results over
    /// 134217728 pixels.
    UpscaleImages {
        /// Input PDF.
        input: PathBuf,
        /// Pages to enlarge: `all`, or a list like `1,3-5`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// 0-based page object index of the image, on every page listed,
        /// instead of each page's largest image.
        #[arg(long)]
        object: Option<usize>,
        /// How many times more pixels on each side, above 1 and at most 4.
        #[arg(long, default_value_t = 2.0)]
        factor: f32,
        /// How the pixels are interpolated: `bicubic` (the default) or
        /// `lanczos`, sharper with more ringing.
        #[arg(long, value_name = "FILTER", default_value = "bicubic")]
        filter: pdfcer_core::ocr::upscale::UpscaleFilter,
        /// Output path. Without it, only report (dry run).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Add a link** — a `/Link` annotation over `--rect` that goes to a
    /// page, a named destination or a URI (ISO 32000-1 §12.5.6.5).
    ///
    /// Without `--border-width` the link is invisible (`/Border [0 0 0]`;
    /// the spec's default is a 1-point border). With one, a stroked
    /// appearance is baked so every viewer draws the same border.
    AddLink {
        /// Input PDF.
        input: PathBuf,
        /// Page to put the link on, 1-BASED.
        #[arg(long)]
        page: usize,
        /// Clickable area `llx,lly,urx,ury` in points.
        #[arg(long, allow_hyphen_values = true)]
        rect: String,
        /// Where the link goes.
        #[command(flatten)]
        target: LinkTargetFlags,
        /// An optional visible border.
        #[command(flatten)]
        border: LinkBorderFlags,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Re-target a link** — replace its `/Dest` or `/A` with a page, a
    /// named destination or a URI (ISO 32000-1 §12.5.6.5).
    ///
    /// The old action is removed whatever it was, and its type is printed
    /// (`replaced a /JavaScript action`). Area, border and object id are
    /// kept. A locked link (`/F` bit 8) is refused.
    SetLinkTarget {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED.
        #[arg(long)]
        index: usize,
        /// Where the link goes.
        #[command(flatten)]
        target: LinkTargetFlags,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Set or remove a link's border** — width, colour and dash, with a
    /// baked appearance; `--none` makes the link invisible
    /// (ISO 32000-1 §12.5.2 Table 164, §12.5.4).
    ///
    /// Any existing appearance is replaced; the output says so. The
    /// target is kept. A locked link is refused.
    SetLinkBorder {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED.
        #[arg(long)]
        index: usize,
        /// Remove the border: `/Border [0 0 0]` and no appearance.
        #[arg(long)]
        none: bool,
        /// The new border.
        #[command(flatten)]
        border: LinkBorderFlags,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Restyle a sticky note, stamp or text box** — its icon and/or its
    /// colour (ISO 32000-1 §12.5.6.4, §12.5.2 Table 164).
    ///
    /// THE VERB `set-markup-style` CANNOT REACH THESE SUBTYPES. That one
    /// reads through the geometric spec model, which has no `/Text` arm and
    /// says so by name. Without this verb the only route to a different
    /// icon would be to delete the note and place another, losing its `/M`,
    /// its object identity and any reply hung off it.
    ///
    /// The appearance is REGENERATED, because pdfcer paints from `/AP` or
    /// not at all — writing `/Name` alone would leave the note drawing its
    /// old icon while the dictionary claimed otherwise.
    ///
    /// `--icon` is refused by name on anything but a `/Text`: a stamp's face
    /// comes from its own vocabulary and a text box has no icon.
    SetTextAnnotStyle {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED.
        #[arg(long)]
        index: usize,
        /// The style to apply.
        #[command(flatten)]
        style: TextAnnotStyleFlags,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Set a review status on a comment** — `/State` + `/StateModel`
    /// (ISO 32000-1 §12.5.6.3, Table 171).
    ///
    /// THE STATUS IS NOT WRITTEN ONTO THE COMMENT. §12.5.6.3 puts it on a
    /// SEPARATE text annotation that points back through `/IRT`, and says
    /// so with a `shall` — so this creates an annotation and leaves the one
    /// you named untouched.
    ///
    /// A SECOND STATUS BY THE SAME AUTHOR CHAINS ONTO THEIR FIRST, not onto
    /// the comment: "Additional state changes shall be made by adding text
    /// annotations in reply to the previous reply for a given user." The
    /// printed `attached_to=` says which annotation this one replied to,
    /// because the wrong shape is invisible in every viewer.
    ///
    /// pdfcer does NOT decide which of several statuses is "current". The
    /// standard says nothing about ordering or currency, `/M` is optional
    /// and empirically ties, so any resolver would be guessing.
    SetReviewState {
        /// Input PDF.
        input: PathBuf,
        /// Page of the annotation being reviewed, 1-BASED.
        #[arg(long)]
        page: usize,
        /// Index of the annotation being reviewed, 0-BASED.
        #[arg(long)]
        index: usize,
        /// The status. `marked`/`unmarked` are the Marked model; the rest
        /// are the Review model. `/StateModel` follows automatically.
        #[arg(long, value_enum)]
        state: ReviewStateArg,
        /// The reviewer's name (`/T`). Required: §12.5.6.3 makes the
        /// per-user chain the structure, so a status with no owner has
        /// nowhere to chain.
        #[arg(long, value_name = "NAME")]
        author: String,
        /// The status's `/M` date, verbatim.
        #[arg(long, value_name = "D:YYYYMMDDHHMMSS")]
        note_date: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Reply to a comment** — a `/Text` annotation carrying `/IRT` and
    /// `/RT /R` (ISO 32000-1 §12.5.6.2, Table 170).
    ///
    /// A thread can be CONTINUED, not merely read: this verb is what writes
    /// `/IRT` and `/RT`.
    ///
    /// The reply is placed at its parent's own rectangle, on its parent's
    /// page, and takes its parent's colour so a thread reads as one
    /// conversation. It arrives CLOSED; use `set-annotation-open` to change
    /// that.
    ///
    /// `--note-date` is yours to supply, as everywhere else — pdfcer reads
    /// no clock, so an omitted date means the key is not written rather
    /// than that "now" is invented.
    AddReply {
        /// Input PDF.
        input: PathBuf,
        /// Page of the annotation being replied to, 1-BASED.
        #[arg(long)]
        page: usize,
        /// Index of the annotation being replied to, 0-BASED.
        #[arg(long)]
        index: usize,
        /// The reply's text (`/Contents`).
        #[arg(long)]
        note: String,
        /// The reply's author (`/T`).
        #[arg(long, value_name = "NAME")]
        note_author: Option<String>,
        /// The reply's `/M` date, verbatim (`D:YYYYMMDDHHMMSS`).
        #[arg(long, value_name = "D:YYYYMMDDHHMMSS")]
        note_date: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Open or close an annotation's pop-up window** — `/Open`
    /// (ISO 32000-1 §12.5.6.4 Table 172, §12.5.6.14 Table 183).
    ///
    /// WRITES BOTH THE ANNOTATION AND ITS `/Popup` COMPANION, as one undo
    /// entry. Table 170 gives geometric markup no `/Open` of its own, so a
    /// square's window state lives only on the companion, and a verb that
    /// wrote one of the two would leave them disagreeing.
    ///
    /// `list-annotations` prints this key as
    /// `open=1|0|none`, where `none` means the file carries no such key —
    /// a different fact from `0`, and the reason the reported value has
    /// three states.
    ///
    /// IT DOES NOT CREATE A `/Popup`. An annotation without one has no
    /// window to open, and choosing that companion's rectangle would be
    /// authoring rather than a state change. Such a call is a reported
    /// no-op, not a refusal, so a script can pass a whole page's
    /// annotations without first filtering by subtype.
    SetAnnotationOpen {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED — the `index=`
        /// value `list-annotations` prints.
        #[arg(long)]
        index: usize,
        /// Open the window. Pass `--open false` to close it.
        #[arg(long, action = clap::ArgAction::Set)]
        open: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Set an annotation's display flags** (`/F`, ISO 32000-1 §12.5.3
    /// Table 165) — hide it, stop it printing, or LOCK it.
    ///
    /// # The whole word, not one bit at a time
    ///
    /// Table 165's bits interact: `--no-view` with `--print` means *prints
    /// but is not on screen*, which an operator reaches deliberately. So this
    /// takes the complete set and writes it, rather than toggling one bit and
    /// leaving the rest — a sequence of individually-sensible toggles can
    /// build a state nobody intended. `list-annotations` prints the current
    /// word as `flags=0x…`; pass the flags you want the annotation to END
    /// with.
    ///
    /// # Locked, and why you can still unlock
    ///
    /// `--locked` is the flag Table 165 bit 8 defines: pdfcer's own move,
    /// resize, rotate and restyle verbs refuse a Locked annotation. Clearing
    /// it here is deliberately allowed — a lock you could only undo in
    /// another application would be a one-way door.
    ///
    /// **`--locked-contents` is a DIFFERENT flag** (bit 10) and guards the
    /// annotation's text, not its geometry. It does not stop a move.
    ///
    /// # Refuses a form widget by name
    ///
    /// A widget's visibility belongs to `edit-widget --visibility`, whose
    /// four combinations cannot express a contradictory pair. Two writers of
    /// one key with different vocabularies is how a field ends up in a state
    /// its own editor cannot describe.
    SetAnnotationFlags {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED — the `index=` value
        /// `list-annotations` prints.
        #[arg(long)]
        index: usize,
        /// Bit 1 — the annotation is not displayed or printed at all.
        #[arg(long)]
        invisible: bool,
        /// Bit 2 — hidden: not displayed, not printed, not interactive.
        #[arg(long)]
        hidden: bool,
        /// Bit 3 — print the annotation. Most authored markup wants this.
        #[arg(long)]
        print: bool,
        /// Bit 4 — do not scale the annotation with the page zoom.
        #[arg(long)]
        no_zoom: bool,
        /// Bit 5 — do not rotate the annotation with the page.
        #[arg(long)]
        no_rotate: bool,
        /// Bit 6 — do not display on screen (may still print).
        #[arg(long)]
        no_view: bool,
        /// Bit 8 — LOCKED: pdfcer's move, resize, rotate and restyle verbs
        /// refuse it. Omit the flag to clear the lock.
        #[arg(long)]
        locked: bool,
        /// Bit 10 — LockedContents: guards the text, NOT the geometry. Does
        /// not stop a move.
        #[arg(long)]
        locked_contents: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Restyle an EXISTING markup annotation in place (ISO 32000-1
    /// §12.5.6), keeping its object identity.
    ///
    /// ADDRESSED BY `--page` + `--index`, the same pair
    /// `list-annotations` prints and `delete-annotation` takes.
    ///
    /// The appearance stream is **regenerated** from the annotation's own
    /// declared geometry, not just its `/C` — pdfcer paints from `/AP` or
    /// not at all, so setting the colour without redrawing would leave the
    /// change invisible. Anything the original appearance expressed that
    /// pdfcer does not model (an exotic arrowhead, say) is reported on stderr as it is dropped.
    ///
    /// Refuses, by name: a ce dimension (use `set-dimension-style`), a
    /// subtype pdfcer cannot author an appearance for (`FreeText`,
    /// `Stamp`, `Widget`, `Link`), an annotation whose geometry keys are
    /// missing, and a `Locked` annotation (§12.5.3 Table 165 bit 8).
    SetMarkupStyle {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED — the `index=`
        /// value `list-annotations` prints.
        #[arg(long)]
        index: usize,
        /// Stroke/border colour as `RRGGBB` hex, or `none` to remove it
        /// (§12.5.6 spells "no border" as an ABSENT `/C`, not as a
        /// colour). On a `/Line`, `/Ink`, `/PolyLine` or text markup the
        /// stroke is unconditional, so `none` there means black.
        #[arg(long, value_name = "RRGGBB|none")]
        color: Option<String>,
        /// Interior (fill) colour as `RRGGBB` hex, or `none` for a
        /// transparent interior. `Square`, `Circle` and `Polygon`; on a
        /// `Line` it fills the closed arrowheads.
        #[arg(long, value_name = "RRGGBB|none")]
        interior: Option<String>,
        /// Border width in points. On every subtype except `Square` and
        /// `Circle` this also moves `/Rect`, because the rectangle is
        /// derived from the geometry plus a margin containing the stroke.
        #[arg(long, value_name = "PT")]
        width: Option<f64>,
        /// Constant opacity `/CA`, 0.0–1.0 (§12.5.2), or `none` to
        /// remove the entry — which is fully opaque, and is a different
        /// fact about the file from an explicit `1.0`.
        #[arg(long, value_name = "0.0-1.0|none")]
        opacity: Option<String>,
        /// Border line style: a dash pattern as comma-separated point
        /// lengths (`4,2` = 4 on, 2 off; `3` = the Table 166 default), or
        /// `solid` to remove the dash.
        ///
        /// OMITTING THIS PRESERVES AN EXISTING DASH — a restyle that
        /// regenerated the appearance without one would silently solidify a
        /// dashed border, because `/AP` is what gets painted.
        ///
        /// Refused by name on a text markup, which has no border to dash.
        #[arg(long, value_name = "ON,OFF,...|solid")]
        dash: Option<String>,
        /// Cloudy border (`/BE << /S /C /I n >>`, ISO 32000-1 §12.5.4
        /// Table 167) at intensity `n`, a continuous value in `0..=2`; or
        /// `none` to make the border straight again.
        ///
        /// OMITTING THIS PRESERVES AN EXISTING CLOUD. `none` also removes a
        /// cloudy square's `/RD`, which only the cloud's bulge needed.
        ///
        /// `Square` and `Polygon` only; refused by name elsewhere.
        #[arg(long, value_name = "0-2|none")]
        cloud: Option<String>,
        /// Line endings `START,END`, each one of `none`, `square`, `circle`,
        /// `diamond`, `openarrow`, `closedarrow`, `butt`, `ropenarrow`,
        /// `rclosedarrow`, `slash` (`/LE`, ISO 32000-2 Table 179), or
        /// `open`/`closed` for short; or `none` alone to remove `/LE`.
        ///
        /// OMITTING THIS PRESERVES THE EXISTING ENDINGS. `Line` and
        /// `PolyLine` only; refused by name elsewhere.
        #[arg(long, value_name = "START,END|none")]
        line_endings: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the restyle reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Delete an annotation** — any subtype, addressed as `list-annotations`
    /// reports it (ISO 32000-1 §12.5.2).
    ///
    /// The general deletion verb. Before it, pdfcer could delete only the three
    /// annotation kinds that had a verb of their own (a redaction mark, a ce
    /// dimension, a form-field widget) — a highlight, a square, a stamp or a
    /// FreeText note, including ones pdfcer itself authored, could not be
    /// removed at all.
    ///
    /// ADDRESSED BY `--page` + `--index`, the exact pair `list-annotations`
    /// prints, so the two commands compose: list, read the index, delete it.
    /// `--page` is 1-based, `--index` is 0-based within that page's `/Annots`
    /// array — the same convention `list-annotations` uses on its own output,
    /// not a second one invented here.
    ///
    /// FOUR THINGS CAN HAPPEN BESIDES THE OBVIOUS ONE, and the output line
    /// reports each:
    ///
    /// - Its `/Popup` window goes with it. §12.5.6.14 says a pop-up "shall not
    ///   appear alone", so this is the spec's requirement, not tidying —
    ///   `popup_removed=1`.
    /// - Replies to it (`/IRT`) SURVIVE, with their now-dangling link removed
    ///   — `replies_orphaned=N`. They are somebody's text and you asked to
    ///   delete one annotation; deleting a thread is N deletions.
    /// - `/RT /Group` subordinates of it are counted separately
    ///   (`group_promoted=N`) because the consequence is worse: while the
    ///   primary existed a reader was instructed to IGNORE their own author
    ///   and note text in favour of its, so removing it makes several other
    ///   comments start displaying text that was previously suppressed.
    /// - Appearance streams go only if nothing else uses them
    ///   (`ap_removed=N`) — forty stamps sharing one "DRAFT" stream keep it.
    ///
    /// A `/Widget` is REFUSED, not deleted: use `delete-widget` for that one
    /// widget or `delete-field` for the whole field. Deleting it here would
    /// leave the field registered in `/AcroForm /Fields` with nothing on the
    /// page, and which of the two you meant is not something this verb may
    /// guess. A `/Redact` mark and a ce dimension ARE accepted and are routed
    /// to their own verbs, so their sidecar/review semantics still apply —
    /// `route=` says which ran.
    DeleteAnnotation {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-BASED — the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's `/Annots`, 0-BASED — the `index=` value
        /// `list-annotations` prints.
        #[arg(long)]
        index: usize,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the deletion reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Delete ONE widget of a form field (ISO 32000-1 §12.5.6.19).
    ///
    /// The usual case is dropping a member from a radio group, or one of the
    /// several places a check box appears across a form's pages.
    ///
    /// THREE THINGS CAN HAPPEN, and the output line says which:
    ///
    /// - Normally the widget goes and the field stays.
    /// - If the deleted widget held the field's VALUE, that value would name
    ///   a state no remaining widget can display, so it is cleared to `Off`
    ///   along with every survivor's appearance state — and
    ///   `selection_cleared=1` reports it.
    /// - If it was the LAST widget, the field goes too, exactly as
    ///   `delete-field` would.
    ///
    /// A group reduced to one member keeps its `/Kids` structure rather than
    /// collapsing back into a single merged dictionary: both shapes are
    /// legal, so the deletion does not rewrite object identities nobody asked
    /// it to change.
    DeleteWidget {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// Which widget to remove, numbered from 0 in the order
        /// `list-fields` reports the field's widgets.
        #[arg(long)]
        index: usize,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the deletion reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Move ONE radio button into another radio group (ISO 32000-1
    /// §12.7.4.2.3).
    ///
    /// The button keeps its object number and its place on the page; it
    /// joins `--into` as one undoable edit.
    ///
    /// - If `--into` already has a button exporting the same value, the moved
    ///   button gets the next free one (`Red` becomes `Red1`), reported as
    ///   `on_state=` and on stderr.
    /// - It shows selected only if `--into`'s value is its value.
    /// - If it was its group's last button, that group is removed
    ///   (`source_removed=1`); otherwise, if the group was selected on it,
    ///   the group becomes unselected.
    ///
    /// Both fields must be radio groups without an `/Opt` array.
    MoveWidgetToField {
        /// Input PDF.
        input: PathBuf,
        /// The radio group the button belongs to now, as `list-fields`
        /// reports it.
        #[arg(long)]
        name: String,
        /// Which of its buttons to move, numbered from 0 in `list-fields`
        /// order.
        #[arg(long)]
        index: usize,
        /// The radio group to move it into.
        #[arg(long)]
        into: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the move reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Set or clear a field's **format**, **validate** or **calculate**
    /// script -- `/AA` `/F`, `/V`, `/C` (`Pass 308.6`).
    ///
    /// ONE of `--format-*`, `--validate-range` or `--calculate` per run, or
    /// `--clear` with `--trigger` to remove one.
    ///
    /// There is NO way to pass arbitrary JavaScript, and that is the point:
    /// pdfcer authors only the helper calls it can also read back and
    /// describe. A script it cannot classify is a script it will not write.
    ///
    /// Only TEXT fields and COMBO (drop-down) choice fields carry these. A
    /// list box carries none of the three -- it is a `/Ch` like a combo box
    /// and Acrobat treats it differently.
    SetFieldScript {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// Number format: decimals,separator,negative,currency-style,symbol,prepend.
        ///
        /// Six values, comma separated, matching `AFNumber_Format`'s own
        /// argument order -- e.g. `2,0,0,0,$,true` for two decimals with a
        /// leading dollar sign. Writes the paired keystroke filter too.
        #[arg(long, value_name = "N,S,N,C,SYM,BOOL")]
        format_number: Option<String>,
        /// Percent format: decimals,separator.
        #[arg(long, value_name = "N,S")]
        format_percent: Option<String>,
        /// Date format by Acrobat's predefined index.
        #[arg(long, value_name = "INDEX")]
        format_date: Option<i64>,
        /// Date format by an explicit format string, e.g. `yyyy-mm-dd`.
        #[arg(long, value_name = "FORMAT")]
        format_date_string: Option<String>,
        /// Time format by Acrobat's predefined index.
        #[arg(long, value_name = "INDEX")]
        format_time: Option<i64>,
        /// Special format selector -- zip, zip+4, phone, social-security.
        #[arg(long, value_name = "SELECTOR")]
        format_special: Option<i64>,
        /// Validate against a numeric range: `MIN..MAX`, `MIN..` or `..MAX`.
        ///
        /// pdfcer DISCLOSES a range and never enforces it -- its fills are
        /// operator-reviewed. Writing one authors a
        /// constraint for other readers, which is what building a form for
        /// distribution means; it is not a promise pdfcer starts keeping.
        #[arg(long, value_name = "MIN..MAX")]
        validate_range: Option<String>,
        /// Calculate: `OP:field,field,...` where OP is SUM, AVG, PRD, MIN or
        /// MAX -- case sensitive, as Acrobat writes them.
        ///
        /// Also registers the field in the form's `/CO` calculation order,
        /// appended at the end. A calculation absent from `/CO` is one Acrobat
        /// will not run.
        #[arg(long, value_name = "OP:FIELDS")]
        calculate: Option<String>,
        /// REMOVE the script named by `--trigger`.
        #[arg(long, requires = "trigger")]
        clear: bool,
        /// Which script `--clear` removes: format, validate or calculate.
        ///
        /// Clearing a format removes its paired keystroke filter too.
        #[arg(long, value_name = "format|validate|calculate")]
        trigger: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Re-open the saved file and verify the undo entry round-trips.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Move a markup, link, redaction-mark, stamp or note annotation** by a
    /// delta in points (`Pass 149.0`).
    ///
    /// The move verb the annotation family did not have. `move-widget` covers
    /// form widgets and `dimension-*` covers ce dimensions; everything else —
    /// Ink, Square, Circle, Line, Polygon, PolyLine, the four text markups,
    /// FreeText, Text notes, Stamp, Link and unapplied Redact marks — had no
    /// way to move at all.
    ///
    /// # What moves, and the half that is easy to get wrong
    ///
    /// `/Rect`, and **every geometry key the annotation carries** — `/L`,
    /// `/Vertices`, `/InkList`, `/QuadPoints`, `/CL`. Those hold absolute
    /// page coordinates and are what any OTHER tool regenerates an appearance
    /// from, so moving `/Rect` alone would render in the new place and be
    /// reconstructed in the old one by the next viewer that rebuilt it.
    ///
    /// The appearance stream is **not rewritten**. ISO 32000-1 §12.5.5
    /// recomputes the placement matrix from the appearance `BBox` and the new
    /// `/Rect`, so a pure translation moves the artwork 1:1 for free — and an
    /// appearance pdfcer did not author survives the move intact. A move is
    /// not a restyle.
    ///
    /// # What is deliberately left, and reported
    ///
    /// `/RD` (rect differences) are inset DISTANCES, not coordinates;
    /// translating them would deform the annotation while claiming to move
    /// it. A `/Popup` is a separate annotation with its own placement
    /// (§12.5.6.14 leaves it to the reader) and is named in the report so you
    /// can move it too if you want it to follow.
    MoveAnnotation {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page the annotation is on.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Which annotation, numbered from 0 in `list-annotations` order.
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// Horizontal shift in points, positive to the right.
        #[arg(long, allow_negative_numbers = true)]
        dx: f64,
        /// Vertical shift in points, positive UP — PDF user space has its
        /// origin at the bottom-left corner (§8.3.2.3), not the top.
        #[arg(long, allow_negative_numbers = true)]
        dy: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Put a page's annotations in a new order** — its `/Annots` array,
    /// which is the paint order and, on nearly every page, the tab order.
    ///
    /// # What this is for
    ///
    /// A page with no `/Tabs` entry (ISO 32000-1 §7.7.3.3 Table 30, values
    /// in §12.5.1) states no tab order at all, and readers in practice fall
    /// back to the order of `/Annots`; under PDF 2.0's `/Tabs /A` (Table 31)
    /// that order is the stated one. So "tab through these fields in this
    /// order" is, at the file level, "arrange these references in this
    /// order" — and that is what this command does. No annotation is
    /// rewritten, recreated or re-registered: every widget keeps its object
    /// id, its field, its `/Parent` chain and its triggers. Cut-and-paste
    /// would have rebuilt them; this moves them.
    ///
    /// # Three things the standard makes follow the array, and do
    ///
    /// A `/TrapNet` annotation shall stay the last entry (§12.5.6.21) — it
    /// is held in place, and may be listed last or left out. A trap
    /// network's `/AnnotStates` shall stay index-parallel to `/Annots`
    /// (Table 366) — it is permuted alongside. A `/GoToE` target's integer
    /// `/A` is an index into this array (Table 202) — every one aimed at
    /// this page is re-indexed to the annotation's new position. Each is
    /// reported when it happens.
    ///
    /// # `--order`
    ///
    /// A comma-separated list of the page's annotation indices **in the
    /// order you want them**, numbered from 0 as `list-annotations` prints
    /// them — every index exactly once. `2,0,1` puts the third annotation
    /// first. A list that drops or repeats an index is refused, because that
    /// would be a delete or a duplicate wearing a reorder's name.
    ///
    /// # What is reported, and why
    ///
    /// The page's `/Tabs` value, because under `/R`, `/C` or `/S` a reader
    /// does not tab by array order at all and the order you arranged will
    /// not be the order it uses — the array is still reordered (paint order
    /// changed as asked), and the mismatch is said out loud rather than
    /// discovered by tabbing. Any non-widget that moved, because `/Annots`
    /// order is also which annotation draws on top where two overlap. And
    /// any entry that is a direct dictionary rather than an indirect object,
    /// which has no identity to name and stays where it was.
    ///
    /// `/Tabs` itself is **not** written. Stating the order in the file is a
    /// change to the page dictionary with its own standards consequences
    /// and is a separate act.
    ReorderAnnotations {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page whose annotations are being reordered.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// The new order as `list-annotations` indices, e.g. `2,0,1` — every
        /// annotation on the page exactly once.
        #[arg(long)]
        order: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **State a page's tab order** — write or remove its `/Tabs` entry.
    ///
    /// `--tabs` is `R` (row), `C` (column), `S` (structure tree), `A`
    /// (annotation-array order) or `W` (widgets first, in array order), or
    /// `none` to remove the entry. `A` and `W` are PDF 2.0 values and are
    /// refused in an older file. `W`'s order after the widgets is contested
    /// inside ISO 32000-2 itself; pdfcer reads it as array order.
    ///
    /// A file that declares PDF/UA is held to it: PDF/UA-1 permits only `S`
    /// on a page with annotations, PDF/UA-2 permits `A`, `W` or `S`. A value
    /// that would break the declared conformance is refused, exit 1.
    ///
    /// Only the one page's dictionary changes; `/Tabs` is not inherited. The
    /// value the page had before is printed as `was=`. Writing the value the
    /// page already has changes nothing and records nothing.
    SetPageTabs {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page whose tab order is stated.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// `R`, `C`, `S`, `A`, `W`, or `none` to remove the entry.
        #[arg(long, value_parser = ["R", "C", "S", "A", "W", "none"])]
        tabs: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the edit reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Rotate an annotation** about a point (`Pass 155.0`) — the third
    /// transform, after `move-annotation` and `resize-annotation`.
    ///
    /// # Why this one cannot distort anything
    ///
    /// A rotation is an isometry: every length is preserved, including the
    /// drawn stroke width. So unlike `resize-annotation` there are no options
    /// and no refusal for foreign artwork — the rotation is written into the
    /// appearance's own `/Matrix` (§12.5.5 step a), composed with whatever
    /// the producer already had, so nothing is redrawn.
    ///
    /// # `/Rect` gets BIGGER, and that is correct
    ///
    /// §12.5.2 requires `/Rect` to be upright, and the upright box bounding a
    /// rotated shape is larger unless the angle is a multiple of 90°. The
    /// artwork does not grow; only the rectangle around it does.
    ///
    /// **`/Rect` IS DERIVED FROM THE ARTWORK**, never from the previous
    /// rectangle, and `rect_derived=` on the second output line says from
    /// which of three sources. Deriving it from the previous rectangle
    /// compounds: each turn bounds an already-grown box while the
    /// appearance's `/Matrix` only accumulates the angle, and §12.5.5 then
    /// scales the artwork **up** to fill the surplus — four 15° turns draw a
    /// square 1.93× wider than one 60° turn.
    ///
    /// `/RD` is left alone and reported: at an angle that is not a quarter
    /// turn, no axis-aligned inset expresses the rotated result.
    RotateAnnotation {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page the annotation is on.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Which annotation, numbered from 0 in `list-annotations` order.
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// Rotation in degrees, ANTICLOCKWISE — PDF user space has its origin
        /// at the bottom-left (§8.3.2.3), so positive turns the way a
        /// mathematician expects and not the way a screen does.
        ///
        /// A DELTA from wherever the annotation is now, unless `--absolute`.
        #[arg(long, allow_negative_numbers = true)]
        degrees: f64,
        /// Treat `--degrees` as an ABSOLUTE angle measured from the
        /// annotation's authored orientation, rather than as a delta
        /// (`Pass 155.2`).
        ///
        /// pdfcer reads the annotation's current angle out of its appearance
        /// `/Matrix` and applies the difference — so `--absolute --degrees 45`
        /// leaves it at 45° whatever it was at before, and running it twice
        /// changes nothing the second time.
        ///
        /// This is what a typed properties field needs. It REFUSES rather
        /// than guesses when the current angle cannot be read: an annotation
        /// with no appearance stream has nowhere to record an orientation
        /// (§12.5.2 requires `/Rect` upright), and a `/Matrix` carrying a
        /// shear or a mirror is not an angle at all. Without this flag the
        /// delta form works on both, because a delta needs no starting angle.
        #[arg(long)]
        absolute: bool,
        /// Pivot x in points — the point that does NOT move.
        #[arg(long, allow_negative_numbers = true)]
        anchor_x: f64,
        /// Pivot y in points.
        #[arg(long, allow_negative_numbers = true)]
        anchor_y: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Resize a markup, link, stamp or note annotation** by scaling it about
    /// an anchor point (`Pass 151.0`).
    ///
    /// The other half of `move-annotation`. `/Rect` and every geometry key
    /// scale together about `--anchor-x`/`--anchor-y`, so the annotation
    /// cannot render at one size and be reconstructed at another by a tool
    /// that regenerates from `/Vertices` or `/InkList`.
    ///
    /// # The two toggles, and why their defaults point opposite ways
    ///
    /// `--scale-stroke-width` is **off**: a border width is a drafting
    /// convention, and on a CAD drawing a line weight means something to
    /// whoever reads the print. `/RD` (rect differences) **does** scale, and
    /// `--keep-rect-differences` opts out.
    ///
    /// That looks inconsistent and is not. The test is: **is the property a
    /// length in the space being transformed?** An inset is; a line weight is
    /// not. It is also why `move-annotation` scales neither — a translation
    /// changes no length at all.
    ///
    /// # The appearance, which is where a resize stops resembling a move
    ///
    /// §12.5.5 maps the appearance's `BBox` onto `/Rect`, which under a
    /// translation is free and under a scale is a matrix applied AFTER
    /// stroking — so the drawn stroke scales whatever `/BS /W` says, and under
    /// a non-uniform scale it is anisotropic, which no single stroke width can
    /// express.
    ///
    /// pdfcer re-authors the appearance where it drew it (established by
    /// comparing BYTES, not by asking whether the dictionary parses), so both
    /// toggle states come out exact. A foreign appearance it will not redraw:
    /// a uniform scale with `--scale-stroke-width` proceeds because the matrix
    /// then does exactly what was asked, and anything else is REFUSED unless
    /// `--allow-appearance-distortion` takes the distortion knowingly.
    ResizeAnnotation {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page the annotation is on.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Which annotation, numbered from 0 in `list-annotations` order.
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// Horizontal scale factor. Negative mirrors; zero is refused.
        #[arg(long, allow_negative_numbers = true)]
        sx: f64,
        /// Vertical scale factor. Negative mirrors; zero is refused.
        #[arg(long, allow_negative_numbers = true)]
        sy: f64,
        /// Anchor x in points — the point that does NOT move. Typically the
        /// corner opposite the grip being dragged.
        #[arg(long, allow_negative_numbers = true)]
        anchor_x: f64,
        /// Anchor y in points. PDF user space has its origin at the
        /// bottom-left corner (§8.3.2.3), not the top.
        #[arg(long, allow_negative_numbers = true)]
        anchor_y: f64,
        /// Scale `/BS /W` with the geometry. Off by default — a line weight
        /// is a drafting convention, not a length in the scaled space.
        #[arg(long)]
        scale_stroke_width: bool,
        /// Leave `/RD` unscaled. By default rect differences DO scale.
        #[arg(long)]
        keep_rect_differences: bool,
        /// Proceed when carrying a foreign appearance would contradict the
        /// other options, accepting the distortion.
        #[arg(long)]
        allow_appearance_distortion: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Turn a form-field widget to any angle**, counterclockwise, on top
    /// of any quarter turn `rotate-widget` gave it.
    ///
    /// The angle is absolute: turning to 30 twice leaves it at 30, and 0
    /// stands it back up. The field's artwork is turned as it is, and its
    /// rectangle grows to the upright box around the turned artwork, centred
    /// where it was. Filling or restyling the field later keeps the angle.
    ///
    /// Multiples of 90 are refused: use `rotate-widget`, which every viewer
    /// keeps. A viewer that redraws the field from its properties keeps only
    /// that quarter turn, which is printed on stderr. Resizing or
    /// quarter-turning a turned widget is refused until it is turned back to
    /// 0; moving it is fine.
    TurnWidget {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// Which widget, numbered from 0 in the order `list-fields` reports
        /// the field's widgets.
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// Degrees counterclockwise; any angle that is not a multiple of 90,
        /// or 0 to stand the widget up.
        #[arg(long, allow_negative_numbers = true)]
        degrees: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Rotate a form-field widget** (Pass 177.0): write `/MK /R` and redraw
    /// the field's appearance in the rotated frame.
    ///
    /// COUNTERCLOCKWISE. The page's `/Rotate` is the CLOCKWISE one -- the two
    /// entries are word-for-word parallel in the standard and the direction
    /// word is the only difference between them (ISO 32000-1 12.5.6.19
    /// Table 189 against 7.7.3.3 Table 30).
    ///
    /// `--degrees` must be a multiple of 90. The standard sets no range, so
    /// `-90` and `450` are accepted and reduced into 0..360, and the result
    /// line says when that happened.
    ///
    /// The `/Rect` does NOT move. A rotated field turns its content inside the
    /// box you placed, so the appearance is redrawn into a width/height
    /// swapped box and stood upright by the appearance stream's own `/Matrix`.
    ///
    /// pdfcer can only redraw appearances it authored -- text and choice
    /// fields. For a push button's caption artwork, a signature, or a form
    /// built elsewhere, `/MK /R` is written, the picture is left alone, and
    /// the result line SAYS SO: a conforming PDF 2.0 reader ignores `/MK`
    /// entirely when an appearance stream is present, so the field will still
    /// look upright there.
    RotateWidget {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// Which widget to rotate, numbered from 0 in the order `list-fields`
        /// reports the field's widgets. Rotation is a WIDGET property, so a
        /// field with several widgets can have each rotated differently.
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// Degrees counterclockwise. Must be a multiple of 90.
        #[arg(long, allow_negative_numbers = true)]
        degrees: i64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Make a push button actually do something** (Pass 182.0/183.0,
    /// ISO 32000-1 12.6.4 and 12.7.5): reset, submit, navigate, open a URL,
    /// or take the action away again.
    ///
    /// WHAT A BUTTON CAN BE GIVEN
    ///
    /// `--reset` resets every field; `--reset-only A,B` just those;
    /// `--reset-except A,B` everything else. `--submit URL` sends form data
    /// to a URL the document names. `--goto-page N` jumps to a page in this
    /// document. `--named next-page` and friends are the four
    /// reader-predefined navigation actions. `--uri URL` opens a link.
    /// `--clear` removes whatever action was there, which is what you want
    /// when you open somebody else's form and want the button inert; the
    /// result line names what it removed, including a script pdfcer would
    /// never write back.
    ///
    /// AUTHORING A SUBMIT SENDS NOTHING. pdfcer has no network code and fires
    /// no trigger; this writes a declaration another program may honour. What
    /// you get instead is a computed statement of what that button WOULD send
    /// -- the full URL including port and path, the format, the method, the
    /// field count, and specifically the things you cannot see: hidden
    /// fields, password fields, file-select fields that carry a local file
    /// off the machine, whether the whole document goes, and whether the
    /// baseline FDF payload carries this document's own path. Acrobat's
    /// equivalent warning names the host only and says nothing at all about
    /// the payload.
    ///
    /// REFUSALS, ALL BEFORE ANYTHING IS WRITTEN. A field that is not a push
    /// button; a reset or submit target that does not exist; a relative or
    /// non-ASCII destination, because a relative one resolves differently in
    /// different readers and pdfcer will not author a button whose target it
    /// cannot state; and a flag combination the standard forbids with a
    /// `shall`. No host is ever refused -- destination policy is open, by
    /// operator ruling.
    ///
    /// JAVASCRIPT AND LAUNCH ARE NOT OFFERED, permanently. pdfcer recognises
    /// scripts and never runs or writes them; a launch action starts a
    /// program.
    SetButtonAction {
        /// Input PDF.
        input: PathBuf,
        /// The push button's fully-qualified name, as `list-fields` reports.
        #[arg(long)]
        name: String,
        /// Reset every field in the form.
        #[arg(long, conflicts_with_all = ["reset_only", "reset_except", "clear", "submit", "goto_page", "named", "uri", "hide", "show"])]
        reset: bool,
        /// Reset ONLY these fields (comma-separated fully-qualified names).
        #[arg(long, value_delimiter = ',', conflicts_with_all = ["reset", "reset_except", "clear", "submit", "goto_page", "named", "uri", "hide", "show"])]
        reset_only: Vec<String>,
        /// Reset everything EXCEPT these fields.
        #[arg(long, value_delimiter = ',', conflicts_with_all = ["reset", "reset_only", "clear", "submit", "goto_page", "named", "uri", "hide", "show"])]
        reset_except: Vec<String>,
        /// Send the form to this URL when the button is pressed.
        ///
        /// Must be absolute and ASCII. Any host, any scheme -- the operator
        /// set destination policy open. The result line states in full what
        /// this button would send.
        #[arg(long, conflicts_with_all = ["reset", "reset_only", "reset_except", "clear", "goto_page", "named", "uri", "hide", "show"])]
        submit: Option<String>,
        /// The submission format (ISO 32000-1 Table 237 bits 3, 6, 9).
        ///
        /// `fdf` is the baseline and is what a zero flag word means. `pdf`
        /// sends the ENTIRE document file and ignores field selection
        /// entirely -- there is no partial-PDF submission.
        #[arg(long, value_enum, default_value_t = SubmitFormatArg::Fdf)]
        submit_format: SubmitFormatArg,
        /// Submit ONLY these fields, and their descendants.
        #[arg(long, value_delimiter = ',', conflicts_with = "submit_except")]
        submit_only: Vec<String>,
        /// Submit everything EXCEPT these fields.
        #[arg(long, value_delimiter = ',')]
        submit_except: Vec<String>,
        /// Use HTTP GET instead of POST. HTML format only -- Table 237 bit 4
        /// `shall` be clear otherwise.
        #[arg(long)]
        submit_get: bool,
        /// Also send where the mouse was clicked. HTML format only.
        #[arg(long)]
        submit_coordinates: bool,
        /// Send empty fields too, by name only -- form structure, not data.
        #[arg(long)]
        include_no_value_fields: bool,
        /// Normalise date-looking values to the standard date format.
        #[arg(long)]
        canonical_dates: bool,
        /// Include every markup annotation in the document, whoever wrote
        /// them. FDF format only.
        #[arg(long)]
        include_annotations: bool,
        /// Narrow --include-annotations to the current user's, as judged by
        /// the receiving server. FDF format only, and requires it.
        #[arg(long)]
        only_current_user_annotations: bool,
        /// Also send every incremental update since the document was opened.
        /// THIS PERFORMS A SAVE FIRST, and ships signatures with it. FDF
        /// format only.
        #[arg(long)]
        include_incremental_updates: bool,
        /// Suppress this document's own file path from the payload. The one
        /// privacy-narrowing flag in the whole word. FDF format only.
        #[arg(long)]
        exclude_document_path: bool,
        /// Embed a copy of this whole PDF inside the submitted FDF. FDF
        /// format only.
        #[arg(long)]
        embed_form: bool,
        /// Jump to this page (0-based) in THIS document when pressed.
        #[arg(long, conflicts_with_all = ["reset", "reset_only", "reset_except", "clear", "submit", "named", "uri", "hide", "show"])]
        goto_page: Option<usize>,
        /// How the page is positioned on arrival.
        #[arg(long, value_enum, default_value_t = GotoViewArg::WholePage)]
        goto_view: GotoViewArg,
        /// Hide these fields (comma-separated fully-qualified names).
        ///
        /// Every widget of each named field, including ones on other pages.
        /// A grouping name is refused: the standard states no descendant rule
        /// for a hide action, so pdfcer will not guess which of the two
        /// readings you meant.
        #[arg(long, value_delimiter = ',', conflicts_with_all = ["reset", "reset_only", "reset_except", "clear", "submit", "goto_page", "named", "uri", "show"])]
        hide: Vec<String>,
        /// Show these fields — the same action with its flag cleared.
        ///
        /// A SEPARATE FLAG, not a modifier, because `/H`'s default is "hide":
        /// an action that omits the flag hides, so "show" has to be written
        /// out and is easy to lose.
        #[arg(long, value_delimiter = ',', conflicts_with_all = ["reset", "reset_only", "reset_except", "clear", "submit", "goto_page", "named", "uri", "hide"])]
        show: Vec<String>,
        /// One of the four reader-predefined navigation actions.
        #[arg(long, value_enum, conflicts_with_all = ["reset", "reset_only", "reset_except", "clear", "submit", "goto_page", "uri", "hide", "show"])]
        named: Option<NamedActionArg>,
        /// Open this URI. Authored as data -- pdfcer never follows one.
        #[arg(long, conflicts_with_all = ["reset", "reset_only", "reset_except", "clear", "submit", "goto_page", "named", "hide", "show"])]
        uri: Option<String>,
        /// Remove the button's action, leaving it inert.
        #[arg(long, conflicts_with_all = ["reset", "reset_only", "reset_except", "submit", "goto_page", "named", "uri", "hide", "show"])]
        clear: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Move a form field's widget** — translate its `/Rect` (§12.5.2).
    ///
    /// MOVES ONE APPEARANCE, NOT THE FIELD. A field can own widgets on
    /// several pages; this shifts the one you name and leaves its siblings
    /// where they are, reporting how many it left behind. That is the same
    /// widget-versus-field distinction `delete-widget` draws against
    /// `delete-field`.
    ///
    /// The artwork is NOT regenerated, and does not need to be: §12.5.5
    /// scales the appearance onto `/Rect` by the ratio of their extents, so
    /// a translation leaves both ratios at 1 and the existing picture is
    /// simply carried along at its original size.
    ///
    /// RESIZING IS A DIFFERENT OPERATION and is deliberately not this verb.
    /// Changing the extent makes those ratios ≠ 1, which §12.5.5 defines as
    /// a non-uniform stretch — a resized check box would get a distorted
    /// tick. A resize has to regenerate the appearance instead.
    MoveWidget {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// Which widget to move, numbered from 0 in the order `list-fields`
        /// reports the field's widgets.
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// Horizontal shift in points, positive to the right.
        #[arg(long, allow_negative_numbers = true)]
        dx: f64,
        /// Vertical shift in points, positive UP — PDF user space has its
        /// origin at the bottom-left corner (§8.3.2.3), not the top.
        #[arg(long, allow_negative_numbers = true)]
        dy: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Change an existing field's FIELD-SCOPE properties (`Pass 134.0`).
    ///
    /// Every property here lives on the field and is therefore shared by
    /// every widget the field owns -- change `--required` on a radio group
    /// and the whole group is required. The per-placement properties
    /// (position, border, visibility, caption) are `edit-widget`.
    ///
    /// A flag not passed is LEFT ALONE. There is no way to say "reset this
    /// to the default", because a default is not a thing a file records.
    ///
    /// The standard's gates are checked against the RESULT, not against
    /// what you typed: clearing `--max-len` on a comb field is refused even
    /// though the request never mentions comb, because Table 228 permits
    /// Comb only when /MaxLen is present.
    EditField {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// `/Ff` bit 2 -- the field must have a value when the form is
        /// submitted.
        #[arg(long)]
        required: Option<bool>,
        /// `/Ff` bit 1 -- the value may not be changed by the operator.
        #[arg(long)]
        read_only: Option<bool>,
        /// `/TU`, the accessibility name a screen reader announces INSTEAD
        /// of the field name. Pass an empty string to remove it.
        #[arg(long)]
        tooltip: Option<String>,
        /// `/Ff` bit 13 (text fields) -- accept multiple lines.
        #[arg(long)]
        multiline: Option<bool>,
        /// `/Ff` bit 14 (text fields) -- echo the value as bullets.
        #[arg(long)]
        password: Option<bool>,
        /// `/Ff` bit 25 (text fields) -- lay the value out in equal cells.
        /// Requires a `--max-len`, and refuses multiline or password.
        #[arg(long)]
        comb: Option<bool>,
        /// `/MaxLen` (text fields) -- the maximum character count. Pass 0 to
        /// REMOVE the limit.
        #[arg(long)]
        max_len: Option<i64>,
        /// `/Ff` bit 15 (radio groups) -- the selected button cannot be
        /// clicked off.
        #[arg(long)]
        no_toggle_to_off: Option<bool>,
        /// `/Ff` bit 26 (radio groups) -- radios sharing an on-state move
        /// together.
        #[arg(long)]
        radios_in_unison: Option<bool>,
        /// `/Ff` bit 18 (choice fields) -- a drop-down rather than a list.
        #[arg(long)]
        combo: Option<bool>,
        /// `/Ff` bit 19 (choice fields) -- the operator may type a value
        /// that is not in the list. Permitted only on a `--combo` field.
        #[arg(long)]
        editable: Option<bool>,
        /// `/Ff` bit 22 (choice fields) -- more than one option may be
        /// selected.
        #[arg(long)]
        multi_select: Option<bool>,
        /// `/Ff` bit 20 (choice fields) -- RECORD that the options were
        /// sorted. Sorts nothing: Table 230 makes this a claim about the
        /// writer, and says conforming readers "shall display the options in
        /// the order in which they occur".
        #[arg(long)]
        sort: Option<bool>,
        /// `/Q` — how the field's text is justified: 0 left, 1 centred,
        /// 2 right (ISO 32000-1 §12.7.3.3 Table 222).
        ///
        /// A value outside 0-2 is REFUSED, not clamped: Table 222 defines
        /// exactly three, and clamping 7 to 2 would silently right-align a
        /// field you meant to do something else with.
        ///
        /// The appearance is REDRAWN, not merely recorded -- justification is
        /// painted into the stream, so writing the key alone would change a
        /// number and no pixels.
        #[arg(long, value_name = "0|1|2")]
        quadding: Option<i64>,
        /// REMOVE `/Q`, so the field INHERITS a justification again.
        ///
        /// Not the same as `--quadding 0`: that STATES left, this says the
        /// field is silent and takes whatever its parent or the form's
        /// /AcroForm says (§12.7.3.2), falling back to left only when nothing
        /// above it states one. Under a parent carrying `/Q 1` this gives you
        /// CENTRED, not left.
        #[arg(long, conflicts_with = "quadding")]
        clear_quadding: bool,
        /// `/DV` — the default value `reset-form` restores, written as given.
        #[arg(long)]
        default_value: Option<String>,
        /// A choice field's default selection, matched against its options
        /// by export value then label and stored as the export value, as
        /// `fill-field` stores a selection. Repeat for several defaults on a
        /// multi-select list box.
        #[arg(
            long = "default-selection",
            value_name = "OPTION",
            conflicts_with_all = ["default_value", "clear_default_value"]
        )]
        default_selections: Vec<String>,
        /// REMOVE `/DV`, so a reset CLEARS this field instead of restoring a
        /// value.
        #[arg(long, conflicts_with = "default_value")]
        clear_default_value: bool,
        /// `Ff` bit 3 — NoExport: this field's value is NOT submitted by a
        /// SubmitForm action (§12.7.4.1 Table 226).
        ///
        /// Changes what a submit SENDS, not what the operator sees, so it is
        /// the kind of property you set once and cannot verify by looking at
        /// the page. `list-fields` prints the whole Ff word.
        #[arg(long)]
        no_export: Option<bool>,
        /// `Ff` bit 21 — FileSelect: the value is a FILE PATH to submit, not
        /// literal text.
        ///
        /// ⚠️ A file-select field is a submit hazard — a form carrying one can
        /// send a local file when activated.
        #[arg(long)]
        file_select: Option<bool>,
        /// `Ff` bit 23 — DoNotSpellCheck. Advisory to the reader; pdfcer
        /// neither spell-checks nor draws differently for it.
        #[arg(long)]
        no_spell_check: Option<bool>,
        /// `Ff` bit 24 — DoNotScroll: text overflowing the box is CLIPPED
        /// rather than scrolled. Worth setting on a box sized deliberately.
        #[arg(long)]
        no_scroll: Option<bool>,
        /// `Ff` bit 27 — CommitOnSelChange: a choice field commits the moment
        /// the selection changes, not on losing focus.
        #[arg(long)]
        commit_on_sel_change: Option<bool>,
        /// `/TM` — the mapping name used when EXPORTING form data, in place
        /// of the field's own name.
        ///
        /// Changes the exported payload without changing anything visible on
        /// the page, which is what makes it worth stating in the report.
        #[arg(long)]
        mapping_name: Option<String>,
        /// REMOVE `/TM`, so an export reverts to the field's own name.
        #[arg(long, conflicts_with = "mapping_name")]
        clear_mapping_name: bool,
        #[command(flatten)]
        style: FieldStyleArgs,
        /// Replace a choice field's option list. Repeatable, in order.
        /// `Label` for a plain option, or `export=Label` when the submitted
        /// value differs from what the operator sees.
        #[arg(long = "option", value_name = "OPTION")]
        options: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Change ONE widget's position, size, border, visibility or caption
    /// (`Pass 134.0`).
    ///
    /// A field may own widgets on several pages -- every radio group does,
    /// and so does any field placed twice. This changes one of them and
    /// reports how many it left alone.
    ///
    /// `--rect` REPLACES the rectangle, so it both moves and resizes.
    /// `move-widget` shifts by a delta and is the cheaper path when you only
    /// want to move: a translation keeps the baked appearance exact, whereas
    /// a changed width or height means the appearance must be rebuilt or a
    /// viewer will stretch it (§12.5.5).
    EditWidget {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name, as `list-fields` reports it.
        #[arg(long)]
        name: String,
        /// Which widget, numbered from 0 in the order `list-fields` reports
        /// the field's widgets.
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// The new rectangle in points, `llx,lly,urx,ury`. PDF user space
        /// has its origin at the BOTTOM-left (§8.3.2.3).
        #[arg(long, value_name = "LLX,LLY,URX,URY")]
        rect: Option<String>,
        /// Border style: solid, dashed, beveled, inset or underline.
        #[arg(long)]
        border_style: Option<String>,
        /// Border width in points. Zero means no border, which Table 166
        /// states explicitly.
        #[arg(long)]
        border_width: Option<f64>,
        /// The dash pattern of a dashed border, `/BS /D`: on/off lengths in
        /// points, comma separated, e.g. `6,2`. `default` removes it, so the
        /// border draws Table 166's `3,3`. Omit to keep the widget's pattern.
        /// Kept on any other style and drawn once the border is dashed.
        #[arg(long, value_name = "ON,OFF,...|default")]
        border_dash: Option<String>,
        /// Where the widget is visible: screen-and-print, screen-only,
        /// print-only or hidden.
        #[arg(long)]
        visibility: Option<String>,
        /// `/MK` `/CA` -- the widget's caption. On a push button this is the
        /// only human-readable thing distinguishing Submit from Reset, since
        /// a push button has no value at all. Pass an empty string to remove.
        ///
        /// On a push button pdfcer drew, this also REDRAWS the plate: the
        /// caption is painted into the artwork, so writing the key alone
        /// would leave the button showing its previous word.
        #[arg(long)]
        caption: Option<String>,
        /// `/MK` `/BG` -- the widget's BACKGROUND (fill) colour, painted into
        /// the appearance. On a check box or radio button this is the fill
        /// behind the tick.
        ///
        /// Accepts one number for DeviceGray, three for DeviceRGB or four for
        /// DeviceCMYK, comma separated, each 0-1 -- CMYK is written as CMYK
        /// and never converted -- plus two words that are NOT the same thing:
        ///
        /// `none` writes Table 189's EMPTY ARRAY, which states *no colour*.
        /// `unset` REMOVES the key, so the file states nothing and the
        /// builder's own default stands. On a push button that difference is
        /// visible: `none` means no plate, `unset` brings the plate grey back.
        #[arg(long, value_name = "none|unset|G|R,G,B|C,M,Y,K")]
        background: Option<String>,
        /// `/MK` `/BC` -- the widget's BORDER COLOUR. Same spelling as
        /// `--background`, `unset` included.
        ///
        /// Not `--border-style` or `--border-width`, which are `/BS`
        /// (Table 166) -- the border's style and width. Different
        /// dictionaries; a widget may carry either without the other.
        #[arg(long, value_name = "none|unset|G|R,G,B|C,M,Y,K")]
        border_color: Option<String>,

        /// Scale `/BS /W` with the geometry. Off by default -- a line weight
        /// is a drafting convention, not a length in the scaled space.
        ///
        /// Same three options `resize-annotation` takes, spelled identically.
        #[arg(long)]
        scale_stroke_width: bool,
        /// Leave `/RD` unscaled. By default rect differences DO scale. A
        /// widget rarely has an `/RD`; accepted so both verbs take the same
        /// answers.
        #[arg(long)]
        keep_rect_differences: bool,
        /// Proceed when the appearance cannot be rebuilt, accepting that a
        /// viewer will stretch it.
        ///
        /// Needed only for artwork pdfcer did not draw -- a foreign `/AP` on a
        /// button, or a signed signature field. A check box, radio button or
        /// push button pdfcer authored, and an unsigned signature field, are
        /// REDRAWN at the new size and need none of this.
        #[arg(long)]
        allow_appearance_distortion: bool,
        /// When to replace a check box's, radio button's or push button's
        /// artwork that pdfcer did not draw with pdfcer's own, so the edit
        /// shows.
        ///
        /// Kept artwork keeps its old look and the edit is reported as
        /// recorded but not painted. Replaced artwork is redrawn whole in
        /// pdfcer's style -- its down and rollover looks are dropped -- and
        /// the run says so. The default replaces a push button's only when
        /// --button-icon, --clear-button-icon or --caption-position changes
        /// it, since an icon left out of the artwork never shows. Widgets
        /// with more than one on state are never replaced.
        #[arg(long, value_enum, default_value_t = ForeignAppearanceArg::OnIconEdit)]
        foreign_appearance: ForeignAppearanceArg,
        /// Give a PUSH BUTTON this image as its icon: PNG, JPEG or BMP.
        ///
        /// Written as `/MK /I`, a form drawing the image at one point per
        /// pixel, which the button's appearance scales into its box keeping
        /// the image's shape (the `/IF` default, written when absent). With
        /// no `--caption-position` the icon goes BELOW a caption, or alone
        /// when there is none; a button already laid out with an icon keeps
        /// its layout. Refused on any other kind of field.
        #[arg(long, value_name = "FILE", conflicts_with = "clear_button_icon")]
        button_icon: Option<PathBuf>,
        /// Remove a push button's icon (`/MK /I`) and its caption position,
        /// so the caption is drawn alone.
        #[arg(long)]
        clear_button_icon: bool,
        /// Where a push button's caption sits relative to its icon
        /// (`/MK /TP`). Refused on any other kind of field.
        #[arg(long, value_enum)]
        caption_position: Option<CaptionPositionArg>,
        /// The widget's opacity, `/CA`: 0 is invisible, 1 is opaque. Some
        /// strict PDF 2.0 readers ignore it when they draw the field, which
        /// is printed when the value is below 1.
        #[arg(long, value_name = "0-1", conflicts_with = "clear_opacity")]
        opacity: Option<f64>,
        /// Remove the widget's `/CA`, so it draws opaque.
        #[arg(long)]
        clear_opacity: bool,

        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Author a new push button (ISO 32000-1 §12.7.4.2.2).
    ///
    /// The button is created WITH NO ACTION and does nothing when clicked.
    /// What this makes is a valid, inert control, and that is stated on every
    /// run rather than left to be discovered.
    ///
    /// GIVING IT ONE IS A SEPARATE COMMAND -- `set-button-action`, which
    /// attaches a reset, a submit, page navigation or a URL. Creation
    /// deliberately does not: a button that gained behaviour as a side effect
    /// of being drawn is exactly what the inert default protects against.
    ///
    /// A push button has no value in any state (§12.7.4.2.2 — it "shall not
    /// use the V and DV entries"), so `fill-field` cannot target it and
    /// there is no `--required` flag: a field that can never hold a value
    /// cannot be required to hold one.
    AddPushButton {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name — also how `list-fields` refers
        /// to it. This is the SCRIPT-FACING identifier, not the label; the
        /// label is `--caption`.
        ///
        /// A PERIOD SEPARATES LEVELS (§12.7.3.2): `Form.Actions.Submit`
        /// creates the group `Form`, the group `Form.Actions`, and the field
        /// `Submit` inside it — reusing any of those that already exist. A
        /// name segment may not itself contain a period, so a leading,
        /// trailing or doubled one is refused rather than guessed at.
        ///
        /// REUSING AN EXISTING PUSH BUTTON'S NAME MERGES: a second widget is
        /// attached to the same field rather than a second field created —
        /// one button, two places to press it. Each widget keeps its OWN
        /// caption, because the caption is a widget property (/MK /CA); the
        /// second add therefore does not relabel the first. A different type
        /// under the same name is refused, and so is a name that belongs to
        /// a group.
        #[arg(long)]
        name: String,
        /// 1-based page number to place the button on.
        #[arg(long)]
        page: usize,
        /// The button rectangle in PDF user space, `llx,lly,urx,ury`.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// The text printed on the button (`/MK` `/CA`).
        ///
        /// Distinct from `--name` (the script identifier) and `--tooltip`
        /// (what a screen reader announces). Defaulting any of the three
        /// from another would put an identifier on a control a person reads,
        /// so none of them is derived from the others.
        ///
        /// An empty caption is allowed and produces a blank plate; it is
        /// reported, because a blank button and a forgotten `--caption` are
        /// the same bytes.
        #[arg(long, default_value = "")]
        caption: String,
        /// `/TU`, the accessibility name a screen reader announces.
        #[arg(long)]
        tooltip: Option<String>,
        /// Explicitly DECLINE an accessibility name.
        ///
        /// Exactly one of `--tooltip` / `--no-tooltip` is required. Omitting
        /// both is an error, never a silent default. This bites harder on a
        /// push button than on any other type: its `/T` is usually a script
        /// identifier and its caption is usually a bare verb, so a
        /// screen-reader user with neither a tooltip nor a meaningful name
        /// has nothing at all to go on.
        #[arg(long, conflicts_with = "tooltip")]
        no_tooltip: bool,
        /// Mark the button read-only (`/Ff` bit 1) — it renders but cannot
        /// be activated.
        #[arg(long)]
        read_only: bool,
        /// Pre-fill this button's properties from an existing push button.
        ///
        /// Copies the CAPTION and nothing else — it is the only non-boolean
        /// property a push button has. A template of any other type (or a
        /// captionless push button) contributes nothing and says so.
        ///
        /// An explicit `--caption` wins; this only fills a gap.
        #[arg(long, value_name = "FIELD")]
        defaults_from: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the add reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
        /// Border line style (§12.5.4 Table 166).
        #[arg(long, value_enum, default_value_t = BorderArg::Solid)]
        border: BorderArg,
        /// Border width in points. Zero means no border.
        #[arg(long, default_value_t = 1.0)]
        border_width: f64,
        /// `/MK` `/BG` -- the widget's BACKGROUND (fill) colour, PAINTED
        /// into the appearance at creation, not merely recorded.
        ///
        /// Accepts `none` (Table 189's empty array, which STATES no colour
        /// and is not the same as the key being absent), one number for
        /// DeviceGray, three for DeviceRGB or four for DeviceCMYK, comma
        /// separated, each 0-1. CMYK is written as CMYK, never converted.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        background: Option<String>,
        /// `/MK` `/BC` -- the widget's BORDER COLOUR, painted into the
        /// appearance at creation. Same spelling as `--background`; `none`
        /// leaves a text or choice field with no frame.
        ///
        /// Not `--border` or `--border-width`, which are `/BS` (Table 166) --
        /// the border's style and width. Different dictionaries.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        border_color: Option<String>,
        /// Where the widget is visible (§12.5.3 Table 165).
        #[arg(long, value_enum, default_value_t = VisibilityArg::Visible)]
        visibility: VisibilityArg,
    },

    /// Author a new list box or drop-down (ISO 32000-1 §12.7.4.4).
    ///
    /// The field is created with its options and NO selection; `fill-field`
    /// puts the first value in.
    AddChoiceField {
        /// Input PDF.
        input: PathBuf,
        /// The field's fully-qualified name — also how `fill-field` and
        /// `list-fields` refer to it.
        ///
        /// A PERIOD SEPARATES LEVELS (§12.7.3.2): `Personal.Address.Zip`
        /// creates the group `Personal`, the group `Personal.Address`, and
        /// the field `Zip` inside it — reusing any of those that already
        /// exist. A name segment may not itself contain a period, so a
        /// leading, trailing or doubled one is refused rather than guessed at.
        ///
        /// REUSING AN EXISTING NAME OF THE SAME TYPE MERGES: a second widget
        /// is attached to the same field rather than a second field created.
        /// One value, two places to see and edit it — which is how a check box
        /// appears on every page of a form. A different type under the same
        /// name is refused, and so is a name that belongs to a group.
        #[arg(long)]
        name: String,
        /// 1-based page number to place the field on.
        #[arg(long)]
        page: usize,
        /// The field rectangle in PDF user space, `llx,lly,urx,ury`.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// One selectable option. Repeat for each.
        ///
        /// `LABEL` alone makes the exported value and the displayed label the
        /// same. `EXPORT=LABEL` splits them — the form submits `EXPORT` and
        /// the operator sees `LABEL`. That split is the whole point of a
        /// choice field's option list: `--option CA=Canada` submits `CA`.
        ///
        /// May be omitted: a choice field with no options is legal and
        /// saves, but cannot be filled until options are added, so creating
        /// one prints a warning rather than failing.
        #[arg(long = "option", value_name = "[EXPORT=]LABEL")]
        options: Vec<String>,
        /// Make this a drop-down (combo box) rather than a scrolling list.
        #[arg(long)]
        combo: bool,
        /// Allow typing a value that is not in the list. Combo boxes only
        /// (§12.7.4.4 Table 230).
        #[arg(long)]
        editable: bool,
        /// Allow more than one selection at a time (`/Ff` bit 22).
        #[arg(long)]
        multi_select: bool,
        /// Sort the options alphabetically by label.
        ///
        /// This REORDERS the written array, because §12.7.4.4 makes readers
        /// display `/Opt` order regardless of the sort flag.
        #[arg(long)]
        sort: bool,
        /// `/TU`, the accessibility name a screen reader announces.
        #[arg(long)]
        tooltip: Option<String>,
        /// Explicitly DECLINE an accessibility name.
        ///
        /// Exactly one of `--tooltip` / `--no-tooltip` is required. Omitting
        /// both is an error, never a silent default: for a form field, `/TU`
        /// — not the tag tree — is what a screen reader announces, so a
        /// missing one is invisible to the person creating the field and
        /// load-bearing for the person who cannot see the form. Declining is
        /// a legitimate answer; it just has to be an ANSWER, and it is
        /// reported back in the operation's disclosures.
        #[arg(long, conflicts_with = "tooltip")]
        no_tooltip: bool,
        /// Mark the field read-only (`/Ff` bit 1).
        #[arg(long)]
        read_only: bool,
        /// Mark the field required at submit time (`/Ff` bit 2).
        #[arg(long)]
        required: bool,
        /// Pre-fill this field's properties from an existing field.
        ///
        /// Copies only NON-BOOLEAN, TYPE-MATCHED data — `--max-len` for a
        /// text field, the option list for a choice field, the on-state for
        /// a check box. A radio template copies nothing.
        ///
        /// Yes/no properties are never copied, and that is deliberate: these
        /// are presence flags, so a copied `--multiline` could be added but
        /// never turned off, and a single-line field could not be made from
        /// a multiline template. The accessibility name is never copied
        /// either — deciding it is the whole point of requiring
        /// `--tooltip`/`--no-tooltip`, and inheriting someone else's answer
        /// is not deciding.
        ///
        /// Anything given explicitly wins; this only fills gaps. When the
        /// template contributes nothing, it says so rather than silently
        /// doing nothing.
        #[arg(long, value_name = "FIELD")]
        defaults_from: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the add reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
        /// Border line style (§12.5.4 Table 166).
        #[arg(long, value_enum, default_value_t = BorderArg::Solid)]
        border: BorderArg,
        /// Border width in points. Zero means no border.
        #[arg(long, default_value_t = 1.0)]
        border_width: f64,
        /// `/MK` `/BG` -- the widget's BACKGROUND (fill) colour, PAINTED
        /// into the appearance at creation, not merely recorded.
        ///
        /// Accepts `none` (Table 189's empty array, which STATES no colour
        /// and is not the same as the key being absent), one number for
        /// DeviceGray, three for DeviceRGB or four for DeviceCMYK, comma
        /// separated, each 0-1. CMYK is written as CMYK, never converted.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        background: Option<String>,
        /// `/MK` `/BC` -- the widget's BORDER COLOUR, painted into the
        /// appearance at creation. Same spelling as `--background`; `none`
        /// leaves a text or choice field with no frame.
        ///
        /// Not `--border` or `--border-width`, which are `/BS` (Table 166) --
        /// the border's style and width. Different dictionaries.
        #[arg(long, value_name = "none|G|R,G,B|C,M,Y,K")]
        border_color: Option<String>,
        #[command(flatten)]
        style: FieldStyleArgs,
        /// Where the widget is visible (§12.5.3 Table 165).
        #[arg(long, value_enum, default_value_t = VisibilityArg::Visible)]
        visibility: VisibilityArg,
    },

    /// Recompute recognised Acrobat calculation scripts natively, without
    /// executing any JavaScript.
    ///
    /// **Shows the plan and changes nothing unless `--apply` is given.** A
    /// recomputed total is something pdfcer inferred from a script it did not
    /// run, so it is visible before it becomes document state (rule 4).
    ///
    /// Only exact-shape `AFSimple_Calculate` calls are recomputed. Anything
    /// else — author code, an edited built-in, a calculation naming a field
    /// this document does not contain — is left alone and reported.
    Recompute {
        /// Input PDF.
        input: PathBuf,
        /// Apply the plan and write `--output`. Without this, nothing is
        /// written and the plan is printed for review.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// How to read a comma in a stored value. A comma is ambiguous
        /// between a decimal point and a thousands separator, and pdfcer
        /// refuses to guess by default.
        #[arg(long, value_enum, default_value_t = CommaArg::NotNumeric)]
        comma: CommaArg,
        /// Also verify that undoing the recompute reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Reset form fields to their default values and save (§12.7.5.3).
    ///
    /// Sets each field's `/V` to its `/DV`, and **removes `/V` entirely**
    /// where there is no `/DV` — both halves are `shall` in the clause, and
    /// removal is not the same as blanking.
    ///
    /// Pushbuttons, signature fields and read-only fields are left alone and
    /// counted. **Destructive**: this discards typed answers, so it prints
    /// what it will clear unless `--apply` is given.
    ResetForm {
        /// Input PDF.
        input: PathBuf,
        /// Reset only this field, by fully-qualified name. Repeatable.
        /// Omit to reset every eligible field.
        #[arg(long = "field", value_name = "NAME")]
        fields: Vec<String>,
        /// Perform the reset and write `--output`. Without this, nothing is
        /// written and the fields that would be cleared are listed.
        #[arg(long)]
        apply: bool,
        /// Output path. Required with `--apply`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the reset reproduces the input file byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// List every form-field script, classified.
    ///
    /// One stable line per script: which field, which `/AA` trigger, what
    /// pdfcer recognised it as, and whether pdfcer can natively reproduce its
    /// effect. **pdfcer never executes any of it** — a recognised built-in is
    /// *read*, never run, and everything else is disclosed as unrun.
    ///
    /// Lines are locale-invariant and ordered by the field tree, so the
    /// output diffs cleanly between two revisions of the same form.
    ListScripts {
        /// Input PDF.
        input: PathBuf,
        /// Show only the scripts pdfcer can natively reproduce.
        #[arg(long)]
        reproducible_only: bool,
    },

    /// List password fields whose value is stored in the file, in any revision.
    ///
    /// ISO 32000 §12.7.4.3 says a password field's value should never be
    /// stored. An incremental save only appends, so a value stored by an
    /// earlier revision stays in the file's bytes after a later revision
    /// removes it; a reader never shows it, but anyone reading the raw file
    /// can. Read-only: names each field and revision, never the value.
    ///
    /// One `stored` line per field and revision, then a summary line.
    /// `latest=1` means a reader sees the value; `latest=0` means only the
    /// raw bytes hold it. Exit 0 either way.
    PasswordValues {
        /// Input PDF.
        input: PathBuf,
    },

    /// Remove every stored password-field value and write a clean copy.
    ///
    /// Removes each password field's stored value, redraws its appearance
    /// empty, and writes the whole file fresh: earlier revisions are dropped,
    /// and any compressed object stream holding a changed object is unpacked,
    /// so no old copy of the value survives in the output's bytes. The output
    /// is then scanned again and the result printed.
    ///
    /// A value inherited from a parent field is not removed (the parent may
    /// hold other fields' values) and is named on stderr. A full rewrite
    /// breaks every digital signature, so a signed file is refused unless
    /// --invalidate-signatures is given.
    ///
    /// Prints `purged field=<name> read_only=0|1` per field, then
    /// `purge-password-values <in> -> <out> purged= read_only= inherited=
    /// appearances_removed= containers_unpacked= remaining= signature=`.
    /// Exit 0 when the output holds no stored value, 9 when one remains.
    PurgePasswordValues {
        /// Input PDF.
        input: PathBuf,
        /// Output PDF.
        #[arg(short, long)]
        output: PathBuf,
        /// Write the output even though the file is signed. The rewrite
        /// invalidates every signature.
        #[arg(long)]
        invalidate_signatures: bool,
    },

    /// Make a form's shared field fonts separate objects, so Acrobat shows
    /// the fields' values.
    ///
    /// Acrobat Reader draws nothing for a filled text field whose font is
    /// stored inside the form's shared font list rather than as an object of
    /// its own. This moves each such font out into its own object and points
    /// the list at it. Nothing else changes: every field keeps its font, and
    /// the text looks the same everywhere else. Forms whose fonts are already
    /// separate objects are written unchanged.
    ///
    /// Prints `promote-dr-fonts <in> -> <out> promoted=<n>`.
    PromoteDrFonts {
        /// Input PDF.
        input: PathBuf,
        /// Output PDF.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the change reproduces the input file
        /// byte for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Fill one or more interactive-form fields and save (Pass 7).
    ///
    /// Each `--set NAME=VALUE` sets a field by fully-qualified name: a text
    /// or choice field's value is set and its appearance regenerated
    /// (§12.7.3.3); a multi-select list takes several values separated by
    /// `|` (`Red|Blue`). A check-box/radio field's state is selected: VALUE
    /// is an on-state name such as `Yes`, or an alias — `on`, `true`, `1`,
    /// `yes`, `checked` select the field's own on-state; `off`, `false`,
    /// `0`, `no`, `unchecked` or an empty value clear it. Saves
    /// incrementally by default (the minimal-diff path). Never flattens —
    /// the fields stay interactive.
    FillField {
        /// Input PDF.
        input: PathBuf,
        /// A field assignment `NAME=VALUE`. Repeatable.
        #[arg(long = "set", value_name = "NAME=VALUE", required = true)]
        sets: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the fill reproduces the input file byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
        /// Allow filling a RICH-TEXT field by converting it to a plain text
        /// field, discarding the stored formatting.
        ///
        /// Without this, a rich-text field is refused: writing /V while a
        /// live /RV remains would make conforming readers regenerate the
        /// appearance from the OLD text (§12.7.3.4), so the file would
        /// display something the operator never typed. Refusing is right,
        /// but it leaves the field unfillable, and this flag is the
        /// deliberate way through.
        ///
        /// It is LOSSY and irreversible within the fill: the /RV is removed
        /// and the RichText flag cleared, so bold, colour and every other
        /// span property in the stored rich text is gone. Every converted
        /// field is named individually on stderr — a count would not tell
        /// the operator WHICH field lost its formatting.
        #[arg(long, conflicts_with = "rich_text")]
        downgrade_rich_text: bool,
        /// Read each VALUE for a RICH-TEXT field as formatted text: an
        /// XHTML rich text string such as
        /// `<body><p>plain <b>bold</b></p></body>` (ISO 32000 §12.7.3.4).
        ///
        /// The value is written to /RV, its plain text to /V, and the
        /// appearance is drawn from the formatting: bold, italic, font
        /// family and size, colour, underline, line-through and paragraph
        /// alignment. Markup outside the PDF rich-text grammar is ignored
        /// (its text is still drawn, in the surrounding style), and a font
        /// pdfcer cannot use is drawn with a substitute; both are listed on
        /// stderr. Fields that are not rich
        /// text are filled as usual.
        #[arg(long)]
        rich_text: bool,
        /// With --rich-text, join paragraphs in /V with nothing between
        /// them, as XFA forms derive it, instead of a line break.
        #[arg(long, requires = "rich_text")]
        rich_plain_concatenated: bool,
        /// When a rich-text field's style string (/DS) and its default
        /// appearance (/DA) both set the font, size or colour of text that
        /// sets none itself, which one wins. The standard does not say.
        /// `rich-style-first`: the style string (the default).
        /// `default-appearance-first`: the default appearance. Omit to use
        /// the stored `rich_style_precedence` setting.
        #[arg(long, value_enum)]
        rich_style_precedence: Option<RichStylePrecedenceArg>,
        /// Store a PASSWORD field's value in the saved file, in plain text.
        ///
        /// By default a password field is drawn as asterisks and its value
        /// is not written to /V, as ISO 32000 §12.7.4.3 recommends: anyone
        /// who opens the file could read it. Use this only when a later
        /// submitter must receive the password from the saved file.
        #[arg(long)]
        store_password_values: bool,
    },

    /// Regenerate widget appearances and clear /NeedAppearances (Pass 7.1).
    ///
    /// For every text/choice field that has no baked appearance — or, when
    /// the document sets /NeedAppearances, every such field — the widget
    /// appearance is rebuilt from the field's stored value (§12.7.3.3), and
    /// the /NeedAppearances flag is removed so pdfcer never emits a stale
    /// "appearances need regenerating" assertion on a file it just fixed
    ///. Buttons are untouched (state selections, not generated).
    RegenerateAppearances {
        /// Input PDF.
        input: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// When a rich-text field's style string (/DS) and its default
        /// appearance (/DA) both set the font, size or colour of text that
        /// sets none itself, which one wins. The standard does not say.
        /// `rich-style-first`: the style string (the default).
        /// `default-appearance-first`: the default appearance. Omit to use
        /// the stored `rich_style_precedence` setting.
        #[arg(long, value_enum)]
        rich_style_precedence: Option<RichStylePrecedenceArg>,
    },

    /// Write the drawn look into markup annotations that have none.
    ///
    /// pdfcer draws an Ink, Highlight, Underline, StrikeOut, Squiggly,
    /// Square, Circle, Polygon, PolyLine, Line or FreeText annotation that
    /// stores no appearance from its own shape and colours, without
    /// changing the file. This command stores that drawing as each one's
    /// appearance (/AP), for a viewer that shows nothing otherwise. The page
    /// looks the same before and after. Each annotation's other settings are
    /// kept; its /Rect grows only when the drawing extends past it (a line's
    /// arrowheads). Locked annotations, pdf dimensions and anything without
    /// enough to draw from are left alone and listed with the reason.
    BakeAppearances {
        /// Input PDF.
        input: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// What a text box's colour paints when it has no interior colour:
        /// fill (as Acrobat reads it) fills the box; border draws the
        /// outline. The standard does not say; the choice is written into
        /// the file. Without the flag, the settings file's `free_text_c` is
        /// used (fill if unset).
        #[arg(long, value_enum)]
        free_text_c: Option<crate::viewer_preview::FreeTextCArg>,
    },

    /// Write a copy made to be handed to a print service.
    ///
    /// Every annotation and form field set to print, 3D posters included,
    /// becomes page content; everything set not to print is left out; no
    /// interactive form, signature or encryption carries over. Use it when
    /// the print service takes one PDF and may not draw annotations itself.
    /// The input is not changed. The copy is renumbered, so it is not an
    /// edit of the input and cannot be appended to it.
    ///
    /// An encrypted input needs --open-password. The copy is NOT encrypted,
    /// so send it and delete it. The input is refused (exit 9) when its
    /// password does not allow printing, or allows only low-quality printing,
    /// and when a redaction is staged.
    ///
    /// Prints the counts and one `disclosure:` line per fact, and
    /// exits 0 even when an annotation set to print had nothing to paint.
    PrintReady {
        /// Input PDF.
        input: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// What a text box's colour paints when it has no interior colour
        /// and pdfcer has to draw it: fill (as Acrobat reads it) fills the
        /// box; border draws the outline. Without the flag, the settings
        /// file's `free_text_c` is used (fill if unset).
        #[arg(long, value_enum)]
        free_text_c: Option<crate::viewer_preview::FreeTextCArg>,
        /// Apply the document's print settings for its layers, as a viewer's
        /// print does, and fix the result in the copy. Without this the
        /// document's default layer state stands, which is what the standard
        /// asks of a batch print.
        #[arg(long)]
        apply_print_usage: bool,
    },

    /// Flatten interactive form fields into page content (Pass 7.1).
    ///
    /// DESTRUCTIVE. Each field's appearance is burned into its page's
    /// content stream and the field is removed from /AcroForm and /Annots —
    /// the fields stop being interactive. Under the default incremental save
    /// the pre-flatten values remain recoverable in the prior revision;
    /// `--full-rewrite` writes a single revision that removes even that
    ///. Refused on a certified document (flatten is structural).
    Flatten {
        /// Input PDF.
        input: PathBuf,
        /// Only flatten these fully-qualified field names (repeatable).
        /// Omit to flatten every field.
        #[arg(long = "field", value_name = "NAME")]
        fields: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Write a single-revision full rewrite that physically removes the
        /// pre-flatten field data, instead of the default incremental
        /// save which leaves it recoverable in the prior revision.
        #[arg(long)]
        full_rewrite: bool,
    },

    /// Export a filled form's field data to FDF or XFDF (Pass 7.1).
    ///
    /// Read-only: writes the document's present field values to a standalone
    /// data file. FDF is a PDF-like data file; XFDF is its XML form. The
    /// source PDF path is embedded as a hint so a reader knows the data's
    /// origin.
    ExportData {
        /// Input PDF (read, never modified).
        input: PathBuf,
        /// Output data file.
        #[arg(short, long)]
        output: PathBuf,
        /// Data format to write.
        #[arg(long, value_enum, default_value_t = DataFormat::Fdf)]
        format: DataFormat,
    },

    /// Import form-field data from an FDF or XFDF file (Pass 7.1).
    ///
    /// Sets each named field's value (dispatched by the target field's type)
    /// and regenerates its appearance, then saves. A named field the
    /// document does not have is counted and skipped, never an error. The
    /// data format is detected from the file's content.
    ImportData {
        /// Input PDF.
        input: PathBuf,
        /// The FDF/XFDF data file to import.
        #[arg(long)]
        data: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Save a PDF and verify the round-trip invariant (ARCHITECTURE.md §5).
    ///
    /// Loads the document, saves it in the chosen mode, and checks the
    /// result: byte identity where the mode promises it, reloadability
    /// always, and — unless `--no-raster` is given — that page 1
    /// re-renders to an identical raster. Exits 0 only if every check
    /// the mode promises passed; see the exit-code table in
    /// `pdfcer --help` and the module documentation.
    RoundTrip {
        /// Input PDF.
        input: PathBuf,
        /// Which save path to exercise.
        #[arg(long, value_enum, default_value_t = RoundTripMode::Incremental)]
        mode: RoundTripMode,
        /// Write the produced file here. Omit to verify in memory only —
        /// which is what a corpus sweep wants, since it never needs the
        /// bytes it just checked.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// `/Producer` handling for `--mode full` (ignored otherwise:
        /// incremental save never touches `/Info`).
        ///
        /// `preserve` is the default here, unlike the pdfcer-core API
        /// default, because this subcommand's job is verification and a
        /// stamped `/Producer` is a deliberate byte change that would
        /// make the per-object identity check fail for one object by
        /// design. Ask for `set` explicitly when you want authorship.
        #[arg(long, value_enum, default_value_t = ProducerArg::Preserve)]
        producer: ProducerArg,
        /// Device pixels per PDF user-space unit for the raster oracle
        /// (`scale = dpi / 72`), matching `render-page --scale`.
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        /// Skip the raster comparison. Faster, and the only option for
        /// a document whose page 1 does not render at all.
        #[arg(long)]
        no_raster: bool,
    },

    /// Edit a page's own text in place (Pass 14.1): re-encode a run + relayout.
    ///
    /// Locates `--find` on `--page` — inside one show operator, or (`Pass 256.0`) across CONSECUTIVE show operators that share font resource, size and baseline, the shape a producer writes when it emits one glyph per operator, re-encodes
    /// `--replace` in that run's OWN font encoding (inverting /Encoding, never
    /// /ToUnicode which is one-way and lossy, ISO 32000-1 §9.6.6), preserves
    /// the §9.4.4 advance so un-edited text stays put, relayouts the edited
    /// line (reflow by default; the line may overflow the original margin,
    /// which is disclosed), and saves INCREMENTALLY. The prior text survives
    /// in the document's revision history by design (disclosed) -- to truly
    /// remove text, use `redact-apply` (a distinct, security operation). A
    /// character the run's font cannot provide is REFUSED by name (the
    /// font-on-edit gate). An embedded TrueType SUBSET takes a character its
    /// program outlines but the document never showed by adding that code's
    /// width to the font dictionary (printed; the program is unchanged), and
    /// refuses one the program does not outline. `--font-dir` supplies
    /// non-embedded faces.
    EditText {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number to edit.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Text to find within a single run on the page.
        ///
        /// May be **empty** when `--pin-span` is given, which means *"the
        /// whole pinned show operator"* — see that flag. Empty WITHOUT a pin
        /// is refused, so forgetting the pin cannot silently restyle an
        /// operator pdfcer chose.
        #[arg(long, default_value = "")]
        find: String,
        /// Pin the target show operator by its **byte span**, as
        /// `START:LEN`, instead of (or as well as) searching for text.
        ///
        /// Get the numbers from `extract-text --json --spans`, whose glyphs
        /// carry `op_start` / `op_len` / `stream`. The span indexes the
        /// **decoded** content buffer named by `stream` — a page's
        /// `/Contents` are concatenated into one buffer and every form
        /// XObject is a separate one, so a form's span pinned against the
        /// page finds nothing.
        ///
        /// # Why pin at all
        ///
        /// Because `--find` describes a target that may already be known.
        /// A caller holding an operator had to hand back a string for pdfcer
        /// to search for inside that very operator, and rebuilding that
        /// string is where it goes wrong: `/ToUnicode` may map ONE glyph to
        /// SEVERAL characters (§9.10.3 — an `ffl` ligature is one glyph and
        /// three characters), so a string rebuilt from extracted text need
        /// not match the operator's own decoded text. That failure is
        /// invisible on unligatured test text and routine on real typeset
        /// copy.
        ///
        /// With a pin and an empty `--find`, the whole operator is the
        /// target and nothing has to be described. The report discloses the
        /// extent it took.
        #[arg(long = "pin-span", value_name = "START:LEN")]
        pin_span: Option<String>,
        /// Let `--find` BEGIN at `--pin-span` and run on across the following
        /// operators, instead of having to lie inside the pinned one.
        ///
        /// This is the flag for text that **repeats on the page**. `--find`
        /// alone lets pdfcer pick an occurrence — and not necessarily the
        /// first: it prefers a match inside a SINGLE operator anywhere on the
        /// page over one that spans operators above it, so a spanning run can
        /// be unreachable by `--find` alone. `--pin-span` alone confines the
        /// match to one operator, and a producer that emits one glyph per
        /// operator will not have the whole run in any single one. Together,
        /// with this flag, they say *"this occurrence, and keep going"*.
        ///
        /// Refused unless `--pin-span` is given, since it has nothing to
        /// start from otherwise.
        #[arg(long = "span-from-pin", requires = "pin_span")]
        span_from_pin: bool,
        /// Replacement text (re-encoded into the run's font).
        #[arg(long)]
        replace: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Pin survivors with a compensating TJ instead of reflowing the line.
        #[arg(long)]
        pin: bool,
        /// Operator-supplied font folder for non-embedded runs, and the faces
        /// `--augment-subset` may extend from. Repeatable.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// When the run's embedded TrueType subset has no glyph for a typed
        /// character, append it from the `--font-dir` face the subset was
        /// cut from. That face must carry the same PostScript name, the same
        /// design grid and identical outlines for the glyphs both share; the
        /// edit writes a new font program under a new subset tag and prints
        /// what it matched.
        #[arg(long = "augment-subset")]
        augment_subset: bool,
        /// Which shared glyphs `--augment-subset` compares: `all-shared`
        /// (every glyph both fonts map) or `shown-only` (only characters the
        /// document shows in that font, tolerating a revised installed face).
        #[arg(
            long = "augment-check",
            value_name = "all-shared|shown-only",
            default_value = "all-shared",
            value_parser = ["all-shared", "shown-only"],
            requires = "augment_subset"
        )]
        augment_check: String,
        /// When the installed face's hinting programs differ from the
        /// subset's: `strip` the appended glyphs' hinting, or `refuse`.
        #[arg(
            long = "augment-hinting",
            value_name = "strip|refuse",
            default_value = "strip",
            value_parser = ["strip", "refuse"],
            requires = "augment_subset"
        )]
        augment_hinting: String,
        /// When the run's font cannot carry the replacement, set the
        /// replacement in another font on the page whose name says it is the
        /// same face (subset tag aside), then switch back for the text after
        /// it. Only for a match inside one `Tj`/`TJ`; prints the font used.
        #[arg(long = "sibling-fonts")]
        sibling_fonts: bool,
        /// When the run's embedded TrueType program draws a typed character
        /// its font cannot encode, set that character through a new CID font
        /// over the same program. Which program the new font embeds; printed.
        /// Also whether a CID subset extended from an installed font
        /// (--augment-subset) keeps its cmap table: only `share` keeps it.
        #[arg(long = "cid-font-program", value_enum, default_value = "strip")]
        cid_font_program: CidProgramArg,
        /// When the run's font cannot encode some typed characters, set just
        /// those characters in this font and keep the rest in the run's font.
        /// NAME is a font already on the page, by resource name (F1) or font
        /// name (Helvetica), or else a standard 14 font name, which is added
        /// as a new resource. Tried only after every route that keeps the run's font
        /// refuses. Prints which characters went to which font.
        ///
        /// `auto` picks an installed face from the settings file's font
        /// folders and each --font-dir: first one whose PostScript name is
        /// the run's font's, then one of the same family and style (serif or
        /// sans, fixed pitch, italic, weight, width), then any face holding
        /// every character needed, else the closest standard 14 font. A face
        /// whose own licence bits forbid embedding or editing it is skipped
        /// and named; there is no way to override that. Prints the face, how
        /// it was matched and its file as face_match= rung= source=.
        /// A settings file line `fallback_font = NAME|auto` supplies this
        /// when neither flag is given.
        #[arg(
            long = "fallback-font",
            value_name = "NAME|auto",
            conflicts_with = "fallback_font_file"
        )]
        fallback_font: Option<String>,
        /// Like --fallback-font, but embeds a subset of this TrueType file
        /// (.ttf) for the characters the run's font cannot encode.
        #[arg(long = "fallback-font-file", value_name = "PATH")]
        fallback_font_file: Option<PathBuf>,
        /// When the exact edit is refused and a workaround is on offer (the
        /// refusal names it), apply it: join a match split across text
        /// objects, rewrite a ' or " operator as T* and Tj, or else retype --
        /// remove the run's show operators and set the new text at the run's
        /// position, size, colour and spacing, in the run's font when it can
        /// encode the text, else in --fallback-font (default: the standard
        /// 14 font closest to the run's font in style -- Times, Helvetica
        /// or Courier, bold and italic as the run's font is).
        /// Prints which workaround it used. A retype loses the run's kerning,
        /// and an incremental save keeps the removed text in the prior
        /// revision. A settings file line `workarounds = always` turns this
        /// on for every run.
        #[arg(long = "workaround")]
        workaround: bool,
        /// Which content stream to edit (Pass 119.0): `auto` (default -- the
        /// page's own content first, then each form XObject it paints, in
        /// paint order), `page` (the page's own content ONLY), or `form:N`
        /// (that form XObject's stream, by object number).
        ///
        /// On a CAD-exported drawing nearly every label lives inside a form
        /// XObject, so `auto` is what finds them; `page` reproduces the
        /// pre-119.0 reach for a batch script that wants a hard failure rather
        /// than a widened search.
        #[arg(
            long = "target",
            value_name = "auto|page|form:N",
            default_value = "auto"
        )]
        target: String,
    },

    /// Format a page's own text in place (Pass 14.2): size, colour, font family.
    ///
    /// Locates `--find` on `--page` — inside one show operator, or (`Pass 256.0`) across CONSECUTIVE show operators that share font resource, size and baseline, the shape a producer writes when it emits one glyph per operator and applies any
    /// combination of three formatting changes to that run, reusing
    /// `edit-text`'s advance-preserving surgery (only the changed text-state
    /// operators differ), then saves INCREMENTALLY (the prior state survives in history
    /// by design; to truly remove content use `redact-apply`):
    ///
    /// - `--set-size N` changes ONLY the `Tf` size operand (never the colour
    ///   operator). Size never needs new glyphs, so it always works on
    ///   existing text; the line is relaid out (reflow by default, `--pin` to
    ///   pin the tail). Arbitrary point values and multi-size flattening are
    ///   pdfcer's own documented choices (Acrobat behaviour unconfirmed).
    /// - `--set-color MODEL:C,…` sets the fill colour and STORES THE CHOSEN
    ///   SPACE (`rgb:` -> `rg`, `cmyk:` -> `k`, `gray:` -> `g`) — pdfcer does
    ///   NOT force-convert to DeviceRGB the way Acrobat does. A run originally
    ///   painted in a non-device space is DISCLOSED as a narrowing conversion.
    /// - `--set-font NAME` swaps to an existing Bold/Italic (or any) font
    ///   RESOURCE (by resource key or `/BaseFont`), re-encoding the run into
    ///   that face. It is gated on COVERAGE: a target that cannot show every
    ///   character in the run is REFUSED by name with nothing applied (never
    ///   `.notdef`, never a silent substitution). A successful change never
    ///   embeds a font. An outlined/vector run has no font to swap and is
    ///   refused. `--font-dir` supplies non-embedded faces.
    ///
    /// Three direct text-state controls follow, each emitted for the
    /// matched run ONLY and explicitly restored to the run's ambient value
    /// immediately after it (text state persists for the whole content stream
    /// per ISO 32000-1 §9.3, and `q`/`Q` are illegal inside a text object per
    /// §8.2 Table 51, so the scope is closed by restoring BY VALUE):
    ///
    /// - `--char-spacing V` sets character spacing `Tc` (§9.3.2). Accepts
    ///   `0.5` or `0.5pt` (ABSOLUTE — unscaled text-space units, written as
    ///   typed at any size) and `20em` (RELATIVE — 20 THOUSANDTHS of an em,
    ///   the typographic tracking unit, NOT 20 ems), which is re-derived
    ///   against the run's size so a later resize stays correct.
    /// - `--h-scale PCT` sets horizontal scaling `Tz` (§9.3.4) as a percentage
    ///   of normal width; 100 is normal. It stretches the glyphs themselves,
    ///   not just the gaps, and also scales the spacing parameters.
    /// - `--superscript` / `--subscript` / `--no-script` set the baseline via
    ///   `Ts` (§9.3.7) plus a reduced `Tf` size. The size and rise ratios are
    ///   pdfcer's OWN documented defaults, NOT a parity claim (Acrobat's are
    ///   undocumented), and are printed by value in the report.
    ///
    /// Word spacing completes the family, and behaves differently from every
    /// flag above in two ways worth knowing BEFORE reaching for it:
    ///
    /// - `--word-spacing V` sets word spacing `Tw` (§9.3.3), same
    ///   `pt`/`em` unit grammar as `--char-spacing`. It applies to EVERY
    ///   occurrence of the single-byte character code 32 in the matched run —
    ///   leading spaces, trailing spaces and both halves of a doubled space
    ///   included. PDF has no per-gap word spacing; per-gap control is what
    ///   `TJ` numeric adjustments do, which is why `reflow --align justified`
    ///   distributes slack as `TJ` and not as `Tw`. The report prints how many
    ///   spaces were affected, including zero.
    /// - It is REFUSED, by name and with nothing applied, on a COMPOSITE
    ///   (Type 0 / CIDFont) run: §9.3.3 states word spacing "shall not apply
    ///   to occurrences of the byte value 32 in multiple-byte codes", so a
    ///   `Tw` there would be written into the file and do nothing. Use
    ///   `reflow` to redistribute inter-word space on a composite run.
    /// - `Tw` is multiplied by horizontal scaling (§9.4.4), so under a
    ///   `--h-scale 50` the visible gap is half the number given; the
    ///   disclosure quotes the effective value.
    ///
    /// If the run's ambient value for a parameter cannot be restored — it was
    /// inherited from outside the edited content stream — the edit is REFUSED
    /// by name with nothing applied, rather than guessing a default that would
    /// silently change content pdfcer did not touch. Changing a run's width
    /// inside a JUSTIFIED line invalidates that line's slack; pdfcer discloses
    /// that and offers re-justification instead of leaving it wrong.
    ///
    /// A formatting change inside a tagged (accessible) run PRESERVES its
    /// BDC/EMC+MCID wrapper and discloses that the structure tree went stale —
    /// pdfcer does not reproduce Acrobat's tag-corruption defect.
    FormatText {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number to format.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Text to find within a single run on the page.
        ///
        /// May be **empty** when `--pin-span` is given, which means *"the
        /// whole pinned show operator"* — see that flag. Empty WITHOUT a pin
        /// is refused, so forgetting the pin cannot silently restyle an
        /// operator pdfcer chose.
        #[arg(long, default_value = "")]
        find: String,
        /// Which match of `--find` inside the located operator to format,
        /// 1-based: `--find the --occurrence 2` restyles the second `the`.
        /// Past the last match the edit is refused as not found.
        #[arg(long, default_value_t = 1, value_name = "N")]
        occurrence: usize,
        /// Underline the matched text. The line is tied to the text: a
        /// later move, delete or reflow of the run redraws it. Combine with
        /// `--strikethrough` for both.
        #[arg(long, conflicts_with = "no_decoration")]
        underline: bool,
        /// Strike through the matched text (see `--underline`). The report
        /// prints `strike_source=` naming where the line's height came from:
        /// `font_table` (the font's own strikeout metric), `x_height` (half
        /// the font's x-height, inferred) or `quarter_em` (guessed).
        #[arg(long, conflicts_with = "no_decoration")]
        strikethrough: bool,
        /// Remove any underline or strikethrough from the matched text,
        /// splitting a longer decorated stretch around it.
        #[arg(long)]
        no_decoration: bool,
        /// Where `--underline` / `--strikethrough` take their position and
        /// thickness from. Kept with the line, so later edits redraw it the
        /// same way.
        #[arg(long, value_enum, default_value_t, value_name = "SOURCE")]
        decoration_metrics: DecorationMetricsArg,
        /// Pin the target show operator by its **byte span**, as
        /// `START:LEN`, instead of (or as well as) searching for text.
        ///
        /// Get the numbers from `extract-text --json --spans`, whose glyphs
        /// carry `op_start` / `op_len` / `stream`. The span indexes the
        /// **decoded** content buffer named by `stream` — a page's
        /// `/Contents` are concatenated into one buffer and every form
        /// XObject is a separate one, so a form's span pinned against the
        /// page finds nothing.
        ///
        /// # Why pin at all
        ///
        /// Because `--find` describes a target that may already be known.
        /// A caller holding an operator had to hand back a string for pdfcer
        /// to search for inside that very operator, and rebuilding that
        /// string is where it goes wrong: `/ToUnicode` may map ONE glyph to
        /// SEVERAL characters (§9.10.3 — an `ffl` ligature is one glyph and
        /// three characters), so a string rebuilt from extracted text need
        /// not match the operator's own decoded text. That failure is
        /// invisible on unligatured test text and routine on real typeset
        /// copy.
        ///
        /// With a pin and an empty `--find`, the whole operator is the
        /// target and nothing has to be described. The report discloses the
        /// extent it took.
        #[arg(long = "pin-span", value_name = "START:LEN")]
        pin_span: Option<String>,
        /// New font size in points (changes only the `Tf` size operand).
        #[arg(long)]
        set_size: Option<f64>,
        /// New DRAWN font size in points: what the page shows. The `Tf`
        /// operand is solved through the text matrix and CTM, so a CAD run
        /// at `1 Tf` under a 13.2x matrix asked for 24 is drawn at 24.
        /// Conflicts with --set-size.
        #[arg(long, value_name = "POINTS", conflicts_with = "set_size")]
        drawn_size: Option<f64>,
        /// New fill colour as `MODEL:comps`, comma-separated components in
        /// `0..=1`: `rgb:1,0,0` (red), `cmyk:0,1,1,0`, `gray:0.5`. The chosen
        /// device space is STORED (never force-converted to DeviceRGB).
        #[arg(long, value_name = "MODEL:C,..")]
        set_color: Option<String>,
        /// New font family/style: an existing page font resource, named by
        /// its resource key (`F2`) or its `/BaseFont` (`Times-Bold`), or a
        /// standard-14 face the page lacks, which is added as a new resource
        /// with no font program.
        #[arg(long, value_name = "NAME")]
        set_font: Option<String>,
        /// Restyle into the TrueType font in FILE (`.ttf`/`.otf` with glyf
        /// outlines), embedding a subset of it when the document does not
        /// already carry that face with the glyphs needed.
        ///
        /// The subset covers exactly the characters of `--find`, so `--find`
        /// is required. It is embedded as a Type0 font with Identity-H
        /// encoding and the run is re-encoded as two-byte glyph ids; the
        /// report states the glyph and byte counts. Refused when the font's
        /// licence forbids embedding, when it lacks a glyph for a character,
        /// or for CFF-outline fonts. Not with `--set-font`, `--bold` or
        /// `--italic`: the file names the face.
        #[arg(
            long = "embed-font",
            value_name = "FILE",
            conflicts_with_all = ["set_font", "bold", "italic"]
        )]
        embed_font: Option<PathBuf>,
        /// Character spacing `Tc` (§9.3.2) for the matched run. `0.5` or
        /// `0.5pt` is ABSOLUTE (unscaled text-space units); `20em` is
        /// RELATIVE and means 20 THOUSANDTHS of an em (the tracking unit) —
        /// not 20 ems — and is re-derived if the run is later resized.
        #[arg(long = "char-spacing", value_name = "V[pt|em]")]
        char_spacing: Option<String>,
        /// Word spacing `Tw` (§9.3.3) for the matched run — the final FF-H
        /// control. Same unit grammar as `--char-spacing`: `2` or `2pt` is
        /// ABSOLUTE (unscaled text-space units); `200em` is RELATIVE and
        /// means 200 THOUSANDTHS of an em, re-derived if the run is later
        /// resized. Applies to EVERY single-byte code 32 in the run —
        /// leading, trailing and doubled spaces included; there is no
        /// per-gap word spacing in PDF. REFUSED by name on a composite
        /// (Type 0 / CIDFont) run, where §9.3.3 makes it void.
        #[arg(long = "word-spacing", value_name = "V[pt|em]")]
        word_spacing: Option<String>,
        /// Horizontal scaling `Tz` (§9.3.4) for the matched run, as a
        /// percentage of normal glyph width. 100 is normal; must be > 0.
        #[arg(long = "h-scale", value_name = "PCT")]
        h_scale: Option<f64>,
        /// Text rendering mode `Tr` (§9.3.6) for the matched run, 0 to 7:
        /// 0 fill, 1 stroke, 2 fill then stroke, 3 invisible, 4 to 7 the
        /// same plus clip. 3 keeps an OCR correction invisible over the
        /// scan. Refused with --bold-synthetic, which is itself mode 2.
        #[arg(long = "render-mode", value_name = "0-7")]
        render_mode: Option<u8>,
        /// Fill opacity for the matched run, 0 (invisible) to 1 (opaque),
        /// written as a graphics state (`/ca`, §8.4.5) before the run; the
        /// opacity in effect after it is put back. Refused when that opacity
        /// is set by a graphics state pdfcer cannot read.
        #[arg(long = "set-opacity", value_name = "0-1")]
        set_opacity: Option<f64>,
        /// Raise the matched run to superscript (`Ts` rise + reduced size).
        #[arg(long, conflicts_with_all = ["subscript", "no_script"])]
        superscript: bool,
        /// Lower the matched run to subscript (`Ts` drop + reduced size).
        #[arg(long, conflicts_with = "no_script")]
        subscript: bool,
        /// Reset the matched run to the baseline (`0 Ts`, size unchanged) —
        /// how an inherited non-zero rise is flattened for one run.
        #[arg(long = "no-script")]
        no_script: bool,
        /// Free-form baseline rise `Ts` (§9.3.7) for the matched run — pdfcer's
        /// deliberate EXCEED over Acrobat, which exposes only the coarse
        /// superscript/subscript toggle. `3.25` or `3.25pt` is ABSOLUTE
        /// (unscaled text-space units, written exactly as typed); `280em` is
        /// RELATIVE and means 280 THOUSANDTHS of an em, re-derived if the run
        /// is later resized. Positive raises the baseline. A rise moves the
        /// run WITHOUT changing its advance, so nothing after it shifts.
        /// Conflicts with the script toggles: both write `Ts`.
        #[arg(
            long,
            value_name = "V[pt|em]",
            conflicts_with_all = ["superscript", "subscript", "no_script"]
        )]
        rise: Option<String>,
        /// Apply SYNTHETIC bold: text rendering mode 2 (fill-then-stroke)
        /// with a user-space stroke width and the stroking colour matched to
        /// the fill (§9.3.6). A synthesised weight is the regular letterforms
        /// thickened, not a real typeface. Nothing is synthesised without
        /// this flag.
        ///
        /// WHAT HAPPENS IF A REAL BOLD FACE IS AVAILABLE depends on
        /// `--style-policy` (or the stored `style_policy` setting): `auto`
        /// applies the synthesis and NAMES the face it passed over, `warn`
        /// does the same and warns, `refuse` stops and points at that face.
        /// `refuse` is what this command always did before that became a
        /// choice.
        ///
        /// "Available" means a face already present as a resource ON THIS
        /// PAGE that `--set-font` WOULD ACCEPT for THIS RUN's characters —
        /// pdfcer checks before it recommends and quotes the exact
        /// `--set-font` argument. If no face of the run's own family can show
        /// the run, a usable face from ANOTHER family is offered and the
        /// message says so outright.
        ///
        /// It does NOT include the standard-14 bold names
        /// (`Helvetica-Bold`, `Times-Bold`, `Courier-Bold`), which
        /// `--set-font` can bind with no embedding at all. So "no real bold
        /// face is available" is a statement about this page's resources, not
        /// about what pdfcer can do. Ask `font-preflight` first.
        #[arg(long = "bold-synthetic")]
        bold_synthetic: bool,
        /// Make the run BOLD and let pdfcer choose how (`Pass 179.0`): a real
        /// bold face already on the page if one can show the text, else the
        /// standard-14 bold sibling of the run's own family (`Helvetica` →
        /// `Helvetica-Bold`, nothing embedded), else — only with
        /// `--embed-styled-face` — a bold face of the run's family from
        /// `--font-dir`, subset and embedded, else the synthetic stroke —
        /// the last step subject to `--style-policy` (`refuse` stops there
        /// and names `--bold-synthetic` as the explicit override). The rung
        /// taken is printed. Not with `--set-font` (name the styled face
        /// directly) or `--bold-synthetic`.
        #[arg(long, conflicts_with_all = ["set_font", "bold_synthetic"])]
        bold: bool,
        /// Make the run ITALIC the same automatic way (`--bold` describes
        /// the ladder); the two combine, per axis — a real Bold may bind
        /// while Italic is synthesised in the same operation.
        #[arg(long, conflicts_with_all = ["set_font", "italic_synthetic"])]
        italic: bool,
        /// Take BOLD off the run. A face that is bold by name
        /// (`Helvetica-Bold`) is swapped for the face of the SAME family
        /// without bold: one already on the page, else the standard-14
        /// sibling, else — with `--embed-styled-face` — one from
        /// `--font-dir`. A bold pdfcer (or another producer) synthesised
        /// with a `2 Tr` stroke is removed instead, back to `0 Tr`. Refused
        /// when no plain face of the family can show the run. The step taken
        /// is printed. Combines with `--italic` / `--no-italic`.
        #[arg(long = "no-bold", conflicts_with_all = ["set_font", "bold_synthetic", "bold"])]
        no_bold: bool,
        /// Take ITALIC off the run, the same way as `--no-bold`; a synthetic
        /// oblique shear is removed from the text matrix (refused, like
        /// `--italic-synthetic`, when a Td/TD/T* follows in the same text
        /// object, or with `--pin`).
        #[arg(long = "no-italic", conflicts_with_all = ["set_font", "italic_synthetic", "italic"])]
        no_italic: bool,
        /// Let `--bold`/`--italic` EMBED a matching face from `--font-dir`
        /// before falling back to the synthetic style.
        ///
        /// pdfcer looks in the font folders for a face of the run's own
        /// family carrying exactly the requested style (`Arial-BoldMT` for
        /// bold on `ArialMT` text), keeps only the glyphs of `--find`, and
        /// adds it to the document; the report names the face and its size.
        /// A face of another family is never taken. Embedding is never
        /// inferred from `--font-dir` alone, so this flag is the request.
        /// Needs `--find`, `--font-dir`, and a `--bold`, `--italic`,
        /// `--no-bold` or `--no-italic`.
        /// TrueType (`.ttf`) faces only.
        #[arg(long = "embed-styled-face", requires = "font_dirs")]
        embed_styled_face: bool,
        /// Apply SYNTHETIC italic: a 12-degree oblique shear premultiplied
        /// into the run's text matrix. Same `--style-policy` handling as
        /// `--bold-synthetic`. REFUSED when a Td/TD/T* next-line operator
        /// follows the run inside the same text object (the injected matrix
        /// would displace that line), and refused with `--pin`.
        #[arg(long = "italic-synthetic")]
        italic_synthetic: bool,
        /// What to do when a bold/italic request needs a FALLBACK, for this
        /// run only. Omit to use the stored `style_policy` setting.
        ///
        /// Bold is not a switch in a PDF -- it is a different typeface -- so
        /// pdfcer prefers a real face and thickens the letters only when it
        /// cannot find one. That preference never changes; this decides only
        /// what pdfcer does about having fallen back.
        ///
        /// `auto` just does it and reports which it used, and is the default.
        /// `warn` says so loudly when the weight was faked. `refuse` stops an
        /// explicit `--bold-synthetic` when a real face was available and
        /// names that face, which is what pdfcer always did before this became
        /// a choice.
        ///
        /// Naming a font with `--set-font`, or forcing the fake one with
        /// `--bold-synthetic`, always works and is not affected by this.
        #[arg(long, value_enum)]
        style_policy: Option<StylePolicyArg>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Pin survivors with a compensating TJ instead of reflowing the line
        /// (only affects a size/font change; colour never shifts the line).
        #[arg(long)]
        pin: bool,
        /// Operator-supplied font folder for non-embedded runs.
        /// Repeatable.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// Which content stream to format (Pass 119.2): `auto` (default -- the
        /// page's own content first, then each form XObject it paints, in paint
        /// order), `page` (the page's own content ONLY), or `form:N`.
        ///
        /// Same selector `edit-text --target` takes, and for the same reason:
        /// on a CAD-exported drawing the text worth restyling lives inside a
        /// form XObject. `pdfcer inspect --forms` lists them.
        #[arg(
            long = "target",
            value_name = "auto|page|form:N",
            default_value = "auto"
        )]
        target: String,
    },

    /// Re-wrap (reflow) a recognized paragraph in place (Pass 15.1).
    ///
    /// Applies an EXPLICIT within-block reflow: the recognized paragraph
    /// `--block` on `--page` is greedily re-wrapped to `--width` (default: a
    /// table cell's inner width for a cell block, else the block's own
    /// detected box width) at `--align` (default: auto-detected
    /// from the block's glyph x-positions and preserved — left/right/center/
    /// justify) and `--leading` (default: the block's measured baseline gap),
    /// and ONLY that block's own content-stream object is re-emitted at the
    /// new per-line origins/breaks. JUSTIFIED full lines distribute their
    /// slack as per-gap `TJ` numbers (ISO 32000-1 §9.4.3); the last line of a
    /// paragraph is never stretched. The save is INCREMENTAL — the prior text
    /// survives in the document's revision history by design (disclosed); to
    /// truly remove text use `redact-apply` (a distinct, security operation).
    ///
    /// Preview first with `inspect --reflow-preview` (Pass 15.0, read-only).
    /// A reflow that grows the block past the page bottom EMITS the off-page
    /// content at its true position and DISCLOSES the overflow — it never
    /// silently clips or drops content. Text that no longer fits its table
    /// cell is emitted and reported; the cell is not resized. A composite
    /// (Type0/CJK) block, a rotated/skewed block, or a block sharing a text
    /// object with other content is REFUSED by name (a clean, named non-zero
    /// exit — never a crash). A tagged block's BDC/EMC+MCID wrapper is preserved and its
    /// stale /ActualText disclosed.
    Reflow {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number holding the block to reflow.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// 0-based index of the recognized block (paragraph) to reflow.
        #[arg(long, default_value_t = 0)]
        block: usize,
        /// Wrap width in points (default: a table cell's inner width for a
        /// cell block, else the block's detected box width).
        #[arg(long)]
        width: Option<f64>,
        /// Alignment override: `left`, `right`, `center`, or `justified`
        /// (default: auto-detected from glyph x-positions and preserved).
        #[arg(long)]
        align: Option<String>,
        /// Leading (baseline-to-baseline) in points (default: the block's
        /// measured baseline gap).
        #[arg(long)]
        leading: Option<f64>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
    },

    /// Replace a recognized paragraph's whole text and re-wrap it.
    ///
    /// The block (`--block`, numbered as `reflow` numbers them, or the one
    /// under `--at x,y`) loses its text and gets `--text` instead, set in the
    /// font, size and colour of its FIRST run and greedily wrapped at the
    /// block's width (or `--width`) under its detected alignment and leading.
    /// The first line keeps its origin; a `\n` in the text starts a new
    /// paragraph. Characters the font cannot encode refuse the whole edit,
    /// each one named; nothing is written. Every line break, the overflow
    /// past the block's old bottom, any font substitution, glyphs added and
    /// removed marked content are printed. The save is INCREMENTAL by
    /// default, so the old text stays in the revision history; use
    /// `redact-apply` to remove text for good.
    EditBlockText {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number holding the block.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// 0-based index of the recognized block (paragraph) to replace.
        #[arg(long, conflicts_with = "at", required_unless_present = "at")]
        block: Option<usize>,
        /// Pick the block under this page point instead of `--block`, in
        /// points from the page's lower-left corner. Its index and current
        /// text are printed first.
        #[arg(long, value_name = "X,Y")]
        at: Option<String>,
        /// The new text. A newline is a paragraph break.
        #[arg(
            long,
            conflicts_with = "text_file",
            required_unless_present = "text_file"
        )]
        text: Option<String>,
        /// Read the new text from this UTF-8 file instead of `--text`.
        #[arg(long, value_name = "PATH")]
        text_file: Option<PathBuf>,
        /// Wrap width in points (default: the block's own width).
        #[arg(long)]
        width: Option<f64>,
        /// When the first run's font cannot carry the text, use another font
        /// on the page whose name says it is the same face. Printed.
        #[arg(long = "sibling-fonts")]
        sibling_fonts: bool,
        /// When the run's embedded TrueType program draws a typed character
        /// its font cannot encode, set that character through a new CID font
        /// over the same program. Which program the new font embeds; printed.
        #[arg(long = "cid-font-program", value_enum, default_value = "strip")]
        cid_font_program: CidProgramArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// Add NEW text as real page content (FF-D).
    ///
    /// Two modes: **point** (`--at "x,y"`) shows the whole `--text` as one
    /// un-wrapped line; **boxed** (`--box "x,y,w,h"`) wraps `--text` to the
    /// box width via the same greedy breaker `reflow` uses, laid out top-anchored from
    /// the box top with `--align` (left|center|right|justify). Exactly one of
    /// `--at`/`--box` is required. Either mode APPENDS a fresh `BT…ET` run
    /// (default user space, §9.4.4) as a new content stream in the page
    /// `/Contents` array (ISO 32000-1 §7.7.3.3) — every ORIGINAL
    /// content stream stays byte-identical; only the page dict's
    /// `/Contents` reference, one new stream, and one new `/Font` entry change.
    /// The run defaults to a bundled Standard-14 face (`--font`, default
    /// Helvetica), written by name+code with NO embedding (§9.6.2.2) — the most
    /// editable font case, never limited by an embedded subset. A character the chosen face cannot represent is
    /// REFUSED by name — a clean, named non-zero exit,
    /// never a crash or a faked glyph.
    ///
    /// This is genuine page content, NOT a `/FreeText` annotation: the
    /// added run is thereafter editable with `edit-text`, formattable with
    /// `format-text`, and reflowable with `reflow`, exactly like the page's own
    /// text. The save is INCREMENTAL. On a TAGGED page the new run is untagged
    /// and that is disclosed (no structure element is fabricated). If the
    /// page inherited its `/Resources`, pdfcer gives it its own (referencing the
    /// same shared sub-dictionaries) rather than mutating the shared ancestor
    /// (§7.7.3.4) — also disclosed. `--font-dir` registers an operator-supplied
    /// face so the disclosed provenance is `Supplied` (shapes only; the written
    /// dict is identical).
    AddText {
        /// Input PDF.
        input: PathBuf,
        /// Place what is added on this layer, named exactly as
        /// `list-layers` prints it. Refused (exit 9) when no layer has the
        /// name, or several do; pick one of those with `--layer-id`.
        #[arg(long, conflicts_with = "layer_id")]
        layer: Option<String>,
        /// Place what is added on the layer with this object number, the
        /// `id=` `list-layers` prints.
        #[arg(long)]
        layer_id: Option<u32>,
        /// Mark what is added as the hand signature for this signature
        /// field (its fully qualified name). The mark is ordinary page
        /// content, findable again with `list-hand-signatures`; no signature
        /// field or certificate signature is touched.
        #[arg(long, value_name = "FIELD")]
        hand_signature: Option<String>,
        /// Write the new text into the page's OCR layer, recorded under
        /// ENGINE (default `manual`), so a later `ocr` run treats it as part
        /// of that layer: `--existing replace` replaces it with the rest.
        /// Written invisible (render mode 3) unless `--render-mode` says
        /// otherwise.
        #[arg(long, value_name = "ENGINE", num_args = 0..=1, default_missing_value = "manual")]
        ocr_layer: Option<String>,
        /// 1-based page number to add text to.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// POINT mode (16.0): origin `x,y` in points (default user space) — the
        /// run's absolute text-matrix translation (§9.4.2), e.g. `72,700`. The
        /// whole `--text` is one un-wrapped line. Mutually exclusive with
        /// `--box`; exactly one of `--at`/`--box` is required.
        #[arg(long, value_name = "X,Y")]
        at: Option<String>,
        /// BOXED mode (16.1): wrap `--text` to the rectangle `x,y,w,h` (points;
        /// `x,y` = lower-left corner), laid out top-anchored from the box top
        /// via the shipped 15.x greedy breaker. Multi-line, honours `--align`.
        /// Mutually exclusive with `--at`. Text taller than the box, or growing
        /// past the page, is DISCLOSED and still emitted in full.
        #[arg(long = "box", value_name = "X,Y,W,H")]
        wrap_box: Option<String>,
        /// BOXED mode alignment: `left` (default) | `center` | `right` |
        /// `justify`. A fresh box has no glyphs to auto-detect from, so
        /// alignment is an explicit choice (justify distributes inter-word
        /// slack; the last line of each paragraph is left un-stretched).
        #[arg(long, value_name = "MODE")]
        align: Option<String>,
        /// BOXED mode leading (baseline-to-baseline, points). Omitted = the
        /// derived default `1.2 x size` (disclosed).
        #[arg(long, value_name = "PT")]
        leading: Option<f64>,
        /// The text to add. In BOXED mode a `\n` (literal newline in the
        /// argument) forces a hard line break; runs of spaces collapse.
        #[arg(long)]
        text: String,
        /// Standard-14 `BaseFont` name (`Helvetica`, `Times-Roman`, `Courier`,
        /// `Symbol`, …) or `auto` (= Helvetica). Exact §9.6.2.2 spelling.
        #[arg(long, default_value = "auto")]
        font: String,
        /// Font size in points.
        #[arg(long, default_value_t = 12.0)]
        size: f64,
        /// Fill colour as `r,g,b` components in `0..=1` (e.g. `1,0,0` red),
        /// or as `MODEL:comps` to write it in that device space: `gray:0.5`,
        /// `rgb:1,0,0`, `cmyk:0,1,1,0`. Omitted = black.
        #[arg(long, value_name = "COLOUR")]
        color: Option<String>,
        /// Text rendering mode `Tr` (§9.3.6), 0 to 7; default 0 (fill), or 3
        /// with `--ocr-layer`. 3 writes the text INVISIBLE: searchable and
        /// selectable but not painted.
        #[arg(long = "render-mode", value_name = "0-7")]
        render_mode: Option<u8>,
        /// Fill opacity of the new text, 0 (invisible) to 1 (opaque),
        /// written as a graphics state (`/ca`, §8.4.5) inside the run's own
        /// save/restore. Omitted = the page's opacity.
        #[arg(long, value_name = "0-1")]
        opacity: Option<f64>,
        /// Operator-supplied font folder: registering a face for
        /// the chosen `--font` name discloses provenance `Supplied`. Repeatable.
        #[arg(long = "font-dir", value_name = "DIR")]
        font_dirs: Vec<PathBuf>,
        /// SUBSET AND EMBED this font file, so the saved PDF carries its own
        /// glyphs for the added text.
        ///
        /// Without this, `add-text` writes a Standard-14 face by name with no
        /// embedding, which means the text is limited to that face's
        /// repertoire — in practice WinAnsi, so no Greek, Cyrillic, CJK or
        /// Hebrew at all. With it, pdfcer reads the given face, keeps only the
        /// glyphs this text needs, and adds them to the document as a new
        /// `/Type0` resource. Nothing already in the file is rewritten.
        ///
        /// This is ALWAYS explicit and never inferred — not from
        /// `--font-dir`, not from the text needing it. Embedding
        /// changes the file size and redistributes someone else's font, so
        /// pdfcer will refuse rather than decide for you.
        ///
        /// TrueType (`.ttf`) only; a CFF/PostScript
        /// (`.otf`) face is refused by name. `--box` is not yet supported
        /// with an embedded face.
        #[arg(long = "embed-font", value_name = "FONT-FILE")]
        embed_font: Option<PathBuf>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
    },
    /// **Import a plain-text file as PDF pages** — the round trip back from
    /// `extract-text`.
    ///
    /// Reads `TEXT_FILE` (UTF-8), wraps it to a column of your page template,
    /// and creates **as many pages as the text needs**. This is the import half
    /// of `extract-text`: text could come out of a document and there was no
    /// route back in. `add-text` is the neighbouring verb and is deliberately
    /// different — it places a run on ONE page and emits whatever will not fit
    /// past the paper edge, which is right for a note and would silently lose
    /// most of a text file.
    ///
    /// With `--input` the pages are inserted into that document at
    /// `--position`. Without it, pdfcer creates the document.
    ///
    /// Everything pdfcer decides on the way is printed: how many pages, how
    /// many lines per page, characters placed, tabs collapsed (indentation is
    /// LOST — PDF has no tab stops), form feeds honoured as page breaks,
    /// control characters removed, and blank pages kept. A character the
    /// Standard-14 face cannot represent — anything outside WinAnsi, so Greek,
    /// Cyrillic, CJK — **refuses the whole import and names every one of them**
    /// rather than dropping it; `--drop-unmappable` places the rest instead and
    /// reports exactly which characters were lost.
    ///
    /// A form feed (U+000C) is honoured as an explicit page break, which is the
    /// separator `extract-text --page-separator formfeed` writes — so an
    /// exported, edited, re-imported file keeps its pagination.
    PlaceText {
        /// The plain-text file to import (UTF-8; a leading byte-order mark is
        /// stripped, CRLF and lone CR both read as one line break).
        text_file: PathBuf,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Insert the created pages into this PDF. Omit to have pdfcer create
        /// the document (a fresh file of exactly the pages the text needs).
        #[arg(long)]
        input: Option<PathBuf>,
        /// Where the created pages go in `--input`: `end` (default), `start`,
        /// `before:N` or `after:N` with N a 1-based page number. Ignored
        /// without `--input`.
        #[arg(long, value_name = "WHERE", default_value = "end")]
        position: String,
        /// Sheet size: `letter` (default), `legal`, `a4`, `a3`, `tabloid`,
        /// `ansi-d`, … Superseded by `--page-size`.
        #[arg(long, default_value = "letter")]
        paper: String,
        /// Turn the sheet on its side.
        #[arg(long)]
        landscape: bool,
        /// Explicit sheet size in points, `W,H` — overrides `--paper` and
        /// `--landscape` (e.g. `612,792`).
        #[arg(long = "page-size", value_name = "W,H")]
        page_size: Option<String>,
        /// Margin on all four sides, points. 72 (one inch) by default.
        #[arg(long, default_value_t = 72.0)]
        margin: f64,
        /// Left margin, points — overrides `--margin` on that side alone.
        #[arg(long = "margin-left", value_name = "PT")]
        margin_left: Option<f64>,
        /// Right margin, points — overrides `--margin` on that side alone.
        #[arg(long = "margin-right", value_name = "PT")]
        margin_right: Option<f64>,
        /// Top margin, points — overrides `--margin` on that side alone.
        #[arg(long = "margin-top", value_name = "PT")]
        margin_top: Option<f64>,
        /// Bottom margin, points — overrides `--margin` on that side alone.
        #[arg(long = "margin-bottom", value_name = "PT")]
        margin_bottom: Option<f64>,
        /// Standard-14 `BaseFont` name (`Helvetica`, `Times-Roman`, `Courier`,
        /// …) or `auto` (= Helvetica). Exact ISO 32000-1 §9.6.2.2 spelling.
        #[arg(long, default_value = "auto")]
        font: String,
        /// Font size in points.
        #[arg(long, default_value_t = 12.0)]
        size: f64,
        /// Leading (baseline-to-baseline) in points. Omitted = `1.2 x size`,
        /// which is reported as a derived default.
        #[arg(long, value_name = "PT")]
        leading: Option<f64>,
        /// Column alignment: `left` (default) | `center` | `right` | `justify`.
        ///
        /// With `justify`, a paragraph cut across a page break has the line
        /// before the break set flush left — each page is wrapped as its own
        /// text and a paragraph's last line is never stretched. pdfcer counts
        /// and reports how many paragraphs that affected.
        #[arg(long, value_name = "MODE")]
        align: Option<String>,
        /// Text colour as `r,g,b` components in `0..=1` (e.g. `0,0,0.5`),
        /// or as `MODEL:comps` to write it in that device space: `gray:0.5`,
        /// `rgb:1,0,0`, `cmyk:0,1,1,0`. Omitted = black.
        #[arg(long, value_name = "COLOUR")]
        color: Option<String>,
        /// Place the text even when the font cannot represent some of it,
        /// dropping those characters and reporting exactly which were lost.
        ///
        /// Off by default, and never inferred. Without it pdfcer refuses the
        /// whole import and names every offending character, because an import
        /// is bulk content nobody has read character by character and a silent
        /// hole in it is unrecoverable.
        #[arg(long = "drop-unmappable")]
        drop_unmappable: bool,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// `/Producer` handling for `--mode full` (ignored otherwise).
        #[arg(long, value_enum, default_value_t = ProducerArg::Preserve)]
        producer: ProducerArg,
    },
    /// Author a dimension: a scaled measurement annotation (an angle is a
    /// `/PolyLine` with `/PCMeasureKind /Angle`) with a baked appearance, on its group's
    /// optional-content layer, with the scale mirrored into a portable
    /// `/Measure` dict and the authoritative `/PieceInfo` sidecar updated.
    /// Purely additive — existing page content is left byte-verbatim.
    DimensionAdd {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Dimension kind.
        #[arg(long, value_enum, default_value_t = DimKindArg::Linear)]
        kind: DimKindArg,
        /// Points as `x,y x,y ...` (space- or `;`-separated, in points).
        /// Linear uses the first two; radius/diameter fits a Taubin circle to
        /// all of them (needs at least 3 non-collinear points).
        #[arg(long)]
        points: String,
        /// Target group id (0 = the always-present default group).
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// Linear alignment constraint.
        #[arg(long, value_enum, default_value_t = ConstraintArg::Aligned)]
        constraint: ConstraintArg,
        /// Standoff of the dimension line from the first point, in points,
        /// perpendicular to the measured axis (Pass 27.1).
        ///
        /// Positive is up for a horizontal dimension, right for a vertical
        /// one, and the sign does not depend on which point you gave first.
        /// 0 (the default) draws the dimension line through the first point,
        /// which is rarely what a drawing wants — a real drawing stands its
        /// dimensions off the geometry so the extension lines are visible.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        offset: f64,
        /// **Treat the two lines as parallel**, whatever the measured angle.
        ///
        /// Only meaningful with `--kind two-lines`. The CLI form of the
        /// checkbox the operator asked for: for a pair that is nominally
        /// parallel and arrived a fraction off from an exporter's rounding,
        /// a scan, or a slightly-off original.
        ///
        /// The measured angle is still REPORTED — this overrides the
        /// decision, not the measurement.
        #[arg(long)]
        treat_as_parallel: bool,
        /// Where the value text sits along the dimension line, in points from
        /// its midpoint (Pass 27.1). 0 is centred.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        text_along: f64,
        /// Attach a measured point to a centre mark, centre line or circle,
        /// as POINT:TARGET:ROLE (repeatable): POINT is the point index (0 and
        /// 1 for a linear ce dimension), TARGET a ce dimension id from
        /// `dimension-list`, ROLE as `dimension-anchor --role` names it. The
        /// ce dimension is placed already solved, and follows its target from
        /// then on. One undo step with the placement.
        #[arg(long = "anchor", value_name = "POINT:TARGET:ROLE")]
        anchors: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Draw a centre line between two lines.
    ///
    /// Two parallel lines get their midline; two lines at an angle get the
    /// bisector of the angle the picks select. Either way the centre line runs
    /// over the length the two lines share and a little past each end, drawn
    /// with the group's centre-line stroke (`--centre-line-dash` on
    /// group-style; unset, the standard's long-short-long pattern; never
    /// `--dash`), stretched to start and end on a long dash. How it fitted
    /// prints as dash_fit=nominal, stretched or solid-too-short.
    ///
    /// It is stored as a ce dimension that measures nothing: it lists as
    /// kind=centre-line in dimension-list, moves with dimension-rotate and
    /// group operations, and is removed with dimension-delete.
    ///
    /// Refused, with nothing written, for collinear lines, a zero-length
    /// line, and lines that share no length along the centre line. The
    /// reading pdfcer made (parallel or angled, the measured angle, whether
    /// the parallel reading was forced) is printed before the save line.
    CentreLine {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Target ce dimension group id (0 = the default group). The group's
        /// colour, line width, opacity and layer apply.
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// The two lines, each by its two ends: `x1,y1 x2,y2  x3,y3 x4,y4`.
        #[arg(long)]
        points: String,
        /// Where each line was picked, `x,y x,y`; for angled lines this
        /// chooses which of the four angles is bisected. Default: each line's
        /// midpoint.
        #[arg(long)]
        picks: Option<String>,
        /// How far the centre line runs past each end of the shared length,
        /// in points.
        #[arg(long, default_value_t = pdfcer_core::dimension::DEFAULT_CENTRE_LINE_OVERSHOOT)]
        overshoot: f64,
        /// Read the two lines as parallel whatever their measured angle. The
        /// measured angle is still printed.
        #[arg(long)]
        treat_as_parallel: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Put a centre mark on a circle or arc: a cross at its centre, in the
    /// group's style.
    ///
    /// Give the circle as three or more points on its rim (fitted, and the
    /// fit's centre, radius and residual are printed) or exactly as
    /// --circle cx,cy,r. With --measure radius or diameter the mark and the
    /// measurement are one ce dimension that moves, deletes and undoes as
    /// one; with --measure none (the default) the mark stands alone and
    /// lists as kind=centre-mark.
    ///
    /// The arm length is the group's centre-mark size (group-style
    /// --centre-mark-size; default half the text height).
    CentreMark {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Target ce dimension group id (0 = the default group). The group's
        /// colour, line width, opacity and layer apply.
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// Three or more points on the rim: `x,y x,y x,y ...`.
        #[arg(long, conflicts_with = "circle")]
        points: Option<String>,
        /// The circle exactly: `cx,cy,r`.
        #[arg(long)]
        circle: Option<String>,
        /// Also author the circle's measurement with the mark.
        #[arg(long, value_enum, default_value_t = CentreMeasureArg::None)]
        measure: CentreMeasureArg,
        /// Draw the mark's four extension lines out past the rim. Off by
        /// default.
        #[arg(long)]
        extension_lines: bool,
        /// Turn the cross by this many degrees, counter-clockwise.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        angle: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// List the drafting symbols a ce dimension caption can print beyond
    /// the WinAnsi characters (diameter, square, counterbore, countersink,
    /// depth, centreline, the 14 GD&T characteristics and the circled
    /// modifiers).
    ///
    /// One line each: the character, its code point and its name. Type the
    /// character itself in `dimension-label --text`; spherical diameter is
    /// `S` followed by the diameter sign.
    DimensionSymbols,
    /// List the dimension groups and dimensions stored in a document —
    /// reads the authoritative `/PieceInfo` sidecar.
    DimensionList {
        /// Input PDF.
        input: PathBuf,
        /// Also print each group's style defaults and each ce dimension's
        /// RESOLVED style with the tier every property came from
        /// (`factory` / `group` / `dimension`) - the inheritance disclosure.
        /// Without it, each ce dimension still reports how many properties it
        /// overrides.
        #[arg(long)]
        style: bool,
    },
    /// **Rename a ce dimension group**.
    ///
    /// Metadata only — **no appearance is regenerated**, because a group's
    /// name is not drawn on the page. Nothing about what any member measures
    /// or prints changes.
    ///
    /// The name matters beyond the group list: a ce dimension copied to
    /// another document is matched to a destination group **by name**, so
    /// renaming here changes where a future paste lands. Two groups may not
    /// share a name.
    ///
    /// List the ids and current names with `dimension-list`.
    GroupRename {
        /// Input PDF.
        input: PathBuf,
        /// The group id, as printed by `dimension-list`.
        #[arg(long)]
        group: u32,
        /// The new name.
        #[arg(long)]
        name: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Delete a ce dimension group**, answering the what-about-the-members
    /// question explicitly.
    ///
    /// `--members refuse` (the default) **refuses** a group that still has
    /// members and reports how many, so a script never destroys measurements
    /// it did not know were there. `--members reassign --to N` moves them to
    /// group N first and **re-measures** every one of them against that
    /// group's scale, unit and precision — the label derives from the group,
    /// so a re-parented ce dimension genuinely reads differently afterwards.
    ///
    /// There is deliberately **no delete-the-members policy.** It would be a
    /// second `/Annots` removal path and would give one undo entry per
    /// member; `dimension-delete` already removes a ce dimension outright.
    ///
    /// One undo entry covering the group, its members and every regenerated
    /// appearance. The default group cannot be deleted.
    GroupDelete {
        /// Input PDF.
        input: PathBuf,
        /// The group id, as printed by `dimension-list`.
        #[arg(long)]
        group: u32,
        /// What happens to member ce dimensions.
        #[arg(long, value_enum, default_value_t = GroupDeletionArg::Refuse)]
        members: GroupDeletionArg,
        /// Destination group for `--members reassign`. Required with it, and
        /// refused without it.
        #[arg(long)]
        to: Option<u32>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Move one placed ce dimension into another group — RE-MEASURING
    /// it**.
    ///
    /// This is not a field assignment. A ce dimension's scale, unit,
    /// precision and drafting standard all live on its GROUP, so re-parenting
    /// changes what the dimension **reads**, not merely which list it appears
    /// in. A 200 pt line reading `5.000 m` in a 1:50 group reads something
    /// else entirely in a 1:100 one.
    ///
    /// The printed value before and after is reported on the result line for
    /// exactly that reason — it is the fact most likely to be mistaken for a
    /// defect.
    ///
    /// `/Rect`, `/Contents`, `/Measure` and `/L` are all regenerated together
    /// through the one shared path, as a single undo entry.
    DimensionGroup {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// The destination group id.
        #[arg(long)]
        group: u32,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Set a ce dimension group's drafting standard** (Pass 27.2) and
    /// regenerate every member to it.
    ///
    /// ANSI (the default) breaks the dimension line and centres the value in
    /// the gap, with all text horizontal. ISO runs the line unbroken with the
    /// value above it, aligned to the line, and uses a comma decimal marker —
    /// mandated by ISO 129-1:2018 cl. 4.1.1 — which is also mirrored into the
    /// portable `/Measure` dict so a conforming reader computes the same
    /// string pdfcer drew.
    ///
    /// pdfcer draws **ISO-style**, not "ISO 129-1 conformant": that standard's
    /// normative Annex A is paywalled and was not obtained, so the claim would
    /// be broader than the evidence.
    GroupSetStandard {
        /// Input PDF.
        input: PathBuf,
        /// Group id, as printed by `dimension-list`.
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// The drafting standard.
        #[arg(long, value_enum)]
        standard: StandardArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Show a ce dimension group in another unit**, keeping what it
    /// measures, and regenerate every member.
    ///
    /// The group's calibration is converted, not reused: a member reading
    /// `1000.00 mm` reads `3.28 ft` after `--unit ft`. The number format
    /// becomes the unit's default (decimal places suited to it; 1/8" fractions
    /// for `ft-in`) with the group's decimal marker kept; use
    /// `group-set-scale` to choose another precision.
    GroupSetUnit {
        /// Input PDF.
        input: PathBuf,
        /// Group id, as printed by `dimension-list`.
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// Display unit: `mm|cm|m|km|in|ft|ft-in|yd|mi`.
        #[arg(long)]
        unit: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Widen every stroke thinner than `--min-width` points to exactly that.
    ///
    /// A stroke is measured on its thinnest axis once the drawing transform is
    /// applied, and width 0 always counts. Each one is widened in its own
    /// coordinates, so nothing else on the page moves; a shared form is
    /// changed everywhere it is drawn, and a `form` line says how far. Any pdf
    /// dimensions among the strokes print at the new lineweight. Strokes in
    /// Type 3 glyphs, tiling patterns and annotation appearances, and stroked
    /// text, are not changed; a `disclosure` line says so. One undo step.
    FixHairlines {
        /// Input PDF.
        input: PathBuf,
        /// Pages: `all`, or a list like `1,3-5`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// The minimum printed width, in points.
        #[arg(long, default_value_t = 0.25)]
        min_width: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Check a document against a preflight profile; read-only unless `--fix`.
    ///
    /// Prints one header line, then one line per finding with its severity,
    /// kind, rule, page, target and, for measuring rules, the measured value
    /// against the limit. A finding is `violation`, `needs-person` (a person
    /// must decide) or `incomplete` (the part it needed could not be read);
    /// none of them is a pass. Exits 18 when an error-severity rule found
    /// anything or findings were dropped at the cap.
    ///
    /// `--profile` takes a built-in name (`digital-printing`, `pdfua-1`,
    /// `pdfua-2`, a PDF/X level: `pdfx-1a-2001`, `pdfx-1a-2003`,
    /// `pdfx-3-2002`, `pdfx-3-2003`, `pdfx-4`, or a PDF/A level: `pdfa-1b`,
    /// `pdfa-2b`, `pdfa-3b`) or a JSON profile file;
    /// `--dump-profile` prints the chosen profile as JSON, to edit and pass
    /// back. `--report FILE` also writes a readable text report;
    /// `--report-format json` writes it as one JSON object instead, with
    /// the same verdict and findings.
    ///
    /// `--fix OUTPUT` runs the fixups the failing rules name in the profile
    /// (a rule's `fixups` list in its JSON) as one undo step, saves the
    /// result to OUTPUT, and checks OUTPUT again. Every fixup prints what it
    /// changed, what it could not do and why; a rule left unfixed is named.
    /// `--fix-suggested` also runs pdfcer's suggested fixup for a rule that
    /// names none. The exit code and `--report` then describe OUTPUT.
    Preflight {
        /// Input PDF; not needed with `--dump-profile`.
        #[arg(required_unless_present = "dump_profile")]
        input: Option<PathBuf>,
        /// A built-in profile name or a profile JSON file.
        #[arg(long, default_value = "digital-printing")]
        profile: String,
        /// Keep at most this many findings; the rest are counted.
        #[arg(long, default_value_t = 25_000)]
        max_findings: usize,
        /// Print the profile as JSON and exit without checking.
        #[arg(long)]
        dump_profile: bool,
        /// Also write the report as readable text to this file.
        #[arg(long, value_name = "FILE")]
        report: Option<PathBuf>,
        /// The `--report` file's format: `text`, or `json` for a program.
        #[arg(long, value_enum, default_value_t = ReportFormatArg::Text, requires = "report")]
        report_format: ReportFormatArg,
        /// Run the profile's fixups and save the fixed document here.
        #[arg(long, value_name = "OUTPUT", conflicts_with = "dump_profile")]
        fix: Option<PathBuf>,
        /// With `--fix`, also run pdfcer's suggested fixup for each failing
        /// rule that names none.
        #[arg(long, requires = "fix")]
        fix_suggested: bool,
        /// With `--fix`, the ICC profile a colour conversion or PDF/X
        /// conversion with no profile of its own converts to.
        #[arg(long, value_name = "FILE", requires = "fix")]
        icc: Option<PathBuf>,
        /// With `--fix`, the save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// With `--fix`, reload and verify the fixups undo byte-identically.
        #[arg(long, requires = "fix")]
        verify_undo: bool,
    },
    /// Check a document against a PDF/X level (ISO 15930), read-only.
    ///
    /// Each requirement of the level is checked and every finding names its
    /// rule, its ISO 15930 clause and the page, object, font, image or
    /// annotation it concerns. A requirement a machine cannot decide (is
    /// this JPEG continuous-tone?) is reported as `needs-person` at warning
    /// level, and one pdfcer does not check, or whose clause is not sourced
    /// for the level, as `incomplete` at info level; neither is a pass.
    ///
    /// The header's verdict is `fails` (an error finding; exit 18),
    /// `unconfirmed` (only warnings or info remain; exit 0) or `conforms`.
    /// The same checks run as `preflight --profile pdfx-4` and so on.
    ValidatePdfx {
        /// Input PDF.
        input: PathBuf,
        /// `x-1a` (2003), `x-1a:2001`, `x-3` (2003), `x-3:2002` or `x-4`.
        #[arg(long, value_parser = parse_pdfx_level)]
        level: pdfcer_core::preflight::PdfxLevel,
        /// Print one JSON object instead of report lines.
        #[arg(long)]
        json: bool,
        /// Keep at most this many findings; the rest are counted.
        #[arg(long, default_value_t = 25_000)]
        max_findings: usize,
    },
    /// Check a document against a PDF/A level (ISO 19005), read-only.
    ///
    /// Levels 1b, 2b and 3b. Every finding names its rule, its ISO 19005
    /// clause and the page, object, font, image or annotation it concerns.
    /// A requirement pdfcer does not check yet, or whose clause is not
    /// sourced for the level, is reported as `incomplete` at info level, so
    /// the verdict is `fails` (an error finding; exit 18) or `unconfirmed`
    /// (exit 0): a file is never reported as conforming while any
    /// requirement goes unchecked. The same checks run as `preflight
    /// --profile pdfa-2b` and so on.
    ValidatePdfa {
        /// Input PDF.
        input: PathBuf,
        /// `1b`, `2b` or `3b`.
        #[arg(long, value_parser = parse_pdfa_level)]
        level: pdfcer_core::preflight::PdfaLevel,
        /// Print one JSON object instead of report lines.
        #[arg(long)]
        json: bool,
        /// Keep at most this many findings; the rest are counted.
        #[arg(long, default_value_t = 25_000)]
        max_findings: usize,
    },
    /// List every ink the document names, read-only.
    ///
    /// One line per ink: process or spot, its name, the alternate space of
    /// every Separation or DeviceN space naming it (more than one means
    /// the definitions disagree), the pages that draw with it and how many
    /// distinct uses they make. `All` and `None` are not inks.
    ///
    /// A name is printed as UTF-8, with `#` and any byte that is not UTF-8
    /// written as `#XX`; `alias-ink` and `spot-to-process --ink` take it as
    /// printed. At most 32 colorants are read from one DeviceN space; when
    /// one names more, the header says `complete=0` and a note follows.
    Inks {
        /// Input PDF.
        input: PathBuf,
    },
    /// Print one spot ink as another, as a saved edit.
    ///
    /// Renames the ink in every Separation and DeviceN space naming it, and
    /// in DeviceN colorant and mixing-hint entries, so it prints on the
    /// `--to` plate. `--to` may be a process ink (`Black`) or another spot.
    /// Each space keeps its own appearance on screen. A DeviceN space that
    /// already names `--to` is left as it was and listed as refused; if a
    /// rename would change an object that space shares, or the search was
    /// cut short, nothing is changed. Names longer than 127 bytes are
    /// refused. Unlike Acrobat, which aliases only at output time, this
    /// changes the file.
    AliasInk {
        /// Input PDF.
        input: PathBuf,
        /// The spot ink to alias away, exactly as `inks` prints it.
        #[arg(long)]
        from: String,
        /// The ink to print it as.
        #[arg(long)]
        to: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Convert spot inks to CMYK process colour, as a saved edit.
    ///
    /// Each colour drawn in a spot ink becomes the CMYK its own tint
    /// transform gives: content colours, images, indexed palettes and axial
    /// and radial shadings. A spot whose alternate space is not DeviceCMYK
    /// is refused (that would be a colour conversion), as are inline images
    /// and mesh shadings; each refusal is printed. Paints that overprinted
    /// and no longer do (overprint mode 0, images, shadings) are printed as
    /// `overprint-lost` lines.
    SpotToProcess {
        /// Input PDF.
        input: PathBuf,
        /// A spot ink to convert, exactly as `inks` prints it. Repeatable;
        /// none converts every spot ink.
        #[arg(long = "ink")]
        inks: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Convert RGB, Lab, calibrated, grey and CMYK colours to one ICC profile.
    ///
    /// Every colour drawn in a chosen source space becomes the destination
    /// profile's device colour: content colours, images (re-encoded as 8-bit
    /// Flate, each listed with its size before and after), indexed palettes
    /// and axial and radial shadings. The destination is `--profile`, or the
    /// document's output intent. DeviceRGB is read as sRGB. Inline images,
    /// mesh shadings, uncoloured patterns and spot inks are left, each
    /// printed as an `unconverted` line with its reason; soft masks are never
    /// converted. Out-of-gamut counts compare each colour before and after
    /// by CIEDE2000 (2.0 or more).
    ConvertColours {
        /// Input PDF.
        input: PathBuf,
        /// Destination ICC profile. Omit to use the document's output intent.
        #[arg(long)]
        profile: Option<PathBuf>,
        /// Source spaces to convert, comma-separated. Default: rgb, icc-rgb,
        /// lab and cal-rgb.
        #[arg(long, value_enum, value_delimiter = ',')]
        from: Vec<crate::convert_colours_cmd::ConvertSourceArg>,
        /// Also convert DeviceCMYK, reading its colours as this CMYK ICC
        /// profile's values. A page's own DefaultCMYK is kept; the result is
        /// inferred, and a note says so.
        #[arg(long, value_name = "PROFILE")]
        cmyk_source: Option<PathBuf>,
        /// Rendering intent, or `own` for each object's own.
        #[arg(long, value_enum, default_value_t = crate::convert_colours_cmd::ConvertIntentArg::Relative)]
        intent: crate::convert_colours_cmd::ConvertIntentArg,
        /// Convert pure black too. By default black stays the destination's
        /// pure black (K only in CMYK).
        #[arg(long)]
        convert_black: bool,
        /// Turn off black point compensation.
        #[arg(long)]
        no_bpc: bool,
        /// Embed the destination profile as an output intent of this
        /// subtype (`GTS_PDFX`, `GTS_PDFA1`). One of the same subtype is
        /// replaced.
        #[arg(long, value_name = "SUBTYPE")]
        embed_intent: Option<String>,
        /// Pages: `all`, or a list such as `1,3-5`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Convert a document to one PDF/X level and claim it if it conforms.
    ///
    /// Runs, in order: transparency flattening (X-1a and X-3 only), the
    /// colour conversion to the `--icc` profile (RGB, Lab and calibrated
    /// colours; for X-1a, calibrated grey too), embedding that profile as
    /// the one GTS_PDFX output intent, and a trim box equal to the crop box
    /// on pages with neither a trim nor an art box. Then it writes the
    /// claim (GTS_PDFXVersion, Trapped, the title and dates, and the XMP
    /// identification; X-4 creates an XMP packet), validates the result as
    /// `validate-pdfx` does, and keeps the claim only if no requirement
    /// fails. Every step, every inference and the findings still standing
    /// are printed. When the claim is refused nothing is written unless
    /// `--write-partial`, and the exit is 18 either way.
    ConvertPdfx {
        /// Input PDF.
        input: PathBuf,
        /// `x-1a` (2003), `x-1a:2001`, `x-3` (2003), `x-3:2002` or `x-4`.
        #[arg(long, value_parser = parse_pdfx_level)]
        level: pdfcer_core::preflight::PdfxLevel,
        /// The printing condition's ICC output profile, embedded as the
        /// output intent and the target of every colour conversion.
        #[arg(long)]
        icc: PathBuf,
        /// The output condition identifier, such as `FOGRA39`. Default:
        /// the profile's description.
        #[arg(long)]
        condition: Option<String>,
        /// The title written when the document has none. Default: the
        /// input's file name.
        #[arg(long)]
        title: Option<String>,
        /// Print one JSON object instead of report lines.
        #[arg(long)]
        json: bool,
        /// When the claim is refused, save the conversion without it.
        #[arg(long)]
        write_partial: bool,
        /// Claim only when every requirement was checked and passed. No
        /// level can reach that yet, so this always refuses today.
        #[arg(long)]
        require_conforms: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Composite page transparency into opaque content.
    ///
    /// Constant alpha, blend modes, soft masks and transparency groups on
    /// the chosen pages are flattened: where flat colours composite, the
    /// result is drawn as opaque vector regions; what cannot be computed
    /// that way (images, shadings, unresolved groups) is rasterised at
    /// `--ppi`. Text and strokes outside the flattened area stay as they
    /// are. Pages whose content uses no transparency are left untouched,
    /// and so are annotations (each one left is counted).
    ///
    /// Prints one line per page, one per rasterised area with its reason,
    /// and a `note:` line for everything inferred: what was rasterised,
    /// text outlined, spot inks redrawn in process colour.
    FlattenTransparency {
        /// Input PDF.
        input: PathBuf,
        /// Pages: `all`, or a list such as `1,3-5`.
        #[arg(long, default_value = "all")]
        pages: String,
        /// Redraw each whole page, every text run as outlines.
        #[arg(long)]
        outline_text: bool,
        /// Draw redrawn strokes as filled outlines.
        #[arg(long)]
        outline_strokes: bool,
        /// Raster resolution, 36 to 2400.
        #[arg(long, default_value_t = 300.0)]
        ppi: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Check a document against PDF/UA (ISO 14289-1 or -2), read-only.
    ///
    /// Runs every machine check the part defines (tagging, artifacts,
    /// alternate descriptions, title and DisplayDocTitle, languages,
    /// annotations and tab order, fonts, the pdfuaid claim) and lists, as
    /// `needs-person` findings, the checks only a person can make. Prints the
    /// `preflight` line format, then a `not-checked` line for each
    /// requirement no check covers yet.
    ///
    /// The header's verdict is `fails` (a violation or incomplete; exit 18),
    /// `unconfirmed` (no error, but a `needs-person` finding, a warning, an
    /// unchecked requirement or an unexamined page remains; exit 0) or
    /// `conforms`. A `needs-person` finding is not a pass.
    ValidatePdfua {
        /// Input PDF.
        input: PathBuf,
        /// The ISO 14289 part: 1 (PDF/UA-1) or 2 (PDF/UA-2).
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=2))]
        part: u8,
        /// Print one JSON object instead of lines.
        #[arg(long)]
        json: bool,
    },
    /// Fix what PDF/UA validation can fix without a person, then re-validate.
    ///
    /// Runs, in order: set the document language (`--lang`, or kept if
    /// already set); show the title in the window bar, copying the title into
    /// the XMP metadata when only the Info dictionary has one (`--title`
    /// supplies one; a title is never invented); set structure tab order on
    /// pages with annotations; mark untagged content on tagged pages as
    /// artifacts; and write the pdfuaid conformance claim. The claim is written
    /// only when validation then finds no violation or incomplete; otherwise a
    /// `refused` line lists what stops it.
    ///
    /// Prints one `fixup` line per step (applied, already-done, refused or
    /// skipped), a `disclosure` line per inference (marking content as
    /// artifacts hides it from assistive technology), a `verdict` line and the
    /// remaining findings. The output is saved either way; exits 18 when the
    /// file still fails. One undo step.
    FixPdfua {
        /// Input PDF.
        input: PathBuf,
        /// The ISO 14289 part: 1 (PDF/UA-1) or 2 (PDF/UA-2, needs a PDF 2.0
        /// file).
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=2))]
        part: u8,
        /// Document language as a BCP 47 tag, such as `en-US`.
        #[arg(long)]
        lang: Option<String>,
        /// Document title, used when the file has none.
        #[arg(long)]
        title: Option<String>,
        /// Print one JSON object instead of lines.
        #[arg(long)]
        json: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Convert lengths to and from a ce dimension group's scale on one page.
    ///
    /// `--typed` reads a length as it would be typed into a box showing the
    /// group's scale (`2.4 m`, `4'-7 1/2"`, `2,4` in a comma group, or a bare
    /// number in the group's unit) and prints the page length in user units
    /// that reads as it. `--user-units` goes the other way and prints what
    /// the group shows for a page length. The page's /UserUnit is honoured.
    ///
    /// With no scale set, a bare number is points and a length with a unit is
    /// that length on the paper. A `pt` suffix always means printed points.
    /// Read-only: nothing is written.
    GroupLength {
        /// Input PDF.
        input: PathBuf,
        /// Page number, from 1.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Group id, as printed by `dimension-list`.
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// A length typed in the group's scale. Repeatable.
        #[arg(long, allow_hyphen_values = true)]
        typed: Vec<String>,
        /// A page length in user units to show in the group's scale.
        /// Repeatable.
        #[arg(long, allow_hyphen_values = true)]
        user_units: Vec<f64>,
    },
    /// **Set a ce dimension GROUP's style defaults** (Pass 69.0) and
    /// regenerate every member.
    ///
    /// This is the middle tier of the style cascade: factory default -> GROUP
    /// default -> per-ce-dimension override. A member that does not override a
    /// property follows what is set here; a member that overrides it does not.
    /// Read the current state, and which tier each value came from, with
    /// `dimension-list --style`.
    ///
    /// Flags not given are LEFT ALONE (read-modify-write), so setting one
    /// property never silently clears another. To clear a property back to the
    /// factory default use `--clear <property>`; to clear them all, `--reset`.
    GroupStyle {
        /// Input PDF.
        input: PathBuf,
        /// Group id, as printed by `dimension-list`.
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// Label point size.
        #[arg(long)]
        text_height: Option<f64>,
        /// Dimension/extension-line stroke width, in points.
        #[arg(long)]
        line_width: Option<f64>,
        /// Arrowhead length, in points.
        #[arg(long)]
        arrow_length: Option<f64>,
        /// Terminator form drawn at each end of the dimension line.
        #[arg(long, value_enum)]
        arrow_form: Option<ArrowFormArg>,
        /// Colour: `r,g,b` in 0.0-1.0 or `#rrggbb` (DeviceRGB), or
        /// `MODEL:comps` to draw it in that device space: `gray:0.5`,
        /// `cmyk:0,1,1,0`.
        #[arg(long)]
        color: Option<String>,
        /// Tolerance, as `none` | `basic` | `min` | `max` | `sym:<v>` |
        /// `dev:<plus>/<minus>` | `limit:<upper>/<lower>`. Values are in the
        /// DISPLAYED unit, not page points.
        #[arg(long, allow_hyphen_values = true)]
        tolerance: Option<String>,
        /// The tolerance's own decimal precision. Omit to follow the nominal's.
        #[arg(long)]
        tolerance_places: Option<u32>,
        /// Dash for the stroked lines: a line type (continuous, hidden,
        /// phantom, chain, center, stitch), drawn to the drafting standard
        /// and line width at --line-type-scale; or dash and gap lengths in
        /// points, comma-separated (`3,1.5`), up to 8 runs; `solid` for an
        /// explicit solid line. Terminators and the label stay solid.
        #[arg(long)]
        dash: Option<String>,
        /// Scale every named line type is drawn at; 1 is the table's own
        /// size, 2 doubles every dash and gap (dots stay one line width).
        /// Custom point runs are not scaled.
        #[arg(long)]
        line_type_scale: Option<f64>,
        /// Opacity, 0.0-1.0, written as the annotation's `/CA`.
        #[arg(long)]
        opacity: Option<f64>,
        /// Centre-mark arm length: text:F for F times the text height
        /// (default text:0.5, the ANSI/ISO convention), or fixed:PT for a
        /// length in points. Extension lines, when shown, start 2x this from
        /// the centre and end this far past the rim.
        #[arg(long, value_name = "text:F|fixed:PT")]
        centre_mark_size: Option<String>,
        /// Dash pattern for a radius/diameter ce dimension's circle, as
        /// `--dash`. Unset, the circle follows the lines' dash.
        #[arg(long)]
        circle_dash: Option<String>,
        /// Stroke width of the circle, in points. Unset, it follows
        /// `--line-width`.
        #[arg(long)]
        circle_width: Option<f64>,
        /// Colour of the circle, as `--color`. Unset, it follows the lines'
        /// colour. Opacity is annotation-wide and stays `--opacity`.
        #[arg(long)]
        circle_color: Option<String>,
        #[command(flatten)]
        centre: CentreStyleFlags,
        /// Clear a property back to the factory default (repeatable, or
        /// comma-separated). Property names are the ones
        /// `dimension-list --style` prints.
        #[arg(long, value_enum, value_delimiter = ',')]
        clear: Vec<StylePropArg>,
        /// Clear every group-tier style property.
        #[arg(long)]
        reset: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Set ONE ce dimension's style overrides** (Pass 69.0) - the operator's
    /// per-ce-dimension "override and set differently" checkbox, in batch form.
    ///
    /// Each property set here detaches THAT property from the group for THIS
    /// ce dimension only; everything else keeps following the group, so a
    /// later group edit still moves it. `--clear`/`--reset` re-attach.
    ///
    /// The scale is deliberately absent: it is a group property and stays one.
    /// A ce dimension quietly measuring at a different scale from its group
    /// would print a number nothing on the page discloses.
    DimensionStyle {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Display unit for this ce dimension only.
        #[arg(long)]
        unit: Option<String>,
        /// Fixed decimal places for this ce dimension only.
        #[arg(long)]
        places: Option<u32>,
        /// Show the value as a fraction with this denominator (inches).
        #[arg(long)]
        denominator: Option<u32>,
        /// Reduce the fraction (only with `--denominator`).
        #[arg(long)]
        reduce: bool,
        /// Decimal marker for this ce dimension only.
        #[arg(long, value_enum)]
        decimal_marker: Option<DecimalMarkerArg>,
        /// Drafting standard for this ce dimension only.
        #[arg(long, value_enum)]
        standard: Option<StandardArg>,
        /// Label point size.
        #[arg(long)]
        text_height: Option<f64>,
        /// Dimension/extension-line stroke width, in points.
        #[arg(long)]
        line_width: Option<f64>,
        /// Arrowhead length, in points.
        #[arg(long)]
        arrow_length: Option<f64>,
        /// Terminator form.
        #[arg(long, value_enum)]
        arrow_form: Option<ArrowFormArg>,
        /// Colour: `r,g,b` in 0.0-1.0 or `#rrggbb` (DeviceRGB), or
        /// `MODEL:comps` to draw it in that device space: `gray:0.5`,
        /// `cmyk:0,1,1,0`.
        #[arg(long)]
        color: Option<String>,
        /// Tolerance, as `none` | `basic` | `min` | `max` | `sym:<v>` |
        /// `dev:<plus>/<minus>` | `limit:<upper>/<lower>`. Values are in the
        /// DISPLAYED unit, not page points.
        #[arg(long, allow_hyphen_values = true)]
        tolerance: Option<String>,
        /// The tolerance's own decimal precision. Omit to follow the nominal's.
        #[arg(long)]
        tolerance_places: Option<u32>,
        /// Dash for the stroked lines: a line type (continuous, hidden,
        /// phantom, chain, center, stitch), drawn to the drafting standard
        /// and line width at --line-type-scale; or dash and gap lengths in
        /// points, comma-separated (`3,1.5`), up to 8 runs; `solid` for an
        /// explicit solid line. Terminators and the label stay solid.
        #[arg(long)]
        dash: Option<String>,
        /// Scale every named line type is drawn at; 1 is the table's own
        /// size, 2 doubles every dash and gap (dots stay one line width).
        /// Custom point runs are not scaled.
        #[arg(long)]
        line_type_scale: Option<f64>,
        /// Opacity, 0.0-1.0, written as the annotation's `/CA`.
        #[arg(long)]
        opacity: Option<f64>,
        /// Centre-mark arm length: text:F for F times the text height
        /// (default text:0.5, the ANSI/ISO convention), or fixed:PT for a
        /// length in points. Extension lines, when shown, start 2x this from
        /// the centre and end this far past the rim.
        #[arg(long, value_name = "text:F|fixed:PT")]
        centre_mark_size: Option<String>,
        /// Dash pattern for a radius/diameter ce dimension's circle, as
        /// `--dash`. Unset, the circle follows the lines' dash.
        #[arg(long)]
        circle_dash: Option<String>,
        /// Stroke width of the circle, in points. Unset, it follows
        /// `--line-width`.
        #[arg(long)]
        circle_width: Option<f64>,
        /// Colour of the circle, as `--color`. Unset, it follows the lines'
        /// colour. Opacity is annotation-wide and stays `--opacity`.
        #[arg(long)]
        circle_color: Option<String>,
        #[command(flatten)]
        centre: CentreStyleFlags,
        /// Clear an override, returning that property to inheritance
        /// (repeatable, or comma-separated).
        #[arg(long, value_enum, value_delimiter = ',')]
        clear: Vec<StylePropArg>,
        /// Clear every override on this ce dimension.
        #[arg(long)]
        reset: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Rotate a ce dimension** about a point (`Pass 159.0`).
    ///
    /// # The measured value does NOT change
    ///
    /// A rotation preserves every distance, so the number is identical either
    /// side of it — not because pdfcer holds it, but because there is nothing
    /// to change. That is what makes rotating a ce dimension a legitimate
    /// drafting operation.
    ///
    /// # Scaling one is deliberately not offered
    ///
    /// It has no honest reading: either the value stays fixed while the
    /// geometry grows, so the dimension lies about the drawing, or both
    /// change, so nothing was measured. Use `group-scale` to change the
    /// measurement RATIO — which is the operation actually wanted.
    ///
    /// # What it may relax, and reports
    ///
    /// A `Linear` dimension locked to horizontal or vertical cannot stay
    /// locked through a rotation. pdfcer relaxes it to *aligned* — which is
    /// what a line following its own picked points actually is — and says so.
    DimensionRotate {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Rotation in degrees, ANTICLOCKWISE.
        #[arg(long, allow_negative_numbers = true)]
        degrees: f64,
        /// Pivot x in points — the point that does not move.
        #[arg(long, allow_negative_numbers = true)]
        pivot_x: f64,
        /// Pivot y in points.
        #[arg(long, allow_negative_numbers = true)]
        pivot_y: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },
    /// **Edit one vertex of a ce dimension** (`Pass 107.0`) — move it, insert
    /// a new one after it, or remove it.
    ///
    /// This is the only ce-dimension verb that deliberately RE-MEASURES.
    /// `dimension-move` translates the whole thing and preserves every
    /// distance; `dimension-offset` writes only placement fields the value
    /// function never reads. Here the number changing is the point, so the
    /// command prints the value **before and after** — the CLI has no session
    /// and no undo, so the invocation IS the commit and the disclosure has to
    /// ride out with it (project rule 4, rule 11).
    ///
    /// Read the current vertex count from `dimension-list`, which prints
    /// `vertices=` for a perimeter. Indices are 0-based and in pick order.
    ///
    /// `--dry-run` answers exactly what the real invocation would answer,
    /// through the same guards, and writes nothing — the scriptable form of
    /// the preflight a GUI uses to grey a menu item.
    ///
    /// Refusals, all evaluated before anything is written: an index that names
    /// nothing; a removal that would leave fewer than two vertices on an open
    /// path or three on a closed one; a non-finite coordinate; and
    /// insert/remove aimed at a linear ce dimension, whose two picked points
    /// are structural (moving one of them IS supported).
    DimensionVertex {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Which edit to perform.
        #[arg(long, value_enum)]
        op: VertexOpArg,
        /// The 0-based vertex index. For `insert`, the FIRST vertex of the
        /// segment being split — so the last index splits a closed shape's
        /// closing segment, and extends an open path.
        #[arg(long)]
        index: usize,
        /// `move` only: page-space x displacement, in points.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dx: f64,
        /// `move` only: page-space y displacement, in points.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dy: f64,
        /// `insert` only: where the new vertex goes, as `x,y` in points.
        #[arg(long, allow_hyphen_values = true)]
        at: Option<String>,
        /// Report what the edit would do and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Output path. Not used with `--dry-run`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Edit one vertex of a markup annotation** (`Pass 255.0`) — move it,
    /// insert a new one after it, or remove it — on a `/Polygon` (plain or
    /// cloudy), a `/PolyLine`, or (move only) a `/Line`.
    ///
    /// The `/Vertices` (or `/L`) array, the `/Rect` and the appearance
    /// stream are all rebuilt from the new geometry by the same bake
    /// `annotate` authored the shape with, so a reshaped revision cloud
    /// scallops exactly as a redrawn one would. Read the current vertices
    /// from `list-annotations`, which prints `vertices=` / `line=` /
    /// `ink=` per annotation. Indices are 0-based in array order.
    ///
    /// Insert and remove on a polygon or polyline EXCEED current Acrobat
    /// (whose GUI only drags existing points) on purpose. The floor is 3
    /// vertices for a Polygon and 2 for a PolyLine — a removal that would
    /// go below it is refused; delete the annotation instead.
    ///
    /// Refused by name, never silently: any vertex edit on `/Ink` (a pen
    /// trace is moved, resized or redrawn whole — Acrobat has never offered
    /// per-point ink editing either), insert/remove on a `/Line` (two
    /// endpoints by definition), any edit on a `/Square`, `/Circle` or text
    /// markup (no vertices), a ce dimension (use `dimension-vertex`, which
    /// re-measures), and an annotation with the Locked flag. The
    /// LockedContents flag does NOT block a reshape — it guards the note
    /// text, not the geometry.
    ///
    /// If the annotation carries a `/Measure` dictionary its stated
    /// measurement is NOT recomputed and the command says so on stderr —
    /// the number may now be stale.
    ///
    /// `--dry-run` answers exactly what the real invocation would, through
    /// the same guards, and writes nothing.
    AnnotationVertex {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page the annotation is on.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Which annotation, numbered from 0 in `list-annotations` order.
        #[arg(long, default_value_t = 0)]
        annot: usize,
        /// What to do: `move`, `insert` or `remove`.
        #[arg(long, value_enum)]
        op: VertexOpArg,
        /// The vertex, 0-based. For `insert`, the vertex the new one goes
        /// AFTER.
        #[arg(long)]
        index: usize,
        /// Horizontal shift in points (move only), positive to the right.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dx: f64,
        /// Vertical shift in points (move only), positive UP.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dy: f64,
        /// Where the new vertex goes (insert only), as `x,y` in points.
        #[arg(long, allow_hyphen_values = true)]
        at: Option<String>,
        /// A `/M` modification date to stamp, verbatim (e.g.
        /// `D:20260905120000Z`). pdfcer reads no clock; without this the
        /// annotation's `/M` is left exactly as it was.
        #[arg(long)]
        modified: Option<String>,
        /// Report what would happen and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Output path (required unless `--dry-run`).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// After saving, undo in memory and check the base bytes are
        /// untouched.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Edit a freehand `/Ink` stroke** (`Pass 278.0`) — move, insert or
    /// remove one point, or replace, move or remove a whole stroke.
    ///
    /// An `/InkList` (§12.5.6.13) is a list **of** strokes, so a point in it
    /// is addressed by `--stroke` and `--point`, not by one index — which is
    /// why `annotation-vertex` refuses `/Ink` and sends you here. Read the
    /// current strokes from `list-annotations`, which prints `ink=` per
    /// annotation. Both indices are 0-based.
    ///
    /// The `/InkList`, the `/Rect` and the appearance stream are all rebuilt
    /// from the new geometry by the same bake `annotate` authors ink with.
    /// pdfcer draws a stroke as a POLYLINE — §12.5.6.13 leaves the join
    /// "implementation-dependent" — so a point move changes where two
    /// segments go and nothing else. On a stroke pdfcer did not draw, the
    /// re-bake REPLACES the other producer's artwork with pdfcer's rendering,
    /// which straightens a smoothed curve; the command says so on stderr
    /// before it saves.
    ///
    /// Refused by name, never silently: a stroke or point index that names
    /// nothing (reported separately, because the two index spaces are
    /// different questions); a point removal that would leave a stroke with
    /// fewer than two points — one point is not a path, so use
    /// `--op remove-stroke`; a stroke removal that would leave the annotation
    /// with nothing drawable — `delete-annotation` removes the annotation
    /// itself, along with its comment and reply thread; a non-finite result;
    /// an annotation that is not an `/Ink`; and the Locked flag. The
    /// LockedContents flag does NOT block a reshape — it guards the note
    /// text, not the geometry.
    ///
    /// `--dry-run` answers exactly what the real invocation would, through
    /// the same guards, and writes nothing.
    InkEdit {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page the annotation is on.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Which annotation, numbered from 0 in `list-annotations` order.
        #[arg(long, default_value_t = 0)]
        annot: usize,
        /// What to do.
        #[arg(long, value_enum)]
        op: InkOpArg,
        /// Which stroke of the `/InkList`, 0-based.
        #[arg(long, default_value_t = 0)]
        stroke: usize,
        /// Which point within that stroke, 0-based. For `insert-point`, the
        /// point the new one goes AFTER — the last index extends the stroke.
        #[arg(long, default_value_t = 0)]
        point: usize,
        /// Horizontal shift in points, positive to the right
        /// (`move-point` / `move-stroke`).
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dx: f64,
        /// Vertical shift in points, positive UP
        /// (`move-point` / `move-stroke`).
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        dy: f64,
        /// Where the new point goes (`insert-point` only), as `x,y` in points.
        #[arg(long, allow_hyphen_values = true)]
        at: Option<String>,
        /// The stroke's new points (`replace-stroke` only), as
        /// `x,y;x,y;…` in points. At least two.
        #[arg(long, allow_hyphen_values = true)]
        points: Option<String>,
        /// A `/M` modification date to stamp, verbatim (e.g.
        /// `D:20260909120000Z`). pdfcer reads no clock; without this the
        /// annotation's `/M` is left exactly as it was.
        #[arg(long)]
        modified: Option<String>,
        /// Report what would happen and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Output path (required unless `--dry-run`).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// How to save: incremental (default) or full rewrite.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// After saving, undo in memory and check the base bytes are
        /// untouched.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Which characters can this run accept?** (`Pass 280.0`) — asked
    /// before an edit is attempted, not after it is refused.
    ///
    /// Locates one text run the same way `edit-text` does (`--find`, or
    /// `--pin-span` for a specific show operator) and prints the set of
    /// characters that run will take. **A character in the set is one
    /// `edit-text` will not refuse for that run** — the query asks the same
    /// accepting code the refusal does, so the two cannot disagree.
    ///
    /// It is computed from the run's OWN font resource, so an embedded subset
    /// is narrowed to the codes this page already carries (`R-INV-1`) rather
    /// than widened to whatever the face could draw. That distinction is the
    /// difference between *"this font cannot draw that character"* and *"this
    /// FILE cannot, yet"* — and only the second has `format-text --set-font`
    /// as a remedy.
    ///
    /// A run whose font has **no usable encoding** is not an error: the set is
    /// empty and `reason=` says why, so a script can skip the run rather than
    /// attempt an edit that cannot succeed.
    ///
    /// `ambiguous=N` counts the characters the run's font draws with more
    /// than one code. They are not accepted, because typing one would make
    /// pdfcer pick a code; one already in the run that the edit leaves in
    /// place keeps its code and is not refused.
    RunRepertoire {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page the run is on.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Text identifying the run, as `edit-text --find` takes it. Empty
        /// with `--pin-span` means the whole pinned operator.
        #[arg(long, default_value = "")]
        find: String,
        /// Pin the run to one show operator by content-stream byte span,
        /// `START:LEN` — the same spelling `edit-text --pin-span` takes.
        #[arg(long)]
        pin_span: Option<String>,
        /// Print every accepted character rather than a summary count, and
        /// each ambiguous one with its codes as ambiguous_chars=U+0041:1/2.
        #[arg(long)]
        list: bool,
        /// Also count the characters edit-text --fallback-font NAME would
        /// set in that face (a page font resource name such as F2, a
        /// family or BaseFont name, or a standard 14 name such as
        /// Helvetica). They are added to accepted and reported as
        /// fallback=N; with --list, as fallback_chars=.
        #[arg(long = "fallback-font", value_name = "NAME")]
        fallback_font: Option<String>,
    },
    /// **Place a ce dimension** (Pass 27.1): set how far its dimension line
    /// stands off the geometry and where its value sits along that line.
    ///
    /// This is the batch form of dragging a dimension in the GUI, and like the
    /// drag it does NOT re-measure: the measured points stay where they were,
    /// the extension lines stretch, and the printed value is unchanged. Read
    /// the current values from `dimension-list`.
    ///
    /// For a RADIUS or DIAMETER (`Pass 370.0`) `--offset` is how far past the
    /// rim the value sits (negative puts it inside; clamped at the centre for
    /// a radius, the far rim for a diameter) and `--text-along` is the leader
    /// angle in degrees counter-clockwise from page +x.
    ///
    /// For a PERIMETER (`Pass 107.0`) the same two numbers displace the label
    /// from the shape's vertex centroid, in PAGE axes: `--offset` is +y and
    /// `--text-along` is +x. A polyline has no single axis for a standoff to
    /// be perpendicular to, and anchoring on the centroid is what keeps the
    /// label from teleporting when a vertex is edited.
    DimensionOffset {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Standoff from the first measured point, in points, perpendicular to
        /// the measured axis. Positive is up for a horizontal dimension, right
        /// for a vertical one.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        offset: f64,
        /// Where the value sits along the dimension line, in points from its
        /// midpoint. 0 is centred. For an angle, `--offset` is the arc radius
        /// and this is degrees along the arc from its midpoint, positive
        /// anticlockwise; for a radius or diameter, the distance past the rim
        /// and the leader angle.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        text_along: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Set a placed ce dimension's radius/diameter display** (Pass 34.2).
    ///
    /// Changes the reading on an already-placed ce dimension, without the
    /// delete-and-redraw that would lose its id, its group and its placement.
    ///
    /// It does NOT re-measure: the fitted circle's centre, radius and fit
    /// residual are untouched, and only the flag deciding whether the label
    /// prints `r` or `2r` moves. Read the current reading from
    /// `dimension-list`.
    ///
    /// Refused by name for a LINEAR ce dimension, which has no circle and so
    /// no radius or diameter to choose between.
    DimensionDisplay {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Which reading the label should print.
        #[arg(long, value_enum)]
        show: DisplayReading,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Set, replace or remove the centre mark of a placed ce dimension.**
    ///
    /// A radius/diameter ce dimension gains, changes or (with --clear) loses
    /// its mark; a standalone centre mark is replaced, and --clear is refused
    /// for it (delete the ce dimension instead). The id, group, fit and
    /// placement are kept. The mark's size is a style property
    /// (`dimension-style --centre-mark-size`).
    ///
    /// A radius/diameter ce dimension with no stored text distance moves its
    /// label outside the rim while it carries a mark; when that happens the
    /// output says label_moved=1 and prints the disclosure.
    DimensionCentreMark {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Remove the mark (radius/diameter ce dimensions only).
        #[arg(long, conflicts_with_all = ["extension_lines", "angle"])]
        clear: bool,
        /// Draw extension lines from the cross out past the rim.
        #[arg(long)]
        extension_lines: bool,
        /// Direction of the first arm, degrees counter-clockwise from page +x.
        #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
        angle: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Show or hide a radius/diameter ce dimension's circle.**
    ///
    /// The leader, label and any centre mark stay; the fit and the value do
    /// not change. `dimension-list` prints circle=hidden for a hidden one.
    /// The circle's own stroke is set with `dimension-style`/`group-style`
    /// --circle-dash, --circle-width and --circle-color.
    ///
    /// Refused by name, with nothing written, for any other kind of ce
    /// dimension.
    DimensionCircle {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Whether the circle is drawn.
        #[arg(long, value_enum)]
        circle: CircleShownArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Switch a closed perimeter ce dimension between its perimeter and its
    /// enclosed area.
    ///
    /// The vertices are untouched; only the reported quantity changes. The
    /// area is in the group's unit squared (m², in², ...), scaled by the
    /// group's scale squared. `dimension-list` prints the current reading as
    /// kind=perimeter or kind=area.
    ///
    /// Refused by name, with nothing written, for a ce dimension that has no
    /// vertices (linear, radius, diameter, angular), for an open path, and
    /// for fewer than three vertices.
    DimensionArea {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Which quantity the label should print.
        #[arg(long, value_enum)]
        show: AreaReading,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Set or clear one extension-line gap on a linear ce dimension**: the
    /// space between the picked point and where that end's extension line
    /// starts.
    ///
    /// Give `--gap` in points, or `--clear` to return that end to the
    /// drafting standard's gap. Nothing is re-measured. `dimension-list`
    /// prints any gap already set as `gap_a=`/`gap_b=`.
    ///
    /// Refused for a ce dimension that is not linear, and for a gap that is
    /// negative or so long that no extension line would be left to draw.
    DimensionExtensionGap {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Which end: `a` (first picked point) or `b` (second).
        #[arg(long, value_enum)]
        end: DimensionEndArg,
        /// The gap in points.
        #[arg(long, required_unless_present = "clear", conflicts_with = "clear")]
        gap: Option<f64>,
        /// Clear the gap back to the drafting standard's.
        #[arg(long)]
        clear: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Set or clear a ce dimension's TEXT OVERRIDE**: make it print what you type instead of what it measured
    /// -- or clear the override and get the measurement back, exactly, with no
    /// re-measurement.
    ///
    /// The override SHADOWS the measurement; it never replaces it. The
    /// measured geometry, the group's scale and the annotation's `/Measure`
    /// dict are all untouched, and the measured value stays in the
    /// `/PieceInfo` sidecar beside the override, so `--clear` a week and three
    /// saves later restores exactly what was there.
    ///
    /// `<DIM>` in the text is replaced by the measured caption, so
    /// `--text "2X <DIM> TYP"` keeps TRACKING the geometry: re-scale the group
    /// and the printed number follows. A bare `--text "55 5/8"` tracks nothing,
    /// which is you saying so.
    ///
    /// Find the id, and see which dimensions are already overridden, with
    /// `dimension-list` -- it prints the measured `value=` and the overriding
    /// `label=` side by side.
    ///
    /// Refused for text that is empty, longer than 128 characters, or contains
    /// a character the caption cannot draw: it prints Helvetica's WinAnsi
    /// characters plus the drafting symbols listed by `dimension-symbols`
    /// (diameter, GD&T and so on), and anything else would print as a
    /// question mark.
    DimensionLabel {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// The caption to print instead of the measurement. May contain
        /// `<DIM>`, which is replaced by the measured caption. Type `\n`
        /// to start a new line (lines stack centred on the widest) and `\\`
        /// for a literal backslash.
        #[arg(long, conflicts_with = "clear", required_unless_present = "clear")]
        text: Option<String>,
        /// Clear the override and restore the measured caption.
        #[arg(long, conflicts_with = "text")]
        clear: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Attach a ce dimension's point to a centre mark, centre line or
    /// circle, or detach it.**
    ///
    /// The point is re-solved at once, and from then on it follows the
    /// target: moving, rotating or reshaping the target re-measures this ce
    /// dimension in the same undo step, and that command prints a
    /// `followed dimension=` line for it. Deleting the target detaches it
    /// (`detached dimension=`); nothing moves.
    ///
    /// Roles: mark-centre (a centre mark's or radius/diameter's centre);
    /// line-end-a, line-end-b, line-midpoint (a centre line); line-axis
    /// (the foot of the perpendicular from the other end onto the centre
    /// line); rim-centre, rim-min, rim-max (a circle: its centre, or the rim
    /// point nearest or farthest from the other end). line-axis, rim-min and
    /// rim-max need a linear ce dimension. `dimension-list` prints each
    /// anchor and whether it solved.
    ///
    /// Refused, with nothing written: a target that is not a centre mark,
    /// centre line or circle of the role; a target on another page; a point
    /// index the ce dimension does not have.
    DimensionAnchor {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension whose point is attached.
        #[arg(long)]
        dimension: u32,
        /// The point index (0 and 1 for a linear ce dimension, 0 for an
        /// angular one's apex, the vertex index for a perimeter).
        #[arg(long)]
        point: usize,
        /// The target ce dimension id.
        #[arg(long, required_unless_present = "clear", requires = "role")]
        target: Option<u32>,
        /// What on the target the point follows.
        #[arg(long, value_enum, requires = "target")]
        role: Option<AnchorRoleArg>,
        /// Detach the point; it stays where it is.
        #[arg(long, conflicts_with_all = ["target", "role"])]
        clear: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Delete a ce dimension** (Pass 25.6): remove its `/Annots` reference,
    /// its annotation dictionary, its `/AP` appearance stream and its
    /// `/PieceInfo` sidecar record, together, as one undoable command.
    ///
    /// Find the id with `dimension-list`. The dimension's GROUP is left alone
    /// even when this was its last member — a group carries a calibrated scale
    /// that is not cheap to redo.
    DimensionDelete {
        /// Input PDF.
        input: PathBuf,
        /// The ce dimension id, as printed by `dimension-list`.
        #[arg(long)]
        dimension: u32,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Create a named dimension group. Prints the new group id.
    ///
    /// A new group has no scale set and shows its unit's usual number
    /// format: decimals, except feet-inches which shows eighths in lowest
    /// terms. With `--like` it starts as a copy of another group's setup.
    GroupAdd {
        /// Input PDF.
        input: PathBuf,
        /// The group name.
        #[arg(long)]
        name: String,
        /// The display unit: `mm|cm|m|km|in|ft|ft-in|yd|mi`.
        #[arg(long, default_value = "mm")]
        unit: String,
        /// Copy the scale, number format, drafting standard and style of
        /// this group id (0 = default group) instead of using `--unit`.
        /// The group's ce dimensions are not copied.
        #[arg(long, conflicts_with = "unit")]
        like: Option<u32>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Set a dimension group's scale + units, regenerating every member's
    /// baked appearance.
    GroupSetScale {
        /// Input PDF.
        input: PathBuf,
        /// Target group id (0 = default group).
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// Real-length path: the real-world length of a drawn reference line,
        /// written the way a drawing writes it.
        ///
        /// Accepts `55 5/8"`, `4'-7 1/2"`, `12'`, `1200mm`, `1.2m`, or a plain
        /// number (which uses `--unit`). A notation that names a unit sets the
        /// group's unit too, so `--unit` is only needed for a bare number —
        /// the same rule the GUI field follows, so a command and a click
        /// produce the same result from the same text.
        #[arg(long)]
        real_length: Option<String>,
        /// Real-length path: the drawn reference line's length in points
        /// (1/72 inch), or in a page's own units with `--drawn-page`.
        #[arg(long)]
        drawn: Option<f64>,
        /// The page (1-based) `--drawn` was measured on, in that page's
        /// units. Needed only where the page sets a user unit other than 1:
        /// the length is multiplied by it, so the scale reads the stated
        /// length on that page and on every other page.
        #[arg(long, requires = "drawn")]
        drawn_page: Option<u32>,
        /// Direct-ratio path, e.g. `1:100` (paper:real; inch paper-unit basis).
        #[arg(long)]
        ratio: Option<String>,
        /// Display unit: `mm|cm|m|km|in|ft|ft-in|yd|mi`.
        #[arg(long, default_value = "mm")]
        unit: String,
        /// Set an explicit 1:1 (full-size) scale instead of calibrating.
        #[arg(long)]
        one_to_one: bool,
        /// Decimal precision (decimal units) or fraction denominator (ft-in).
        #[arg(long)]
        precision: Option<u32>,
        /// With a ft-in `--precision`, keep the denominator (`6/8"`) instead
        /// of printing lowest terms (`3/4"`).
        #[arg(long, requires = "precision")]
        keep_denominator: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Add a new, empty layer.
    ///
    /// The layer is listed last in the layer panel and is visible by default
    /// unless `--visible off`. A file with no layers gains a layer panel. Use
    /// `layer-edit` to change it later. Prints one `layer-add` line with the
    /// new layer's `id=`.
    ///
    /// Exit 9 when the name is empty.
    LayerAdd {
        /// Input PDF.
        input: PathBuf,
        /// The new layer's name.
        #[arg(long)]
        name: String,
        /// Whether the layer is shown when the document opens (default on).
        #[arg(long, value_enum)]
        visible: Option<OnOffArg>,
        /// Whether the layer panel locks the layer's visibility.
        #[arg(long, value_enum)]
        locked: Option<OnOffArg>,
        /// When the layer prints.
        #[arg(long, value_enum)]
        print: Option<LayerOutputArg>,
        /// When the layer is kept on export.
        #[arg(long, value_enum)]
        export: Option<LayerOutputArg>,
        /// Whether the layer is for viewing, for design tools, or both.
        #[arg(long, value_enum)]
        intent: Option<LayerIntentArg>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Add a folder to the layer panel.
    ///
    /// A folder groups entries in the panel only: it has no visibility of its
    /// own and hides nothing. `--parent` is the `at=` of the entry to put it
    /// in (`list-layers --tree` prints them; default `root`, the top level)
    /// and `--index` its place among that entry's entries (default: last).
    /// Prints one `layer-folder-add` line with the new folder's `at=`.
    /// `follows_layer=1` means it sits directly after a layer, a placement
    /// the PDF standard leaves undefined: pdfcer shows it as that layer's
    /// sibling, other viewers may show it as the layer's sublayer folder.
    ///
    /// Exit 9 when there is no entry at `--parent`, `--index` is past its
    /// last entry, the label is empty, or a folder cannot go there (a folder
    /// cannot be a layer's first sublayer). Nothing is written then.
    LayerFolderAdd {
        /// Input PDF.
        input: PathBuf,
        /// The folder's name.
        #[arg(long)]
        label: String,
        /// Where to put it: an `at=` position, or `root`.
        #[arg(long, default_value = "root")]
        parent: LayerPathArg,
        /// Its place among the parent's entries, from 0. Default: last.
        #[arg(long)]
        index: Option<usize>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Rename a layer-panel folder.
    ///
    /// Pick the folder by the `at=` `list-layers --tree` prints. Prints one
    /// `layer-folder-rename` line with `changed=true|false`.
    ///
    /// Exit 9 when there is no entry there, it is a layer rather than a
    /// folder, or the name is empty.
    LayerFolderRename {
        /// Input PDF.
        input: PathBuf,
        /// The folder's `at=` position.
        #[arg(long)]
        at: LayerPathArg,
        /// The new name.
        #[arg(long)]
        label: String,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Remove a layer-panel folder, keeping what it held.
    ///
    /// No layer is deleted and no page changes: the folder's entries take
    /// its place, in order. Prints one `layer-folder-delete` line with the
    /// `at=` of the first entry it held.
    ///
    /// Exit 9 when there is no entry there, it is a layer rather than a
    /// folder, or its entries would regroup with their new neighbours.
    LayerFolderDelete {
        /// Input PDF.
        input: PathBuf,
        /// The folder's `at=` position.
        #[arg(long)]
        at: LayerPathArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Move a layer-panel entry: a layer with its sublayers, or a folder
    /// with what it holds.
    ///
    /// `--from` is the entry's `at=` (`list-layers --tree`). `--parent` and
    /// `--index` say where it goes, read as if the entry were already taken
    /// out: `--parent root --index 0` makes it first; `--parent 2` puts it in
    /// the entry now at `2`. Under a folder it joins the folder; under a
    /// layer it becomes a sublayer in the panel, which changes no visibility.
    /// Prints one `layer-move` line with the entry's new `at=` and
    /// `follows_layer` as for `layer-folder-add`.
    ///
    /// Exit 9 when a position does not exist, or the result cannot be written
    /// without regrouping other entries (a folder cannot be a layer's first
    /// sublayer). Nothing is written then.
    LayerMove {
        /// Input PDF.
        input: PathBuf,
        /// The entry's `at=` position.
        #[arg(long)]
        from: LayerPathArg,
        /// The new parent: an `at=` position, or `root`.
        #[arg(long, default_value = "root")]
        parent: LayerPathArg,
        /// Its place among the parent's entries, from 0. Default: last.
        #[arg(long)]
        index: Option<usize>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Delete a layer, keeping or removing what is drawn on it.
    ///
    /// The layer leaves the layer panel and every layer setting. With
    /// `--content keep` (the default) what was drawn on it stays on the page,
    /// always visible and on no layer. With `--content remove` it goes: the
    /// page looks as it did with the layer hidden, and annotations on the
    /// layer are deleted with their pop-ups. Either way anything nested inside
    /// it keeps its own layer. Prints one `layer-delete` line: layer sections
    /// unwrapped, content streams rewritten, annotations and XObjects
    /// affected, and for `remove` the paint operators and XObject calls
    /// removed.
    ///
    /// Exit 9 when there is no such layer, when a visibility expression or
    /// membership dictionary names it (deleting it would change what that
    /// shows), when a content stream that draws on it cannot be rewritten,
    /// and for `remove` when a form field's widget is on the layer or
    /// removing its text would move visible text after it. Nothing is
    /// written then.
    LayerDelete {
        /// Input PDF.
        input: PathBuf,
        /// The layer's name, exactly as `list-layers` prints it.
        #[arg(long, required_unless_present = "id", conflicts_with = "id")]
        layer: Option<String>,
        /// The layer's object number, the `id=` `list-layers` prints.
        #[arg(long)]
        id: Option<u32>,
        /// What happens to what the layer draws.
        #[arg(long, value_enum, default_value_t = LayerContentArg::Keep)]
        content: LayerContentArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Merge layers into one: what they draw moves onto the target layer.
    ///
    /// Nothing drawn changes; each merged layer's content, annotations,
    /// XObjects and visibility-expression mentions are rebound to the target,
    /// and the merged layers leave the layer panel and every layer setting.
    /// What they drew then shows, hides, locks, prints and exports as the
    /// target does, which is stated as a disclosure. Prints one `layer-merge`
    /// line: layers merged, resource bindings, annotations, XObjects and
    /// membership dictionaries rebound.
    ///
    /// Exit 9 when the target or a merged layer does not exist, or a name
    /// matches more than one layer. Nothing is written then.
    LayerMerge {
        /// Input PDF.
        input: PathBuf,
        /// The target layer's name, exactly as `list-layers` prints it.
        #[arg(long, required_unless_present = "into_id", conflicts_with = "into_id")]
        into: Option<String>,
        /// The target layer's object number.
        #[arg(long)]
        into_id: Option<u32>,
        /// A layer to merge into the target, by name. Repeatable.
        #[arg(long, required_unless_present = "id")]
        layer: Vec<String>,
        /// A layer to merge into the target, by object number. Repeatable.
        #[arg(long)]
        id: Vec<u32>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Flatten every layer into the page, so the document has no layers.
    ///
    /// Each page keeps what it showed when the document opened: what visible
    /// layers draw stays, on no layer. A layer hidden when the document
    /// opens needs `--hidden`: `refuse` (the default) exits 9 and writes
    /// nothing, `remove` removes what it draws (colour, position
    /// and clipping it set still apply), `show` keeps it, now always shown.
    /// Removal is not redaction: an incremental save keeps the previous
    /// revision's bytes; use `redact-apply` to make content unrecoverable.
    ///
    /// `--dry-run` flattens in memory, prints what it would do and writes
    /// nothing. Prints one `layer-flatten` line (layers, hidden layers,
    /// sections, annotations, XObjects, paints removed, groups
    /// missing from the layer list and left in place) and one `disclosure:`
    /// line per statement of what changed.
    ///
    /// Exit 9 when a layer is hidden and `--hidden refuse`, or when a layer
    /// cannot be deleted (see `layer-delete`). Nothing is written then.
    LayerFlatten {
        /// Input PDF.
        input: PathBuf,
        /// What happens to layers hidden when the document opens.
        #[arg(long, value_enum, default_value_t = HiddenLayerArg::Refuse)]
        hidden: HiddenLayerArg,
        /// Print what would change and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Output path.
        #[arg(short, long, required_unless_present = "dry_run")]
        output: Option<PathBuf>,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Burn annotations into the page, so they look the same and are no
    /// longer annotations.
    ///
    /// Without `--index`, every annotation on the page that can be burned is,
    /// and the rest are listed as `skipped:` lines. With `--index` (the
    /// `index=` `list-annotations` prints; repeatable), exactly those are,
    /// and one that cannot be is exit 9. Form fields go through
    /// `flatten-fields`; links, redaction marks, file attachments, media,
    /// locked, hidden and action-running annotations are never burned.
    ///
    /// Each burn paints the annotation's appearance as it is shown: its
    /// opacity and its layer are kept. Its pop-up note is removed with it,
    /// and replies to it are un-linked. An incremental save keeps the
    /// annotations in the previous revision.
    ///
    /// Prints one `flatten-annotations` line (flattened, grouped, layered,
    /// popups, replies, skipped, changed), one `skipped:` line per annotation
    /// left in place and one `disclosure:` line per statement of what
    /// changed. `--dry-run` writes nothing.
    ///
    /// Exit 9 when a named annotation cannot be burned, the page or index is
    /// out of range, or the document refuses the edit.
    FlattenAnnotations {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-based.
        #[arg(long)]
        page: usize,
        /// An annotation to burn, 0-based within the page, as
        /// `list-annotations` prints it. Repeatable; none means all.
        #[arg(long)]
        index: Vec<usize>,
        /// Print what would change and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Output path.
        #[arg(short, long, required_unless_present = "dry_run")]
        output: Option<PathBuf>,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Put an annotation on a layer, move it to another layer, or take it
    /// off every layer (`--none`).
    ///
    /// The annotation then shows, prints and exports as that layer does. Its
    /// pop-up note moves with it. Form fields are accepted. Pick the
    /// annotation by the `page=` and `index=` `list-annotations` prints, and
    /// the layer by the name or `id=` `list-layers` prints.
    /// `list-annotations` prints the current layer as `oc=<id>|none`.
    ///
    /// Prints one `set-annotation-layer` line with `oc=<before>-><after>`
    /// (`none` for no layer; a `before` that is not a layer is a visibility
    /// expression that was replaced), `popup=1|0` and `changed=true|false`.
    ///
    /// Exit 9 when there is no such layer, the name matches more than one
    /// layer, or the annotation is Locked.
    SetAnnotationLayer {
        /// Input PDF.
        input: PathBuf,
        /// Page, 1-based: the `page=` value `list-annotations` prints.
        #[arg(long)]
        page: usize,
        /// Index within that page's annotations, 0-based: the `index=`
        /// value `list-annotations` prints.
        #[arg(long)]
        index: usize,
        /// The layer's name, exactly as `list-layers` prints it.
        #[arg(long, required_unless_present_any = ["id", "none"], conflicts_with_all = ["id", "none"])]
        layer: Option<String>,
        /// The layer's object number, the `id=` `list-layers` prints.
        #[arg(long, conflicts_with = "none")]
        id: Option<u32>,
        /// Take the annotation off every layer.
        #[arg(long)]
        none: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Put page objects on a layer, move them to another, or take them off
    /// every layer.
    ///
    /// Pick objects by the `index=` `object-list` prints for the page (its
    /// `oc=` column shows the layer each is on now) and the layer by the
    /// name `list-layers` prints, or by its `id=`. Neighbouring objects keep
    /// their layer. Prints one `set-object-layer` line: `moved=` objects
    /// changed, `unchanged=` already there, and `name=` the resource name
    /// the page's content uses for the layer (`binding_added=1` when the
    /// page gained it). Nothing to change still writes the output file.
    ///
    /// Exit 9 when the layer does not exist, an index is out of range, the
    /// object is an image or form carrying its own layer, or the page's
    /// marked content cannot be split around the object (a structure tag
    /// inside the layer section, or a section crossing `q`/`Q` or `BT`/`ET`).
    SetObjectLayer {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object indices, comma-separated.
        #[arg(long, value_delimiter = ',', required = true)]
        objects: Vec<usize>,
        /// The layer's name, exactly as `list-layers` prints it.
        #[arg(long, required_unless_present_any = ["id", "none"], conflicts_with_all = ["id", "none"])]
        layer: Option<String>,
        /// The layer's object number, the `id=` `list-layers` prints.
        #[arg(long, conflicts_with = "none")]
        id: Option<u32>,
        /// Take the objects off every layer.
        #[arg(long)]
        none: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Recolour page paths: set their fill colour, stroke colour, or both.
    ///
    /// Pick paths by the `index=` `object-list` prints for the page. Each
    /// path is wrapped in its own colour, so a colour operator other objects
    /// share is never changed for them. Prints one `set-object-paint` line:
    /// `changed=` the indices recoloured (`none` when nothing was) and
    /// `refused=` how many were left alone. Each refused object gets a
    /// stderr line saying why: a spot or calibrated ink (`/Separation`,
    /// `/DeviceN`, `/ICCBased`, `/Indexed`, `/Lab`) is never overwritten
    /// with a screen colour, because that would destroy the printing plate;
    /// a pattern has no colour to replace; text and images are not paths.
    /// The output file is written even when nothing changed.
    ///
    /// Exit 9 when an index is out of range (nothing is recoloured) or the
    /// page has no content.
    SetObjectPaint {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object indices, comma-separated.
        #[arg(long, value_delimiter = ',', required = true)]
        objects: Vec<usize>,
        /// New fill colour: `r,g,b` in 0.0-1.0 or `#rrggbb` (DeviceRGB), or
        /// `MODEL:comps` to write it in that device space: `gray:0.5`,
        /// `rgb:1,0,0`, `cmyk:0,1,1,0`.
        #[arg(long, value_parser = parse_device_color, required_unless_present = "stroke")]
        fill: Option<pdfcer_core::annot_author::Color>,
        /// New stroke colour, in the same forms as `--fill`.
        #[arg(long, value_parser = parse_device_color)]
        stroke: Option<pdfcer_core::annot_author::Color>,
        /// Treat each index as a form-leaf index (`object-list`'s
        /// `kind=leaf:` lines) rather than a page object. The paths must all
        /// be in one placement of one form, and the edit changes every place
        /// that form is drawn; `invocations=` and `pages=` say how many.
        #[arg(long)]
        leaf: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Set the line width, dash pattern and/or opacity of page paths, and
    /// fade images and forms.
    ///
    /// Pick objects by the `index=` `object-list` prints for the page. Only
    /// the options given change; each replaces the value already in force.
    /// An image or form takes only the opacity: `--fill-alpha` fades an
    /// image, and a form's content starts from either alpha; width and dash
    /// never reach them.
    /// Width and dash lengths are in each path's own units, or with
    /// `--points` in page points, converted through each path's scale so a
    /// selection drawn at different scales strokes alike. Opacity goes in a new graphics-state entry on the
    /// page (or, with `--leaf`, on the form, which must have resources of
    /// its own). Prints one `set-object-stroke-style` line: `changed=` the
    /// indices styled (`none` when nothing was) and `refused=` how many were
    /// left alone; each refused object (text, or an image or form given no
    /// opacity it reads) gets a stderr line.
    ///
    /// Exit 9 when an index is out of range or a value is invalid (a
    /// negative width, an opacity outside 0-1, a dash that is negative or
    /// all zero); nothing is changed.
    #[command(group = clap::ArgGroup::new("stroke-style").required(true).multiple(true))]
    SetObjectStrokeStyle {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object indices, comma-separated.
        #[arg(long, value_delimiter = ',', required = true)]
        objects: Vec<usize>,
        /// Line width; 0 is the thinnest line the device can draw.
        #[arg(long, group = "stroke-style")]
        width: Option<f64>,
        /// Dash and gap lengths, comma-separated (e.g. `3,2`), or `solid`.
        #[arg(long, value_parser = parse_dash_array, group = "stroke-style")]
        dash: Option<DashArray>,
        /// How far into the dash pattern the line starts.
        #[arg(long, default_value_t = 0.0, requires = "dash")]
        dash_phase: f64,
        /// Stroke opacity, 0.0-1.0.
        #[arg(long, group = "stroke-style")]
        stroke_alpha: Option<f64>,
        /// Fill opacity, 0.0-1.0.
        #[arg(long, group = "stroke-style")]
        fill_alpha: Option<f64>,
        /// Read `--width`, `--dash` and `--dash-phase` as page points rather
        /// than each path's own units. A path stretched more one way than
        /// the other gets the average of the two, and stderr says so.
        #[arg(long)]
        points: bool,
        /// Treat each index as a form-leaf index (`object-list`'s
        /// `kind=leaf:` lines) rather than a page object. The paths must all
        /// be in one placement of one form, and the edit changes every place
        /// that form is drawn; `invocations=` and `pages=` say how many.
        #[arg(long)]
        leaf: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Move page objects to the front, to the back, or one step forward or
    /// backward in paint order, changing what covers what and nothing else.
    ///
    /// Pick objects by the `index=` `object-list` prints for the page;
    /// several keep their order relative to each other. `forward` and
    /// `backward` step past the nearest other object whose bounds overlap,
    /// and leave an object with none where it is. Each moved object is
    /// drawn exactly as before: its colours, line style, opacity and
    /// position go with it, and a new graphics-state entry on the page
    /// undoes opacity or blending it would otherwise pick up.
    ///
    /// An object never leaves its own clip, layer or tagged-structure
    /// element: it goes as far as it can, and gets a stderr line saying so.
    /// Prints one `restack-objects` line: `indices=` each object's new
    /// index in the order given (valid for the next `object-list`),
    /// `moved=` the old indices of those that moved (`none` when nothing
    /// did; the output is still written) and `limited=` how many did not
    /// get where asked.
    ///
    /// Exit 9 when an index is out of range; nothing is changed.
    RestackObjects {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object indices, comma-separated.
        #[arg(long, value_delimiter = ',', required = true)]
        objects: Vec<usize>,
        /// Where to move them.
        #[arg(long, value_enum)]
        to: StackMoveArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Group page objects into one object that moves, restacks and deletes
    /// as a unit, without changing how the page looks.
    ///
    /// Pick objects by the `index=` `object-list` prints for the page. The
    /// group takes the front-most member's place in paint order, so a
    /// member that was behind an object the front-most member is in front
    /// of now covers it. Each member keeps its colours, line style, opacity
    /// and position. The group is a form XObject with a marker saying
    /// pdfcer made it; `ungroup-form` turns it back into loose objects.
    ///
    /// Prints one `group-objects` line: `index=` the group's index for the
    /// next `object-list`, `form=` its object number and `members=` how
    /// many objects went in.
    ///
    /// Exit 9 when an index is out of range or an object cannot join: one
    /// under a different clip, layer or tagged-structure element than the
    /// front-most member, or whose own bytes set one. Nothing is changed.
    ///
    /// With `--leaf` the objects are ones inside a form XObject, a group
    /// included, and the new group is made inside that form: a group
    /// within a group. The line then carries `container=` the form it was
    /// made in, and `invocations=` and `pages=`: how many places draw that
    /// form and so show the change, across how many pages. Exit 9 when the
    /// indices are not all in one placement of one form, or that form has
    /// no resources of its own.
    GroupObjects {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object indices, comma-separated.
        #[arg(long, value_delimiter = ',', required = true)]
        objects: Vec<usize>,
        /// Treat `--objects` as form-leaf indices (the `leaf index=` rows of
        /// `object-list`) and group them inside the form they are in.
        #[arg(long)]
        leaf: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Replace a form XObject on a page with the objects inside it,
    /// without changing how the page looks.
    ///
    /// Works on a group `group-objects` made and on a form that came with
    /// the document. The objects stay clipped to the form's box unless it
    /// is a pdfcer group whose contents fit inside it. A form drawn more
    /// than once is replaced at this one place only. Fonts, images and
    /// graphics states the form used are added to the page, under a new
    /// name where the page already uses the name for something else.
    ///
    /// Prints one `ungroup-form` line: `indices=A..B` the objects that
    /// replaced the form (B exclusive, valid for the next `object-list`),
    /// `clipped=` whether the form's box was kept as a clip and `renamed=`
    /// how many resources took a new name.
    ///
    /// Exit 9 when the object is not a form, or the form is a transparency
    /// group, belongs to a layer, or holds content that cannot be moved.
    /// Nothing is changed.
    ///
    /// With `--leaf`, `--object` is the index of an object inside a form,
    /// and the form that object is directly in is the one replaced: its
    /// objects go into the form that draws it, or onto the page when the
    /// page draws it. The line then carries `container=` (`page` or a form's
    /// object number), `invocations=` and `pages=` in place of `indices=`.
    UngroupForm {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order index of the form.
        #[arg(long)]
        object: usize,
        /// Treat `--object` as a form-leaf index (a `leaf index=` row of
        /// `object-list`) and replace the form that leaf is directly in.
        #[arg(long)]
        leaf: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Group markup annotations so that viewers treat them as one: moving,
    /// copying or deleting one applies to all.
    ///
    /// The group's text, author, date, colour and pop-up are the primary's;
    /// the members keep their own in the file and get them back on
    /// `ungroup-annotations`. Pick annotations by the `index=`
    /// `list-annotations` prints for the page.
    ///
    /// Prints one `group-annotations` line: `primary=` and `members=` as
    /// object numbers, `count=` how many joined. A member already in the
    /// group is skipped.
    ///
    /// Exit 9 when an annotation is not markup (a link, a form field), is
    /// on another page, is a reply, is already in another group, or is a
    /// ce dimension. Nothing is changed.
    ///
    /// With --merge, whole groups are put together: each of --members
    /// brings the group it is in, and --primary may itself be a member of
    /// a group. The PDF format has no group of groups, so the file holds
    /// one group and viewers treat it as one. pdfcer also records the
    /// groups that went in, and `ungroup-annotations` then gives them back
    /// one level per run; a note on stderr says so. Add --flat to record
    /// nothing, so that ungrouping releases every annotation.
    GroupAnnotations {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based `/Annots` index of the annotation the group is named by.
        #[arg(long)]
        primary: usize,
        /// 0-based `/Annots` indices of the annotations to join, comma-separated.
        #[arg(long, value_delimiter = ',', required = true)]
        members: Vec<usize>,
        /// Join whole groups: each member brings the group it is in.
        #[arg(long)]
        merge: bool,
        /// With --merge, do not record the groups that were merged.
        #[arg(long, requires = "merge")]
        flat: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Dissolve an annotation group, named by any annotation in it.
    ///
    /// Every member becomes an annotation of its own again, with its own
    /// text, author and colour. Replies are not group links and stay.
    ///
    /// A group made by `group-annotations --merge` comes apart one level
    /// per run: the groups that were merged are groups again, and
    /// `restored=` lists their primaries.
    ///
    /// Prints one `ungroup-annotations` line: `primary=` and `members=` as
    /// object numbers, `count=` how many were rewritten, `restored=` the
    /// primaries of the groups put back, or `none`.
    ///
    /// Exit 9 when the annotation is in no group. Nothing is changed.
    UngroupAnnotations {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based `/Annots` index of any annotation in the group.
        #[arg(long)]
        index: usize,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Edit a layer's properties: rename it, set whether it is visible when
    /// the document opens, lock it, and set whether it prints or exports.
    ///
    /// Only the options given change. Pick the layer by the name
    /// `list-layers` prints, or by its `id=` when two layers share a name.
    /// Prints one `layer-edit` line with `changed=true|false`; nothing to
    /// change still writes the output file and reports `changed=false`.
    ///
    /// Exit 9 when the layer does not exist, the name matches more than one
    /// layer, or the new name is empty.
    LayerEdit {
        /// Input PDF.
        input: PathBuf,
        /// The layer's name, exactly as `list-layers` prints it.
        #[arg(long, required_unless_present = "id", conflicts_with = "id")]
        layer: Option<String>,
        /// The layer's object number, the `id=` `list-layers` prints.
        #[arg(long)]
        id: Option<u32>,
        /// A new name.
        #[arg(long)]
        rename: Option<String>,
        /// Whether the layer is shown when the document opens.
        #[arg(long, value_enum)]
        visible: Option<OnOffArg>,
        /// Whether the layer panel locks the layer's visibility.
        #[arg(long, value_enum)]
        locked: Option<OnOffArg>,
        /// When the layer prints.
        #[arg(long, value_enum)]
        print: Option<LayerOutputArg>,
        /// When the layer is kept on export.
        #[arg(long, value_enum)]
        export: Option<LayerOutputArg>,
        /// Whether the layer is for viewing, for design tools, or both.
        #[arg(long, value_enum)]
        intent: Option<LayerIntentArg>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Toggle a dimension group's optional-content layer visibility
    /// (§8.11 `/D` config).
    LayerToggle {
        /// Input PDF.
        input: PathBuf,
        /// Target group id.
        #[arg(long, default_value_t = 0)]
        group: u32,
        /// Hide the layer (default is to show it).
        #[arg(long)]
        hide: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **List** a page's vector objects in paint order — the index discovery
    /// path for `object-move`, `object-delete` and `node-move`.
    ///
    /// Read-only; nothing is written. One `object …` line per selectable
    /// object, then an `object-list …` summary line. The `index=` on each
    /// line IS the value those three editing subcommands take as `--object`:
    /// both come from the same `pdfcer_core::vector::decompose_page` walk, in
    /// the same paint order, so the correspondence is exact and not a
    /// convention this subcommand invents.
    ///
    /// Every geometry figure is in **PDF user space** (page space): origin at
    /// the page's lower-left, Y increasing upward, units of points (1/72 in).
    /// That is the same frame `object-move --dx/--dy`, `node-move --x/--y`
    /// and `dimension-add --points` use.
    ///
    /// `--hit X,Y` additionally answers "which object would a click here
    /// select?" by calling the SAME `pdfcer_core::vector::hit_test_point_deep`
    /// the GUI's object-edit tool calls, so the answer is authoritative for
    /// the GUI's behaviour rather than a second implementation of it.
    ///
    /// FORMS ARE NOT CANDIDATES, which a script has to plan for. A
    /// form's `/BBox` is a clipping extent (ISO 32000-1 8.10.1), not ink, so
    /// a page-sized form is not a page-sized hit target — what is drawn
    /// INSIDE it is reported instead, on rows carrying `leaf=N
    /// containment=… paint_order=N editable=false` and `kind=leaf:…` in place
    /// of `index=N`. The key differs deliberately: `index=` is what the
    /// editing subcommands take, and they write to the PAGE's stream, so a
    /// leaf ordinal under that key would be a number that is in range and
    /// corrupts the page.
    ///
    /// `--hit-scope page` gives a shallow, page-only query if a script needs
    /// one. It is not the GUI's behaviour, and the `scope=` field on every
    /// `hit` line says which one you asked for.
    ///
    /// One difference from the GUI, deliberately: the GUI receives a
    /// *canvas-space* pointer (Y-down device coordinates, page rotation
    /// applied) and converts it to PDF space before hit-testing, whereas
    /// `--hit` takes PDF space directly — so on a rotated or non-zero-origin
    /// page the number you would read off a screen ruler is NOT the number to
    /// pass here. Use the `bbox=` values this subcommand prints.
    ///
    /// `--all-hits` adds one `hit-candidate …` line per target under the
    /// point, front-most first — the same list the GUI's Alt+click cycling
    /// steps through, interleaved on paint order so an object inside a form
    /// is a first-class stop on that walk. Without it the `hit …` line names
    /// only the winner, which cannot answer "why did my click select THAT?"
    /// when two objects overlap.
    ///
    /// A `--hit` MISS is a valid answer, not an error: the exit code stays 0
    /// and the `hit …` line reports `index=none`. Scripts branch on that
    /// field, not on the exit status.
    ///
    /// Example — inventory page 1:
    ///
    ///     pdfcer object-list drawing.pdf --page 1
    ///
    /// Example — ask what a click at (200, 200) would select:
    ///
    ///     pdfcer object-list drawing.pdf --page 1 --hit 200,200
    ///
    /// Example — ask what ELSE is under that point, in cycling order:
    ///
    ///     pdfcer object-list drawing.pdf --page 1 --hit 200,200 --all-hits
    ///
    /// Example — move whatever object index 2 turned out to be:
    ///
    ///     pdfcer object-move drawing.pdf --object 2 --dx=10 --dy=0 -o out.pdf
    ObjectList {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// Report which object a click at this page-space point would select,
        /// as `X,Y` in PDF user space (points).
        #[arg(long, value_name = "X,Y", allow_hyphen_values = true)]
        hit: Option<String>,
        /// List EVERY object under `--hit`, front-most first, as
        /// `hit-candidate …` lines with an `ordinal=` field — the order the
        /// GUI's Alt+click click-through cycling visits them in. The `hit …`
        /// line is still printed and still names the topmost. Ignored
        /// without `--hit`.
        #[arg(long)]
        all_hits: bool,
        /// How deep `--hit` looks: `deep` descends into form XObjects and
        /// never names a form itself (the GUI's behaviour, and the default);
        /// `page` is a shallow query over the page's own object list only.
        ///
        /// Under `page` a page-sized form wins every click at every point,
        /// which is what the operator originally reported as "all I get is
        /// the page selected".
        #[arg(long, value_enum, default_value_t = HitScope::Deep)]
        hit_scope: HitScope,
        /// Whether `--hit` honours image transparency: `honour` (the default,
        /// and the GUI's behaviour) lets a click on a fully transparent part
        /// of an image - its soft mask, stencil mask or colour-key mask - fall
        /// through to what is drawn underneath; `ignore` hits an image
        /// anywhere inside its placed outline. A mask that cannot be decoded
        /// keeps the image hittable.
        #[arg(long, value_enum, default_value_t = ImageAlphaArg::Honour)]
        image_alpha: ImageAlphaArg,
        /// Report which straight LINE a click at this page-space point would
        /// resolve to, as `X,Y` in PDF user space — the headless twin of the
        /// two-line measure gesture.
        ///
        /// Different from `--hit`, and the difference matters on a CAD sheet:
        /// `--hit` names an OBJECT, and one measured export holds an entire
        /// orthographic view as a single object with 1194 subpaths. "Which
        /// object" does not answer "which line did I click".
        ///
        /// Searches page objects AND the contents of form XObjects, so it
        /// works on a wrapped drawing. A curve is never reported: pdfcer does
        /// not chord a Bezier into a line, because dimensioning "the line" of
        /// a curve would measure something the drawing does not contain.
        ///
        /// A miss prints `index=none` with a `reason=` and exits 0.
        #[arg(long, value_name = "X,Y", allow_hyphen_values = true)]
        line_pick: Option<String>,
        /// Descend INTO this object index and report which of its subpaths the
        /// `--hit` point lands on, nearest first, as `subpath-hit …` lines.
        ///
        /// A CAD producer routinely emits an entire drawing view as ONE path
        /// object with hundreds of subpaths — one measured SolidWorks export
        /// has a single object holding 1194 subpaths and 6681 anchors for a
        /// whole isometric view. Per-object hit testing correctly names that
        /// object, which is useless if what you meant was one line of it. This
        /// is the level below: the same query the GUI runs after a double-click
        /// enters an object.
        ///
        /// Combine with `--hit`; ignored without it. Prints nothing for a
        /// non-path object or an out-of-range index.
        #[arg(long, value_name = "INDEX")]
        enter: Option<usize>,
        /// Page-space slack, in points, a `--hit` point may miss an object's
        /// edge by and still select it. Default 3.0 — the catch radius a
        /// click gets at 100% zoom. Ignored without `--hit`.
        // `allow_hyphen_values`: a negative must reach the handler's named
        // refusal, not die as a usage error that does not say why.
        #[arg(long, default_value_t = HIT_TOLERANCE_PT, allow_hyphen_values = true)]
        tolerance: f64,
    },
    /// **Move** a path or text object by a page-space `(dx, dy)` via
    /// content-stream surgery: a path's construction operands are translated;
    /// a text object's `Tm` and first `Td` are (a `Td` is added, and said so,
    /// when the text has none to adjust). Only the edited content stream
    /// changes; every other object stays byte-verbatim. Images are refused —
    /// use `object-transform`. `--object` is the object's 0-based paint-order
    /// index — run `object-list` on the page to discover it.
    ObjectMove {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page.
        #[arg(long)]
        object: usize,
        /// Page-space x displacement, in points.
        #[arg(long, allow_hyphen_values = true)]
        dx: f64,
        /// Page-space y displacement, in points.
        #[arg(long, allow_hyphen_values = true)]
        dy: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Move several objects, each by its own page-space offset**, as one
    /// edit — what aligning or distributing a selection needs. Any object
    /// kind: a path or text object has its position operands rewritten (as
    /// `object-move`), an image is wrapped in `q <cm> ... Q` (as
    /// `object-transform`). All or nothing: a bad index, an object named
    /// twice, or any object that cannot move refuses the whole command and
    /// writes nothing.
    ///
    /// With `--leaf`, each index is a form-leaf index from `object-list`
    /// (an object inside a placed form XObject), and every leaf must sit in
    /// the same placement of the same form. The edit changes the form, so it
    /// shows everywhere the form is drawn; the output line says how many
    /// placements and pages that is.
    ///
    /// Example — move object 0 right 10pt and object 3 up 5pt:
    ///
    ///     pdfcer object-move-each drawing.pdf --move 0,10,0 --move 3,0,5 -o out.pdf
    ObjectMoveEach {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// One object and its offset, as `INDEX,DX,DY` (0-based paint-order
        /// index; page-space points). Repeat for each object.
        #[arg(
            long = "move",
            value_name = "INDEX,DX,DY",
            required = true,
            allow_hyphen_values = true
        )]
        moves: Vec<String>,
        /// Treat each INDEX as a form-leaf index rather than a page object.
        #[arg(long)]
        leaf: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Transform several objects, each by its own page-space matrix**, as
    /// one edit — what arranging a selection on a circle and turning each
    /// object to face outward needs. Any object kind: each object is wrapped
    /// in `q <cm> ... Q` (as `object-transform`). All or nothing: a bad index,
    /// an object named twice, a matrix that maps area to zero, or any object
    /// that cannot be transformed refuses the whole command and writes nothing.
    ///
    /// Each matrix is `A,B,C,D,E,F` in page space, as a PDF `cm` operand
    /// reads: x' = A*x + C*y + E, y' = B*x + D*y + F. To rotate or scale an
    /// object about its own centre, include the translation to and from that
    /// centre in the matrix (`object-list` prints each object's box).
    ///
    /// Example — move object 0 right 10pt, and turn object 3 a quarter turn
    /// about the point (100,100):
    ///
    ///     pdfcer object-transform-each drawing.pdf --transform 0,1,0,0,1,10,0 --transform 3,0,1,-1,0,200,0 -o out.pdf
    ObjectTransformEach {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// One object and its matrix, as `INDEX,A,B,C,D,E,F` (0-based
        /// paint-order index; page space). Repeat for each object.
        #[arg(
            long = "transform",
            value_name = "INDEX,A,B,C,D,E,F",
            required = true,
            allow_hyphen_values = true
        )]
        transforms: Vec<String>,
        /// Treat each INDEX as a form-leaf index (`object-list`'s
        /// `kind=leaf:` lines) rather than a page object. The parts must all
        /// be in one placement of one form, and the edit changes every place
        /// that form is drawn; `invocations=` and `pages=` say how many.
        #[arg(long)]
        leaf: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Transform** a selection of vector objects (Pass 113.0): scale, rotate,
    /// shear or move them by one page-space matrix, by wrapping each object's
    /// operator run in `q <cm> ... Q`.
    ///
    /// Works on ANY object kind — path, text, image XObject, form XObject,
    /// inline image — because wrapping never looks at an operand. That is what
    /// `object-move` cannot do: operand rewriting can express translation and
    /// nothing else, and an image has no operand to rewrite at all.
    ///
    /// The transform is built from `--scale`, `--rotate` and `--translate`,
    /// composed in that order, and applied about `--pivot` (default: the
    /// selection's own bounding-box centre, so a scale or rotation stays where
    /// the objects are instead of flying toward the page origin).
    ///
    /// `--objects` takes 0-based paint-order indices, the numbering
    /// `object-list` prints. `--preview` plans and reports WITHOUT writing
    /// anything, which is the same body the real verb runs.
    ObjectTransform {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object indices, comma-separated (`3,4,7`).
        #[arg(long, value_name = "N,N,...")]
        objects: String,
        /// Treat `--objects` as form-leaf indices (the `leaf index=` rows of
        /// `object-list`) and transform those objects inside their form
        /// XObject. Every place the form is drawn changes; the output line
        /// reports `invocations=` and `pages=`. All leaves must be in one form.
        #[arg(long)]
        leaf: bool,
        /// Uniform or `SX,SY` scale factor. A NEGATIVE factor is a mirror and
        /// is perfectly legal; exactly zero is refused (see `--on-singular`).
        #[arg(long, value_name = "S|SX,SY", allow_hyphen_values = true)]
        scale: Option<String>,
        /// Rotation in DEGREES, counter-clockwise.
        #[arg(long, value_name = "DEG", allow_hyphen_values = true)]
        rotate: Option<f64>,
        /// Page-space translation `DX,DY` in points, applied last.
        #[arg(long, value_name = "DX,DY", allow_hyphen_values = true)]
        translate: Option<String>,
        /// Pivot `X,Y` in page points for the scale/rotation. Defaults to the
        /// selection's bounding-box centre.
        #[arg(long, value_name = "X,Y", allow_hyphen_values = true)]
        pivot: Option<String>,
        /// What to do when the selection holds more than one object kind:
        /// `whole` (default) or `refuse`.
        #[arg(long, value_name = "whole|refuse", default_value = "whole")]
        on_mixed: String,
        /// What to do when the transform is singular (maps area to zero):
        /// `refuse` (default) or `clamp:MIN`.
        #[arg(long, value_name = "refuse|clamp:MIN", default_value = "refuse")]
        on_singular: String,
        /// Keep each stroked path's drawn line weight and dash lengths instead
        /// of scaling them with the geometry. Objects that cannot keep it (a
        /// form XObject, or a path mixed with other operators) scale anyway and
        /// are listed on stderr as `line weight not kept for objects N,N`.
        #[arg(long)]
        keep_line_weight: bool,
        /// Plan and report WITHOUT writing anything (Pass 113.1). `--output`
        /// is then optional and ignored.
        #[arg(long)]
        preview: bool,
        /// Output path. Required unless `--preview`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Copy** a selection of page objects to a clipboard file.
    ///
    /// Writes a self-contained `.pdfceclip` payload carrying the copied bytes
    /// AND every resource they reference — the font, the image, the graphics
    /// state — so `object-paste` needs neither the source file nor this
    /// process. That is what makes cross-document paste work.
    ///
    /// Reads only; the input PDF is not modified and no output PDF is written.
    ///
    /// `--objects` takes 0-based paint-order indices, the numbering
    /// `object-list` prints. Add `--cut OUTPUT.pdf` to also remove them from a
    /// copy of the input, which is cut in the one-shot shape a CLI can offer.
    ///
    /// `--clipboard` puts the selection on the OS clipboard as vectors
    /// (SVG, a Windows metafile and a one-page PDF, plus PNG and a bitmap
    /// for applications that read only pixels), the same forms `copy-page`
    /// places. With `--cut` that is cut-as-vector. `paste-clipboard` and
    /// other applications paste it. Give `--clip`, `--clipboard`, or both.
    ObjectCopy {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object indices, comma-separated (`3,4,7`).
        ///
        /// May be empty when `--annotations` is given: content objects and
        /// annotations are two different address spaces, and a selection may
        /// be entirely one or the other.
        #[arg(long, value_name = "N,N,...", default_value = "")]
        objects: String,
        /// Treat `--objects` as form-leaf indices (the `leaf index=` rows of
        /// `object-list`) and copy those objects from inside their form
        /// XObject. The form's placement is baked in, so `object-paste`
        /// places them as page content where and as large as they were
        /// drawn. All leaves must be in one form; not with `--annotations`
        /// or `--cut`.
        #[arg(long)]
        leaf: bool,
        /// 0-based ANNOTATION indices, comma-separated (Pass 120.4) — markup
        /// and ce dimensions, in the page's /Annots order.
        ///
        /// A different numbering from `--objects`: an annotation is not page
        /// content, so it has no paint-order index. A widget is carried but
        /// NOT pasted — see the paste refusal.
        #[arg(long, value_name = "N,N,...", default_value = "")]
        annotations: String,
        /// Where to write the clipboard payload.
        #[arg(long, value_name = "FILE", required_unless_present = "clipboard")]
        clip: Option<PathBuf>,
        /// Put the selection on the OS clipboard as vectors (Windows).
        /// Annotations are drawn as they appear; they are not annotations
        /// in what another application pastes.
        #[arg(long)]
        clipboard: bool,
        /// Resolution of the pixel forms `--clipboard` places.
        #[arg(long, default_value_t = 150.0, requires = "clipboard")]
        clipboard_dpi: f32,
        /// Also write the selection as a standalone one-page PDF here
        /// (Pass 120.2) — the interchange format, for applications that are
        /// not pdfcer.
        ///
        /// The page IS the selection: its MediaBox is the selection's own
        /// bounding box, so a consumer placing the file gets the objects and
        /// no surrounding whitespace. Deliberately NOT the same thing as
        /// `--clip`: a PDF cannot carry which byte range was which object,
        /// each item's CTM, or which resource names its operators consumed, so
        /// a pdfcer-to-pdfce paste through it would be worse than the private
        /// format. Write both; use each with its own consumer.
        #[arg(long, value_name = "FILE.pdf")]
        pdf: Option<PathBuf>,
        /// Also remove what was copied, writing the result here — CUT.
        ///
        /// Removes the annotations too, not only the objects — a cut that
        /// took the content objects and left every `--annotations` entry on
        /// the page would still report `cut=1`, which is the shape of a
        /// silent partial deletion.
        ///
        /// ONE undo entry, however many things were removed — so undoing a
        /// cut in a shell puts back exactly what one cut took.
        ///
        /// REFUSED when the selection holds an annotation the clipboard
        /// cannot carry back (a `/Link`, a `/Popup`, a sticky note). Copy
        /// leaves such a thing in place and says so; a cut would delete it
        /// with nothing to paste, which is a deletion wearing a clipboard's
        /// clothes.
        #[arg(long, value_name = "OUTPUT.pdf")]
        cut: Option<PathBuf>,
        /// Save mode for `--cut`.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
    },

    /// **Paste** a clipboard file onto a page (Pass 120.0/120.1).
    ///
    /// The payload's resources are imported at fresh object numbers and bound
    /// to fresh names, and the copied content is rewritten to use them — so a
    /// text run copied from a Helvetica document stays Helvetica even when the
    /// destination's own `/F1` is Courier. Pasting the bytes verbatim would
    /// bind to the destination's font and silently render the wrong typeface.
    ///
    /// Placement is a page-space transform built from `--translate`,
    /// `--scale` and `--rotate`, the same flags `object-transform` takes. With
    /// none of them the paste lands exactly where it was copied from.
    ///
    /// `--preview` reports what would happen and writes nothing.
    ObjectPaste {
        /// Input PDF — the destination.
        input: PathBuf,
        /// Place what is added on this layer, named exactly as
        /// `list-layers` prints it. Refused (exit 9) when no layer has the
        /// name, or several do; pick one of those with `--layer-id`.
        #[arg(long, conflicts_with = "layer_id")]
        layer: Option<String>,
        /// Place what is added on the layer with this object number, the
        /// `id=` `list-layers` prints.
        #[arg(long)]
        layer_id: Option<u32>,
        /// 1-based page number to paste onto.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// The clipboard payload written by `object-copy`.
        #[arg(long, value_name = "FILE")]
        clip: PathBuf,
        /// Page-space translation `DX,DY` in points.
        #[arg(long, value_name = "DX,DY", allow_hyphen_values = true)]
        translate: Option<String>,
        /// Uniform or `SX,SY` scale, about the clip's own centre.
        #[arg(long, value_name = "S|SX,SY", allow_hyphen_values = true)]
        scale: Option<String>,
        /// Rotation in DEGREES counter-clockwise, about the clip's own centre.
        #[arg(long, value_name = "DEG", allow_hyphen_values = true)]
        rotate: Option<f64>,
        /// Plan and report WITHOUT writing anything.
        #[arg(long)]
        preview: bool,
        /// Output path. Required unless `--preview`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Give one page its own private copy of a shared form XObject**
    /// (`unshare_form`), so a later edit to it changes that page and no other.
    ///
    /// # Why you would want this
    ///
    /// A form XObject may legally be invoked from more than one page and more
    /// than once from one page — ISO 32000-1 §8.10.1 names CAD output as its
    /// own illustration, and a shared title block is the everyday case. So
    /// editing content inside one **necessarily changes every sheet that
    /// invokes it**: there is exactly one stream object to write, and pdfcer
    /// cannot prevent that structurally.
    ///
    /// That is the documented default (edit-in-place, disclosed). This is the
    /// explicit, separate act of **breaking the sharing first**, so that the
    /// edit which follows lands on one page only.
    ///
    /// # What changes in the file
    ///
    /// The form is cloned to a new object and this page's reference(s) are
    /// re-pointed at the copy. Every other invocation site keeps naming the
    /// original and is left byte-identical. If the page's `/Resources` or its
    /// `/XObject` subdictionary was inherited or shared, it is privatised in
    /// the same write — otherwise the re-point would leak onto every page that
    /// shares the dictionary, producing a "private" copy that is still shared.
    ///
    /// # Refused for a form invoked from INSIDE another form
    ///
    /// Re-binding a nested invocation means editing the parent form, which may
    /// itself be shared, so the blast radius would depend on the document's
    /// nesting structure. Unshare the outer form instead, or edit in place and
    /// accept that every invocation changes.
    ///
    /// # Finding the object number
    ///
    /// `object-list --page N` prints `kind=form` rows. The form's object number
    /// is what `--form` takes.
    UnshareForm {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number to give the private copy to.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// The form XObject stream's **object number**.
        #[arg(long)]
        form: u32,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Delete** page objects: remove their construction and painting
    /// operators from the content stream. Works on any object kind (path,
    /// text, image).
    ///
    /// Give one object by `--object`, or a region by `--rect`. A region
    /// deletes every object its `--select` rule picks, as one edit, and
    /// prints how many crossing objects it kept. Objects are removed whole;
    /// nothing is cut at the region's edge (that is `redact-mark`).
    /// Annotations are not touched.
    ///
    /// NOT redaction: removing an object leaves nothing hidden behind, but
    /// it is a drawing edit, not a security operation.
    ObjectDelete {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page.
        #[arg(long, required_unless_present = "rect", conflicts_with = "rect")]
        object: Option<usize>,
        /// Delete the objects in this region, in page space (points, y up).
        #[arg(long, value_name = "X0,Y0,X1,Y1", allow_hyphen_values = true)]
        rect: Option<String>,
        /// With `--rect`: `enclosed` deletes objects wholly inside the
        /// region; `touched` also deletes objects that cross its edge.
        #[arg(long, value_enum, default_value_t = RegionSelect::Enclosed, requires = "rect")]
        select: RegionSelect,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Move one subpath** of a path object (Pass 28.0): translate a single
    /// subpath's construction operands, leaving the object's other subpaths
    /// byte-verbatim.
    ///
    /// The companion to `subpath-delete`, for the same CAD-export case: when
    /// one path object holds a whole drawing view, moving "this line" means
    /// moving one of its subpaths.
    ///
    /// Refused for a subpath that starts implicitly (a segment after `h`,
    /// whose start point is inherited rather than written) — translating the
    /// operands that exist would tear it away from a start that stayed put.
    SubpathMove {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index, as `object-list` prints it on an
        /// `object index=` row.
        ///
        /// Mutually exclusive with `--leaf`; pass exactly one.
        #[arg(long)]
        object: Option<usize>,
        /// 0-based FORM LEAF index -- an object drawn INSIDE a form XObject,
        /// as `object-list` prints it on a `leaf index=` row.
        ///
        /// A form has one set of bytes and may be drawn many times, so this
        /// edit changes every place that form appears. How many is printed on
        /// stderr; `unshare-form` gives one page its own copy first.
        #[arg(long)]
        leaf: Option<usize>,
        /// 0-based subpath index within that object.
        #[arg(long)]
        subpath: usize,
        /// Page-space x displacement, in points.
        #[arg(long, allow_hyphen_values = true)]
        dx: f64,
        /// Page-space y displacement, in points.
        #[arg(long, allow_hyphen_values = true)]
        dy: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Export a page's vector geometry as DXF** — the format SOLIDWORKS,
    /// AutoCAD and plasma-table controllers import natively.
    ///
    /// WHY THIS EXISTS. SOLIDWORKS gates its own PDF import on Adobe Acrobat
    /// or Illustrator being installed and licensed. It imports DXF with no
    /// Adobe dependency at all — so this does not work around that gate, it
    /// makes it irrelevant.
    ///
    /// SCALE IS THE THING TO GET RIGHT. A PDF drawing is at PAPER scale, so a
    /// 1:2 detail view exports at half size and looks entirely plausible.
    /// Pass `--scale 2` for a 1:2 view. Every generic PDF-to-DXF converter
    /// skips this and says nothing.
    ///
    /// Circles and arcs are RECOGNISED, not flattened: PDF has no arc
    /// primitive, so a hole arrives as four Bezier curves, and emitting those
    /// as fine polylines is what turns forty washers into a 767 KB file.
    /// `--no-fit-arcs` disables it if you want the curves verbatim.
    ///
    /// The output carries no `MATERIAL` object and no group code 94, so it
    /// loads in AutoCAD LT 2004 and older CAM controllers that reject both.
    ///
    /// NOT A ROUND TRIP TO A MODEL. A PDF of a CAD drawing is printed output
    /// — derived geometry. You get sketch entities, never features and never
    /// dimensions as constraints.
    ExportDxf {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number. One page, one `--output` file.
        #[arg(long, default_value_t = 1, conflicts_with = "pages")]
        page: u32,
        /// 1-based pages to export, one DXF each into `--output-dir`:
        /// `all`, `3`, `1-4`, `5,1-2`.
        ///
        /// Files are named `<stem>_p<n>.dxf`, zero-padded to the widest
        /// page number in the run so they sort in page order — the same
        /// naming the GUI's multi-page export uses, deliberately, so a
        /// batch script and an operator produce interchangeable output.
        ///
        /// The drawing scale is derived from the ce dimensions on **all**
        /// the selected pages together, because one `--scale` serves the
        /// whole run. Pages at different scales are therefore a REFUSAL,
        /// exactly as two disagreeing groups on one page are: export them
        /// in separate runs, or pass `--scale`.
        #[arg(long, conflicts_with = "page")]
        pages: Option<String>,
        /// Output `.dxf` path (single-page mode).
        #[arg(short, long, conflicts_with = "output_dir")]
        output: Option<PathBuf>,
        /// Existing directory to write one DXF per page into
        /// (multi-page mode; requires `--pages`).
        #[arg(long, conflicts_with = "output", requires = "pages")]
        output_dir: Option<PathBuf>,
        /// Output units.
        #[arg(long, value_enum, default_value_t = DxfUnitArg::In)]
        units: DxfUnitArg,
        /// Drawing scale — real-world units per paper unit. `2` for a 1:2
        /// view, `0.5` for a 2:1 view.
        ///
        /// OMIT IT and pdfcer derives the scale from the ce dimensions
        /// already on the page: if the drawing has been calibrated with the
        /// measure tool's "scale by known dimension", that answer is exactly
        /// what this needs, and the derived figure is printed before the
        /// file is written. With nothing calibrated, the export falls back
        /// to paper scale and says so loudly. If two dimension groups
        /// disagree — a 1:1 plan and a 1:5 detail on one sheet — the export
        /// is REFUSED and both are listed, because DXF carries one scale and
        /// picking either silently exports half the sheet wrong.
        #[arg(long)]
        scale: Option<f64>,
        /// Emit Bezier curves verbatim as SPLINEs instead of recognising
        /// circles and arcs.
        #[arg(long)]
        no_fit_arcs: bool,
        /// Leave the page's text out of the DXF entirely.
        ///
        /// By default each text run becomes a TEXT entity on its own layer
        /// (`PDFCER_TEXT`), so the drawing's dimensions and notes are
        /// readable and can be switched off in one click without touching
        /// the geometry. Pass this when the destination is a cutting table
        /// and any stray entity is a hazard.
        #[arg(long)]
        no_text: bool,
        /// DXF version to write: r2000 (default, read by everything
        /// current), r2004, or r12 for old CAM and cutting software.
        ///
        /// R12 has no SPLINE entity and no units field, so curves become
        /// polylines and the report says how many; declare the units in the
        /// receiving program yourself.
        #[arg(long = "dxf-version", value_enum, default_value_t = DxfVersionArg::R2000)]
        dxf_version: DxfVersionArg,
    },
    /// **Find which editable text runs draw some text** — the bridge from
    /// "the word I can see" to the `--object`/`--leaf` and `--run` operands
    /// the `text-run-*` commands take.
    ///
    /// Prints one `match ordinal=K start=S len=L targets=T unresolved=U`
    /// line per occurrence of `--find` on the page, then a
    /// `text-locate … matches=N` totals line. `targets=` lists
    /// `object=I/run=J` (page content) or `leaf=I/run=J` (inside a form
    /// XObject — an edit there reaches every page the form is drawn on), or
    /// `none`. `unresolved=` counts glyphs that map to no editable run (a
    /// Type 3 glyph, replacement `/ActualText`, a repeated form drawn at
    /// placements that cannot be told apart).
    ///
    /// After each match, one `target match=K ref=R font=F render_mode=M
    /// line_width=W synthetic=S` line per run: `F` the `/BaseFont` it is
    /// shown in (or `?`), `M` the text render mode 0-7, `W` the line width,
    /// and `S` whether its bold or italic is FAKED by a stroke or a slant
    /// rather than drawn by the font — `none`, `bold`, `italic`,
    /// `bold-italic`, or `unknown` when the font has no readable name.
    ///
    /// Matching is exact and case-sensitive against the page's text as
    /// `extract-text --include-artifacts` prints it (`start=` is a byte
    /// offset into that), so a word drawn in several pieces is found and
    /// every piece is listed. No match prints `matches=0` and exits 0.
    ///
    /// Example — find a word:
    ///
    ///     pdfcer text-locate notes.pdf --page 1 --find "DRAFT"
    ///
    /// Example — then delete the run it reported as `object=4/run=0`:
    ///
    ///     pdfcer text-run-delete notes.pdf --page 1 --object 4 --run 0 -o out.pdf
    TextLocate {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// The text to find (exact, case-sensitive).
        #[arg(long, allow_hyphen_values = true)]
        find: String,
    },
    /// **Delete ONE text run** — one show operator — out of a text object
    /// (`Pass 32.0`, ISO 32000-1 §9.4).
    ///
    /// The text-side twin of `subpath-delete`. Deletion is otherwise
    /// object-granular, and a CAD exporter puts every label on a sheet inside
    /// ONE `BT`...`ET` — measured on a real drawing, one text object holding
    /// all 237 dimension labels — so deleting "a label" deleted all of them.
    ///
    /// `--run` is 0-based in content order, the same numbering `object-list`
    /// reports as `runs=`.
    ///
    /// REFUSED when the FOLLOWING run has no position of its own. §9.4.2
    /// leaves the pen advanced past the string just drawn, so such a run
    /// starts wherever this one ends; removing this one would slide it, in an
    /// edit that round-trips and passes `--verify-undo` and is still wrong.
    /// The remedy is in the message and always works: delete the later run
    /// first.
    ///
    /// Deleting the only run deletes the text object.
    TextRunDelete {
        /// Input PDF.
        input: PathBuf,
        /// 0-based paint-order object index on the page.
        ///
        /// Pass exactly one of this and `--leaf`.
        #[arg(long)]
        object: Option<usize>,
        /// 0-based index into this page's form leaves, to delete a run inside
        /// a form XObject.
        ///
        /// On a SolidWorks set the title block IS a form, drawn on every
        /// sheet — so this is where most of a drawing's text actually lives,
        /// and until now nothing inside one could be deleted at all. The
        /// form's stream is SHARED: one delete removes the run from every
        /// page the form is drawn on, and the reach is printed.
        #[arg(long)]
        leaf: Option<usize>,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based show-operator index within that text object, content order.
        #[arg(long)]
        run: usize,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Move a text run** — one show operator, or several as one edit —
    /// inside a text object (ISO 32000-1 §9.4).
    ///
    /// The twin `text-run-delete` has long implied this verb, and a text run
    /// was the last part kind in pdfcer to be missing one: a subpath and an
    /// anchor could each already be moved and deleted.
    ///
    /// The operator's case: one `BT`...`ET` on a SolidWorks title block holds
    /// every string in it — the sibling case measures at 237 dimension labels
    /// in one text object — so nudging one line of a title block meant moving
    /// the whole block or nothing.
    ///
    /// `--dx`/`--dy` are a PAGE-space displacement in points, exactly as for
    /// `subpath-move`. `--run` is 0-based in content order, the same numbering
    /// `object-list` reports as `runs=`.
    ///
    /// REFUSED, before any mutation, in two cases, both §9.4.2: when the run
    /// itself has no position of its own (it starts where the previous string
    /// left the pen, and that position is written nowhere in the file), and
    /// when the run AFTER it does not (moving this one would drag that one
    /// along). Both name the same remedies: list the neighbouring run too, or
    /// move the whole text object. With several runs listed, only a run
    /// whose neighbour is NOT listed is refused — so a whole line moves.
    ///
    /// Where the producer wrote no operand that could be adjusted — a `TD`,
    /// whose second operand IS the leading, or a bare `T*` — a positioning
    /// operator is ADDED and the addition is disclosed on stderr. The text
    /// goes exactly where asked either way; what differs is that the file now
    /// records the position differently from the way its producer did.
    TextRunMove {
        /// Input PDF.
        input: PathBuf,
        /// 0-based paint-order object index on the page.
        ///
        /// Pass exactly one of this and `--leaf`.
        #[arg(long)]
        object: Option<usize>,
        /// 0-based index into this page's form leaves, to move a run inside a
        /// form XObject. The form's stream is SHARED — the run moves on every
        /// page the form is drawn on, and the reach is printed.
        #[arg(long)]
        leaf: Option<usize>,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based show-operator index within that text object, content order.
        ///
        /// Repeat it, or separate indices with commas and no spaces, to move
        /// several runs together as one edit — the way to move a whole line.
        /// A run that inherits its position is then accepted when the run
        /// before it is listed too.
        #[arg(long, required = true, num_args = 1.., value_delimiter = ',')]
        run: Vec<usize>,
        /// Page-space horizontal displacement, in points.
        #[arg(long, allow_negative_numbers = true)]
        dx: f64,
        /// Page-space vertical displacement, in points.
        #[arg(long, allow_negative_numbers = true)]
        dy: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Set a text run's width** — stretch or squeeze one show operator to
    /// an exact width on the page by setting its horizontal scaling
    /// (ISO 32000-1 §9.3.4, `Tz`).
    ///
    /// The case this is for: an OCR word whose recognised box is wider or
    /// narrower than the glyphs laid into it, so a selection highlight or a
    /// search hit does not line up with the scanned word underneath.
    ///
    /// `--width` is in PAGE points, measured along the run's own baseline, so
    /// a rotated or scaled run gets the width asked for on the page. The
    /// scale is absolute: a run that already has a horizontal scaling gets
    /// the same result as one that has none, and running this twice with the
    /// same width changes nothing the second time.
    ///
    /// The run keeps its origin, its font, its size and its render mode (an
    /// invisible OCR word stays invisible). Nothing after it moves: a run that
    /// starts where this one ends is held in place.
    ///
    /// REFUSED, before any mutation: a width that is zero, negative or not a
    /// number; a run whose `TJ` carries kerning; a run whose font has no
    /// advance widths to measure; and a run whose text or page transform is
    /// singular, so it has no baseline to measure along.
    TextRunWidth {
        /// Input PDF.
        input: PathBuf,
        /// 0-based paint-order object index on the page.
        ///
        /// Pass exactly one of this and `--leaf`.
        #[arg(long)]
        object: Option<usize>,
        /// 0-based index into this page's form leaves, to address a text
        /// object inside a form XObject.
        ///
        /// The form's stream is SHARED: the edit shows on every page the form
        /// is drawn on, and the reach is printed.
        #[arg(long)]
        leaf: Option<usize>,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based show-operator index within that text object, content order,
        /// the same numbering `object-list` reports as `runs=`.
        #[arg(long)]
        run: usize,
        /// The width to fit the run to, in page points.
        #[arg(long, allow_negative_numbers = true)]
        width: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Merge consecutive text runs into one** — join the show operators an
    /// OCR engine or a producer split a word or line into, so it selects,
    /// searches and edits as one run (ISO 32000-1 §9.4.3).
    ///
    /// The first run keeps its origin, font, size and render mode (an
    /// invisible OCR word stays invisible). The text of every listed run is
    /// joined, with `--separator` between each pair, and the merged run is
    /// scaled with `Tz` so it spans from the first run's start to the last
    /// run's end (`--fit span`, the default). `--fit natural` keeps the first
    /// run's own scaling instead, so the merged run may be shorter or longer
    /// than the runs it replaces.
    ///
    /// Runs after the merge renumber down by one less than the number merged.
    ///
    /// REFUSED, before any mutation: fewer than two runs; runs that are not
    /// consecutive and ascending; a run after the merge that inherits its
    /// position (it would move); runs that differ in font, size, spacing,
    /// rise, render mode or colour; a marked-content boundary between them; a
    /// `'` or `"` show; and a composite (Type0) font.
    TextRunMerge {
        /// Input PDF.
        input: PathBuf,
        /// 0-based paint-order object index on the page.
        ///
        /// Pass exactly one of this and `--leaf`.
        #[arg(long)]
        object: Option<usize>,
        /// 0-based index into this page's form leaves, to address a text
        /// object inside a form XObject.
        ///
        /// The form's stream is SHARED: the edit shows on every page the form
        /// is drawn on, and the reach is printed.
        #[arg(long)]
        leaf: Option<usize>,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based show-operator indices to merge, consecutive and ascending,
        /// comma-separated or repeated — the numbering `object-list` reports
        /// as `runs=`.
        #[arg(long, required = true, num_args = 1.., value_delimiter = ',')]
        run: Vec<usize>,
        /// Text written between each pair of runs: `none` (the default),
        /// `space`, or any other literal text.
        #[arg(long, default_value = "none")]
        separator: String,
        /// How wide the merged run is.
        #[arg(long, value_enum, default_value_t = MergeFitArg::Span)]
        fit: MergeFitArg,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Cut one text object into several** so each line can be moved and
    /// styled on its own (`Pass 306.0`, ISO 32000-1 §9.4).
    ///
    /// A CAD exporter may put every string on a sheet inside ONE `BT`...`ET`,
    /// and SolidWorks does — a measured drawing has one absolute `Tm` followed
    /// by a chain of relative `Td` steps covering the whole page. Two things
    /// follow. A *line* is not addressable at all: the object is the whole
    /// sheet and a run is one show operator, with no handle between them. And
    /// neighbours are coupled, because `Td` is relative — which is why
    /// `text-run-move` has to compensate the run after the one it moves, and
    /// refuses outright when that one has no position of its own.
    ///
    /// This removes the coupling instead of compensating for it. After a split
    /// each piece is an ordinary text object: move it with `object-move`,
    /// recolour it, delete it, or reflow it.
    ///
    /// Choose the cuts one of two ways:
    ///
    /// - `--granularity run` — one new text object per show operator.
    /// - `--granularity line` — a new object wherever the baseline changes
    ///   between consecutive show operators, or clear space (or a jump
    ///   backwards) separates them, so a table row splits into its cells.
    ///   This is an INFERENCE (the file
    ///   does not record where its lines are, §14.8) and is disclosed on
    ///   stderr with the count.
    /// - `--before N` (repeatable) — cut before exactly these runs, 0-based in
    ///   content order, the same numbering `object-list` reports as `runs=`.
    ///   Overrides `--granularity`.
    ///
    /// The mechanism inserts `ET BT <the run's own Tm>` before each named run
    /// and changes nothing else — every original operator keeps its bytes, its
    /// order and its paint position, so the page renders identically.
    ///
    /// REFUSED, before any mutation: a cut before run 0 (it divides nothing);
    /// a cut before a run with no position of its own (§9.4.2 — it starts
    /// where the previous string left the pen, so there is no origin to
    /// re-state); a cut before a run shown by `'` or `"` (those move the line
    /// and then show, and the injected `Tm` would apply that move twice); and
    /// a cut inside a marked-content sequence opened within the same text
    /// object (§14.6 requires the two nest). The whole split is refused rather
    /// than part of it.
    ///
    /// Object indices after the split target SHIFT by the number of cuts.
    TextObjectSplit {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page.
        ///
        /// Pass exactly one of this and `--leaf`.
        #[arg(long)]
        object: Option<usize>,
        /// 0-based index into this page's form leaves, to address a text
        /// object inside a form XObject.
        ///
        /// The form's stream is SHARED: the edit shows on every page the form
        /// is drawn on, and the reach is printed. Needs `--before`; takes no
        /// `--dry-run`.
        #[arg(long)]
        leaf: Option<usize>,
        /// Where to cut, when `--before` is not given.
        #[arg(long, value_enum, default_value_t = SplitGranularityArg::Line)]
        granularity: SplitGranularityArg,
        /// Cut before this 0-based run; repeatable. Overrides `--granularity`.
        #[arg(long)]
        before: Vec<usize>,
        /// Print the cut points and the disclosure, and write nothing. Exits
        /// with the real run's refusal when the split would be refused.
        #[arg(long)]
        dry_run: bool,
        /// Output path. Required unless `--dry-run`.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Delete one subpath** of a path object (Pass 25.2): remove a single
    /// subpath's construction operators via surgery, leaving the
    /// object's other subpaths byte-verbatim.
    ///
    /// This is the operation for CAD output. A producer routinely emits a whole
    /// drawing view as ONE path object — a measured SolidWorks export has a
    /// single stroked path holding 1194 subpaths for one isometric view — so
    /// `object-delete` there removes the entire view. This removes one line of
    /// it. Find the index with
    /// `object-list --hit X,Y --enter OBJECT`, which prints `subpath-hit` lines
    /// nearest-first.
    ///
    /// NOT redaction: it removes a drawing element from a page, not covered
    /// content for security.
    ///
    /// Refused, by name and before any mutation, when the path defines a
    /// clipping region (deleting part of it would change what OTHER content is
    /// visible), and when the subpaths found in the operators disagree in count
    /// with the geometry (the index could then name a different line from the
    /// one intended). Deleting the only subpath deletes the object.
    SubpathDelete {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page.
        #[arg(long)]
        object: usize,
        /// 0-based subpath index within that object, in decomposition order —
        /// the same order `object-list --enter` reports.
        #[arg(long)]
        subpath: usize,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Delete a node** of a path object (Pass 36.1): remove ONE anchor via
    /// surgery, joining its neighbours directly. `--node` is the
    /// anchor's 0-based index in decomposition order — the same numbering
    /// `node-move` takes.
    ///
    /// The segment operator that produced the anchor is excised. When the
    /// anchor is its subpath's FIRST, the following operator is rewritten into
    /// the new `m` instead; if that follower was a curve, its control points
    /// go with it and the loss is disclosed on stderr.
    ///
    /// Refused, by name and before any mutation, when the removal would leave
    /// a part with fewer than two points (delete the part instead), when the
    /// anchor is a corner of an `re` rectangle (no operand names it, and the
    /// result would be a triangle), when it is the inherited start of an
    /// `h`-reopened subpath (its coordinates belong to the part before it),
    /// and when the path defines a clipping region.
    NodeDelete {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page.
        #[arg(long)]
        object: usize,
        /// 0-based anchor node index (decomposition order).
        #[arg(long)]
        node: usize,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Add a point** to a path without changing its shape: split the
    /// segment leaving `--node` at `--at`, a position from 0 to 1 along it
    /// (for a curve, the curve parameter, not the length). The new point is
    /// `--node` + 1, and every later point in the object is renumbered up by
    /// one. A rectangle is first rewritten as lines, which is printed on
    /// stderr.
    ///
    /// Refused when `--at` is not strictly between 0 and 1, and when no
    /// segment leaves the point (the last point of an open path).
    NodeInsert {
        #[command(flatten)]
        target: NodeTargetArgs,
        /// Where along the segment, strictly between 0 and 1.
        #[arg(long)]
        at: f64,
    },
    /// **Make a point a corner, smooth or symmetric point**. The point
    /// stays where it is; only the handles either side of it change.
    ///
    /// `smooth` lines the handles up, each keeping its length; beside a
    /// straight side, the curve's handle lines up with the line. `symmetric`
    /// also gives both handles the same length. A straight side that has to
    /// become a curve to do this is reported on stderr. Refused for `smooth`
    /// and `symmetric` at the end of an open path, which has only one side.
    NodeConvert {
        #[command(flatten)]
        target: NodeTargetArgs,
        /// What the point becomes.
        #[arg(long, value_enum)]
        kind: NodeKindArg,
    },
    /// **Make a segment a line or a curve**: the segment leaving
    /// `--node`. A line becomes a curve that still looks straight, ready to
    /// bend with `handle-move`; a curve becomes a straight line.
    ///
    /// Turning the closing edge of a closed shape into a curve adds a point at
    /// the end of that shape. Refused when no segment leaves the point.
    SegmentConvert {
        #[command(flatten)]
        target: NodeTargetArgs,
        /// What the segment becomes.
        #[arg(long, value_enum)]
        to: SegmentKindArg,
    },
    /// **Continue an open path** from one of its ends: draw each `--to`, in
    /// the order given, onward from `--node`, which must be the first or the
    /// last point of an open path.
    ///
    /// From the last point the new points follow it. From the first point the
    /// last `--to` becomes the path's new first point, so every point of the
    /// path is renumbered up by the number of `--to` given. Coordinates are
    /// page space, in points, including for a path inside a form.
    ///
    /// Refused on a closed path (open it with `path-open` first) and at a
    /// point that is not an end.
    PathExtend {
        #[command(flatten)]
        target: NodeTargetArgs,
        /// A segment to add: X,Y for a straight line to that point, or
        /// X1,Y1,X2,Y2,X,Y for a curve to X,Y whose handles are X1,Y1 (at the
        /// end being continued) and X2,Y2 (at X,Y). Repeat to add several.
        #[arg(long, required = true, value_parser = parse_segment_arg, allow_hyphen_values = true)]
        to: Vec<SegmentArg>,
    },
    /// **Open a closed path** at `--node`, without changing what is drawn:
    /// the point becomes both the first and the last point of its path, so
    /// the path gains a point and can be continued with `path-extend`.
    ///
    /// The edges all stay, so a filled shape fills as before. A rectangle is
    /// rewritten as lines, and a painting operator that would close the path
    /// again is replaced by the one that does not; both are printed on
    /// stderr where they change the file's form. Refused on a path that is
    /// already open.
    PathOpen {
        #[command(flatten)]
        target: NodeTargetArgs,
    },
    /// **Drag a node** of a path object:
    /// move ONE anchor to a page-space point via surgery.
    /// `--node` is the anchor's 0-based index in decomposition order (start,
    /// then each segment endpoint, across subpaths). Every anchor is
    /// draggable, including an `re` rectangle corner and the inherited start
    /// of a subpath reopened after `h` — each of which has no operand of its
    /// own, so one is materialized and the change of form is disclosed on
    /// stderr (Pass 30.0).
    NodeMove {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page, as `object-list`
        /// prints it on an `object index=` row.
        ///
        /// Mutually exclusive with `--leaf`; pass exactly one.
        #[arg(long)]
        object: Option<usize>,
        /// 0-based FORM LEAF index -- an anchor of a path drawn INSIDE a form
        /// XObject, as `object-list` prints it on a `leaf index=` row.
        ///
        /// `--x`/`--y` stay in PAGE space; the conversion into the form's own
        /// coordinates uses the placement matrix `object-list` prints beside
        /// the leaf. A form drawn many times is edited in every one of them,
        /// and the count is printed on stderr.
        #[arg(long)]
        leaf: Option<usize>,
        /// 0-based anchor node index (decomposition order).
        #[arg(long)]
        node: usize,
        /// New anchor x, page space (points).
        #[arg(long, allow_hyphen_values = true)]
        x: f64,
        /// New anchor y, page space (points).
        #[arg(long, allow_hyphen_values = true)]
        y: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Move SEVERAL anchors of one path object at once**, as a single
    /// undoable surgery (`Pass 23.3`).
    ///
    /// The batch form of `node-move`. Repeat `--move NODE,X,Y` once per
    /// anchor; every anchor named goes to its own absolute page-space point,
    /// so this expresses a rigid translation and an arbitrary re-shaping
    /// equally well — nothing here requires the targets be a uniform offset.
    ///
    /// WHY THIS IS NOT JUST A LOOP OVER `node-move`. Two reasons, and only
    /// the first is about convenience:
    ///
    /// - One command, so ONE undo entry. A loop leaves N of them, and undoing
    ///   a batch then means pressing undo N times and knowing what N was.
    /// - Anchors that share an OPERATOR are rewritten together. All four
    ///   corners of a rectangle are the same four operands of one `re`, and an
    ///   `h`-reopened subpath's implicit start shares its byte range with the
    ///   segment that inherits it — cases where two independent edits would
    ///   overlap, and an overlapping edit is silently dropped rather than
    ///   applied.
    ///
    /// REFUSED, all before any byte changes: naming no anchors at all; naming
    /// the same anchor twice (last-wins and first-wins are equally defensible
    /// and give different geometry, so pdfcer will not pick one for you); and
    /// any index the object does not have — which refuses the WHOLE batch,
    /// never a partial application.
    ///
    /// Disclosures go to stderr, as `node-move`'s do, so the stdout record
    /// stays machine-parseable. They are DE-DUPLICATED: rewriting three
    /// rectangles says so once, not three times.
    NodesMove {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page.
        #[arg(long)]
        object: usize,
        /// One anchor's destination, as `NODE,X,Y` — a 0-based anchor index
        /// (decomposition order, as `object-list` counts them) and an
        /// absolute page-space point. Repeat once per anchor.
        // NOT `num_args = 1..`: that makes the flag GREEDY, so
        // `--move 0,1,2 -o out.pdf` swallows `-o` and `out.pdf` as further
        // move tokens and the command dies reporting `--output` missing.
        // A `Vec` field already appends on repeat, which is the behaviour
        // wanted — one value per occurrence, occur as often as you like.
        #[arg(
            long = "move",
            value_name = "NODE,X,Y",
            required = true,
            allow_hyphen_values = true
        )]
        moves: Vec<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },
    /// **Drag a curve handle** of a path object (Pass 30.1): move one Bézier
    /// control point, leaving the on-curve node itself where it is. This is
    /// the operation that changes a curve's SHAPE — `node-move` can only move
    /// the points a curve passes through.
    ///
    /// `--side incoming` is the control point governing the curve as it
    /// ARRIVES at the node, `--side outgoing` as it LEAVES. A straight
    /// segment has no handle and is refused rather than silently turned into
    /// a curve. `v` and `y` operators leave one control point implied by
    /// another point (§8.5.2.1 Table 59); dragging that one re-spells the
    /// segment as `c` and discloses it on stderr.
    HandleMove {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 0-based paint-order object index on the page.
        #[arg(long)]
        object: usize,
        /// 0-based anchor node index (decomposition order).
        #[arg(long)]
        node: usize,
        /// Which of the node's two handles to move.
        #[arg(long, value_enum)]
        side: HandleArg,
        /// New control-point x, page space (points).
        #[arg(long, allow_hyphen_values = true)]
        x: f64,
        /// New control-point y, page space (points).
        #[arg(long, allow_hyphen_values = true)]
        y: f64,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Save mode.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Reload and verify the edit undoes byte-identically.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Place a raster image on a page as an image XObject (ISO 32000-1 §8.9.5).
    ///
    /// PNG, JPEG, BMP, TIFF, GIF and JPEG XL are placed. A multi-page TIFF places its
    /// first page and an animated GIF its first frame; the count left behind
    /// is reported. Anything else is refused BY NAME, with a
    /// message saying which formats do work — never a silent failure and
    /// never a wrong-looking placement.
    ///
    /// NOTHING IS RE-ENCODED THAT DOES NOT HAVE TO BE. A JPEG's codestream is
    /// embedded byte for byte behind `/DCTDecode`, so placing a scan or a
    /// photograph costs no quality; a non-interlaced PNG's compressed image
    /// data is reused verbatim behind `/FlateDecode` with `/Predictor 15`.
    /// pdfcer decodes and re-compresses only where PDF cannot express the
    /// source's layout — a PNG with an interleaved alpha channel (which
    /// becomes a base image plus a separate `/SMask`), a BMP (which has no
    /// compressed form at all), a TIFF or a GIF (whose LZW is not PDF's).
    /// Every such case is reported.
    ///
    /// `--compression jpeg` is the one way to ask for a re-encode anyway. It
    /// is lossy by definition and is never chosen for you.
    AddImage {
        /// Input PDF.
        input: PathBuf,
        /// Place what is added on this layer, named exactly as
        /// `list-layers` prints it. Refused (exit 9) when no layer has the
        /// name, or several do; pick one of those with `--layer-id`.
        #[arg(long, conflicts_with = "layer_id")]
        layer: Option<String>,
        /// Place what is added on the layer with this object number, the
        /// `id=` `list-layers` prints.
        #[arg(long)]
        layer_id: Option<u32>,
        /// Mark what is added as the hand signature for this signature
        /// field (its fully qualified name). The mark is ordinary page
        /// content, findable again with `list-hand-signatures`; no signature
        /// field or certificate signature is touched.
        #[arg(long, value_name = "FIELD")]
        hand_signature: Option<String>,
        /// The image file to place: PNG, JPEG, BMP, TIFF, GIF or JPEG XL.
        #[arg(long, value_name = "FILE")]
        image: PathBuf,
        /// 1-based page number to place the image on.
        #[arg(long)]
        page: usize,
        /// The rectangle to place the image in, `llx,lly,urx,ury`, in PDF
        /// user space (points, origin at the page's lower-left).
        ///
        /// By default the image keeps its shape and is CENTRED inside this
        /// rectangle, so one axis may end up smaller than asked — PDF itself
        /// preserves no aspect ratio (§8.9.4), so pdfcer has to choose, and a
        /// distorted picture is a defect nobody asked for. Pass `--stretch`
        /// to fill the rectangle exactly instead.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// Fill `--rect` exactly, distorting the aspect ratio if it differs.
        ///
        /// The right answer when the rectangle came from a measurement —
        /// fitting a scan to a known paper size, replacing a stamp of fixed
        /// extent — rather than from a freehand drag.
        #[arg(long)]
        stretch: bool,
        /// Replace `--rect`'s SIZE with the image's natural size, keeping its
        /// lower-left corner.
        ///
        /// Natural size comes from the resolution the image file declares (a
        /// PNG `pHYs` chunk, a JFIF density, EXIF `XResolution`, a BMP's
        /// pixels-per-metre). When the file declares none, one pixel becomes
        /// one point (72 dpi) — and the reported `dpi_source=` says which of
        /// the two happened, so an assumed resolution is never mistaken for a
        /// declared one.
        ///
        /// Not the default: applying an embedded resolution silently would
        /// make the same picture land at wildly different sizes depending on
        /// metadata the operator never saw.
        #[arg(long, conflicts_with = "stretch")]
        natural: bool,
        /// How the image's pixels are stored in the PDF.
        ///
        /// `passthrough` (the DEFAULT) embeds the source's own compressed
        /// bytes unchanged — a JPEG's codestream verbatim, a PNG's compressed
        /// image data verbatim. Nothing is re-encoded, so nothing is
        /// degraded. Where a source has no compressed form to keep (a BMP) or
        /// its layout cannot be expressed in PDF (a PNG with an interleaved
        /// alpha channel), the result is lossless compression instead, and the
        /// reported `compression_applied=` says so.
        ///
        /// `lossless` stores the decoded samples with lossless compression.
        /// On a PNG or BMP this changes nothing. ON A JPEG IT RECOVERS
        /// NOTHING — it preserves exactly the pixels the JPEG decodes to,
        /// artefacts included, while typically multiplying the stored size
        /// several-fold. Useful before further editing; not a quality
        /// improvement.
        ///
        /// `jpeg` RE-ENCODES the image lossily at `--quality`. This is the
        /// only policy that degrades the picture, and it does so on purpose.
        /// ON A SOURCE THAT WAS ALREADY A JPEG IT IS A SECOND LOSSY PASS:
        /// the DCT runs again over the artefacts the first one left, which
        /// COMPOUNDS them rather than adding one predictable generation of
        /// loss, and no quality setting undoes that. The reported
        /// `jpeg_from_lossy=1` says when this happened; the honest fix is
        /// usually to place the original file instead. A transparent colour
        /// (a PNG `tRNS` on a truecolour image) is refused by name rather
        /// than re-encoded, because lossy encoding moves the exact sample
        /// values that transparency is matched against.
        ///
        /// This flag never resamples: the image keeps its pixel dimensions.
        #[arg(long, value_enum, default_value_t = CompressionArg::Passthrough)]
        compression: CompressionArg,
        /// Encoder quality for `--compression jpeg`, 1-100. Ignored by every
        /// other policy.
        ///
        /// Larger is better and bigger. 100 is NOT lossless — it is the
        /// finest quantisation the scale defines, and on synthetic content
        /// (a screenshot, a CAD export) it routinely produces a file LARGER
        /// than `--compression lossless` would, while still losing detail.
        /// Values outside 1-100 are rejected here at parse time and, for
        /// library callers, refused by name rather than clamped.
        #[arg(long, default_value_t = 85, value_parser = clap::value_parser!(u8).range(1..=100))]
        quality: u8,
        /// Memory one image may use while it is imported, for this run
        /// only: `8gib`, `512mb`, `1073741824`, or `auto`.
        ///
        /// `auto` (the default, also the `max_image_memory` setting's
        /// default) is half this machine's physical memory. A picture whose
        /// decoded samples plus their re-encoded stream would need more is
        /// refused before the document is touched. The `max_image_pixels`
        /// setting, when on, also applies.
        #[arg(long, value_name = "SIZE")]
        max_image_memory: Option<String>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the placement reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// Place an image as a STAMP comment (ISO 32000-1 §12.5.6.12) rather
    /// than as page content: it can be moved, resized, hidden or deleted
    /// like any other comment, and the page itself is not changed.
    ///
    /// Use `add-image` instead to put the picture into the page.
    AddImageStamp {
        /// Input PDF.
        input: PathBuf,
        /// The image file: PNG, JPEG or BMP. A PNG's alpha channel becomes
        /// an `/SMask`, so the stamp is transparent where the image was.
        #[arg(long, value_name = "FILE")]
        image: PathBuf,
        /// 1-based page number.
        #[arg(long)]
        page: usize,
        /// The stamp's rectangle, `llx,lly,urx,ury`, in points with the
        /// origin at the page's lower-left. The image keeps its shape and is
        /// centred inside it.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// Constant opacity `/CA`, 0-1.
        #[arg(long)]
        opacity: Option<f64>,
        /// A note (`/Contents`) shown in the comment's pop-up.
        #[arg(long)]
        note: Option<String>,
        /// The note's author (`/T`). Needs `--note`.
        #[arg(long, requires = "note")]
        author: Option<String>,
        /// Put the stamp on this layer, named as `list-layers` prints it.
        #[arg(long, conflicts_with = "layer_id")]
        layer: Option<String>,
        /// Put the stamp on the layer with this object number.
        #[arg(long)]
        layer_id: Option<u32>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the stamp reproduces the input byte for
        /// byte.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Place an SVG drawing on a page as VECTOR content: a Form XObject of
    /// path, gradient and pattern operators (ISO 32000-1 §8.10), never a
    /// raster. SVGZ (gzip) is accepted.
    ///
    /// Paths, fills, strokes, dashes, linear and radial gradients (every
    /// spread method), patterns, clip paths, masks, group opacity and
    /// embedded raster images are carried. What PDF content cannot carry is
    /// skipped and NAMED on stderr and in `not_carried=`: filters, text
    /// (convert it to paths in the SVG editor first), and external images,
    /// which are never fetched. A stop-opacity gradient or a luminance mask
    /// is drawn as near as PDF allows and named in `approximated=`.
    ///
    /// Without `--stamp` the drawing is appended to the page content; with
    /// it, the drawing becomes a `/Stamp` annotation's appearance, movable
    /// and deletable as a comment. Either way it is one undoable edit.
    AddSvg {
        /// Input PDF.
        input: PathBuf,
        /// The SVG or SVGZ file to place.
        #[arg(long, value_name = "FILE")]
        svg: PathBuf,
        /// 1-based page number to place the drawing on.
        #[arg(long)]
        page: usize,
        /// The rectangle to place the drawing in, `llx,lly,urx,ury`, in PDF
        /// user space (points, origin at the page's lower-left).
        ///
        /// By default the drawing keeps its shape and is centred inside the
        /// rectangle; `--stretch` fills it exactly; `--natural` uses the
        /// drawing's own size.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// Fill `--rect` exactly, distorting the drawing if the shapes
        /// differ (reported as `distorted=1`).
        #[arg(long)]
        stretch: bool,
        /// Replace `--rect`'s size with the drawing's own, at 96 SVG pixels
        /// per inch (the CSS reference pixel), keeping the lower-left corner.
        #[arg(long, conflicts_with = "stretch")]
        natural: bool,
        /// Place the drawing as a `/Stamp` annotation instead of page
        /// content.
        #[arg(long)]
        stamp: bool,
        /// The stamp's constant opacity `/CA`, 0-1. Needs `--stamp`.
        #[arg(long, requires = "stamp")]
        opacity: Option<f64>,
        /// A note (`/Contents`) shown in the stamp's pop-up. Needs `--stamp`.
        #[arg(long, requires = "stamp")]
        note: Option<String>,
        /// The note's author (`/T`). Needs `--note`.
        #[arg(long, requires = "note")]
        author: Option<String>,
        /// Put the placed content (or the stamp, with `--stamp`) on this
        /// layer, named as `list-layers` prints it.
        #[arg(long, conflicts_with = "layer_id")]
        layer: Option<String>,
        /// Put the placed content (or the stamp, with `--stamp`) on the
        /// layer with this object number.
        #[arg(long)]
        layer_id: Option<u32>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the placement reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },
    /// Place an EMF (Windows enhanced metafile) picture on a page as VECTOR
    /// content: a Form XObject of path, text and image operators, never a
    /// raster of the whole picture.
    ///
    /// Lines, polygons, Bézier curves, rectangles, ellipses, rounded
    /// rectangles, paths, pens (width, caps, joins, dashes), solid brushes,
    /// clipping, world transforms and map modes are drawn exactly. Bitmaps
    /// become images. Text becomes real, searchable text in a standard PDF
    /// face; every substituted font is NAMED in `fonts=` and on stderr.
    /// Records PDF cannot express (raster operations that combine with
    /// the page, hatched or bitmap brushes, gradients, arcs) are skipped and
    /// counted BY NAME in `skipped=`; near matches are named in
    /// `approximated=`.
    ///
    /// A file holding both EMF and EMF+ records is drawn from its EMF
    /// records and says so (`emf_plus_ignored=1`); an EMF+-only file is
    /// refused, as is a damaged file or one over a size ceiling (exit 9,
    /// nothing written).
    ///
    /// Without `--stamp` the picture is appended to the page content; with
    /// it, the picture becomes a `/Stamp` annotation's appearance, movable
    /// and deletable as a comment. Either way it is one undoable edit.
    AddEmf {
        /// Input PDF.
        input: PathBuf,
        /// The EMF file to place.
        #[arg(long, value_name = "FILE")]
        emf: PathBuf,
        /// 1-based page number to place the picture on.
        #[arg(long)]
        page: usize,
        /// The rectangle to place the picture in, `llx,lly,urx,ury`, in PDF
        /// user space (points, origin at the page's lower-left).
        ///
        /// By default the picture keeps its shape and is centred inside the
        /// rectangle; `--stretch` fills it exactly; `--natural` uses the
        /// picture's own size.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: String,
        /// Fill `--rect` exactly, distorting the picture if the shapes
        /// differ (reported as `distorted=1`).
        #[arg(long)]
        stretch: bool,
        /// Replace `--rect`'s size with the picture's own (its EMF picture
        /// frame), keeping the lower-left corner.
        #[arg(long, conflicts_with = "stretch")]
        natural: bool,
        /// Place the picture as a `/Stamp` annotation instead of page
        /// content.
        #[arg(long)]
        stamp: bool,
        /// The stamp's constant opacity `/CA`, 0-1. Needs `--stamp`.
        #[arg(long, requires = "stamp")]
        opacity: Option<f64>,
        /// A note (`/Contents`) shown in the stamp's pop-up. Needs `--stamp`.
        #[arg(long, requires = "stamp")]
        note: Option<String>,
        /// The note's author (`/T`). Needs `--note`.
        #[arg(long, requires = "note")]
        author: Option<String>,
        /// Put the placed content (or the stamp, with `--stamp`) on this
        /// layer, named as `list-layers` prints it.
        #[arg(long, conflicts_with = "layer_id")]
        layer: Option<String>,
        /// Put the placed content (or the stamp, with `--stamp`) on the
        /// layer with this object number.
        #[arg(long)]
        layer_id: Option<u32>,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the placement reproduces the input byte
        /// for byte.
        #[arg(long)]
        verify_undo: bool,
    },

    /// **Paste** what the OS clipboard holds onto a page (Windows).
    ///
    /// Vectors stay vectors. The clipboard usually holds several forms of
    /// one copy; the best one is taken, in this order: a PDF, an SVG, a
    /// Windows metafile (EMF), a PNG, a bitmap. So a copy made by
    /// `copy-page`, `object-copy --clipboard`, Inkscape, Illustrator,
    /// Word or Excel is pasted as editable paths and text, and only a
    /// copy that exists as pixels alone (a screenshot) becomes an image.
    ///
    /// Prints one `paste-clipboard` line: `took=` the form used, `from=`
    /// its clipboard format name, `held=` every form that was available,
    /// `vector=` 1 or 0, `placed=` the rectangle, `shrunk=` 1 when the
    /// content was larger than the space and was made smaller. Then the
    /// line and notes of the command that placed it (`place-stamp`,
    /// `add-svg`, `add-emf` or `add-image`), which name anything that was
    /// approximated or not carried. A note on stderr says when the paste
    /// is an image because no vector form was held.
    ///
    /// By default the content keeps its own size, centred on the page.
    /// `--rect` centres it in a rectangle instead; `--contain` makes it
    /// as large as fits; `--stretch` fills the rectangle exactly.
    ///
    /// Exit 9 when the clipboard holds none of these forms, or not the
    /// one `--format` names. Nothing is written.
    PasteClipboard {
        /// Input PDF.
        input: PathBuf,
        /// 1-based page number.
        #[arg(long, default_value_t = 1)]
        page: usize,
        /// Where to paste, in points; the default is the whole page.
        #[arg(long, value_name = "LLX,LLY,URX,URY", allow_hyphen_values = true)]
        rect: Option<String>,
        /// Make the content as large as fits, keeping its proportions.
        #[arg(long)]
        contain: bool,
        /// Fill the rectangle exactly, distorting the content if the
        /// shapes differ.
        #[arg(long, conflicts_with = "contain")]
        stretch: bool,
        /// Take this form instead of the best one held.
        #[arg(long, value_enum)]
        format: Option<crate::clipboard_read::PasteFormat>,
        /// Paste as a `/Stamp` annotation instead of page content (an
        /// image is always page content).
        #[arg(long)]
        stamp: bool,
        /// Output path.
        #[arg(short, long)]
        output: PathBuf,
        /// Which save path to use.
        #[arg(long, value_enum, default_value_t = SaveMode::Incremental)]
        mode: SaveMode,
        /// Also verify that undoing the paste reproduces the input byte
        /// for byte (not for a PDF form).
        #[arg(long)]
        verify_undo: bool,
    },
}

/// The measurements `3d-views` and `3d-view-measures` add.
#[derive(clap::Args, Debug, Clone)]
#[group(skip)]
#[command(group = clap::ArgGroup::new("measures-with-units")
    .args(["measures", "perpendiculars", "radii"]).multiple(true))]
pub(crate) struct ThreeDMeasureArgs {
    /// A linear measurement from one model point to another; repeat for
    /// several.
    #[arg(long = "measure", value_name = "X,Y,Z:X,Y,Z", value_parser = parse_segment3,
          allow_hyphen_values = true, requires = "units")]
    pub(crate) measures: Vec<[[f64; 3]; 2]>,
    /// A perpendicular distance: from the first point to the second, measured
    /// along the third, a direction such as a face's normal. Repeatable.
    #[arg(long = "measure-perpendicular", value_name = "X,Y,Z:X,Y,Z:X,Y,Z",
          value_parser = parse_triple3, allow_hyphen_values = true, requires = "units")]
    pub(crate) perpendiculars: Vec<[[f64; 3]; 3]>,
    /// An angle: at the first point, between the lines to the second and
    /// third, in degrees. Repeatable.
    #[arg(long = "measure-angle", value_name = "X,Y,Z:X,Y,Z:X,Y,Z",
          value_parser = parse_triple3, allow_hyphen_values = true)]
    pub(crate) angles: Vec<[[f64; 3]; 3]>,
    /// A radius: of the circle through three points, taken as an arc from the
    /// first through the second to the third. Repeatable.
    #[arg(long = "measure-radius", value_name = "X,Y,Z:X,Y,Z:X,Y,Z",
          value_parser = parse_triple3, allow_hyphen_values = true, requires = "units")]
    pub(crate) radii: Vec<[[f64; 3]; 3]>,
    /// A note on a model point. Everything after the first colon is the
    /// note. Repeatable.
    #[arg(long = "note", value_name = "X,Y,Z:TEXT", value_parser = parse_note3,
          allow_hyphen_values = true)]
    pub(crate) notes: Vec<([f64; 3], String)>,
    /// The units label shown after each measured distance or radius, e.g.
    /// `mm`. An angle takes none.
    #[arg(long, requires = "measures-with-units")]
    pub(crate) units: Option<String>,
}

/// Which objects a region (`--rect`) picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum RegionSelect {
    /// Objects whose bounds lie wholly inside the region.
    Enclosed,
    /// Objects whose bounds overlap the region at all.
    Touched,
}
