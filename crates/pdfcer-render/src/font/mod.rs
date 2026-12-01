//! # Font machinery for text rendering (decision 004)
//!
//! The `FontEnvironment` seam (004 §6.3) plus the submodules that
//! enact rules R17–R22: [`bundled`] (the 14 Foxit substitute faces,
//! provenance in `assets/fonts/PROVENANCE.md`), [`program`] (embedded
//! font-program parsing via skrifa — the ONE parser, R21), and
//! [`select`] (BaseFont-name / descriptor-driven substitute choice).
//!
//! ## The seam's contract (R19 — deterministic by default)
//!
//! `pdfcer-render` never discovers, opens, or reads a font from the
//! filesystem, environment, or OS. Its default [`FontEnvironment`] is
//! the bundled 14 and nothing else: same input → same pixels on every
//! machine, in the CLI, and in the WASM fork. Additional faces arrive
//! only through this API, supplied by the shell (`pdfce-gui` /
//! `pdfcer` own any system-font discovery). No `cfg(target_os)`
//! appears anywhere in this crate (decision 003 R10).

/// Appending installed-face glyphs to an embedded TrueType subset
/// (decision 173).
pub(crate) mod augment;
pub use augment::InstalledFaceAugmenter;
/// Installed faces for the replacement-face ladder (decision 178).
mod face_catalog;
mod installed_faces;
mod xfa_faces;
pub use face_catalog::FaceCatalog;
pub use installed_faces::InstalledFaces;
pub use xfa_faces::xfa_fonts;
pub mod bundled;
pub mod coredata;
pub mod embedded_glyphs;
pub mod program;
/// Cutting an embedded TrueType program to the glyphs a document draws.
pub mod resubset;
pub mod select;
/// The sfnt container: table directory, checksums, assembly.
pub(crate) mod sfnt;
/// Donor-face subsetting for FF-C (Pass 21.x, decision 021). Produces the
/// plain-data `FontEmbedPlan` that `pdfcer-core::font_embed` emits from.
pub mod subset;
/// Type 1 → bare CFF, so SVG export can keep Type 1 text (G033).
pub(crate) mod type1_cff;
/// Web-loadable sfnt subsets for SVG `<text>` export (G033).
pub(crate) mod webfont;

// The annotation scope lives in `crate::annot` — beside the markup
// classification it selects over and the walk that enforces it — rather
// than here, so the sourced Table 169 partition and the type that consumes
// it cannot drift apart across two files.
use crate::annot::AnnotationScope;
use pdfcer_core::image_codec::peak::DecodeLimits;
use pdfcer_core::settings::{
    CmykIntent, CmykJpegPolarity, MagnifyFilter, MaskResample, MinifyFilter, MissingAppearanceState,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Shared, immutable font-program bytes.
///
/// `Arc`-backed so a face parsed once can be shared across pages and
/// threads without copying. The renderer never *obtains* bytes — it
/// only ever receives them (R19).
#[derive(Clone)]
pub struct FontData(Arc<dyn AsRef<[u8]> + Send + Sync>);

impl FontData {
    /// Wrap owned bytes.
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Arc::new(bytes))
    }

    /// Wrap a static slice (the bundled faces — zero-copy).
    #[must_use]
    pub fn from_static(bytes: &'static [u8]) -> Self {
        Self(Arc::new(bytes))
    }

    /// The raw bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        (*self.0).as_ref()
    }
}

impl std::fmt::Debug for FontData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FontData({} bytes)", self.bytes().len())
    }
}

/// Which substitute a document font falls back to when it carries no
/// embedded program: the twelve Latin standard-14 slots plus Symbol
/// and ZapfDingbats (§9.8.1 Table 123 `Flags` drive the non-std-14
/// classification in [`select`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FallbackKey {
    /// Helvetica slot (sans-serif regular).
    Sans,
    /// Helvetica-Bold.
    SansBold,
    /// Helvetica-Oblique.
    SansItalic,
    /// Helvetica-BoldOblique.
    SansBoldItalic,
    /// Times-Roman.
    Serif,
    /// Times-Bold.
    SerifBold,
    /// Times-Italic.
    SerifItalic,
    /// Times-BoldItalic.
    SerifBoldItalic,
    /// Courier.
    Fixed,
    /// Courier-Bold.
    FixedBold,
    /// Courier-Oblique.
    FixedItalic,
    /// Courier-BoldOblique.
    FixedBoldItalic,
    /// Symbol.
    Symbol,
    /// ZapfDingbats.
    Dingbats,
}

/// The provenance of the glyphs a document font paints — the three
/// trust levels of decision 012 (rule R63), replacing the earlier
/// two-state `substituted: bool`.
///
/// The distinction is operator-facing, not cosmetic: a bundled
/// substitute is *pdfcer's* plausible Base-14 shape, while a supplied
/// face is *the operator's own* deliberate choice. Both are still
/// substitutes — neither is the document's embedded program — and a
/// supplied glyph is **never** presented as embedded, nor a bundled one
/// as supplied. The decision-004 §3.6 fact holds for all three:
/// positions come from the PDF's own `/Widths`, so a supplied face
/// improves *shapes*, not *layout*.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlyphSource {
    /// The document's own embedded font program (exact letterforms).
    Embedded,
    /// A bundled Foxit Base-14 substitute face selected by name /
    /// descriptor (plausible, but pdfcer's shapes — decision 004 §4.2).
    Bundled,
    /// An operator-supplied face, matched by name through the
    /// [`FontEnvironment::named`] seam the shell filled from a font
    /// folder (decision 012 — the operator's own shapes).
    Supplied,
}

impl GlyphSource {
    /// Whether this source is a substitute (bundled or supplied) rather
    /// than the document's own embedded program — i.e. whether R20/R63
    /// disclosure applies at all.
    #[must_use]
    pub fn is_substitute(self) -> bool {
        matches!(self, Self::Bundled | Self::Supplied)
    }
}

/// The set of faces available to the renderer.
///
/// `Default` == [`FontEnvironment::bundled`]: the 14 Foxit faces and
/// nothing else (R19). The shell may layer overrides on top.
#[derive(Debug, Clone)]
pub struct FontEnvironment {
    fallbacks: HashMap<FallbackKey, FontData>,
    named: HashMap<String, FontData>,
}

impl FontEnvironment {
    /// The bundled standard-14 substitutes. Infallible, no I/O.
    #[must_use]
    pub fn bundled() -> Self {
        Self {
            fallbacks: bundled::faces(),
            named: HashMap::new(),
        }
    }

    /// Replace a fallback slot with a caller-supplied face.
    pub fn insert_fallback(&mut self, key: FallbackKey, data: FontData) {
        self.fallbacks.insert(key, data);
    }

    /// Offer a face by `BaseFont` name (e.g. a system CJK face the
    /// shell discovered), consulted before the descriptor-derived
    /// fallback.
    pub fn insert_named(&mut self, base_font: &str, data: FontData) {
        self.named.insert(base_font.to_owned(), data);
    }

    /// The face for a fallback slot (always present in a bundled or
    /// bundled-derived environment).
    #[must_use]
    pub fn fallback(&self, key: FallbackKey) -> Option<&FontData> {
        self.fallbacks.get(&key)
    }

    /// A shell-supplied face for an exact `BaseFont` name, if any.
    #[must_use]
    pub fn named(&self, base_font: &str) -> Option<&FontData> {
        self.named.get(base_font)
    }

    /// Every shell-supplied face name, **sorted**, for a shell that needs to
    /// OFFER them rather than merely resolve one.
    ///
    /// # Why this exists
    ///
    /// [`Self::named`] answers "do you have this face?", which is all the
    /// renderer ever needs — it is handed a `/BaseFont` name by the document.
    /// A shell building a font picker has the opposite problem: it has no name
    /// to ask about, it needs the list. Before this, `pdfce-gui` could load an
    /// operator's font folder, register every face in it, render with them —
    /// and still not enumerate them, so its Add-Text font list was frozen at
    /// the fourteen Standard-14 faces and the GUI could not embed a donor for
    /// non-Latin text even though `pdfcer-core` and `pdfcer` both could
    /// (Pass 21.0's never-started GUI slice).
    ///
    /// # Why sorted, and why owned `&str`s in a `Vec`
    ///
    /// The backing store is a `HashMap`, whose iteration order varies run to
    /// run. An unsorted list would reshuffle a font picker between launches,
    /// and — worse for this project — would make a scripted GUI run
    /// non-reproducible, which is exactly what `tools/gui-drive.ps1` depends
    /// on. A `Vec` rather than an `impl Iterator` because the sort has to
    /// materialise it anyway, so an iterator return would only hide that cost
    /// without avoiding it.
    #[must_use]
    pub fn named_faces(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.named.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// Strip a §9.6.4 subset tag (`ABCDEF+Helvetica` → `Helvetica`) for a
    /// name lookup: exactly six uppercase letters then `+`; anything else is
    /// returned unchanged.
    ///
    /// Hoisted here (Pass 14.3 UI spec §7) so the CLI (`pdfcer`) and the
    /// GUI (`pdfce-gui`) share ONE copy of the Bundled-vs-Supplied name
    /// normalization rather than each carrying a private, drift-prone regex.
    /// `FontEnvironment` already owns the registry the classification
    /// consults, so it is the natural home — and it keeps `pdfcer-render`
    /// GUI-dependency-free (the load-bearing separation, `ARCHITECTURE.md`
    /// §3), which a `pdfce-gui`-side helper would not.
    #[must_use]
    pub fn subset_stem(base_font: &str) -> &str {
        match base_font.split_once('+') {
            Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => {
                rest
            }
            _ => base_font,
        }
    }

    /// Classify a **non-embedded** run's `base_font` into the operator-facing
    /// [`GlyphSource::Supplied`] vs [`GlyphSource::Bundled`] trust level: it
    /// is `Supplied` when this environment has a shell-registered
    /// [`Self::named`] face for the name (matched by its subset-stripped stem
    /// or exactly), else `Bundled` (a plausible pdfcer Base-14 substitute).
    ///
    /// This is the ONE copy of the refinement decision-012's shell applies on
    /// top of `pdfcer-core`'s Embedded/NonEmbedded report (Pass 14.1 judgment
    /// call #1): core reports Embedded/NonEmbedded only; the shell — CLI and
    /// GUI alike — refines NonEmbedded here. It returns `Supplied`/`Bundled`
    /// only; an Embedded run never reaches this (the caller already knows it
    /// is [`GlyphSource::Embedded`]). Either way it is a SHAPE-only
    /// distinction: positions still come from the PDF's own `/Widths`
    /// (decision 004 §3.6).
    #[must_use]
    pub fn classify_nonembedded(&self, base_font: &str) -> GlyphSource {
        if self.named(Self::subset_stem(base_font)).is_some() || self.named(base_font).is_some() {
            GlyphSource::Supplied
        } else {
            GlyphSource::Bundled
        }
    }

    /// Resolve a document's `/BaseFont` to a face that could be **embedded**
    /// into the file for it (Pass 67.0 phase E).
    ///
    /// # Why this lives here and not in either shell
    ///
    /// `pdfcer-core` decides what may lawfully be written into a font
    /// dictionary; it must never learn what fonts a machine has (project
    /// rule 2 — the GUI-core separation is what keeps the WASM fork a
    /// shell-crate swap). So the name→bytes step is the shell's. But BOTH
    /// shells need it and they must not disagree, so it lives on the type
    /// that already owns the registry — the same argument that put
    /// [`Self::subset_stem`] and [`Self::classify_nonembedded`] here rather
    /// than in `pdfce-gui`.
    ///
    /// # The ladder, in order, and why each rung is where it is
    ///
    /// | Rung | Match | Reported as |
    /// |---|---|---|
    /// | 1 | a registered face whose name is the `/BaseFont` verbatim | `Exact` |
    /// | 2 | a registered face whose name is the `/BaseFont` with its §9.6.4 subset tag stripped | `Exact` |
    /// | 3 | a registered face named by [`select::candidate_names`] for the standard-14 slot the name denotes | `Alias` |
    /// | 4 | pdfcer's own bundled substitute for that slot, if `allow_bundled` | `Bundled` |
    ///
    /// Rungs 1 and 2 are both `Exact` because a subset tag is a statement
    /// about the *program that used to be here*, not about the face: after
    /// [`Self::subset_stem`], `ABCDEF+Arial` and `Arial` name the same face,
    /// and calling the match inexact would misreport it.
    ///
    /// Rung 4 is opt-in rather than automatic. The bundled faces are
    /// BSD-3-Clause (pdfium's Foxit-origin set, see
    /// `THIRD_PARTY_LICENSES.md`), and **embedding one puts it inside a
    /// document the operator then distributes** — a different act from using
    /// it to draw pixels on their own screen, and one that carries the
    /// licence's attribution condition with it. Whether to accept that is
    /// the operator's decision, so the shells expose it as a flag and never
    /// take it silently.
    ///
    /// # What this does NOT do
    ///
    /// It does not read a `/FontDescriptor`. [`select::by_descriptor`]
    /// classifies an unrecognised name by its Table 123 flags, which is
    /// exactly right for *rendering* — any plausible face beats a blank —
    /// and wrong for embedding, where the result is written into the
    /// document permanently. A font pdfcer cannot name is a font pdfcer
    /// reports as unresolved.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_render::{FontData, FontEnvironment};
    /// use pdfcer_render::font::EmbedMatch;
    ///
    /// let mut env = FontEnvironment::bundled();
    /// env.insert_named("ArialMT", FontData::new(vec![0u8; 4]));
    ///
    /// // The document says `Helvetica`; the folder has Arial.
    /// let hit = env.resolve_for_embedding("Helvetica", false).expect("alias");
    /// assert_eq!(hit.quality, EmbedMatch::Alias);
    /// assert_eq!(hit.face_name, "ArialMT");
    ///
    /// // A subset tag does not make the match inexact.
    /// let hit = env.resolve_for_embedding("ABCDEF+ArialMT", false).expect("exact");
    /// assert_eq!(hit.quality, EmbedMatch::Exact);
    ///
    /// // Nothing answers to this, and the bundled faces are not offered.
    /// assert!(env.resolve_for_embedding("Wingdings", false).is_none());
    /// ```
    #[must_use]
    pub fn resolve_for_embedding(
        &self,
        base_font: &str,
        allow_bundled: bool,
    ) -> Option<EmbedDonor<'_>> {
        if let Some(data) = self.named(base_font) {
            return Some(EmbedDonor {
                data,
                face_name: base_font.to_owned(),
                quality: EmbedMatch::Exact,
            });
        }
        let stem = Self::subset_stem(base_font);
        if let Some(data) = self.named(stem) {
            return Some(EmbedDonor {
                data,
                face_name: stem.to_owned(),
                quality: EmbedMatch::Exact,
            });
        }
        let key = select::by_name(base_font)?;
        for candidate in select::candidate_names(key) {
            if let Some(data) = self.named(candidate) {
                return Some(EmbedDonor {
                    data,
                    face_name: (*candidate).to_owned(),
                    quality: EmbedMatch::Alias,
                });
            }
        }
        if !allow_bundled {
            return None;
        }
        let data = self.fallback(key)?;
        Some(EmbedDonor {
            data,
            face_name: bundled::face_name(key).to_owned(),
            quality: EmbedMatch::Bundled,
        })
    }
}

/// How [`FontEnvironment::resolve_for_embedding`] reached a donor.
///
/// The provenance `pdfcer_core::font_embed_missing::FontMatch` mirrors. Two
/// enums rather than one because the crate boundary is load-bearing:
/// `pdfcer-core` must not depend on `pdfcer-render`, so neither can name the
/// other's type, and a shell converts between them in one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EmbedMatch {
    /// The face answers to the name the document spells (with or without a
    /// §9.6.4 subset tag).
    Exact,
    /// The face was reached through a standard-14 family equivalence.
    Alias,
    /// One of pdfcer's own bundled substitute faces.
    Bundled,
}

/// A face a shell may embed for a document font, with the provenance of the
/// match.
#[derive(Debug, Clone)]
pub struct EmbedDonor<'a> {
    /// The program bytes.
    pub data: &'a FontData,
    /// The name the face was matched under — what an operator recognises.
    ///
    /// Owned rather than borrowed: three of the four rungs produce a name
    /// that is not a sub-slice of the input (the registry key, a candidate
    /// from a static table, a bundled face's own label), so a borrow would
    /// have to be `'static` on some rungs and input-lifetimed on others.
    pub face_name: String,
    /// How it was reached.
    pub quality: EmbedMatch,
}

impl Default for FontEnvironment {
    fn default() -> Self {
        Self::bundled()
    }
}

/// Per-render knobs (decision 004 §6.3).
///
/// `#[non_exhaustive]` so later Passes can add image, annotation and
/// overprint options without a breaking change — and so that callers
/// construct it through [`Default`] plus field assignment, which keeps
/// every future addition source-compatible.
///
/// The default is [`FontEnvironment::bundled`] plus **annotations on, every
/// class** ([`AnnotationScope::DocumentAndMarkups`]), which is what makes
/// rendering reproducible on any machine (R19) and matches what a reader
/// shows by default (a document's stamps, markup and form-field appearances
/// are part of the page).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RenderOptions {
    /// The faces available to the renderer. Replace or extend this to
    /// hand the renderer a shell-discovered system face — the renderer
    /// itself never goes looking.
    pub fonts: FontEnvironment,
    /// Whether to paint annotation appearances (`/AP` `/N`) over the page
    /// content at all (Pass 6.0, ISO 32000-1 §12.5). **Default `true`** — a
    /// reader shows annotations. Set `false` to reproduce the pre-6.0
    /// content-only raster (the CLI's `render-page --no-annotations` and
    /// the GUI's annotation-visibility toggle), which keeps the round-trip
    /// raster oracle's self-comparison and any A/B baseline reproducible.
    ///
    /// # This is a MASTER GATE over [`Self::annotation_scope`]
    ///
    /// Two fields now describe annotation painting, and they compose in
    /// exactly one direction: `annotations = false` forces the effective
    /// scope to [`AnnotationScope::ContentOnly`] whatever
    /// [`Self::annotation_scope`] says, and `annotations = true` lets the
    /// scope decide. The composition lives in one place —
    /// [`Self::effective_annotation_scope`] — and every consumer in this
    /// crate reads it from there rather than looking at either field.
    ///
    /// The gate can therefore only ever **subtract**: it cannot cause page
    /// content to disappear (that is [`AnnotationScope::FormFieldsOnly`]'s
    /// doing, and this field suppresses annotations, not content), and it
    /// cannot make an excluded class paint. So the pre-existing meaning of
    /// `with_annotations(false)` — "reproduce the content-only raster" — is
    /// preserved *unconditionally*, which is the property the round-trip
    /// oracle depends on.
    ///
    /// # Why the `bool` was kept rather than replaced
    ///
    /// [`AnnotationScope`] could have absorbed it; `ContentOnly` is
    /// precisely `annotations = false`. It was not absorbed because this
    /// struct's own contract invites `let mut o = RenderOptions::default();
    /// o.annotations = false;` (see the type docs — `#[non_exhaustive]`
    /// means field assignment is the documented way to reach a field), and
    /// deleting a `pub` field a type's documentation tells callers to
    /// assign is a breaking change dressed as a refactor. Keeping it costs
    /// one `match` arm in [`Self::effective_annotation_scope`] and buys
    /// every existing caller — including any this crate cannot see —
    /// compiling and rendering exactly as before.
    pub annotations: bool,
    /// Skip geometry too small to be seen, trading a little fidelity for a
    /// large speed-up at page-fit zoom. **Default `false`.**
    ///
    /// # What it does
    ///
    /// A Form XObject whose transformed `/BBox` is narrower than
    /// `SUBPIXEL_CULL_PX` in BOTH axes is not executed at all, and is
    /// counted on `Diagnostics::subpixel_culled`.
    ///
    /// # Why it is off by default, and why it exists at all
    ///
    /// It is **lossy**. Those forms are not invisible — each contributes
    /// anti-aliased coverage, and hundreds of them contribute a visible
    /// tint. Decision 082 says a render may skip work only where skipping
    /// is EXACT, and a lossy speed-up is the operator's call, so it is
    /// offered rather than taken: `Pass 74.4`'s `/BBox` cull is exact and
    /// always on; this one is neither.
    ///
    /// # Measured, on `tools/gen-scale-demo`
    ///
    /// 342 mitochondria, each a full section of ~2 500 path operators, at
    /// a page-fit zoom where every one is about 1/70th of a pixel across.
    /// All the work, none of the picture:
    ///
    /// | render | time off | time on | pixels differing |
    /// |---|---|---|---|
    /// | whole page, 1.6x | 1 468 ms | **108 ms** | **0** of 1 242 640 |
    ///
    /// And the number that keeps this honest, because "zero" above
    /// would otherwise read as "free". The loss appears as the objects
    /// approach the threshold rather than sitting far below it — same
    /// page, a 1 pt window, ~339 forms dropped each time:
    ///
    /// | scale | pixels differing | worst channel delta |
    /// |---|---|---|
    /// | 20 | 18 of 400 | 16 |
    /// | 35 | 47 of 1 296 | 54 |
    /// | 60 | 82 of 3 600 | **62** — about a quarter of a channel |
    ///
    /// So it is genuinely lossy, the loss is largest exactly where the
    /// speed-up is smallest, and at the zoom where the speed-up is
    /// enormous the loss happens to be nil. That shape is why this is a
    /// switch and not a heuristic.
    ///
    /// # It is DISCLOSED, not silent (rule 4)
    ///
    /// The counter is on the metrics line whether the option is on or
    /// off, so a raster produced this way carries the number of things it
    /// left out. An operator comparing two renders can see which one paid
    /// for its speed and how much.
    pub subpixel_culling: bool,
    /// How strokes are drawn relative to their declared width
    /// ([`StrokeDisplay`], `Pass 254.0`). `Actual` by default; `Hairline`
    /// is the CAD "line weights off" display convention; `Fixed` is the
    /// print "one width for every line" option. A shell sets these for its
    /// canvas or a print job the operator configured; exports keep real
    /// widths.
    ///
    /// # It is DISCLOSED, not silent (rule 4)
    ///
    /// `Diagnostics::strokes_hairlined` counts the strokes the ceiling
    /// actually thinned, and — following
    /// [`Self::subpixel_culling`]'s counter exactly — it is reported
    /// whether or not this field is set, so a raster always carries the
    /// fact that it is not a faithful one. A hairline raster looks like a
    /// CAD drawing rather than like a renderer decision, so the operator
    /// cannot see this one; that is precisely when rule 4 bites.
    pub stroke_display: StrokeDisplay,
    /// Whether shape, clip and image edges are antialiased. Default
    /// [`EdgeAntialiasing::On`]; see that type for when `Off` is right.
    pub edge_antialiasing: EdgeAntialiasing,
    /// Annotations to leave out of this render, by object identity.
    /// **Default empty.**
    ///
    /// For a shell's live preview: re-render the region under a dragged
    /// annotation without it, then draw the preview over that, so an edit
    /// that SHRINKS the annotation shows (a shortened ce dimension extension
    /// line is a sub-segment of the committed one, and would add no ink over
    /// it). A display knob only; the document is not touched.
    ///
    /// An omitted annotation is withheld exactly as an out-of-scope class
    /// is: counted in `Diagnostics::annotations_out_of_scope`, and every
    /// other annotation counter still sees it. An id matching no annotation
    /// on the page is ignored. Identities come from
    /// `pdfcer_core::annot::Annotation::id` or, for a ce dimension,
    /// `DimensionRecord::annot`.
    pub omit_annotations: Vec<pdfcer_core::object::ObjId>,
    /// **Which classes** of annotation to paint when [`Self::annotations`]
    /// permits any — the four-way Acrobat print scope (Document / Document
    /// and Markups / Document and Stamps / Form fields only) plus pdfcer's
    /// own content-only scope. See [`AnnotationScope`].
    ///
    /// **Default [`AnnotationScope::DocumentAndMarkups`]** — every class,
    /// which together with `annotations = true` is exactly the behaviour
    /// every pre-existing caller already had. A caller that never mentions
    /// this field cannot observe that it exists.
    ///
    /// Read it through [`Self::effective_annotation_scope`], never
    /// directly: this field alone does not account for the
    /// [`Self::annotations`] gate.
    pub annotation_scope: AnnotationScope,
    /// Paint annotations as a print of the page does rather than as a screen
    /// shows it (ISO 32000-1 §12.5.3 Table 165): an annotation appears when
    /// [`pdfcer_core::annot::Annotation::prints`] says so, so Print clear
    /// leaves it out and NoView does not. Default `false`. Which classes are
    /// painted is still [`Self::annotation_scope`].
    pub print_intent: bool,
    /// An optional flag the render polls between operators so a caller
    /// can abandon it in flight ([`crate::cancel::RenderCancel`]).
    ///
    /// **`None` by default**, which is not merely a neutral default: it
    /// means every existing caller — the CLI, the round-trip oracle,
    /// the R85 preview-equals-saved harness — keeps a render that cannot
    /// be interrupted, so none of them can acquire a new failure mode
    /// from this field existing. Only a caller that opts in can be
    /// cancelled.
    pub cancel: Option<crate::cancel::RenderCancel>,
    /// The operator's layer-visibility override, or `None` to obey the
    /// document's own default configuration (§8.11.4.3).
    ///
    /// **`None` by default**, and that default is load-bearing: it means
    /// every existing caller renders the document as the document asks,
    /// which is what a reader does with a file it was just handed. Only
    /// a front end that has an operator turning layers on and off sets
    /// this.
    ///
    /// Owned here and BORROWED by [`RenderPolicy`], so the policy stays
    /// `Copy`. See [`crate::LayerVisibility`] for the replace-not-merge
    /// contract.
    pub layers: Option<crate::LayerVisibility>,
    /// Apply `View`-event `/AS` usage applications at this magnification
    /// (§8.11.4.4), or `None` to render the `/D`-initial state.
    ///
    /// # `None` is the PRINT answer, and it is the default for a reason
    ///
    /// §8.11.4.5 says the `/D`-initial state *"shall be the state used by
    /// printing and aggregating application\[s\]. Such applications **shall
    /// not** apply the changes based on usage application dictionaries"*.
    /// Only a **viewer** examines `/AS`.
    ///
    /// So this is opt-IN. A caller that has not thought about whether it
    /// is a viewer gets the print-correct answer, and the only way to
    /// apply usage is to say so — which means a print or aggregate path
    /// cannot acquire it by inheriting a default. Defaulting the other
    /// way would put a `shall not` violation one forgotten argument away.
    ///
    /// The value is a SCALE FACTOR where `1.0` is 100 %. §8.11.4.4 never
    /// defines the quantity; the unit is sourced from §12.3.2.2 and
    /// Annex C.2 (see `pdfcer_core::annot::apply_view_usage`).
    ///
    /// A viewer must re-render when this changes — §8.11.4.5 requires the
    /// dictionaries to be reapplied "whenever there is a change to a
    /// factor that \[they\] depend on (such as zoom level)". In the GUI
    /// that falls out of the raster cache keying on scale.
    pub view_magnification: Option<f32>,
    /// How `DeviceCMYK` is converted to sRGB for display
    /// (ISO 32000-1 §8.6.4.4).
    ///
    /// **Default [`CmykIntent::Calibrated`]** — agreement with what
    /// Acrobat's default profile and pdfium produce. §8.6.4.4 mandates no
    /// conversion at all, so this is a choice rather than a fact, which is
    /// exactly why it is a knob: it is the operator's call, and pdfcer's
    /// job is to default it to what is usually followed.
    ///
    /// The visible consequence of the default is that solid black ink
    /// (`0 0 0 1 k`) renders `#231F20` rather than `#000000`.
    /// [`CmykIntent::NeutralBlack`] is the answer for CAD and line
    /// drawings, where every stroke is pure K and true black is expected.
    pub cmyk_intent: CmykIntent,
    /// The ceiling on the subtractive compositing buffer, in bytes.
    /// `None` = [`crate::DEFAULT_MAX_CMYK_BUFFER_BYTES`].
    ///
    /// Raising it lets a **larger raster** composite in ink rather than
    /// falling back to sRGB and disclosing it (`cmyk_buffer_refused`). It
    /// changes nothing about a page that does not declare a subtractive
    /// blending space, and nothing about the colours of a raster that was
    /// already under the ceiling.
    ///
    /// Deliberately uncapped — see [`crate::DEFAULT_MAX_CMYK_BUFFER_BYTES`]
    /// for why the §10 allocation rule does not reach an operator's own
    /// number, and for the memory and time it costs.
    pub max_cmyk_buffer_bytes: Option<usize>,
    /// Where a page's blending colour space comes from when its group
    /// declares none — spec ambiguity `PGB-A1`. See
    /// [`pdfcer_core::settings::PageBlendSpaceSource`], whose docs carry the
    /// clause citations and the reason this is a setting rather than a fix.
    pub page_blend_space_source: pdfcer_core::settings::PageBlendSpaceSource,
    /// Whether ICC conversions compensate the black point where the document
    /// leaves it open. See
    /// [`pdfcer_core::settings::Settings::black_point_compensation`].
    pub black_point_compensation: bool,
    /// Keep a four-component `ICCBased` colour's numbers as the ink when
    /// compositing in ink, instead of converting them from the embedded
    /// profile to the output intent. Off by default (the colorimetric
    /// conversion ISO 32000-1 §8.6.5.5 describes). On is the print-shop
    /// "preserve CMYK numbers" policy: a 100 % magenta tagged with a
    /// slightly different press profile stays 100 % magenta rather than
    /// landing a level or two off.
    pub preserve_calibrated_cmyk: bool,
    /// Which colour spaces get `OPM 1`'s zero-tint rule under overprint —
    /// a **divergence from ISO 32000-1** toward Acrobat (`Pass 143.0`), and
    /// edition-gated: 32000-2 deletes two of the three provisions that
    /// settle it in 1.7. See
    /// [`pdfcer_core::settings::OverprintZeroTintScope`], whose docs carry
    /// the clause citations, the three grounds, and the measurement behind
    /// the default. (This said *"the §8.6.7 ambiguity … both defensible
    /// readings"* until `Pass 174.6`.)
    pub overprint_zero_tint_scope: pdfcer_core::settings::OverprintZeroTintScope,
    /// Which output-device model a spot colorant renders against — spec
    /// fork `OP-A7`.
    ///
    /// ISO 32000-1 §8.6.6.4 *requires* a reader to substitute the alternate
    /// colour space when the device has no colorant of that name, which a
    /// screen never does; ISO 32000-2 §10.8.3 *permits* simulating a device
    /// that does. **Both are conformant and they render a spot backdrop
    /// under overprint differently** — one knocks it out, the other
    /// preserves it. See
    /// [`pdfcer_core::settings::SpotColorantDeviceModel`].
    pub spot_colorant_device_model: pdfcer_core::settings::SpotColorantDeviceModel,
    /// How a type 6/7 mesh-shading patch record is byte-padded - spec
    /// ambiguity `MSH-A1`. See
    /// [`pdfcer_core::settings::MeshPatchPadding`], whose docs carry the
    /// clause text and the reason the ambiguity is permanent.
    ///
    /// It is observable only on a file whose `BitsPerFlag`,
    /// `BitsPerCoordinate` and `BitsPerComponent` make a patch record a
    /// non-multiple of 8 bits; every mesh measured so far is byte aligned
    /// under both readings.
    pub mesh_patch_padding: pdfcer_core::settings::MeshPatchPadding,
    /// Which filter resamples a size-mismatched `/SMask` or explicit
    /// `/Mask` (spec ambiguity `SM-A1`, §8.9.6.3 / Table 145).
    ///
    /// **Default [`MaskResample::Nearest`]** — the shipped behaviour.
    /// **Evidence tier (d)**: a reasoned guess, not a sourced claim. The
    /// spec fixes where the two grids line up and says nothing at all
    /// about the filter, and no Acrobat citation, census, or documented
    /// third-party behaviour exists for this question.
    pub mask_resample: MaskResample,
    /// How an image drawn smaller than its own pixel grid is sampled
    /// (spec ambiguity `IM-A1`, §8.9.5.3).
    ///
    /// **Default [`MinifyFilter::AreaAverage`]**, matching Acrobat as the
    /// operator observed it (see the type docs). §8.9.5.3 defines
    /// interpolation only for magnification, so `/Interpolate false` does
    /// not legislate this direction.
    pub image_minify: MinifyFilter,
    /// How an image drawn larger than its own pixel grid is sampled when it
    /// lacks `/Interpolate true` (§8.9.5.3).
    ///
    /// **Default [`MagnifyFilter::PointSample`]**, the display behaviour
    /// render parity is measured against. Set [`MagnifyFilter::Smooth`] when
    /// the raster is read rather than shown (OCR at a dpi above the scan's).
    pub image_magnify: MagnifyFilter,
    /// How a four-component JPEG that declares no `/Decode` is read
    /// (spec ambiguity `DCT-A1`, §7.4.8 + Table 13).
    ///
    /// **Default [`CmykJpegPolarity::NeverInvert`]** — the shipped
    /// behaviour and standing rule R29. **Evidence tier (c)**, the
    /// strongest-sourced default in the ambiguity register.
    pub cmyk_jpeg_polarity: CmykJpegPolarity,
    /// The memory budget and optional pixel cap every image decode is
    /// checked against (decision 227). An image over either is not drawn;
    /// it is counted in [`crate::Diagnostics::images_over_limit`], with
    /// both figures in [`crate::Diagnostics::largest_over_limit`].
    ///
    /// **Default [`DecodeLimits::default`]**, the library fallback (4 GiB on
    /// 64-bit, 1 GiB on 32-bit). A shell supplies a budget derived from the
    /// machine's physical memory; the renderer never queries the machine.
    /// [`DecodeLimits::downstream_bytes_per_pixel`] is ignored here: the
    /// renderer sets it per image from what it allocates after the decode.
    pub decode_limits: DecodeLimits,
    /// Hold each decoded image at no more than this many texels per inch
    /// of the rendered page, or `None` for full resolution (decision 227).
    ///
    /// For a viewer that caches recordings: an image is box-reduced right
    /// after its decode, so a 600 dpi scan kept for a 150 dpi screen costs
    /// a sixteenth of the memory. At or above the render's own device
    /// resolution the picture matches a full-resolution render under
    /// [`MinifyFilter::AreaAverage`] (byte-identical at exactly the device
    /// resolution); below it, detail finer than the cap is averaged away.
    ///
    /// **Default `None`.** The command line and export always use `None`,
    /// and [`crate::display_list::record_page_for_export`] ignores the
    /// field. A render with no page (a bare content stream, an XFA layout,
    /// an edit preview) has no page resolution and draws at full resolution.
    pub image_texel_dpi: Option<f32>,
    /// What to paint for an annotation whose `/AP` `/N` is a multi-entry
    /// subdictionary with no `/AS` (spec ambiguity `AS-A1`, §12.5.5).
    ///
    /// **Default [`MissingAppearanceState::PaintNothing`]** — the shipped
    /// behaviour. **Evidence tier (d)**: a guess, and deliberately the
    /// conservative one; the alternatives are empirical guesses that would
    /// put a plausible appearance on screen with nothing to say pdfcer
    /// picked it.
    pub missing_as: MissingAppearanceState,
    /// **Report the INK at one device pixel**, as `(x, y)` in the raster's
    /// own coordinates — origin top-left, the same numbers an image editor
    /// shows. `None` (the default) probes nothing and costs nothing.
    ///
    /// # What it answers that a PNG cannot
    ///
    /// A saved raster is sRGB. It is the *output* of pdfcer's colour
    /// pipeline, and every question about what happened *inside* that
    /// pipeline — how much of each ink is on this pixel, was the page
    /// composited in ink at all, did the colorant values survive the
    /// composite — is unanswerable from it. Two very different colorant
    /// states can flatten to the same sRGB triple, and the interesting
    /// defects live exactly there.
    ///
    /// The probe reads the four-colorant page buffer **immediately before
    /// the exit conversion to sRGB** (§11.4.7's "convert the result to the
    /// device's native colour space"), so it splits a colour error into
    /// the half that happened during compositing and the half that
    /// happened during conversion. For a single opaque paint over an empty
    /// page a correct composite is the identity on its operand, so an
    /// operand that arrives unchanged and an output that is still wrong
    /// convicts the conversion and acquits the compositor.
    ///
    /// # When the page was not composited in ink
    ///
    /// Most pages are not: pdfcer allocates the colorant buffer only when
    /// [`Self::page_blend_space_source`] resolves to a subtractive blending
    /// space, and it falls back to on-screen compositing when the buffer
    /// would exceed [`Self::max_cmyk_buffer_bytes`]. In both cases the
    /// probe still reports — with **no colorant values**, because there
    /// were none, rather than by manufacturing them from the sRGB result.
    /// Reconstructing CMYK from sRGB is a *different* number that would be
    /// indistinguishable from a measurement (this is `R188`'s shape: two
    /// routes to a value are one measurement only if they are independent).
    ///
    /// # Out of range is not an error
    ///
    /// A coordinate outside the raster reports
    /// [`InkProbeSource::OutOfRange`] and the render proceeds. A probe is a
    /// diagnostic; refusing to draw the page because a diagnostic asked
    /// about a pixel that does not exist would trade the operator's actual
    /// output for their question about it.
    pub ink_probe: Option<(u32, u32)>,
    /// What the finished page group is composited onto — the last step of
    /// a render, and the one an **export with transparency** skips
    /// (`Pass 248.0`).
    ///
    /// ISO 32000-1 §11.4.7 renders the page as an *isolated* transparency
    /// group and then composites its result "with a backdrop colour
    /// appropriate for the medium … nominally white". pdfcer has done
    /// exactly that since 2026-08-17: the buffer starts transparent, every
    /// operator composites into it, and the white is added **once at the
    /// end**. So for the whole of a render the transparent page the
    /// operator asked for already exists; [`PageBackdrop::Transparent`]
    /// simply declines the final step and hands it over with its own
    /// `αg` intact.
    ///
    /// **Default [`PageBackdrop::White`]** — a screen render and a
    /// `render-page` PNG show paper, as they always have. A see-through
    /// page is something a caller asks for, because it is only right for
    /// one use (dropping the artwork onto another background) and looks
    /// like a defect in every other.
    pub backdrop: PageBackdrop,
    /// Paint invisible text (Table 106 modes 3 and 7) visibly, or `None`
    /// to follow the spec and paint none. See [`crate::InvisibleTextPaint`].
    pub invisible_text: Option<crate::InvisibleTextPaint>,
    /// What to paint for a form-field widget with no `/AP`: drawn from its
    /// field data at view time (§12.7.3.3), or left blank. Default
    /// [`crate::WidgetsWithoutAp::Draw`]; never writes the document.
    pub widgets_without_ap: crate::WidgetsWithoutAp,
    /// Whether a text or choice widget is drawn from its value at view time
    /// when the form sets `/NeedAppearances` true (ISO 32000-1 §12.7.2 Table
    /// 218), or from its stored `/AP`. Default
    /// [`crate::NeedAppearances::Honour`]; never writes the document.
    pub need_appearances: crate::NeedAppearances,
    /// A tint behind fillable widgets, as an editor shows them, or `None`
    /// (the default) for none. Never drawn on a print render. See
    /// [`crate::FieldHighlight`].
    pub field_highlight: Option<crate::FieldHighlight>,
    /// Which appearance every widget is drawn in (ISO 32000-1 §12.5.5 Table
    /// 168): `/N` (the default), `/R` or `/D`, `/AS` selecting within it as
    /// it does within `/N`. A widget with no such entry is drawn from `/N`
    /// and counted in [`crate::Diagnostics::annotations_state_fallback`]; a
    /// push button with no `/AP` is built in the requested state. An entry
    /// in [`Self::appearance_states`] overrides this for its annotation.
    /// Never writes the document.
    pub widget_state: pdfcer_core::annot::AppearanceKind,
    /// Per-annotation appearance choices, by annotation object id, applied
    /// to any annotation subtype as [`Self::widget_state`] is to widgets.
    /// Empty by default; the first entry for an id wins.
    pub appearance_states: Vec<(
        pdfcer_core::object::ObjId,
        pdfcer_core::annot::AppearanceKind,
    )>,
    /// What to paint for a markup annotation with no `/AP`: drawn from its
    /// own geometry at view time (decision 203), or left blank. Default
    /// [`crate::MarkupWithoutAp::FromGeometry`]; never writes the document.
    pub markup_without_ap: crate::MarkupWithoutAp,
    /// What a `/FreeText`'s `/C` colours when one with no `/AP` and no `/IC`
    /// is drawn: the fill (Acrobat's reading, the default) or the border.
    pub free_text_c: crate::FreeTextC,
    /// Whether overprinting marks are composited as overprints. Default
    /// [`OverprintPreview::Simulate`](crate::OverprintPreview::Simulate).
    pub overprint_preview: crate::OverprintPreview,
    /// Composite in ink and leave the named plates off, or `None` for a
    /// normal render. See [`crate::SeparationPreview`].
    pub separation_preview: Option<crate::SeparationPreview>,
    /// What the colorant buffer collapses to; colour except for the
    /// crate's own measuring renders.
    pub(crate) collapse: Collapse,
}

/// What a colorant buffer collapses to at the end of a render.
#[derive(Debug, Clone, Default)]
pub(crate) enum Collapse {
    /// The page's colour (§11.4.7).
    #[default]
    Colour,
    /// Up to three rules' masks, one per RGB channel
    /// ([`crate::coverage_warning_masks`]); colour when every slot is empty.
    Warnings(crate::coverage_warning::RuleSlots),
    /// Each pixel's total coverage ([`crate::total_area_coverage`]).
    Readout,
    /// Up to four named inks' plates, one per RGBA channel
    /// ([`crate::plates`]).
    Plates(Vec<String>),
}

/// The medium a finished page group is composited onto — §11.4.7's
/// "backdrop colour appropriate for the medium" (`Pass 248.0`).
///
/// See [`RenderOptions::backdrop`] for why this exists and why the default
/// is white. Two variants and no colour parameter, deliberately: a
/// non-white opaque backdrop is a *consumer's* choice (a JPEG export
/// flattens over `--background`), and it is performed by
/// [`crate::export::flatten_over`] on the transparent result rather than
/// inside the renderer, so that one render can serve any number of
/// backgrounds and the renderer never learns a colour it would have to
/// disclose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum PageBackdrop {
    /// Composite over opaque white — what paper does, and what every
    /// screen render shows. Every pixel of the result has alpha 255.
    #[default]
    White,
    /// Keep the page group's own alpha. A pixel nothing painted is fully
    /// transparent; an anti-aliased edge or a `/ca 0.5` fill is partially
    /// so. The colour channels are the group's own colour (premultiplied
    /// in the `Pixmap`, straight in a PNG written from it).
    Transparent,
}

/// Where an [`InkProbe`]'s numbers came from — and, for two of the three
/// variants, why there are no colorant numbers at all.
///
/// This exists so a reader of a probe line cannot mistake *"this page was
/// not composited in ink"* for *"this pixel has no ink on it"*. They are
/// wholly different facts and both would print as four blanks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InkProbeSource {
    /// The page **was** composited in a four-colorant buffer, and the
    /// values are that buffer's, read immediately before the exit
    /// conversion to sRGB. This is the only variant carrying colorants.
    CmykBuffer,
    /// The page was composited **on screen**, in sRGB — either because its
    /// blending colour space is additive, or because the colorant buffer
    /// was refused for memory (`cmyk_buffer_refused` on the same render).
    /// There are no colorant values to report.
    ScreenSrgb,
    /// The requested coordinate lies outside the raster. Nothing was read.
    OutOfRange,
}

/// One pixel's ink, sampled at the operator's request.
///
/// Emitted only when [`RenderOptions::ink_probe`] is set; absent otherwise,
/// so a caller cannot read a probe that was never asked for.
/// `Copy` was dropped when [`Self::spots`] landed: a page's spot roster is
/// variable-length, so this type owns a `Vec` and cannot be bit-copied. It
/// stays `Clone`. Recorded rather than silently changed because dropping a
/// `Copy` impl is a breaking change for any consumer that relied on implicit
/// copies — and there is exactly one probe per render, so nothing here is on
/// a hot path.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct InkProbe {
    /// The device pixel asked about, echoed back so a report line is
    /// self-describing.
    pub x: u32,
    /// The device pixel asked about, echoed back. Origin top-left.
    pub y: u32,
    /// Where the numbers came from — and whether [`Self::cmyk`] exists.
    pub source: InkProbeSource,
    /// Cyan, magenta, yellow, black tints in `0.0..=1.0`, as they stood in
    /// the page's colorant buffer **before** the conversion to sRGB.
    ///
    /// `None` for every source other than [`InkProbeSource::CmykBuffer`] —
    /// see [`RenderOptions::ink_probe`] for why this is not filled in by
    /// converting the sRGB result backwards.
    pub cmyk: Option<[f32; 4]>,
    /// This page's SPOT colorants at the probed pixel: the colorant name
    /// and its tint, in the buffer's plane order.
    ///
    /// # Why the probe was incomplete without this, and what it cost
    ///
    /// [`Self::cmyk`] reports **four** channels. Once a page composites a
    /// `/Separation` or `/DeviceN` ink in its own plane, four numbers stop
    /// being the whole ink state — and the probe went on printing them as
    /// though they were.
    ///
    /// That is not a cosmetic gap. On 2026-09-02 the probe reported a trap
    /// mark and its surround as **identical** — `c=0 m=0 y=0 k=0.500` at
    /// both — while the rendered pixels were visibly different colours,
    /// because the entire difference lived in a spot plane the probe could
    /// not see. An hour went into reconciling a "clean" measurement with a
    /// defect that was in plain sight in the PNG.
    ///
    /// ⇒ **An instrument that reports a fixed number of channels for a
    /// buffer whose channel count is now variable answers a different
    /// question from the one its name asks.** Empty on a page that names no
    /// spot colorant, which is 98.6 % of a 4,023-file corpus.
    pub spots: Vec<(String, f32)>,
    /// The page group's alpha at this pixel, before the media composite
    /// over white. `None` when there was no colorant buffer to read it
    /// from.
    ///
    /// Reported because a colorant tuple is uninterpretable without it: a
    /// pixel holding `[0,0,0,0]` at `α = 0` is *bare paper*, and one
    /// holding `[0,0,0,0]` at `α = 1` is *deliberately painted no-ink*,
    /// which behave differently under overprint.
    pub alpha: Option<f32>,
    /// The final 8-bit sRGB the raster actually carries at this pixel,
    /// after the exit conversion and the media composite over white.
    ///
    /// Always present (except [`InkProbeSource::OutOfRange`]), and it is
    /// the half of the pair that a PNG can also answer — carried here so a
    /// single probe line states both ends of the conversion under test.
    pub srgb: Option<[u8; 3]>,
}

/// The subset of [`RenderOptions`] that has to reach the interpreter and
/// the annotation walk — every operator setting whose effect is a
/// rendering decision.
///
/// # Why this is a struct and not four more parameters
///
/// [`crate::interpret::run`] already carries an
/// `#[allow(clippy::too_many_arguments)]` whose comment explains that its
/// parameters are `RenderOptions` *decomposed into the pieces the
/// interpreter actually uses*. R169 turns one such piece (the CMYK intent)
/// into four, and four scalars threaded independently through `run`,
/// `run_nested`, `run_form_at`, `trace_paths` and the annotation walk is
/// four chances for one of them to be dropped at a recursion seam —
/// silently, because a dropped setting looks exactly like a setting the
/// operator never changed.
///
/// # Why a parameter and not a global
///
/// Two renders of the same page must never differ for a reason invisible
/// at the call site. That is the property `tools/render-parity` depends
/// on, and a `static` or thread-local would destroy it: a render's output
/// would depend on when the settings file was last read, which is not a
/// question a caller can answer or a test can pin.
// `Eq` is deliberately NOT derived: `view_magnification` is an `f32`,
// and a policy carrying a float has no total equality. `PartialEq` is
// what the projection test actually needs, and claiming `Eq` for a type
// that can hold a NaN would be a lie the compiler happens to allow via
// the other fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct RenderPolicy<'a> {
    /// See [`RenderOptions::cmyk_intent`].
    pub cmyk_intent: CmykIntent,
    /// See [`RenderOptions::max_cmyk_buffer_bytes`].
    pub max_cmyk_buffer_bytes: Option<usize>,
    /// See [`RenderOptions::page_blend_space_source`].
    pub page_blend_space_source: pdfcer_core::settings::PageBlendSpaceSource,
    /// See [`RenderOptions::black_point_compensation`].
    pub black_point_compensation: bool,
    /// See [`RenderOptions::preserve_calibrated_cmyk`].
    pub preserve_calibrated_cmyk: bool,
    /// See [`RenderOptions::overprint_zero_tint_scope`].
    pub overprint_zero_tint_scope: pdfcer_core::settings::OverprintZeroTintScope,
    /// See [`RenderOptions::spot_colorant_device_model`].
    pub spot_colorant_device_model: pdfcer_core::settings::SpotColorantDeviceModel,
    /// See [`RenderOptions::mesh_patch_padding`].
    pub mesh_patch_padding: pdfcer_core::settings::MeshPatchPadding,
    /// See [`RenderOptions::mask_resample`].
    pub mask_resample: MaskResample,
    /// See [`RenderOptions::image_minify`].
    pub image_minify: MinifyFilter,
    /// See [`RenderOptions::image_magnify`].
    pub image_magnify: MagnifyFilter,
    /// See [`RenderOptions::cmyk_jpeg_polarity`].
    pub cmyk_jpeg_polarity: CmykJpegPolarity,
    /// See [`RenderOptions::decode_limits`].
    pub decode_limits: DecodeLimits,
    /// See [`RenderOptions::image_texel_dpi`].
    pub image_texel_dpi: Option<f32>,
    /// Device pixels per inch of the page this policy draws, set only by
    /// [`RenderOptions::policy_for_page`]; `None` disables
    /// [`Self::image_texel_dpi`], which has nothing to be relative to.
    pub(crate) device_dpi: Option<f32>,
    /// See [`RenderOptions::missing_as`]. Read by the annotation walk
    /// ([`crate::annot`]), not by the content-stream interpreter — it
    /// travels here because it is one of the same operator's rendering
    /// choices and splitting the bundle by consumer would mean two
    /// bundles that must be kept in step.
    pub missing_as: MissingAppearanceState,
    /// The operator's layer-visibility override for this render, or
    /// `None` to obey the document's default configuration
    /// (§8.11.4.3 `/OCProperties /D`).
    ///
    /// A BORROW, so `RenderPolicy` stays `Copy` while the set itself is
    /// owned by the [`RenderOptions`] that outlives the render. See
    /// [`crate::LayerVisibility`] for why it REPLACES the document's
    /// defaults rather than merging with them.
    pub layers: Option<&'a crate::LayerVisibility>,
    /// See [`RenderOptions::view_magnification`].
    pub view_magnification: Option<f32>,
    /// See [`RenderOptions::subpixel_culling`]. The only LOSSY entry in
    /// this bundle, which is why its counter is reported separately.
    pub subpixel_culling: bool,
    /// See [`RenderOptions::stroke_display`]. Carried so the interpreter's
    /// `stroke_params` can cap the device width without reaching for options.
    pub stroke_display: StrokeDisplay,
    /// See [`RenderOptions::edge_antialiasing`].
    pub edge_antialiasing: EdgeAntialiasing,
    /// See [`RenderOptions::print_intent`]. Read by the annotation walk.
    pub print_intent: bool,
    /// See [`RenderOptions::omit_annotations`]. Read by the annotation walk.
    pub omit_annotations: &'a [pdfcer_core::object::ObjId],
    /// See [`RenderOptions::invisible_text`].
    pub invisible_text: Option<crate::InvisibleTextPaint>,
    /// See [`RenderOptions::overprint_preview`].
    pub overprint_preview: crate::OverprintPreview,
    /// See [`RenderOptions::widgets_without_ap`].
    pub widgets_without_ap: crate::WidgetsWithoutAp,
    /// The separation preview's soft-proof profile, when there is one: the
    /// destination non-CMYK colour separates into, in place of the output
    /// intent ([`crate::SoftProof`]).
    pub proof_destination: Option<&'a std::sync::Arc<[u8]>>,
    /// See [`RenderOptions::need_appearances`].
    pub need_appearances: crate::NeedAppearances,
    /// See [`RenderOptions::field_highlight`].
    pub field_highlight: Option<crate::FieldHighlight>,
    /// See [`RenderOptions::widget_state`].
    pub widget_state: pdfcer_core::annot::AppearanceKind,
    /// See [`RenderOptions::appearance_states`].
    pub appearance_states: &'a [(
        pdfcer_core::object::ObjId,
        pdfcer_core::annot::AppearanceKind,
    )],
    /// See [`RenderOptions::markup_without_ap`].
    pub markup_without_ap: crate::MarkupWithoutAp,
    /// See [`RenderOptions::free_text_c`].
    pub free_text_c: crate::FreeTextC,
}

/// Whether the edges of filled and stroked shapes, clips and images are
/// antialiased (`Pass 700.1`).
///
/// # Why it can be turned off
///
/// Antialiasing gives each edge pixel a partial coverage and composites the
/// shapes one after another. Where two shapes ABUT — a knockout tile beside
/// its neighbour, a trapped object beside its hole — each covers half of the
/// shared pixels, and `½ over ½` leaves a quarter of the backdrop showing: a
/// faint seam the page does not contain. ISO 32000-1 §10.6.5 leaves smoothing
/// to the device, and at print resolution the stair-step it hides is far
/// below what the eye resolves, while the seam is not.
///
/// `Off` paints each pixel whose centre the shape covers (§10.6.4's scan
/// conversion rule), so abutting shapes tile exactly. It is a raster choice
/// only: no export writes it into a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum EdgeAntialiasing {
    /// Antialias every edge. The default, and right for a screen.
    #[default]
    On,
    /// Hard edges, so abutting shapes leave no seam. For print resolutions.
    Off,
    /// Smooth AND seam-free: the page is drawn with hard edges at
    /// [`SUPERSAMPLE_FACTOR`]× the requested resolution and box-filtered
    /// down. Abutting shapes tile exactly at the fine resolution, so no
    /// backdrop leaks between them, while every edge still gets
    /// `factor²` coverage levels. Costs `factor²` the pixels and time.
    Supersampled,
}

/// The per-axis oversampling of [`EdgeAntialiasing::Supersampled`].
pub const SUPERSAMPLE_FACTOR: u32 = 4;

impl EdgeAntialiasing {
    /// Whether the rasterizer antialiases each edge itself. `false` for
    /// [`Self::Supersampled`], whose smoothing comes from the downsample.
    #[must_use]
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    /// Fine raster pixels per output pixel along each axis: 1, or
    /// [`SUPERSAMPLE_FACTOR`] for [`Self::Supersampled`]. Device-pixel
    /// thresholds (the thinnest stroke, sub-pixel culling) scale by it so
    /// they keep meaning one OUTPUT pixel.
    #[must_use]
    pub const fn pixel_factor(self) -> u32 {
        match self {
            Self::Supersampled => SUPERSAMPLE_FACTOR,
            Self::On | Self::Off => 1,
        }
    }
}

/// How strokes are drawn relative to their declared width (`Pass 254.0`).
///
/// A DISPLAY convention, set by a shell for its interactive canvas — NOT an
/// export knob. Every export (PNG/JPEG/SVG/EMF/DXF/PDF) renders with the
/// document's real widths; a hairline raster is a reading aid, never something
/// that follows the operator into a file (`pdfcer-gui` request 2026-09-05).
///
/// # Why an enum and not a `bool`
///
/// There is a **third**, opposite convention with an equal claim to the name
/// "thin lines": Acrobat's *enhance thin lines*, which thickens strokes that
/// would fall below one device pixel so they do not fade. `hairline: bool`
/// would then have to mean "one of the two", and the field would be unable to
/// say which. It is not implemented here — it is only the reason the shape of
/// this type is an enum.
///
/// # Where the spec sits, and where it does not
///
/// ISO 32000-1 §8.4.3.2 defines the line-width parameter and gives `0 w` the
/// meaning *"the thinnest line that can be rendered at device resolution: 1
/// device pixel wide"*, and §10.6.4 *Scan Conversion Rules* (renumbered
/// §10.7.4 in ISO 32000-2) sets the minimum-coverage floor that keeps a
/// sub-pixel stroke visible. Both are FLOORS, and pdfcer implements them in
/// [`Actual`](Self::Actual) — see the floor in `Interpreter::stroke_params`.
///
/// **No clause authorises a ceiling.** Thinning a stroke the file declared
/// wide has no basis in the standard and is not offered as one: it is a
/// reading aid the operator switches on, applied at display time only, and it
/// never reaches emitted bytes (`w`, `/LW` and `/SA` round-trip untouched
/// under R34 — this is a render-radius decision, like the zoom). The standard
/// does not even contain the word *hairline*: measured zero hits in ISO
/// 32000-1 and zero in ISO 32000-2, so it is an industry term used here for
/// what it communicates, never cited as a spec concept.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub enum StrokeDisplay {
    /// Draw every stroke at its declared width, mapped through the CTM (with
    /// the pre-existing one-device-pixel floor, §8.4.3.2). The default.
    #[default]
    Actual,
    /// The CAD "line weights OFF" convention (AutoCAD `LWDISPLAY` off): CAP
    /// every stroke's DEVICE width at one pixel, so a fat 8 px stroke reads as
    /// 1 px and adjacent geometry stops merging into a blob. A CEILING, not a
    /// set — combined with pdfcer's existing sub-pixel floor, every stroke
    /// ends up ~1 device pixel. FILLS are untouched (only `S`/`s`/`B`/`B*`
    /// strokes change): a filled region is geometry, not a drafting weight.
    /// This is the OPPOSITE of Acrobat's "enhance thin lines" (which makes thin
    /// things thicker); this makes thick things thinner.
    ///
    /// # A CEILING, not a set — what happens to an already-thin stroke
    ///
    /// Nothing. A stroke whose device width is already at or below one pixel
    /// is drawn exactly as [`Actual`](Self::Actual) would draw it — which,
    /// because of pdfcer's §8.4.3.2/§10.6.4 floor, means one device pixel in
    /// both modes. A page of hairlines therefore renders **byte-identically**
    /// with this mode on and off, and `Diagnostics::strokes_hairlined` reports
    /// `0` for it. The mode can only ever remove weight, never add it.
    ///
    /// # What it applies to
    ///
    /// Every stroking paint, because the cap lives at the single point where
    /// stroke geometry is resolved: path strokes (`S`, `s`, `B`, `B*`, `b`,
    /// `b*`), stroked TEXT (§9.3.6 render modes 1/2/5/6 — §9.3.6 requires the
    /// line width to be interpreted in user space for text exactly as for a
    /// path, so a stroked title block thins with the drawing rather than
    /// standing out against it), and the same operators inside form XObjects,
    /// tiling patterns, Type 3 glyph procedures and annotation appearance
    /// streams. Dash patterns, caps, joins and the miter limit are untouched:
    /// a dashed centreline stays a dashed centreline, drawn thin.
    Hairline,
    /// Every stroke drawn at exactly `device_px` DEVICE pixels, whatever
    /// width the file declared, thinner and thicker alike: the print
    /// "line weights off, one fixed width" option (G039).
    ///
    /// Device pixels because that is the space the stroke is resolved in; a
    /// print shell converts millimetres or points with the job's resolution
    /// (`mm / 25.4 × dpi`). Same reach as [`Hairline`](Self::Hairline):
    /// path strokes, stroked text, forms, patterns, Type 3 procedures and
    /// appearance streams; dashes, caps and joins untouched; fills untouched.
    ///
    /// Unlike `Hairline` this is a SET, so it can make a line thicker.
    /// `Diagnostics::strokes_width_fixed` counts the strokes whose width it
    /// changed in either direction. A non-finite or non-positive `device_px`
    /// renders as [`Actual`](Self::Actual) and counts nothing.
    Fixed {
        /// The stroke width, in device pixels.
        device_px: f32,
    },
}

/// Bitwise on `device_px`, so equality is a true equivalence (reflexive even
/// for NaN) and agrees with [`Hash`].
impl PartialEq for StrokeDisplay {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Actual, Self::Actual) | (Self::Hairline, Self::Hairline) => true,
            (Self::Fixed { device_px: a }, Self::Fixed { device_px: b }) => {
                a.to_bits() == b.to_bits()
            }
            _ => false,
        }
    }
}

impl Eq for StrokeDisplay {}

impl std::hash::Hash for StrokeDisplay {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        if let Self::Fixed { device_px } = self {
            device_px.to_bits().hash(state);
        }
    }
}

impl Default for RenderOptions {
    /// [`FontEnvironment::bundled`] with annotation painting **on** —
    /// annotations must NOT default off, or `render_page` (the no-options
    /// entry point every existing caller uses) would silently stop
    /// showing a document's markup.
    fn default() -> Self {
        Self {
            fonts: FontEnvironment::default(),
            annotations: true,
            // ISO 32000-2 Annex P's route, taken only when the output
            // intent is subtractive -- see `PageBlendSpaceSource`, whose
            // docs carry why this is a choice and not a right answer.
            page_blend_space_source: pdfcer_core::settings::PageBlendSpaceSource::default(),
            black_point_compensation: true,
            preserve_calibrated_cmyk: false,
            // A DIVERGENCE from §8.6.7's literal reading, kept as the default
            // for the sequencing reason given at
            // `OverprintZeroTintScope::GreyAsKOnly` -- NOT because it is
            // "Acrobat's reading", which was measured false on process
            // geometry in `Pass 206.0`.
            overprint_zero_tint_scope: pdfcer_core::settings::OverprintZeroTintScope::default(),
            spot_colorant_device_model: pdfcer_core::settings::SpotColorantDeviceModel::default(),
            // OFF. The one lossy knob in this struct, and decision 082
            // puts that choice with the operator rather than with the
            // default.
            subpixel_culling: false,
            // Faithful widths by default; a shell opts its canvas into
            // hairline display, never an export.
            stroke_display: StrokeDisplay::Actual,
            edge_antialiasing: EdgeAntialiasing::default(),
            omit_annotations: Vec::new(),
            // Every class painted — the pre-existing "annotations on"
            // behaviour, spelled as a scope. See `AnnotationScope`'s type
            // docs for why the default is Acrobat Pro's rather than
            // Reader's: it is a compatibility decision about what
            // `render_page` has always drawn, not a choice of which product
            // to imitate.
            annotation_scope: AnnotationScope::default(),
            print_intent: false,
            cancel: None,
            // Every R169 knob reads its default off the enum that models
            // the choice, never a literal — so `RenderOptions::default()`,
            // `Settings::default()` and the generated settings file's own
            // comments cannot come to disagree about what pdfcer does out
            // of the box. `settings_defaults_match_render_defaults` in
            // this module pins that.
            cmyk_intent: CmykIntent::default(),
            // `None` rather than the constant: "unset" has exactly one
            // resolution point (`cmyk_buffer::resolve_max_bytes`), so a
            // default restated here could drift from it.
            max_cmyk_buffer_bytes: None,
            mesh_patch_padding: pdfcer_core::settings::MeshPatchPadding::default(),
            mask_resample: MaskResample::default(),
            image_minify: MinifyFilter::default(),
            image_magnify: MagnifyFilter::default(),
            cmyk_jpeg_polarity: CmykJpegPolarity::default(),
            decode_limits: DecodeLimits::default(),
            image_texel_dpi: None,
            missing_as: MissingAppearanceState::default(),
            // See the field docs: None means "render the document as the
            // document asks", which is the only correct default for a
            // caller that has no operator behind it.
            layers: None,
            // See the field docs: the print-correct answer is the safe
            // default, and a viewer opts in.
            view_magnification: None,
            // Nobody asked, so nothing is sampled. A probe is a question
            // the operator puts, never a cost every render pays.
            ink_probe: None,
            // Paper; transparency is asked for (see the field docs).
            backdrop: PageBackdrop::default(),
            invisible_text: None,
            widgets_without_ap: crate::WidgetsWithoutAp::Draw,
            need_appearances: crate::NeedAppearances::Honour,
            field_highlight: None,
            widget_state: pdfcer_core::annot::AppearanceKind::Normal,
            appearance_states: Vec::new(),
            markup_without_ap: crate::MarkupWithoutAp::FromGeometry,
            free_text_c: crate::FreeTextC::Fill,
            overprint_preview: crate::OverprintPreview::Simulate,
            separation_preview: None,
            collapse: Collapse::Colour,
        }
    }
}

impl RenderOptions {
    /// Set whether annotation appearances are painted (Pass 6.0, §12.5),
    /// returning `self` for chaining.
    ///
    /// A consuming builder rather than direct field assignment because
    /// [`RenderOptions`] is `#[non_exhaustive]`: an out-of-crate caller
    /// cannot use struct-update syntax to flip one field, and the
    /// `let mut o = default(); o.annotations = false;` form trips
    /// `clippy::field_reassign_with_default`. This keeps the one common
    /// tweak a single readable expression:
    /// `RenderOptions::default().with_annotations(false)`.
    #[must_use]
    pub fn with_annotations(mut self, annotations: bool) -> Self {
        self.annotations = annotations;
        self
    }

    /// Set which classes of annotation are painted (the four-way Acrobat
    /// print scope), returning `self` for chaining.
    ///
    /// Same `#[non_exhaustive]` consuming-builder reasoning as
    /// [`Self::with_annotations`]. This does **not** touch
    /// [`Self::annotations`], so
    /// `RenderOptions::default().with_annotations(false).with_annotation_scope(s)`
    /// still paints nothing — the `bool` is a master gate that only
    /// subtracts. Callers that want the scope to be the only control
    /// should leave `annotations` at its `true` default and set this alone.
    #[must_use]
    pub fn with_annotation_scope(mut self, scope: AnnotationScope) -> Self {
        self.annotation_scope = scope;
        self
    }

    /// Paint annotations as a print does ([`Self::print_intent`]).
    #[must_use]
    pub fn with_print_intent(mut self, print_intent: bool) -> Self {
        self.print_intent = print_intent;
        self
    }

    /// The annotation scope this render will actually use — the
    /// composition of [`Self::annotations`] and [`Self::annotation_scope`].
    ///
    /// **The one place the two fields are combined**, and the only value
    /// the render path reads. Having exactly one composition point is the
    /// point: two knobs that describe the same thing are a standing
    /// invitation for a caller's setting to be honoured on one code path
    /// and dropped on another, which is the failure mode
    /// [`RenderPolicy`]'s own docs were written to prevent one level down.
    ///
    /// The rule is a single sentence: **the `bool` can only subtract.**
    /// `annotations = false` ⇒ [`AnnotationScope::ContentOnly`], full stop;
    /// otherwise the scope field stands.
    ///
    /// ```
    /// use pdfcer_render::{AnnotationScope, RenderOptions};
    ///
    /// // The default: every annotation class, exactly as before.
    /// let options = RenderOptions::default();
    /// assert_eq!(
    ///     options.effective_annotation_scope(),
    ///     AnnotationScope::DocumentAndMarkups
    /// );
    ///
    /// // Acrobat's "Document": page content plus form fields, no markups.
    /// let options = RenderOptions::default()
    ///     .with_annotation_scope(AnnotationScope::Document);
    /// assert_eq!(options.effective_annotation_scope(), AnnotationScope::Document);
    ///
    /// // The master gate wins over any scope.
    /// let options = options.with_annotations(false);
    /// assert_eq!(
    ///     options.effective_annotation_scope(),
    ///     AnnotationScope::ContentOnly
    /// );
    /// ```
    #[must_use]
    pub const fn effective_annotation_scope(&self) -> AnnotationScope {
        if let Some(paint) = self.invisible_text
            && paint.only
        {
            AnnotationScope::ContentOnly
        } else if self.annotations {
            self.annotation_scope
        } else {
            AnnotationScope::ContentOnly
        }
    }

    /// Set how `DeviceCMYK` is converted for display (§8.6.4.4),
    /// returning `self` for chaining.
    ///
    /// Same `#[non_exhaustive]` reasoning as [`Self::with_annotations`].
    /// This is the seam the operator's persisted setting arrives through:
    /// `RenderOptions::default().with_cmyk_intent(settings.cmyk_intent)`.
    #[must_use]
    pub fn with_cmyk_intent(mut self, intent: CmykIntent) -> Self {
        self.cmyk_intent = intent;
        self
    }

    /// **Ask what ink is at one device pixel**, returning `self` for
    /// chaining. See [`Self::ink_probe`] for what the answer means and for
    /// the two cases where there are no colorant numbers to give.
    ///
    /// Same `#[non_exhaustive]` reasoning as [`Self::with_annotations`].
    ///
    /// # Example
    ///
    /// ```no_run
    /// # use pdfcer_render::{RenderOptions, InkProbeSource};
    /// let options = RenderOptions::default().with_ink_probe(612, 440);
    /// # let page: pdfcer_core::page_tree::Page = unimplemented!();
    /// # let doc: pdfcer_core::view::DocumentView<'_> = unimplemented!();
    /// let rendered = pdfcer_render::render_page_with_view(&doc, &page, 2.0, &options)?;
    /// if let Some(probe) = rendered.diagnostics.ink_probe {
    ///     match probe.source {
    ///         InkProbeSource::CmykBuffer => println!("ink {:?}", probe.cmyk),
    ///         // Not a failure — this page simply never held ink.
    ///         _ => println!("no colorant buffer; srgb {:?}", probe.srgb),
    ///     }
    /// }
    /// # Ok::<(), pdfcer_render::RenderError>(())
    /// ```
    #[must_use]
    pub const fn with_ink_probe(mut self, x: u32, y: u32) -> Self {
        self.ink_probe = Some((x, y));
        self
    }

    /// Set the ceiling on the subtractive compositing buffer, in bytes,
    /// returning `self` for chaining. `None` restores the built-in default.
    ///
    /// Same `#[non_exhaustive]` reasoning as [`Self::with_annotations`].
    /// This is the seam the operator's persisted setting arrives through:
    /// `RenderOptions::default().with_max_cmyk_buffer_bytes(settings.max_cmyk_buffer_bytes)`.
    ///
    /// # What it changes, and what it cannot
    ///
    /// Whether a raster **this large** composites in ink or falls back to
    /// sRGB and discloses it. It is a *permission*, not a request: a page
    /// with no subtractive blending space still composites on screen at any
    /// setting, which §8.6.6.4 makes the specified behaviour rather than a
    /// shortfall. Ask [`crate::will_composite_in_cmyk`] before rastering if
    /// the answer would change what you ask for.
    ///
    /// A ceiling larger than the machine can allocate is not an error and
    /// not a crash: the allocation is attempted fallibly and refuses through
    /// the same disclosed path as the ceiling itself.
    #[must_use]
    pub fn with_max_cmyk_buffer_bytes(mut self, max_bytes: Option<usize>) -> Self {
        self.max_cmyk_buffer_bytes = max_bytes;
        self
    }

    /// Turn edge antialiasing on or off, returning `self` for chaining.
    /// See [`EdgeAntialiasing`].
    #[must_use]
    pub fn with_edge_antialiasing(mut self, edges: EdgeAntialiasing) -> Self {
        self.edge_antialiasing = edges;
        self
    }

    /// Choose which colour spaces get `OPM 1`'s zero-tint rule, returning
    /// `self` for chaining (`Pass 143.0`).
    ///
    /// Same `#[non_exhaustive]` reasoning as [`Self::with_annotations`].
    /// This is the seam the operator's persisted setting arrives through:
    /// `RenderOptions::default().with_overprint_zero_tint_scope(settings.overprint_zero_tint_scope)`.
    ///
    /// # What it changes
    ///
    /// Whether a `DeviceGray` fill overprinting a spot backdrop **preserves
    /// it or knocks it out**. §8.6.7 scopes `OPM 1` to `DeviceCMYK` and grey
    /// is not that, so the LITERAL reading knocks the backdrop out. The
    /// shipped default converts grey to K-only CMYK first and then applies
    /// the rule, so its zero C, M and Y leave the backdrop alone — a
    /// deliberate **divergence** from ISO 32000-1, not an ambiguity.
    ///
    /// This said *"Acrobat converts grey… Both readings are defensible"*.
    /// Wrong twice. `Pass 174.5` had already ruled it a divergence rather
    /// than a defensible pair, and `Pass 206.0` measured that the default
    /// matches Acrobat only over a SPOT backdrop — over process components
    /// the literal reading is the one that matches. Which value "is Acrobat"
    /// depends on the geometry you test on. See
    /// [`pdfcer_core::settings::OverprintZeroTintScope`].
    ///
    /// ⇒ Recorded because of HOW it survived: `Pass 209.0` swept eight copies
    /// of this claim and edited THIS FILE, one function away. **A file is not
    /// a site** — a sweep that greps for the claim finds every copy, and a
    /// sweep that checks off files finds one per file.
    ///
    /// A sampled image is **never** upgraded, under any value, because Table
    /// 149 already excludes a CMYK image from the direct-CMYK row.
    ///
    /// The choice is disclosed rather than silent: `pdfcer render-page`
    /// reports it on the metrics line.
    #[must_use]
    pub fn with_overprint_zero_tint_scope(
        mut self,
        scope: pdfcer_core::settings::OverprintZeroTintScope,
    ) -> Self {
        self.overprint_zero_tint_scope = scope;
        self
    }

    /// Choose the output-device model a spot colorant renders against
    /// (`OP-A7`). See [`RenderOptions::spot_colorant_device_model`].
    #[must_use]
    pub fn with_spot_colorant_device_model(
        mut self,
        model: pdfcer_core::settings::SpotColorantDeviceModel,
    ) -> Self {
        self.spot_colorant_device_model = model;
        self
    }

    /// Set where a page's blending colour space comes from when its group
    /// declares none (§11.4.7; spec ambiguity `PGB-A1`), returning `self`
    /// for chaining.
    ///
    /// Same `#[non_exhaustive]` reasoning as [`Self::with_annotations`].
    /// This is the seam the operator's persisted setting arrives through:
    /// `RenderOptions::default().with_page_blend_space_source(settings.page_blend_space_source)`.
    ///
    /// # What it changes
    ///
    /// Whether a PDF/X file that declares no page group composites in ink
    /// or on screen — and therefore whether **overprint can be represented
    /// at all**, which in an additive space it cannot be (see
    /// [`pdfcer_core::settings::PageBlendSpaceSource`]). On the suite PDF
    /// Output Suite this moves 24 of 51 patches between the two paths.
    ///
    /// The choice is disclosed rather than silent: the resulting space's
    /// provenance is reported as `blend_space_from` on
    /// `pdfcer render-page`'s metrics line.
    #[must_use]
    pub fn with_page_blend_space_source(
        mut self,
        source: pdfcer_core::settings::PageBlendSpaceSource,
    ) -> Self {
        self.page_blend_space_source = source;
        self
    }

    /// Set [`Self::black_point_compensation`], returning `self` for
    /// chaining: the seam for the operator's persisted setting,
    /// `settings.black_point_compensation`. A document's own
    /// `/UseBlackPtComp /ON` or `/OFF` still wins.
    #[must_use]
    pub fn with_black_point_compensation(mut self, on: bool) -> Self {
        self.black_point_compensation = on;
        self
    }

    /// Set [`Self::preserve_calibrated_cmyk`], returning `self` for
    /// chaining.
    #[must_use]
    pub fn with_preserve_calibrated_cmyk(mut self, on: bool) -> Self {
        self.preserve_calibrated_cmyk = on;
        self
    }

    /// Attach a cancellation flag, returning `self` for chaining.
    ///
    /// Same consuming-builder reason as [`Self::with_annotations`]:
    /// [`RenderOptions`] is `#[non_exhaustive]`, so an out-of-crate
    /// caller cannot reach the field with struct-update syntax.
    #[must_use]
    pub fn with_cancel(mut self, cancel: crate::cancel::RenderCancel) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// Set how a mesh-shading patch record is byte-padded (`MSH-A1`),
    /// returning `self` for chaining. Same `#[non_exhaustive]` reasoning as
    /// [`Self::with_annotations`].
    ///
    /// This is the seam the operator's persisted setting arrives through:
    /// `RenderOptions::default().with_mesh_patch_padding(settings.mesh_patch_padding)`.
    #[must_use]
    pub fn with_mesh_patch_padding(
        mut self,
        padding: pdfcer_core::settings::MeshPatchPadding,
    ) -> Self {
        self.mesh_patch_padding = padding;
        self
    }

    /// Set the mask resampling filter (`SM-A1`), returning `self` for
    /// chaining. Same `#[non_exhaustive]` reasoning as
    /// [`Self::with_annotations`].
    #[must_use]
    pub fn with_mask_resample(mut self, filter: MaskResample) -> Self {
        self.mask_resample = filter;
        self
    }

    /// Set the image minification filter (`IM-A1`), returning `self` for
    /// chaining.
    #[must_use]
    pub fn with_image_minify(mut self, filter: MinifyFilter) -> Self {
        self.image_minify = filter;
        self
    }

    /// Set the image magnification filter, returning `self` for chaining.
    #[must_use]
    pub fn with_image_magnify(mut self, filter: MagnifyFilter) -> Self {
        self.image_magnify = filter;
        self
    }

    /// Set the CMYK-JPEG polarity rule (`DCT-A1`), returning `self` for
    /// chaining.
    #[must_use]
    pub fn with_cmyk_jpeg_polarity(mut self, polarity: CmykJpegPolarity) -> Self {
        self.cmyk_jpeg_polarity = polarity;
        self
    }

    /// Set the image-decode memory budget and pixel cap, returning `self`
    /// for chaining.
    #[must_use]
    pub fn with_decode_limits(mut self, limits: DecodeLimits) -> Self {
        self.decode_limits = limits;
        self
    }

    /// Set [`Self::image_texel_dpi`], returning `self` for chaining.
    #[must_use]
    pub fn with_image_texel_dpi(mut self, dpi: Option<f32>) -> Self {
        self.image_texel_dpi = dpi;
        self
    }

    /// Set the missing-`/AS` policy (`AS-A1`), returning `self` for
    /// chaining.
    #[must_use]
    /// Override which optional-content groups are hidden for this render
    /// (§8.11), returning `self` for chaining.
    ///
    /// The set REPLACES the document's default configuration. Build it
    /// from [`pdfcer_core::annot::optional_content_default_off`] and apply
    /// the operator's toggles — passing only the groups the operator
    /// touched would show every layer the document had turned off. See
    /// [`crate::LayerVisibility`].
    pub fn with_layers(mut self, layers: crate::LayerVisibility) -> Self {
        self.layers = Some(layers);
        self
    }

    /// Leave these annotations out of the render (see
    /// [`Self::omit_annotations`]), returning `self` for chaining.
    ///
    /// ```
    /// use pdfcer_core::object::ObjId;
    /// let options = pdfcer_render::RenderOptions::default()
    ///     .with_omit_annotations([ObjId::new(12, 0)]);
    /// assert_eq!(options.omit_annotations, [ObjId::new(12, 0)]);
    /// ```
    #[must_use]
    pub fn with_omit_annotations(
        mut self,
        ids: impl IntoIterator<Item = pdfcer_core::object::ObjId>,
    ) -> Self {
        self.omit_annotations = ids.into_iter().collect();
        self
    }

    /// Render as a VIEWER at this magnification, applying `View`-event
    /// `/AS` usage applications (§8.11.4.4). See
    /// [`RenderOptions::view_magnification`] — do not call this on a
    /// print or aggregate path.
    #[must_use]
    pub fn with_view_magnification(mut self, magnification: f32) -> Self {
        self.view_magnification = Some(magnification);
        self
    }

    pub fn with_missing_as(mut self, policy: MissingAppearanceState) -> Self {
        self.missing_as = policy;
        self
    }

    /// Set what the finished page is composited onto (`Pass 248.0`),
    /// returning `self` for chaining. See [`PageBackdrop`].
    ///
    /// Same `#[non_exhaustive]` consuming-builder reasoning as
    /// [`Self::with_annotations`].
    ///
    /// # Example
    ///
    /// ```
    /// use pdfcer_render::{PageBackdrop, RenderOptions};
    ///
    /// let options = RenderOptions::default().with_backdrop(PageBackdrop::Transparent);
    /// assert_eq!(options.backdrop, PageBackdrop::Transparent);
    /// ```
    #[must_use]
    pub fn with_backdrop(mut self, backdrop: PageBackdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    /// The backdrop a render actually uses: [`Self::backdrop`], except
    /// that an [`crate::InvisibleTextPaint`] with `only` set forces
    /// [`PageBackdrop::Transparent`].
    #[must_use]
    pub const fn effective_backdrop(&self) -> PageBackdrop {
        match self.invisible_text {
            Some(paint) if paint.only => PageBackdrop::Transparent,
            _ => self.backdrop,
        }
    }

    /// Paint invisible text visibly (`Some`) or not at all (`None`, the
    /// default), returning `self` for chaining. See
    /// [`crate::InvisibleTextPaint`].
    #[must_use]
    pub const fn with_invisible_text(mut self, paint: Option<crate::InvisibleTextPaint>) -> Self {
        self.invisible_text = paint;
        self
    }

    /// Set how a widget with no `/AP` is painted, returning `self` for
    /// chaining. See [`RenderOptions::widgets_without_ap`].
    #[must_use]
    pub const fn with_widgets_without_ap(mut self, mode: crate::WidgetsWithoutAp) -> Self {
        self.widgets_without_ap = mode;
        self
    }

    /// Set whether `/NeedAppearances` redraws text and choice widgets,
    /// returning `self` for chaining. See [`RenderOptions::need_appearances`].
    #[must_use]
    pub const fn with_need_appearances(mut self, mode: crate::NeedAppearances) -> Self {
        self.need_appearances = mode;
        self
    }

    /// Set the fillable-field highlight, returning `self` for chaining. See
    /// [`RenderOptions::field_highlight`].
    #[must_use]
    pub const fn with_field_highlight(mut self, highlight: Option<crate::FieldHighlight>) -> Self {
        self.field_highlight = highlight;
        self
    }

    /// Set which appearance widgets are drawn in, returning `self` for
    /// chaining. See [`RenderOptions::widget_state`].
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::annot::AppearanceKind;
    /// use pdfcer_render::RenderOptions;
    ///
    /// let options = RenderOptions::default().with_widget_state(AppearanceKind::Down);
    /// assert_eq!(options.widget_state, AppearanceKind::Down);
    /// ```
    #[must_use]
    pub const fn with_widget_state(mut self, kind: pdfcer_core::annot::AppearanceKind) -> Self {
        self.widget_state = kind;
        self
    }

    /// Set per-annotation appearance choices, returning `self` for chaining.
    /// See [`RenderOptions::appearance_states`].
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_core::annot::AppearanceKind;
    /// use pdfcer_core::object::ObjId;
    /// use pdfcer_render::RenderOptions;
    ///
    /// let one = ObjId::new(12, 0);
    /// let options =
    ///     RenderOptions::default().with_appearance_states([(one, AppearanceKind::Rollover)]);
    /// assert_eq!(options.appearance_states, [(one, AppearanceKind::Rollover)]);
    /// ```
    #[must_use]
    pub fn with_appearance_states(
        mut self,
        states: impl IntoIterator<
            Item = (
                pdfcer_core::object::ObjId,
                pdfcer_core::annot::AppearanceKind,
            ),
        >,
    ) -> Self {
        self.appearance_states = states.into_iter().collect();
        self
    }

    /// Set how a markup annotation with no `/AP` is painted, returning
    /// `self` for chaining. See [`RenderOptions::markup_without_ap`].
    #[must_use]
    pub const fn with_markup_without_ap(mut self, mode: crate::MarkupWithoutAp) -> Self {
        self.markup_without_ap = mode;
        self
    }

    /// Set what a no-`/AP` `/FreeText`'s `/C` colours, returning `self` for
    /// chaining. See [`RenderOptions::free_text_c`].
    #[must_use]
    pub const fn with_free_text_c(mut self, mode: crate::FreeTextC) -> Self {
        self.free_text_c = mode;
        self
    }

    /// Set whether overprint is simulated, returning `self` for chaining.
    #[must_use]
    pub const fn with_overprint_preview(mut self, preview: crate::OverprintPreview) -> Self {
        self.overprint_preview = preview;
        self
    }

    /// Set the separation preview, returning `self` for chaining.
    #[must_use]
    pub fn with_separation_preview(mut self, preview: Option<crate::SeparationPreview>) -> Self {
        self.separation_preview = preview;
        self
    }

    /// The rendering-decision subset of these options, as the one value
    /// the interpreter and the annotation walk thread down.
    ///
    /// Deliberately a *projection* rather than a stored field: the
    /// builders above set individual options, and a stored bundle would
    /// have to be rebuilt by every one of them or go stale. Projecting on
    /// demand makes staleness unrepresentable.
    #[must_use]
    pub const fn policy(&self) -> RenderPolicy<'_> {
        RenderPolicy {
            cmyk_intent: self.cmyk_intent,
            max_cmyk_buffer_bytes: self.max_cmyk_buffer_bytes,
            page_blend_space_source: self.page_blend_space_source,
            black_point_compensation: self.black_point_compensation,
            preserve_calibrated_cmyk: self.preserve_calibrated_cmyk,
            overprint_zero_tint_scope: self.overprint_zero_tint_scope,
            spot_colorant_device_model: self.spot_colorant_device_model,
            mesh_patch_padding: self.mesh_patch_padding,
            mask_resample: self.mask_resample,
            image_minify: self.image_minify,
            image_magnify: self.image_magnify,
            cmyk_jpeg_polarity: self.cmyk_jpeg_polarity,
            decode_limits: self.decode_limits,
            image_texel_dpi: self.image_texel_dpi,
            device_dpi: None,
            missing_as: self.missing_as,
            layers: self.layers.as_ref(),
            view_magnification: self.view_magnification,
            subpixel_culling: self.subpixel_culling,
            stroke_display: self.stroke_display,
            edge_antialiasing: self.edge_antialiasing,
            print_intent: self.print_intent,
            omit_annotations: self.omit_annotations.as_slice(),
            invisible_text: self.invisible_text,
            overprint_preview: self.overprint_preview,
            widgets_without_ap: self.widgets_without_ap,
            proof_destination: match &self.separation_preview {
                Some(crate::SeparationPreview {
                    soft_proof: Some(proof),
                    ..
                }) => Some(proof.profile()),
                _ => None,
            },
            need_appearances: self.need_appearances,
            field_highlight: self.field_highlight,
            widget_state: self.widget_state,
            appearance_states: self.appearance_states.as_slice(),
            markup_without_ap: self.markup_without_ap,
            free_text_c: self.free_text_c,
        }
    }

    /// [`Self::policy`] for a page whose user space `ctm` maps to device
    /// pixels (`[sx, ky, kx, sy]`; translation is irrelevant), so
    /// [`Self::image_texel_dpi`] can become a per-image reduction. A
    /// supersampled raster's finer grid is in `ctm`, which keeps the cap
    /// relative to output pixels.
    pub(crate) fn policy_for_page(&self, user_unit: f64, ctm: [f64; 4]) -> RenderPolicy<'_> {
        let mut policy = self.policy();
        let det = ctm[0].mul_add(ctm[3], -(ctm[1] * ctm[2])).abs();
        // A user unit is `user_unit / 72` inch (§14.11.2 Table 30).
        let dpi = det.sqrt() * 72.0 / user_unit;
        if dpi.is_finite() && dpi > 0.0 {
            #[allow(clippy::cast_possible_truncation)] // a pixel density fits an f32
            let dpi = dpi as f32;
            policy.device_dpi = Some(dpi);
        }
        policy
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod render_policy_tests {
    use super::{DecodeLimits, RenderOptions, RenderPolicy};

    #[test]
    fn settings_defaults_match_render_defaults() {
        // The two halves of every R169 knob: `Settings` is what the
        // operator's file says, `RenderOptions` is what the renderer does
        // when nobody said anything. If they disagree, "the default"
        // silently means two different things depending on whether a
        // settings file happens to exist — which is the exact failure the
        // settings module's own docs warn about, one crate boundary over.
        let settings = pdfcer_core::settings::Settings::default();
        let options = RenderOptions::default();
        assert_eq!(settings.cmyk_intent, options.cmyk_intent);
        assert_eq!(settings.mesh_patch_padding, options.mesh_patch_padding);
        assert_eq!(settings.mask_resample, options.mask_resample);
        assert_eq!(settings.image_minify, options.image_minify);
        assert_eq!(settings.cmyk_jpeg_polarity, options.cmyk_jpeg_polarity);
        assert_eq!(settings.missing_as, options.missing_as);
        assert_eq!(settings.free_text_c, options.free_text_c);
    }

    #[test]
    fn the_policy_projection_carries_every_field() {
        // A field added to `RenderPolicy` but forgotten in `policy()`
        // would compile and would silently ignore the operator's choice.
        // Building a non-default options value and comparing the whole
        // projection catches that without naming the fields twice.
        // `layers` is the one field whose value is BORROWED from the
        // options, so it is set here too: a projection that dropped it
        // would render every layer the document turns off, which is
        // exactly the operator choice this gate exists to protect.
        let hidden = crate::LayerVisibility::hiding([pdfcer_core::object::ObjId::new(10, 0)]);
        let options = RenderOptions::default()
            .with_cmyk_intent(pdfcer_core::settings::CmykIntent::NeutralBlack)
            .with_page_blend_space_source(pdfcer_core::settings::PageBlendSpaceSource::DeviceNative)
            .with_black_point_compensation(false)
            .with_overprint_zero_tint_scope(
                pdfcer_core::settings::OverprintZeroTintScope::DeviceCmykOnly,
            )
            .with_mesh_patch_padding(pdfcer_core::settings::MeshPatchPadding::None)
            .with_mask_resample(pdfcer_core::settings::MaskResample::Bilinear)
            .with_image_minify(pdfcer_core::settings::MinifyFilter::Smooth)
            .with_cmyk_jpeg_polarity(pdfcer_core::settings::CmykJpegPolarity::InvertOnApp14)
            .with_decode_limits(DecodeLimits::new(12_345).with_max_pixels(Some(678)))
            .with_missing_as(pdfcer_core::settings::MissingAppearanceState::FirstEntry)
            .with_max_cmyk_buffer_bytes(Some(64 * 1024 * 1024))
            .with_layers(hidden.clone())
            .with_view_magnification(2.5)
            .with_image_magnify(pdfcer_core::settings::MagnifyFilter::Smooth)
            .with_invisible_text(Some(
                crate::InvisibleTextPaint::new([1, 2, 3]).with_only(true),
            ))
            .with_overprint_preview(crate::OverprintPreview::Off)
            .with_widgets_without_ap(crate::WidgetsWithoutAp::Blank)
            .with_need_appearances(crate::NeedAppearances::AsStored)
            .with_field_highlight(Some(crate::FieldHighlight::new([1, 2, 3, 4], [5, 6, 7, 8])))
            .with_widget_state(pdfcer_core::annot::AppearanceKind::Down)
            .with_appearance_states([(
                pdfcer_core::object::ObjId::new(3, 0),
                pdfcer_core::annot::AppearanceKind::Rollover,
            )])
            .with_markup_without_ap(crate::MarkupWithoutAp::Blank)
            .with_free_text_c(crate::FreeTextC::Border)
            .with_preserve_calibrated_cmyk(true)
            .with_image_texel_dpi(Some(150.0));
        assert_eq!(
            options.policy(),
            RenderPolicy {
                cmyk_intent: pdfcer_core::settings::CmykIntent::NeutralBlack,
                // NOT the default, and deliberately SMALLER than it — a
                // ceiling test that only ever moves upward would pass on a
                // projection that quietly substituted the constant.
                max_cmyk_buffer_bytes: Some(64 * 1024 * 1024),
                // NOT the default. This test proves a builder call reaches
                // the policy, and a field left at its default would pass
                // whether or not `with_page_blend_space_source` did anything.
                page_blend_space_source: pdfcer_core::settings::PageBlendSpaceSource::DeviceNative,
                // NOT the default (`true`).
                black_point_compensation: false,
                // NOT the default (`GreyAsKOnly`), for the same reason as the
                // two above: a projection that dropped this field would still
                // match if the expected value were the default.
                overprint_zero_tint_scope:
                    pdfcer_core::settings::OverprintZeroTintScope::DeviceCmykOnly,
                spot_colorant_device_model: pdfcer_core::settings::SpotColorantDeviceModel::default(
                ),
                mesh_patch_padding: pdfcer_core::settings::MeshPatchPadding::None,
                mask_resample: pdfcer_core::settings::MaskResample::Bilinear,
                image_minify: pdfcer_core::settings::MinifyFilter::Smooth,
                // NOT the default (`PointSample`).
                image_magnify: pdfcer_core::settings::MagnifyFilter::Smooth,
                cmyk_jpeg_polarity: pdfcer_core::settings::CmykJpegPolarity::InvertOnApp14,
                // NOT the default, on both figures.
                decode_limits: DecodeLimits::new(12_345).with_max_pixels(Some(678)),
                image_texel_dpi: Some(150.0),
                // Only `policy_for_page` knows the device.
                device_dpi: None,
                missing_as: pdfcer_core::settings::MissingAppearanceState::FirstEntry,
                layers: Some(&hidden),
                view_magnification: Some(2.5),
                // Not set by any `with_*` above, so it must still be the
                // default. That is the assertion, not the boilerplate:
                // this test exists to catch a knob that reaches
                // `RenderOptions` and never reaches `RenderPolicy`.
                subpixel_culling: false,
                // Not set by any `with_*` above, so it must still be the
                // default — same carried-field assertion as its sibling.
                stroke_display: crate::font::StrokeDisplay::Actual,
                // Not set by any `with_*` above — same carried-field assertion.
                edge_antialiasing: crate::font::EdgeAntialiasing::On,
                // NOT the default (`false`).
                preserve_calibrated_cmyk: true,
                omit_annotations: &[],
                invisible_text: Some(crate::InvisibleTextPaint::new([1, 2, 3]).with_only(true)),
                // NOT the default (`Simulate`).
                overprint_preview: crate::OverprintPreview::Off,
                // NOT the default (`Draw`).
                widgets_without_ap: crate::WidgetsWithoutAp::Blank,
                proof_destination: None,
                // NOT the default (`Honour`).
                need_appearances: crate::NeedAppearances::AsStored,
                // NOT the default (`None`).
                field_highlight: Some(crate::FieldHighlight::new([1, 2, 3, 4], [5, 6, 7, 8])),
                // NOT the default (`Normal`).
                widget_state: pdfcer_core::annot::AppearanceKind::Down,
                // NOT the default (empty).
                appearance_states: &[(
                    pdfcer_core::object::ObjId::new(3, 0),
                    pdfcer_core::annot::AppearanceKind::Rollover,
                )],
                // NOT the default (`FromGeometry`).
                markup_without_ap: crate::MarkupWithoutAp::Blank,
                // NOT the default (`Fill`).
                free_text_c: crate::FreeTextC::Border,
                print_intent: false,
            }
        );
        assert_ne!(options.policy(), RenderPolicy::default());
    }
}
