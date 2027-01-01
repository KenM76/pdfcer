//! Persisted operator settings — the R15 user-state partition. `pdfcer-core`
//! re-exports this crate as `crate`.
//!
//! # Why it exists
//!
//! **R15 (decision 003 §5.6, §6.1)**: user state never sits loose among the
//! binaries. pdfcer updates by replacing its folder, so a settings file in
//! the program directory would be wiped by every update; the store keeps it
//! in its own partition.
//!
//! Where the standard leaves a choice, it becomes an operator setting whose
//! default is the usual reading; a setting that forgets itself at restart is
//! worse than none. The same store backs shell-side state (ribbon layout,
//! key bindings, dock layout) that the engine itself never reads.
//!
//! # Where the file lives
//!
//! `<directory of the running executable>/userdata/settings.txt`.
//!
//! Decision 003 wrote the folder as a literal `<user-state>` placeholder
//! and never named it — the README sentence it drafted reads *"replace the
//! program files (keep your `<user-state>` folder)"*. **`userdata` is that
//! name**, chosen here because it reads correctly in exactly that
//! sentence, is self-describing to someone who has never read the docs,
//! and is the convention portable Windows applications already use.
//!
//! ## The read-only-install fallback, and why it is disclosed
//!
//! `ARCHITECTURE.md` §6 requires pdfcer to *"run read-only-folder-clean"* —
//! an operator may put the program on a read-only share or in
//! `Program Files`. So when `userdata/` cannot be created or written,
//! [`resolve_store`] falls back to the platform configuration directory
//! and **says which one it used** ([`StoreLocation::kind`]).
//!
//! The disclosure is not decoration. The two locations behave differently
//! on update — the portable one is the operator's to preserve, the
//! platform one survives a folder replace by itself — so an operator who
//! does not know which one is live cannot follow the update instructions
//! correctly. This is the fuzzy-never-sneaky rule applied to a decision
//! pdfcer made on the operator's behalf: pdfcer inferred a location, so the
//! inference is visible.
//!
//! # The format, and why it is not TOML or JSON
//!
//! A flat, line-oriented `key = value` text file with `#` comments.
//!
//! The obvious move is `serde` plus `toml`. It was rejected, and the
//! reason is a requirement rather than a preference: **§7's fail-soft
//! contract is per-key, and derived deserialization is per-document.** A
//! `serde` derive presented with one unknown key, one misspelled enum
//! variant, or one out-of-range number fails the *whole* file, which would
//! discard every setting the operator got right because of the one they
//! got wrong — on a file they are explicitly invited to hand-edit. Writing
//! per-field recovery on top of `serde` means fighting it with
//! `#[serde(default)]` on every field plus a custom deserializer per
//! enum, which is more code than the twenty-line grammar below and still
//! cannot report *which line* was wrong.
//!
//! The grammar is small enough to state completely:
//!
//! ```text
//! line    := comment | blank | entry
//! comment := ws* '#' .*
//! blank   := ws*
//! entry   := ws* key ws* '=' ws* value ws*
//! key     := [A-Za-z0-9_.]+
//! value   := .*            (trailing whitespace trimmed; not unquoted)
//! ```
//!
//! No sections, no nesting, no escapes, no quoting. Values that would need
//! any of those do not belong in this file — a ribbon layout or a keymap
//! is a *document*, not a setting, and gets its own file under the same
//! `userdata/` roof rather than being crammed into this grammar.
//!
//! # The fail-soft contract (§7, A.6, R82)
//!
//! Nothing in this module returns an error to a caller who merely wants to
//! know what the settings are. [`Settings::load`] **always** produces
//! usable settings. Every departure from the file's literal content is
//! recorded as a [`SettingNote`] the front end can show:
//!
//! | Situation | Result |
//! |---|---|
//! | No file at all | Every default. **No note** — a first run is not a fault. |
//! | Directory unreachable / unreadable file | Every default, [`SettingNote::Unreadable`]. |
//! | Unknown key | Other keys still applied, [`SettingNote::UnknownKey`]. |
//! | Unparseable value | That key defaults, [`SettingNote::BadValue`] naming the value used. |
//! | Value out of range | Clamped, [`SettingNote::Clamped`]. |
//! | Malformed line (no `=`) | Skipped, [`SettingNote::Malformed`]. |
//! | Duplicate key | **Last wins**, [`SettingNote::Duplicate`]. |
//!
//! A missing file is deliberately silent and everything else is not. The
//! distinction is whether the operator did something: a first run is the
//! expected state, whereas a typo in a file they edited is a thing they
//! want told about *at the line number*, not discovered later by noticing
//! pdfcer behaves oddly.
//!
//! **Never an error dialog, never a lost document session** — `dock.rs`'s
//! wording, and it binds here because this store is what `dock.rs` was
//! waiting for. A configuration problem must not be able to stop pdfcer
//! opening a file.
//!
//! # What this module does not do
//!
//! - **It does not decide defaults.** Each default lives with the type it
//!   belongs to ([`Default`] impls elsewhere in the crate), so there is
//!   exactly one answer to "what does pdfcer do by default?" and it is not
//!   in a settings file. This module reads and writes; it does not define.
//! - **It does not watch the file.** Settings are read when asked. A file
//!   watcher would make the live configuration depend on when an editor
//!   happened to flush, which is a source of irreproducible behaviour, not
//!   a feature.
//! - **It does not write on exit.** [`Settings::save`] is called
//!   deliberately, so a crash cannot persist half a session's accidental
//!   state, and an operator's hand-edited file is never rewritten behind
//!   their back with pdfcer's own formatting.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

pub use pdfcer_annot::options::{MissingAppearanceState, QuadPointOrder};
mod host_dir;
mod image_limits;
mod raster_choices;
mod render_limits;
pub use raster_choices::{
    RASTER_CHOICE_KEYS, RasterChoiceError, RasterChoiceSettings, parse_raster_choice,
    raster_choice_values,
};
pub use render_limits::{
    LimitSetting, LimitSettingError, RENDER_LIMIT_KEYS, RenderLimitSettings, format_limit_setting,
    parse_limit_setting,
};
/// Named render-setting bundles for the PDF subset standards
/// (PDF/X, PDF/A, PDF/UA) - each value carrying its own evidence tier.
pub mod presets;

pub use host_dir::{StoreDirError, set_store_dir};
pub use image_limits::{
    PixelCapError, format_image_memory, format_pixel_cap, parse_image_memory, parse_pixel_cap,
};

pub use pdfcer_function::mesh_shading::MeshPatchPadding;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

mod separation;
pub use separation::SeparationPolicy;

/// File name of the settings file inside the user-state directory.
pub const SETTINGS_FILE: &str = "settings.txt";

/// Name of the user-state directory beside the executable.
///
/// The name decision 003 left as a `<user-state>` placeholder. It appears
/// verbatim in the update instructions, so changing it is a documentation
/// change and a migration, not a rename.
pub const USER_STATE_DIR: &str = "userdata";

/// How `DeviceCMYK` is converted for display (ISO 32000-1 §8.6.4.4).
///
/// §8.6.4.4 mandates **no** conversion at all — it is device-dependent by
/// definition — so there is no correct answer to appeal to, and Acrobat's
/// own answer is a user-configurable working-space profile. That makes
/// this the textbook case for R169: the standard is silent, so the choice
/// is the operator's.
///
/// # THE DEFAULT, AS DATA
///
/// ```text
///   shipped default : Calibrated       (operator ruling, 2026-08-28)
///   best-evidenced  : Calibrated       (Acrobat's shipped profile + pdfium)
///   they differ     : NO. They agree.
/// ```
///
/// # THEY DID NOT ALWAYS AGREE, AND THE HISTORY IS LOAD-BEARING
///
/// From 2026-08-08 to 2026-08-28 the shipped default was
/// `Self::NeutralBlack`, by Ken's explicit ruling ("flip it") once he saw
/// what the calibrated answer does to pure-K line art. The evidence favoured
/// `Calibrated` throughout — tier (a)/(c), the strongest in the ambiguity
/// register — and lost to a deliberate judgement about CAD drawings.
///
/// **He reversed it on 2026-08-28**, relayed through `pdfcer-gui`, verbatim:
/// *"under the colour setting we are going to change our default to Match
/// other PDF viewers."*
///
/// The reversal is recorded rather than erased for one specific reason:
/// **`NeutralBlack`'s reasoning did not stop being true.** Pure-K line art
/// still renders `#231F20` under the new default, and that is still not what
/// a CAD operator expects. What changed is which of two good answers ships
/// first. A future session finding a drawing's blacks "wrong" should reach
/// for `Self::NeutralBlack`, not treat it as a defect.
///
/// # A NOTE THAT DIED WITH ITS DIVERGENCE, AND WHY THAT MATTERED
///
/// This block previously carried a long argument that pdfcer's default
/// *knowingly diverged* from Acrobat, written after `pdfce-gui` misread the
/// prose and restated `NeutralBlack` in its own PDF/X preset believing it was
/// diverging from pdfcer — it never was.
///
/// With the default now matching, that argument is not merely redundant, it
/// is **backwards**: a note explaining a divergence, left standing after the
/// divergence ends, actively misinforms. `pdfcer-gui` made the same call on
/// their side and deleted their divergence note rather than rewording it.
///
/// The generalisable half survives the deletion and is kept here because
/// it outlived its example: **a doc comment that describes a default as a
/// divergence invites being read as a divergence in VALUE.** State the
/// shipped default and the best-evidenced answer as two lines of data. When
/// they agree, say so — an absent statement reads as an unexamined one.
///
/// # A variant was DELETED here, which is rarer than a default moving
///
/// What pdfcer does when the operator asks for **bold or italic** and the
/// ideal face may or may not be there (`Pass 179.0`, decision 106).
///
/// # The operator ruled this, twice, and the second half is why it is a
/// setting rather than a constant
///
/// First (2026-08-30): *"bold font should be automatically used if available,
/// but otherwise synthetic should be supported, and the user shouldn't have to
/// intervene."* That gives [`Self::Auto`] and makes it the default.
///
/// Then, immediately after: *"let's still make the current method of warning
/// or forcing it manually or refusing available as well as the automatic
/// silent one."* So the postures pdfcer already had are **kept**, not replaced.
///
/// This is the same argument [`SeparationPolicy`] carries and the same reason:
/// **all three answers are defensible for different workflows.** A drawing
/// office wants the bold and does not want to be asked; a typographer setting
/// body text wants to be told when a weight was faked; a conformance run wants
/// to be stopped rather than given a fake. None of those is wrong.
///
/// # What each posture does NOT change
///
/// The **ladder** is the same in every posture — a real face is always
/// preferred to a synthesised one, and the rung order never varies. What
/// varies is only **what pdfcer does about a fallback once it has picked one**.
/// A posture that changed which face was chosen would be a second resolution
/// path, and two paths drift.
///
/// Naming the face explicitly (`set_font`) or forcing synthesis
/// (`set_synthetic`) is the operator "forcing it manually" and is honoured
/// under [`Self::Auto`] and [`Self::Warn`] exactly as asked — those controls
/// are unchanged and are not a posture.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StylePolicy {
    /// **Decide and apply, silently. The default** (operator ruling,
    /// 2026-08-30).
    ///
    /// Walk the ladder, bind the best face available, synthesise only if
    /// nothing real is reachable, and never refuse and never ask. Which rung
    /// was used is **reported in the outcome** — rule 4 obliges disclosure,
    /// not a gate, and the operator's *"shouldn't have to intervene"* forbids
    /// the gate specifically.
    #[default]
    Auto,
    /// As [`Self::Auto`], but a **fallback is warned about**.
    ///
    /// The edit still happens — this is not a refusal and not a prompt. It
    /// raises the disclosure from a reported field to a warning a caller has
    /// to actively ignore, for a workflow where a faked weight in the output
    /// is a problem worth noticing at the moment it is created.
    ///
    /// A rung-1, -2 or -3 result — a genuine face — warns about nothing,
    /// because nothing was faked.
    Warn,
    /// **Refuse a synthesis request when a real face is available**, naming
    /// the face — pdfcer's behaviour before `Pass 179.0`, kept because the
    /// operator asked for it to be kept.
    ///
    /// Strictly narrower than the others: it only ever fires on an **explicit**
    /// `set_synthetic` request that the ladder could have satisfied for real.
    /// An automatic bold request still resolves normally, and a run with no
    /// real face anywhere still synthesises — there is nothing to refuse in
    /// favour of.
    Refuse,
}

pub use pdfcer_color::color::CmykIntent;

pub use pdfcer_color::policy::{
    OverprintZeroTintScope, PageBlendSpaceSource, SpotColorantDeviceModel,
};
pub use pdfcer_image_codec::sampling::{
    MagnifyFilter, MaskResample, MinifyFilter, UnknownMagnifyFilter,
};

pub use pdfcer_image_codec::CmykJpegPolarity;

pub use pdfcer_text::text_extract::{ActualTextPrecedence, UnmappableCode};

/// What a `/Tabs /W` page's **second** pass visits — spec ambiguity
/// **`TAB-A1`**, and the standard contradicts itself in body text.
///
/// # The ambiguity
///
/// ISO 32000-2 added `/Tabs /W` (widget order) and described it twice,
/// differently, in two places that neither cite nor acknowledge each other:
///
/// | Locus | What pass 2 visits |
/// |---|---|
/// | §7.7.3.3 Table 31, the `Tabs` row | *"making two passes, the first only picking the widget annotations and the second picking all other annotations"* — governed by the same sentence's *"the same array ordering"* ⇒ **`/Annots` order** |
/// | §12.5.1, the `W` bullet | *"…followed by other annotation types **in row order**"*, cross-referencing the `R` description explicitly ⇒ **row order, geometric** |
///
/// Both are body text; neither is a NOTE. They give different sequences for
/// the same file whenever two non-widget annotations' array order differs
/// from their row order — the common case, since `/Annots` is append-ordered
/// by creation and rows are geometric.
///
/// The spec corpus measured the errata channels on 2026-09-02 (the PDF
/// Association's per-clause errata for clauses 7 and 12, the errata
/// annotations inside the sponsored ISO 32000-2 PDF, and the
/// `pdf-association/pdf-issues` tracker, each with a positive control) and
/// found **the contradiction unreported and uncorrected**. It is not a
/// reading pdfcer can resolve by looking harder.
///
/// # Why this is a setting
///
/// The 2026-08-08 operator directive this module exists to serve: *"where
/// standards are ambiguous those should become settings that the user can
/// choose direction one, with the initial installed default as the best
/// guess of what is usually followed."* Whichever side pdfcer took, the
/// other is defensible, and a page exists for which the choice changes the
/// answer.
///
/// **The choice is disclosed either way.** Whatever this is set to,
/// `pdfcer_pageops::tab_order::TabSequence::notes` names the reading that was applied
/// and says the standard contradicts itself — a `/W` page is never reported
/// as though its tail were settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum WidgetTabTail {
    /// Table 31's reading: the non-widget tail follows in `/Annots` order.
    ///
    /// **The shipped default**, for three reasons in rank order. `/W`'s
    /// stated purpose in the 2.0 Introduction is *more control over forms
    /// tab ordering*, and a pass 2 that reverts to geometry re-introduces
    /// the thing `/A` and `/W` were added to escape. Table 31 is the
    /// **definitional** locus — it defines `/A` in the same breath, and its
    /// *"the same array ordering"* binds both passes in one clause. And
    /// `/A` and `/W` are the two array-order values; reading `/W` as
    /// half-geometric makes it a hybrid nobody asked for.
    #[default]
    ArrayOrder,
    /// §12.5.1's reading: the non-widget tail follows in **row order**,
    /// computed the same way `pdfcer_pageops::tab_order::TabOrderBasis::ComputedRowOrder`
    /// computes it.
    ///
    /// For a consumer that implements §12.5.1's bullet literally, or an
    /// operator who has measured what their readers actually do and found
    /// this to be it.
    RowOrder,
}

pub use pdfcer_model::writer::{EditedStreamCompression, TrailingEol, XrefEntryEol};

pub use pdfcer_annot::options::FreeTextC;

pub use pdfcer_annot::options::RichStylePrecedence;

mod byte_size;
mod parse;
mod report;
mod store;
mod tokens;
mod write;
pub use byte_size::{ByteSizeError, format_byte_size, parse_byte_size};
pub use report::{LoadReport, SettingNote};
pub use store::{StoreKind, StoreLocation, resolve_store, store_in};
use tokens::*;
pub use write::SaveError;

/// The operator's persisted choices.
///
/// Deliberately a flat struct of plain values. Grouping into
/// sub-structures would make the file format hierarchical, and the format
/// is flat on purpose (see the module docs).
///
/// # Adding a setting
///
/// Four edits, all in this file, and the compiler finds three of them:
/// a field here, a line in `Settings::apply`, a line in
/// [`Settings::write_to_string`], and a row in the round-trip test. The
/// default belongs on the *type*, not here.
/// Whether pdfcer may read an installed Acrobat/Reader's downloaded trust store
/// (AATL + EU Trusted Lists) as a signature-trust anchor source (`Pass 10.4`;
/// decisions 133/134). OFF by default. `AtOwnRisk` is an explicit operator
/// opt-in: reading Adobe's own downloaded file is a local read, and whether
/// relying on it fits the Adobe Reader licence is the operator's call, not a
/// pdfcer legal determination -- so it is never on unless the operator sets it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum AcrobatTrustStore {
    /// Do not read Acrobat's trust store; signature trust stays `NotChecked`
    /// unless a caller supplies anchors another way. The default.
    #[default]
    Off,
    /// Read it, at the operator's own risk (see the type docs).
    AtOwnRisk,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Settings {
    /// What happens when a page operation splits a preseparated page set
    /// (§14.11.4).
    ///
    /// Note this is a **product policy**, not a spec ambiguity — §14.11.4
    /// is perfectly clear about the invariant and simply does not say what
    /// an editor should do when an edit breaks it. It is a setting because
    /// all three answers are defensible for different workflows, not
    /// because the standard is unclear.
    pub separations: SeparationPolicy,
    /// What pdfcer does when a bold/italic request may need a fallback
    /// (`Pass 179.0`). Defaults to [`StylePolicy::Auto`] — decide and apply,
    /// silently.
    pub style_policy: StylePolicy,
    /// Whether to read an installed Acrobat/Reader's trust store for signature
    /// trust (`Pass 10.4`). `Off` by default; `AtOwnRisk` is the operator's
    /// explicit, disclosed opt-in (see [`AcrobatTrustStore`]).
    pub acrobat_trust_store: AcrobatTrustStore,
    /// How `DeviceCMYK` is converted for display.
    pub cmyk_intent: CmykIntent,
    /// The largest **subtractive compositing buffer** the renderer may
    /// allocate, in bytes. `None` = the renderer's built-in default.
    ///
    /// # Why this is the operator's number and not a constant
    ///
    /// A page whose group declares a subtractive blending space
    /// (ISO 32000-1 §11.4.7) is composited in a four-colorant buffer, and
    /// that buffer costs 20 bytes per pixel — so it grows with the square of
    /// the zoom. Past a ceiling the renderer composites on screen instead
    /// and discloses that it did. The consequence is operator-visible and is
    /// what prompted this field: **the same page rendered different colours
    /// at different zoom levels**, crossing the built-in ceiling at about
    /// 518 % on A4, with nothing on screen able to say where the boundary
    /// was because nothing outside the renderer could read it.
    ///
    /// The right value is a function of the operator's screen and their
    /// tolerance for memory — a 4K viewport with overscan wants ~633 MB
    /// where a 1600×900 one wants ~110 MB — and **neither is knowable from
    /// inside the renderer.** So it is a setting, uncapped, on the same
    /// ruling the operator gave for the zoom ceiling: *"it is up to the user
    /// to determine how much of a performance hit they want to take."*
    ///
    /// # It is uncapped, and that is safe for a specific reason
    ///
    /// `ARCHITECTURE.md` §10 forbids an **untrusted-input-sized**
    /// allocation without a ceiling. A page's dimensions are untrusted
    /// input; a number the operator typed is not. A value larger than the
    /// machine can supply is not a crash either — the renderer attempts the
    /// allocation fallibly and falls back to the disclosed sRGB path, the
    /// same as if the ceiling had refused.
    ///
    /// Raising it costs time as well as memory: compositing in ink measured
    /// roughly 50 % slower than compositing on screen at the same pixel
    /// count.
    pub max_cmyk_buffer_bytes: Option<usize>,
    /// Heap bytes one image decode may use, decoded samples and the
    /// renderer's pixmap included (decision 227). `None` (written `auto`,
    /// the default) means half the machine's physical memory, measured by
    /// the shell; an image predicted to need more is not drawn, and the
    /// shell says how much it needed. The operator raises or lowers it.
    pub max_image_memory: Option<u64>,
    /// Operator strict mode: the most pixels an image may declare before it
    /// is refused, whatever memory allows. `None` (written `off`, the
    /// default) means memory alone decides.
    pub max_image_pixels: Option<u64>,
    /// The render limits and their off switch (decision 246); a shell
    /// turns them into `pdfcer_render::RenderLimits`.
    pub render_limits: RenderLimitSettings,
    /// The rasteriser policies that change how a page looks; a shell hands
    /// them to `pdfcer_render::RenderOptions::with_raster_choices` for every
    /// raster it draws from a page.
    pub raster_choices: RasterChoiceSettings,
    /// Which visual theme the GUI uses, as an opaque token.
    ///
    /// # A `String`, deliberately, and core does not validate it
    ///
    /// The set of themes is a **shell** concern — `pdfce-gui` owns the
    /// palettes, and `pdfcer-core` must never gain a GUI dependency
    /// (`ARCHITECTURE.md` §3, the invariant that keeps a future WASM
    /// fork a shell swap rather than a rewrite). An enum here would put
    /// the shell's vocabulary in the core crate for no benefit, and
    /// would have to be extended in core every time the shell added a
    /// look.
    ///
    /// So core stores and round-trips the token and takes no view on
    /// what it means. The shell resolves it, and is responsible for
    /// saying so when it cannot — an unknown token is a note the
    /// operator sees, not a silent reset, because silently discarding a
    /// preference is indistinguishable from losing it.
    ///
    /// A consequence worth having: a settings file written by a NEWER
    /// pdfcer keeps its theme when an older one opens and re-saves it.
    pub theme: String,
    /// The gap, as a multiple of the current font size, at which
    /// text extraction inserts a word break.
    ///
    /// Already existed as `ExtractOptions::word_gap_ratio` with a
    /// documented default and a builder — and with **zero** CLI and GUI
    /// callers, which is what made it the register's cheapest win: the
    /// setting was built, just unreachable.
    pub word_gap_ratio: f32,
    /// Measure the word-gap threshold from each page
    /// (`ExtractOptions::word_gap_auto`, G209); `word_gap_ratio` is then
    /// the fallback for a page with no measurable valley.
    pub word_gap_auto: bool,
    /// How many degrees apart two lines may be and still be dimensioned as
    /// PARALLEL rather than as an angle (ce dimensions, two-line pick).
    ///
    /// # Why this is a setting and not a constant
    ///
    /// Nothing defines it. A search of the SolidWorks dimension/tolerance
    /// corpus at `D:\Dev\Rag-Specialized\SolidWorks_Dimensions\` for an
    /// epsilon, a threshold or a near-parallel snap rule found none — the
    /// catalog records the whole question as unverified. Standing rule R169
    /// says a choice no standard makes is a setting rather than a number
    /// buried in the geometry, and this is exactly that case.
    ///
    /// The default of half a degree is a judgement and is documented as one:
    /// CAD-exported geometry is usually exact, so a pair a hair off parallel
    /// is far more likely to be an exporter's rounding artefact than a
    /// deliberate shallow taper. An operator who genuinely dimensions
    /// shallow tapers should lower it.
    ///
    /// This governs only the AUTOMATIC classification. The operator can
    /// always force the parallel reading for one specific ce dimension —
    /// see the two-line authoring surface — so a wrong global default costs
    /// a checkbox, never the ability to get the dimension they want.
    pub parallel_epsilon_degrees: f64,
    /// Which filter resamples a size-mismatched `/SMask` or `/Mask`
    /// (`SM-A1`, §8.9.6.3 / Table 145). RENDER radius.
    /// Where a page's blending colour space comes from when its group
    /// declares none — spec ambiguity `PGB-A1`. See
    /// [`PageBlendSpaceSource`], whose docs carry the clause citations
    /// and the reason this is a setting rather than a fix.
    pub page_blend_space_source: PageBlendSpaceSource,
    /// Whether an ICC conversion compensates the black point (ISO 18619)
    /// where the document leaves it open: no `/UseBlackPtComp`, or
    /// `/Default` (ISO 32000-2 §8.6.5.9, "left to the PDF processor").
    /// `true` by default, as print-industry test references and Acrobat
    /// assume. An explicit `/ON` or `/OFF` always wins, and absolute
    /// colorimetric never compensates.
    pub black_point_compensation: bool,
    /// Whether an `ICCBased` CMYK colour keeps its own numbers as the ink
    /// when a page composites in ink, instead of being converted to the
    /// output intent (ISO 32000-1 §8.6.5.5 permits either). `false` by
    /// default (colorimetric). A print-shop policy, not a view setting;
    /// feeds `RenderOptions::with_preserve_calibrated_cmyk`.
    pub preserve_calibrated_cmyk: bool,
    /// Which colour spaces get `OPM 1`'s zero-tint rule (`Pass 143.0`).
    /// See [`OverprintZeroTintScope`] — a **divergence from ISO 32000-1**
    /// toward Acrobat, edition-gated (32000-2 opens the question that 1.7
    /// answers). This line said *"the §8.6.7 ambiguity"* until `Pass 174.6`,
    /// **960 lines below the block `Pass 174.5` corrected and in the same
    /// file** — `R234`'s own worked example.
    pub overprint_zero_tint_scope: OverprintZeroTintScope,
    /// Which output-device model a spot colorant is rendered against —
    /// spec fork `OP-A7`. See [`SpotColorantDeviceModel`]; both values are
    /// conformant and they render a spot backdrop under overprint
    /// differently.
    pub spot_colorant_device_model: SpotColorantDeviceModel,
    /// How a type 6/7 mesh-shading patch record is byte-padded - spec
    /// ambiguity `MSH-A1`, 8.7.4.5.5/.7/.8. See [`MeshPatchPadding`], whose
    /// docs carry the clause text and the reason it is permanent rather
    /// than pending. RENDER radius.
    pub mesh_patch_padding: MeshPatchPadding,
    pub mask_resample: MaskResample,
    /// How an image drawn smaller than its own pixel grid is sampled
    /// (`IM-A1`, §8.9.5.3). RENDER radius.
    pub image_minify: MinifyFilter,
    /// How a CMYK JPEG that declares no `/Decode` is read (`DCT-A1`,
    /// §7.4.8 + Table 13). RENDER radius, and BYTES wherever pdfcer
    /// re-encodes — a re-encode under the wrong polarity bakes the
    /// inversion in permanently.
    pub cmyk_jpeg_polarity: CmykJpegPolarity,
    /// What extraction emits for a code the §9.10.2 ladder cannot map
    /// (`TX-A1`). **EXTRACT radius** — it moves character offsets, so it
    /// moves redaction-by-text coverage (R35).
    pub unmappable_code: UnmappableCode,
    /// Whether `/ActualText` replaces the glyphs it covers (`AT-A1`,
    /// §14.9.4). **EXTRACT radius**, same R35 note as
    /// [`Self::unmappable_code`].
    pub actual_text: ActualTextPrecedence,
    /// What to paint for a multi-entry `/AP` `/N` subdictionary with no
    /// `/AS` (`AS-A1`, §12.5.5). RENDER radius only — pdfcer never writes
    /// an `/AS` to repair the file.
    pub missing_as: MissingAppearanceState,
    /// `/QuadPoints` corner order for authored text markup — ambiguity
    /// `QP-A1`. Key `quad_point_order`.
    pub quad_point_order: QuadPointOrder,
    /// What a `/Tabs /W` page's second pass visits — ambiguity `TAB-A1`
    /// (§7.7.3.3 Table 31 against §12.5.1). Key `widget_tab_tail`.
    pub widget_tab_tail: WidgetTabTail,
    /// How far apart two annotations' leading edges may be and still be
    /// treated as one row (or column) when a page's `/Tabs` is `/R` or
    /// `/C`, in points. §12.5.1 states no such test at all; this is
    /// pdfcer's, and every sequence it produces says so. Key
    /// `tab_row_tolerance`.
    pub tab_row_tolerance: f64,
    /// The two-byte terminator on a classic cross-reference entry
    /// (`EOL-A1`, §7.5.4). **BYTES radius.**
    pub xref_entry_eol: XrefEntryEol,
    /// Whether a byte follows the final `%%EOF` (`EOL-A2`, §7.5.5).
    /// **BYTES radius** — one byte.
    pub trailing_eol: TrailingEol,
    /// Whether an edited stream that was `/FlateDecode` is compressed again
    /// on save. Key `edited_stream_compression`.
    pub edited_stream_compression: EditedStreamCompression,
    /// What a FreeText annotation's `/C` paints when it has no `/AP` and
    /// no `/IC`: ISO 32000-1 §12.5.6.6 does not say whether `/C` is the
    /// box fill or the border. Read by the renderer's geometry drawing
    /// and by `AnnotationsMut::bake_missing_appearances`, so both agree. Key
    /// `free_text_c`.
    pub free_text_c: FreeTextC,
    /// Whether a rich-text field's `/DS` or `/DA` supplies the font, size
    /// and colour a run does not set — ambiguity RT-A6 (§12.7.3.4). Key
    /// `rich_style_precedence`.
    pub rich_style_precedence: RichStylePrecedence,
}

impl Default for Settings {
    /// Every default, **taken from the type that owns it** rather than
    /// restated here.
    ///
    /// `#[derive(Default)]` was the obvious choice and it was wrong: it
    /// gives `word_gap_ratio = 0.0`, because `f32`'s default is zero and
    /// the engine's default is `0.20`. That is the exact failure mode this
    /// module warns about in its own docs — one answer to "what does pdfcer
    /// do by default?", not two — and it shipped for about ten minutes
    /// until `every_setting_round_trips_through_the_file` caught it.
    ///
    /// Reading the value off `ExtractOptions::default` rather than
    /// copying the number means the two cannot drift at all, which is
    /// strictly better than a mirrored constant plus a test asserting the
    /// mirror still holds.
    fn default() -> Self {
        Self {
            separations: SeparationPolicy::default(),
            style_policy: StylePolicy::default(),
            acrobat_trust_store: AcrobatTrustStore::default(),
            cmyk_intent: CmykIntent::default(),
            // `None`, and deliberately NOT a copy of the renderer's
            // constant: `pdfcer-core` cannot see `pdfcer-render` (the
            // dependency runs the other way), and a mirrored number is the
            // exact drift this module's `word_gap_ratio` default already
            // demonstrated once. `None` means "whatever the renderer's
            // default is", which is true forever without being restated.
            max_cmyk_buffer_bytes: None,
            max_image_memory: None,
            max_image_pixels: None,
            render_limits: RenderLimitSettings::default(),
            raster_choices: RasterChoiceSettings::default(),
            // The shell's default preset name, as a literal rather than
            // an import, for the layering reason on the field. The GUI's
            // `theme::Preset::default().key()` must agree, and
            // `the_core_default_theme_token_is_one_the_shell_knows` in
            // `pdfce-gui` is what checks that it does.
            theme: "quiet".to_owned(),
            word_gap_ratio: pdfcer_text::text_extract::ExtractOptions::default().word_gap_ratio,
            word_gap_auto: pdfcer_text::text_extract::ExtractOptions::default().word_gap_auto,
            // Taken from the geometry module's own policy default rather than
            // restated, so the settings file and the classifier cannot come to
            // disagree about the same number — the failure this module's
            // `word_gap_ratio` default already demonstrated once.
            parallel_epsilon_degrees: pdfcer_geom::parallel::ParallelPolicy::default()
                .epsilon_degrees,
            // The ambiguity-register enums declare their own default on
            // the variant, the same way `CmykIntent` does, because the
            // *choice* is the thing they exist to model — there is no
            // other type that "owns the behaviour" for, say, a mask
            // resampling filter. The consuming option structs
            // (`ExtractOptions`, `RenderOptions`, `SaveOptions`) read
            // `Enum::default()` in turn, so there is still exactly one
            // answer to "what does pdfcer do by default?", and tests in
            // this module and in `pdfcer-render` pin that agreement.
            page_blend_space_source: PageBlendSpaceSource::default(),
            black_point_compensation: true,
            preserve_calibrated_cmyk: false,
            overprint_zero_tint_scope: OverprintZeroTintScope::default(),
            spot_colorant_device_model: SpotColorantDeviceModel::default(),
            mesh_patch_padding: MeshPatchPadding::default(),
            mask_resample: MaskResample::default(),
            image_minify: MinifyFilter::default(),
            cmyk_jpeg_polarity: CmykJpegPolarity::default(),
            unmappable_code: pdfcer_text::text_extract::ExtractOptions::default().unmappable_code,
            actual_text: pdfcer_text::text_extract::ExtractOptions::default().actual_text,
            missing_as: MissingAppearanceState::default(),
            quad_point_order: QuadPointOrder::default(),
            widget_tab_tail: WidgetTabTail::default(),
            tab_row_tolerance: DEFAULT_TAB_ROW_TOLERANCE,
            xref_entry_eol: pdfcer_model::writer::SaveOptions::default().xref_entry_eol,
            trailing_eol: pdfcer_model::writer::SaveOptions::default().trailing_eol,
            edited_stream_compression: pdfcer_model::writer::SaveOptions::default()
                .edited_stream_compression,
            free_text_c: FreeTextC::default(),
            rich_style_precedence: RichStylePrecedence::default(),
        }
    }
}

/// Lowest accepted `word_gap_ratio`. Zero would break a word at every
/// glyph pair.
///
/// Public so a front end can bound its own control by the **same** number
/// the parser clamps to. A slider whose range is a restated literal is a
/// slider that eventually disagrees with the file's own validation, and
/// then the operator drags to a value that silently clamps.
pub const MIN_WORD_GAP_RATIO: f32 = 0.01;
/// Highest accepted `word_gap_ratio`. Beyond this a line never breaks
/// into words at all. Public for the same reason as
/// [`MIN_WORD_GAP_RATIO`].
pub const MAX_WORD_GAP_RATIO: f32 = 5.0;

/// Lowest accepted `parallel_epsilon_degrees`.
///
/// Zero is allowed and means "exactly parallel only" — a legitimate strict
/// choice for someone working with exact CAD output, not a degenerate value,
/// so it is the floor rather than being rejected.
pub const MIN_PARALLEL_EPSILON_DEGREES: f64 = 0.0;
/// Highest accepted `parallel_epsilon_degrees`.
///
/// Above 45 degrees the classification inverts in spirit: more pairs would be
/// called parallel than angled, which is no longer a tolerance on "parallel"
/// but a different feature. Public for the same reason as
/// [`MIN_WORD_GAP_RATIO`] — a front end bounds its control by THIS number
/// rather than a restated literal.
pub const MAX_PARALLEL_EPSILON_DEGREES: f64 = 45.0;

/// The shipped `tab_row_tolerance`, in points.
///
/// **One point.** §12.5.1 states no tolerance, and no source found for
/// Acrobat states one either — what the reference implementation's community
/// documents instead is a workaround: align a row's fields to the same top
/// edge *before* relying on row order. That is evidence the tolerance there
/// is tight, not evidence of its value. So pdfcer takes the tightest number
/// that still absorbs what a form author cannot avoid: a point is below the
/// difference a reader could see between two fields, and above the
/// coordinate rounding a producer writing two or three decimal places
/// introduces.
///
/// Public so a front end can label its control with THIS number rather than
/// a restated literal that drifts from it.
pub const DEFAULT_TAB_ROW_TOLERANCE: f64 = 1.0;
/// Lowest accepted `tab_row_tolerance`.
///
/// Zero is allowed and means *identical leading edges only* — the strict
/// reading, and a legitimate choice for a form whose fields were placed by a
/// tool that aligns them exactly. A negative value is not a stricter zero;
/// it is a rule under which no two annotations are ever in the same row.
pub const MIN_TAB_ROW_TOLERANCE: f64 = 0.0;
/// Highest accepted `tab_row_tolerance`.
///
/// 72 points is one inch. Past that a "row" is deeper than any plausible run
/// of form fields, and the grouping stops being a tolerance on *same row*
/// and becomes a statement that the page has one row. Public for the same
/// reason as [`DEFAULT_TAB_ROW_TOLERANCE`].
pub const MAX_TAB_ROW_TOLERANCE: f64 = 72.0;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod probe_race_tests {
    use super::store::directory_is_writable;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Concurrent probes of ONE writable directory must all answer true.
    ///
    /// Reported by the `pdfcer-gui` session with a measured reproduction: the
    /// probe used a fixed filename, so one caller's `remove_file` raced
    /// another's `write` and the function answered `false` for a writable
    /// directory — **1,223 of 16,000 calls, ~7.6 %**.
    ///
    /// Thread and iteration counts mirror that reproduction closely enough to
    /// hit the same interleaving; at their rate 8 x 1,000 would expect ~600
    /// failures before the fix. **Zero** is asserted rather than "few", because
    /// unique names make the collision impossible by construction rather than
    /// merely unlikely.
    #[test]
    fn concurrent_probes_never_call_a_writable_directory_unwritable() {
        let dir = std::env::temp_dir().join(format!("pdfcer-probe-race-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");

        let bad = Arc::new(AtomicUsize::new(0));
        std::thread::scope(|s| {
            for _ in 0..8 {
                let dir = dir.clone();
                let bad = Arc::clone(&bad);
                s.spawn(move || {
                    for _ in 0..1000 {
                        if !directory_is_writable(&dir) {
                            bad.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                });
            }
        });

        let bad = bad.load(Ordering::Relaxed);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            bad, 0,
            "{bad} of 8000 probes called a WRITABLE directory unwritable. In production this does not error -- it silently relocates settings, layout and the recent list out of the portable userdata/ directory."
        );
    }

    /// The probe cleans up after itself.
    ///
    /// Unique names make a leftover harmless, but 8,000 of them would be a
    /// different defect. Asserted separately so "unique" cannot be satisfied by
    /// "never deleted".
    #[test]
    fn probing_leaves_no_files_behind() {
        let dir = std::env::temp_dir().join(format!("pdfcer-probe-litter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        for _ in 0..50 {
            assert!(directory_is_writable(&dir));
        }
        let leftovers: Vec<String> = std::fs::read_dir(&dir)
            .expect("readable")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains("write-probe"))
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            leftovers.is_empty(),
            "probe files left behind: {leftovers:?}"
        );
    }

    /// Every caller in a process gets the SAME store, by construction.
    ///
    /// The reported defect's sharpest symptom was two callers in one process
    /// disagreeing — the layout store resolving `Portable` while the recent
    /// list resolved `PlatformFallback`. The probe fix makes that unlikely;
    /// the `OnceLock` makes it impossible, which is the property actually
    /// wanted. Hammered from threads because that is where the disagreement
    /// arose.
    #[test]
    fn every_caller_in_a_process_resolves_the_same_store() {
        let first = super::resolve_store();
        let all_same = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        std::thread::scope(|s| {
            for _ in 0..8 {
                let first = first.clone();
                let all_same = std::sync::Arc::clone(&all_same);
                s.spawn(move || {
                    for _ in 0..200 {
                        let got = super::resolve_store();
                        if got.kind != first.kind || got.path != first.path {
                            all_same.store(false, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        assert!(
            all_same.load(std::sync::atomic::Ordering::Relaxed),
            "two callers in one process resolved DIFFERENT stores — this is the defect that put the layout file and the recent-file list in different directories"
        );
    }

    /// An unwritable directory is still reported unwritable.
    ///
    /// The fix must not turn the function into one that always says yes --
    /// which is the cheapest way to make the race test pass and would be
    /// strictly worse than the bug.
    #[test]
    fn a_path_that_cannot_be_a_directory_is_still_refused() {
        let file = std::env::temp_dir().join(format!("pdfcer-probe-file-{}", std::process::id()));
        std::fs::write(&file, b"x").expect("write");
        // A FILE, not a directory: create_dir_all must fail on it.
        let answer = directory_is_writable(&file);
        let _ = std::fs::remove_file(&file);
        assert!(!answer, "a regular file is not a writable directory");
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::float_cmp
)]
mod tests {
    use super::*;

    #[test]
    fn no_default_is_restated_in_this_module() {
        // A regression guard against someone "simplifying" the manual
        // Default impl back to a hard-coded number. Every default must
        // come from the type that owns the behaviour, or "the default"
        // starts meaning two things depending on whether a settings file
        // happens to exist.
        let engine = pdfcer_text::text_extract::ExtractOptions::default();
        assert!((Settings::default().word_gap_ratio - engine.word_gap_ratio).abs() < f32::EPSILON);
        assert_eq!(Settings::default().separations, SeparationPolicy::default());
        assert_eq!(Settings::default().cmyk_intent, CmykIntent::default());

        // The ambiguity-register settings whose value is carried by an
        // option struct elsewhere in the crate: the same rule applies, and
        // the assertion is what stops the two drifting.
        assert_eq!(
            Settings::default().unmappable_code,
            engine.unmappable_code,
            "the extraction engine owns the sentinel default"
        );
        assert_eq!(
            Settings::default().actual_text,
            engine.actual_text,
            "the extraction engine owns the /ActualText precedence default"
        );
        let writer = pdfcer_model::writer::SaveOptions::default();
        assert_eq!(Settings::default().xref_entry_eol, writer.xref_entry_eol);
        assert_eq!(Settings::default().trailing_eol, writer.trailing_eol);
        assert_eq!(
            Settings::default().edited_stream_compression,
            writer.edited_stream_compression
        );

        // And the ones whose only home is the enum itself.
        assert_eq!(Settings::default().mask_resample, MaskResample::default());
        assert_eq!(Settings::default().image_minify, MinifyFilter::default());
        assert_eq!(
            Settings::default().cmyk_jpeg_polarity,
            CmykJpegPolarity::default()
        );
        assert_eq!(
            Settings::default().missing_as,
            MissingAppearanceState::default()
        );
        assert_eq!(Settings::default().free_text_c, FreeTextC::default());
    }

    #[test]
    fn every_shipped_default_is_the_behaviour_that_shipped_before_the_setting() {
        // R169 says a shipped default is "the best guess of what is usually
        // followed", and for every entry the ambiguity register triaged out
        // of already-shipped code that guess is, by construction, WHAT
        // PDFCER ALREADY DID. This test is the guard against a later session
        // flipping one of them on its own authority: adding the knob must
        // not change a single observable behaviour, so each default is
        // pinned to the variant the pre-settings code hard-coded.
        let d = Settings::default();
        assert_eq!(d.mask_resample, MaskResample::Nearest, "mask.rs was NN");
        // EXCEPTION: `image_minify` moves on operator comparisons with
        // Acrobat, recorded in `MinifyFilter`'s docs (decision log). A
        // session may not move it on its own reasoning.
        assert_eq!(
            d.image_minify,
            MinifyFilter::AreaAverage,
            "operator viewer comparisons vs Acrobat; see MinifyFilter's docs"
        );
        assert_eq!(
            d.cmyk_jpeg_polarity,
            CmykJpegPolarity::NeverInvert,
            "R29: pdfcer never inverted"
        );
        assert_eq!(
            d.unmappable_code,
            UnmappableCode::ReplacementChar,
            "the ladder's rung 4 emitted U+FFFD"
        );
        assert_eq!(
            d.actual_text,
            ActualTextPrecedence::Always,
            "/ActualText always won"
        );
        assert_eq!(
            d.missing_as,
            MissingAppearanceState::PaintNothing,
            "a multi-entry /N with no /AS painted nothing"
        );
        // THE ONE DELIBERATE EXCEPTION, and it is an operator ruling, not
        // a later session flipping a default on its own authority — which
        // is the thing this test exists to prevent.
        //
        // Ken, 2026-08-08: "change the shipped default so that we match
        // the file's existing 2-byte EOL." The register had recommended
        // exactly that and said the shipped fixed `SP LF` was "arguably
        // wrong on pdfcer's own invariant": a full rewrite of a `CR LF`
        // file changes two bytes in every entry of a document nobody
        // edited, which is the diff rule 3 exists to prevent.
        //
        // The guarantee this test protects is NOT broken by that, and the
        // distinction is worth being precise about. `MatchSource` on an
        // `SP LF` source resolves to `SP LF` — so for every file pdfcer
        // previously round-tripped byte-identically it still does. What
        // changed is the answer for files pdfcer was previously getting
        // WRONG. Pinned from both sides: the resolution below, and
        // `tests/xref_eol.rs::a_full_rewrite_keeps_the_files_own_entry_eol`.
        assert_eq!(
            d.xref_entry_eol,
            XrefEntryEol::MatchSource,
            "operator ruling 2026-08-08: the default matches the source file"
        );
        assert_eq!(
            XrefEntryEol::MatchSource.resolve(b""),
            XrefEntryEol::SpaceLf,
            "with nothing to match, the answer is still what xref_out.rs always emitted"
        );
        assert_eq!(
            d.trailing_eol,
            TrailingEol::Lf,
            "xref_out.rs emitted an LF after %%EOF"
        );
    }

    #[test]
    fn an_empty_file_yields_defaults_quietly() {
        let mut notes = Vec::new();
        let settings = Settings::parse("", &mut notes);
        assert_eq!(settings, Settings::default());
        assert!(notes.is_empty());
    }

    #[test]
    fn comments_and_blank_lines_are_not_content() {
        let mut notes = Vec::new();
        let settings = Settings::parse("# a comment\n\n   \n\t# indented\n", &mut notes);
        assert_eq!(settings, Settings::default());
        assert!(notes.is_empty(), "no note for a file of pure commentary");
    }

    #[test]
    fn every_setting_round_trips_through_the_file() {
        // The test that keeps `write_to_string` and `apply` from drifting:
        // a setting that can be written but not read back is a setting
        // that silently resets on the next launch.
        //
        // Every field is set to a value that is NOT its default, so a key
        // that `write_to_string` forgot cannot pass by accidentally
        // matching the default on the way back in.
        let written = Settings {
            separations: SeparationPolicy::Discard,
            // Was `Calibrated`, WHICH IS THE DEFAULT -- so this one field
            // broke the discipline the comment above states, and if
            // `write_to_string` had forgotten `cmyk_intent` entirely this
            // test would have passed. Found 2026-08-30 while adding
            // `style_policy` below. `NeutralBlack` is the non-default.
            cmyk_intent: CmykIntent::NeutralBlack,
            // NOT the default (`Auto`), same reason.
            style_policy: StylePolicy::Refuse,
            // NOT the default (`Off`), per the round-trip discipline.
            acrobat_trust_store: AcrobatTrustStore::AtOwnRisk,
            // NOT the default (`OutputIntentIfSubtractive`) -- see the note
            // above about a value that matches the default proving nothing.
            page_blend_space_source: PageBlendSpaceSource::DeviceNative,
            // NOT the default (`true`), same reason.
            black_point_compensation: false,
            // NOT the default (`false`), same reason.
            preserve_calibrated_cmyk: true,
            // NOT the default (`DeviceCmykOnly` since `Pass 244.0`), same reason.
            overprint_zero_tint_scope: OverprintZeroTintScope::GreyAsKOnly,
            // Non-default, per the discipline the comment above states.
            spot_colorant_device_model: SpotColorantDeviceModel::AlternateSpaceSubstitution,
            // NOT the default (`PerRecord`), same reason.
            mesh_patch_padding: MeshPatchPadding::None,
            word_gap_ratio: 0.35,
            // NOT the default (`false`), same reason.
            word_gap_auto: true,
            // Deliberately NOT the default (0.5): this test exists to catch a
            // field `write_to_string` forgot, and a value equal to the default
            // would pass by accident on the way back in.
            parallel_epsilon_degrees: 1.25,
            mask_resample: MaskResample::BoxAverage,
            image_minify: MinifyFilter::AreaAverage,
            cmyk_jpeg_polarity: CmykJpegPolarity::InvertOnApp14,
            unmappable_code: UnmappableCode::Omit,
            actual_text: ActualTextPrecedence::Glyphs,
            missing_as: MissingAppearanceState::FirstEntry,
            quad_point_order: QuadPointOrder::Counterclockwise,
            // NOT the default (`ArrayOrder`), same reason as every other
            // non-default above.
            widget_tab_tail: WidgetTabTail::RowOrder,
            // NOT the default (1.0), and deliberately fractional so the
            // round trip proves the number survives rather than a token.
            tab_row_tolerance: 2.5,
            xref_entry_eol: XrefEntryEol::CrLf,
            trailing_eol: TrailingEol::None,
            edited_stream_compression: EditedStreamCompression::AsAuthored,
            // NOT the default (`Fill`), same reason.
            free_text_c: FreeTextC::Border,
            // NOT the default (`RichStyleFirst`), same reason.
            rich_style_precedence: RichStylePrecedence::DefaultAppearanceFirst,
            // NOT the default (`None`), and deliberately a value that is a
            // whole number of GiB so the friendly writer's suffix branch is
            // the one exercised — a round trip that only ever went through
            // the bare-integer branch would not prove the suffix parses.
            max_cmyk_buffer_bytes: Some(2 * 1024 * 1024 * 1024),
            // NOT the defaults (`auto`, `off`).
            max_image_memory: Some(3 << 30),
            max_image_pixels: Some(50_000_000),
            render_limits: {
                let mut r = RenderLimitSettings::default();
                r.off = true;
                r.set("max_ps_steps", LimitSetting::At(7));
                r.set("max_page_content", LimitSetting::At(1 << 30));
                r.set("max_coverage", LimitSetting::Unlimited);
                r
            },
            raster_choices: {
                let mut r = RasterChoiceSettings::default();
                r.set("sub_pixel_fill", "coverage").unwrap();
                r
            },
            // A token core does NOT know, on purpose: this pins that the
            // round trip preserves whatever the shell wrote rather than
            // normalising it to something core recognises — which is the
            // whole point of storing it opaquely.
            theme: "dark".to_owned(),
        };
        assert_ne!(
            written,
            Settings::default(),
            "the round-trip fixture must not be the default settings"
        );
        let mut notes = Vec::new();
        let read = Settings::parse(&written.write_to_string(), &mut notes);
        assert_eq!(read, written);
        assert!(notes.is_empty(), "pdfcer's own output must parse cleanly");
    }

    #[test]
    fn the_default_settings_round_trip_too() {
        let mut notes = Vec::new();
        let read = Settings::parse(&Settings::default().write_to_string(), &mut notes);
        assert_eq!(read, Settings::default());
        assert!(notes.is_empty());
    }

    #[test]
    fn one_bad_value_does_not_discard_the_good_ones() {
        // The whole reason this is not a serde derive.
        let mut notes = Vec::new();
        let settings = Settings::parse(
            "separations = discard\ncmyk_intent = purple\nword_gap_ratio = 0.4\n",
            &mut notes,
        );
        assert_eq!(settings.separations, SeparationPolicy::Discard);
        assert_eq!(
            settings.cmyk_intent,
            CmykIntent::default(),
            "an unreadable value falls back to the default, whatever it currently is"
        );
        assert!((settings.word_gap_ratio - 0.4).abs() < f32::EPSILON);
        assert_eq!(
            notes,
            vec![SettingNote::BadValue {
                key: "cmyk_intent".to_owned(),
                value: "purple".to_owned(),
                line: 2,
                using: cmyk_token(CmykIntent::default()).to_owned(),
            }]
        );
    }

    #[test]
    fn an_unknown_key_is_reported_at_its_line_and_nothing_else_breaks() {
        let mut notes = Vec::new();
        let settings = Settings::parse("ribbon_layout = wide\nseparations = refuse\n", &mut notes);
        assert_eq!(settings.separations, SeparationPolicy::Refuse);
        assert_eq!(
            notes,
            vec![SettingNote::UnknownKey {
                key: "ribbon_layout".to_owned(),
                line: 1,
            }]
        );
    }

    #[test]
    fn a_line_with_no_equals_is_malformed_and_skipped() {
        let mut notes = Vec::new();
        let settings = Settings::parse("this is not a setting\nseparations = refuse\n", &mut notes);
        assert_eq!(settings.separations, SeparationPolicy::Refuse);
        assert_eq!(notes, vec![SettingNote::Malformed { line: 1 }]);
    }

    #[test]
    fn an_out_of_range_number_is_clamped_and_said_so() {
        let mut notes = Vec::new();
        let settings = Settings::parse("word_gap_ratio = 99\n", &mut notes);
        assert!((settings.word_gap_ratio - MAX_WORD_GAP_RATIO).abs() < f32::EPSILON);
        assert_eq!(
            notes,
            vec![SettingNote::Clamped {
                key: "word_gap_ratio".to_owned(),
                value: "99".to_owned(),
                line: 1,
                using: MAX_WORD_GAP_RATIO.to_string(),
            }]
        );
    }

    #[test]
    fn a_byte_size_is_accepted_in_every_form_an_operator_would_write_it() {
        // 256 MiB, written six ways. All six must mean the same number —
        // the point of accepting more than one spelling is that the
        // operator never has to guess which one the file wants, and that
        // guarantee is only real if it is tested.
        const EXPECT: usize = 256 * 1024 * 1024;
        for text in [
            "268435456",
            "256mib",
            "256 MiB",
            "256mb",
            "256MB",
            "0.25gb",
            "268435456b",
        ] {
            let mut notes = Vec::new();
            let settings =
                Settings::parse(&format!("max_cmyk_buffer_bytes = {text}\n"), &mut notes);
            assert_eq!(
                settings.max_cmyk_buffer_bytes,
                Some(EXPECT),
                "{text:?} should mean 256 MiB"
            );
            assert!(notes.is_empty(), "{text:?} should parse cleanly");
        }
    }

    #[test]
    fn an_unreadable_byte_size_falls_back_rather_than_becoming_zero() {
        // The failure worth naming: a size that silently became `Some(0)`
        // would turn "I typed something wrong" into "never composite in
        // ink", which looks like a rendering regression rather than a typo.
        // Zero itself is legal and IS that instruction, said deliberately.
        for text in ["-1", "lots", "", "8gx", "NaN", "1e400gib"] {
            let mut notes = Vec::new();
            let settings =
                Settings::parse(&format!("max_cmyk_buffer_bytes = {text}\n"), &mut notes);
            assert_eq!(
                settings.max_cmyk_buffer_bytes, None,
                "{text:?} must fall back to the default"
            );
            assert_eq!(notes.len(), 1, "{text:?} must be reported, not swallowed");
        }
        let mut notes = Vec::new();
        let settings = Settings::parse("max_cmyk_buffer_bytes = 0\n", &mut notes);
        assert_eq!(settings.max_cmyk_buffer_bytes, Some(0));
        assert!(notes.is_empty());
    }

    #[test]
    fn every_byte_size_round_trips_through_the_friendly_writer() {
        // `format_byte_size` is allowed to be friendly and is NOT allowed
        // to be lossy: a writer that rounded 1.5 GiB to "1gib" would edit
        // the operator's setting every time pdfcer saved the file, which is
        // indistinguishable from pdfcer ignoring it.
        for bytes in [
            None,
            Some(0),
            Some(1),
            Some(1023),
            Some(256 * 1024 * 1024),
            Some(3 * 1024 * 1024 * 1024 / 2),
            Some(5 * 1024 * 1024 * 1024),
            Some(usize::from(u16::MAX) * 7919),
        ] {
            let text = format_byte_size(bytes);
            assert_eq!(parse_byte_size(&text), Ok(bytes), "wrote {text:?}");
        }
    }

    #[test]
    fn a_non_finite_number_is_a_bad_value_not_a_clamp() {
        // `NaN.clamp(..)` and `inf.clamp(..)` do not do what a reader
        // expects, so they are rejected before the clamp rather than
        // silently becoming a bound.
        for text in ["word_gap_ratio = NaN\n", "word_gap_ratio = inf\n"] {
            let mut notes = Vec::new();
            let settings = Settings::parse(text, &mut notes);
            assert_eq!(settings.word_gap_ratio, Settings::default().word_gap_ratio);
            assert!(matches!(notes.as_slice(), [SettingNote::BadValue { .. }]));
        }
    }

    #[test]
    fn the_last_duplicate_wins_and_the_duplication_is_reported() {
        let mut notes = Vec::new();
        let settings = Settings::parse("separations = discard\nseparations = refuse\n", &mut notes);
        assert_eq!(settings.separations, SeparationPolicy::Refuse, "last wins");
        assert_eq!(
            notes,
            vec![SettingNote::Duplicate {
                key: "separations".to_owned(),
                line: 2,
            }]
        );
    }

    #[test]
    fn whitespace_around_keys_and_values_is_not_significant() {
        let mut notes = Vec::new();
        let settings = Settings::parse("   separations   =   refuse   \n", &mut notes);
        assert_eq!(settings.separations, SeparationPolicy::Refuse);
        assert!(notes.is_empty());
    }

    #[test]
    fn a_missing_file_is_silent_but_a_present_one_is_flagged_as_existing() {
        let dir = std::env::temp_dir().join(format!("pdfcer-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let location = store_in(&dir);

        let (settings, report) = Settings::load(location.clone());
        assert_eq!(settings, Settings::default());
        assert!(!report.existed, "a first run has no file");
        assert!(report.is_quiet(), "and a first run is not a fault");

        let written = Settings {
            cmyk_intent: CmykIntent::Calibrated,
            ..Settings::default()
        };
        written.save(&location).expect("save must succeed");
        let (reloaded, report) = Settings::load(location);
        assert_eq!(reloaded, written);
        assert!(report.existed);
        assert!(report.is_quiet());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_stated_at_its_default_is_distinguishable_from_an_absent_one() {
        let dir = std::env::temp_dir().join(format!("pdfcer-stated-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let location = store_in(&dir);
        let path = location.path.clone().expect("a path");
        let default_token = cmyk_token(Settings::default().cmyk_intent);

        std::fs::write(&path, "separations = refuse\n").expect("write");
        let (absent, report) = Settings::load(location.clone());
        assert!(!report.was_stated("cmyk_intent"), "absent is not stated");
        assert!(report.was_stated("separations"));

        std::fs::write(&path, format!("cmyk_intent = {default_token}\n")).expect("write");
        let (stated, report) = Settings::load(location);
        assert_eq!(
            absent.cmyk_intent, stated.cmyk_intent,
            "same value both ways"
        );
        assert!(report.was_stated("cmyk_intent"), "stated at the default");
        assert!(!report.was_stated("separations"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_value_that_took_counts_as_stated() {
        let mut notes = Vec::new();
        let mut stated = BTreeSet::new();
        Settings::parse_stating(
            "cmyk_intent = purple\nword_gap_ratio = 99\nribbon_layout = wide\n\
             separations = refuse\nseparations = nonsense\n",
            &mut notes,
            &mut stated,
        );
        assert!(!stated.contains("cmyk_intent"), "a bad value was defaulted");
        assert!(
            stated.contains("word_gap_ratio"),
            "a clamped value is the operator's"
        );
        assert!(
            !stated.contains("ribbon_layout"),
            "an unknown key is not a setting"
        );
        assert!(
            stated.contains("separations"),
            "a bad duplicate leaves the earlier good value in force"
        );
    }

    #[test]
    fn saving_without_a_location_is_a_named_refusal() {
        let nowhere = StoreLocation {
            path: None,
            kind: StoreKind::None,
        };
        assert_eq!(
            Settings::default().save(&nowhere),
            Err(SaveError::NoWritableLocation)
        );
    }

    #[test]
    fn every_line_of_the_written_file_is_a_comment_a_setting_or_a_blank() {
        // WHY THIS EXISTS, AND IT IS NOT HYPOTHETICAL.
        //
        // The file's comment block is one enormous Rust string literal held
        // together by `\n\` line continuations. Lose one backslash and the
        // literal STILL COMPILES, still round-trips, still passes every
        // other test here — and emits a stray blank line plus thirteen
        // spaces of source indentation into a file pdfcer writes onto the
        // operator's own disk. That happened on 2026-08-26, inside the very
        // commit whose purpose was correcting this paragraph, and it was
        // caught by a reading agent rather than by anything mechanical:
        // `check-string-gaps.sh` looks for a run of spaces INSIDE a
        // sentence, and this defect puts the run at the START of a line,
        // where that gate cannot see it.
        //
        // So the assertion is on the OUTPUT, not on the source. Every line
        // pdfcer writes must be a comment, a `key = value`, or empty —
        // which is exactly what `parse` demands of an operator, and there
        // is no reason pdfcer's own output should be held to a looser
        // standard than the file it will read back.
        let text = Settings::default().write_to_string();
        for (index, line) in text.lines().enumerate() {
            let n = index + 1;
            assert!(
                line.is_empty() || line.starts_with('#') || line.contains(" = "),
                "line {n} of the written file is neither comment, setting nor blank: {line:?}"
            );
            assert_eq!(
                line.trim_end(),
                line,
                "line {n} has trailing whitespace: {line:?}"
            );
            assert_eq!(
                line.trim_start(),
                line,
                "line {n} is INDENTED, which means a `\\n\\` continuation lost \
                 its backslash and leaked the source's own indentation: {line:?}"
            );
        }
        // A blank line separates settings; two in a row means a continuation
        // emitted an extra newline, which is the other half of the same
        // defect and is invisible to the per-line checks above.
        assert!(
            !text.contains("\n\n\n"),
            "the written file has a doubled blank line — a `\\n\\` continuation \
             emitted a raw newline as well as its escape"
        );
    }

    #[test]
    fn the_written_file_names_every_legal_value_of_every_key() {
        // The file is meant to be hand-edited, so a key whose alternatives
        // are undiscoverable from the file itself is a key the operator
        // can only change by reading source.
        let text = Settings::default().write_to_string();
        for token in [
            "repair",
            "discard",
            "refuse",
            "calibrated",
            "neutral_black",
            "nearest",
            "box_average",
            "bilinear",
            "point_sample",
            "smooth",
            "area_average",
            "never_invert",
            "invert_on_app14",
            "replacement_char",
            "question_mark",
            "omit",
            "always",
            "tagged_only",
            "glyphs",
            "paint_nothing",
            "first_entry",
            "off_else_nothing",
            "space_lf",
            "space_cr",
            "cr_lf",
            "lf",
            "none",
        ] {
            assert!(
                text.contains(token),
                "{token} is not documented in the file"
            );
        }
        assert!(
            text.contains("KEEP THIS FOLDER"),
            "R15's update instruction must be in the file the update would destroy"
        );
    }
}
