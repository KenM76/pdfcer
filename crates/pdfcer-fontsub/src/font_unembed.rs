//! Font **unembedding** — planning the removal of an embedded font program,
//! and stating everything the removal changes before it changes anything.
//!
//! This is the *action* half of the font-cleanup story. [`pdfcer_fonts::fontinfo`]
//! is the *report* half, and this module **consumes its
//! [`Removability`] verdict rather than
//! deriving one of its own**. There is exactly one classifier in pdfcer, so
//! the panel that says "this font can go" and the command that makes it go
//! cannot disagree. Nothing here re-reads an `/Encoding`, re-checks a
//! symbolic flag, or re-decides what `Identity-H` means; if a verdict is
//! wrong it is wrong in one place.
//!
//! Nothing in this module mutates a document. It produces an
//! [`UnembedPlan`] — a description of what *would* happen — and
//! `EditSession::unembed_fonts`
//! executes it through the command log. The split exists because rule 4
//! (fuzzy, never sneaky) requires the operator to see the consequences
//! before they become document state, and a preview that ran different code
//! from the commit would be a disclosure that could lie.
//!
//! # What unembedding actually is
//!
//! Remove `/FontFile`, `/FontFile2` or `/FontFile3` from the
//! `/FontDescriptor` (§9.9 Table 126), leaving a font reference the reader
//! satisfies by **substitution**. §9.8.1 states that this is what the rest
//! of the descriptor is *for*:
//!
//! > "These font metrics provide information that enables a conforming
//! > reader to **synthesize a substitute font or select a similar font when
//! > the font program is unavailable**."
//!
//! So the operation is not a mutilation of the descriptor — it moves the
//! descriptor from its secondary job (carrying a program) back to its
//! primary one (describing a face well enough to stand one in). Everything
//! §9.8.1 names as substitution input — `/Flags`, `/FontBBox`,
//! `/ItalicAngle`, `/Ascent`, `/Descent`, `/CapHeight`, `/StemV`,
//! `/MissingWidth` — is therefore **kept**, and so is the font dictionary's
//! `/Widths` array. Removing any of them would break the substitution the
//! operation depends on.
//!
//! # The rule that decides everything else
//!
//! **Only a font whose verdict is
//! [`Removability::Removable`] may
//! be unembedded.** Every other verdict refuses **by name, with its reason
//! shown** — never silently, never merely absent from a list.
//!
//! That is a deliberate divergence from Acrobat, which refuses the same
//! fonts *silently*: the font simply does not appear in the Optimizer's
//! unembed list, with no reason given anywhere on screen (sourced to a
//! former Adobe Principal Scientist in
//! `Acrobat_Features/optimize__font_unembedding.md`, and independently
//! corroborated by a user whose largest font was absent from the list with
//! no explanation).
//!
//! Refusal is not the edge case, and the shape of it was measured rather
//! than assumed. `tools/unembed-sweep` over **4,023 real-world files**
//! (pdfbox, pdfium, qpdf, pdf20examples, veraPDF-corpus) examined 3,097
//! distinct fonts, of which 1,560 carried a readable embedded program:
//!
//! | Verdict | Share of the 1,560 embedded |
//! |---|---|
//! | `unknown-symbolic-builtin` | 53.6 % |
//! | `removable` | 28.8 % |
//! | `blocked-identity` | 12.9 % |
//! | `unknown-embedded-cmap` | 4.4 % |
//! | `unknown-predefined-cmap` | 0.4 % |
//!
//! **Seven embedded fonts in ten refuse.** A refusal path that was an
//! afterthought would therefore be the path most operators actually take.
//!
//! The other two denominators the same sweep reports, because a table
//! headed "refusal reasons" invites a reader to supply whichever one they
//! had in mind — and one of them was mislabelled once, in a commit message,
//! before anyone re-derived it. Of the **2,648 fonts that refused**,
//! `not-embedded` is 56.1 % and `unknown-symbolic-builtin` is 31.6 %; the
//! same 836 symbolic fonts are 53.6 % of the *embedded* set above. Both
//! figures are correct and they answer different questions. The 1,560
//! denominator is `3,097 − 1,485 not-embedded − 49 Type 3 − 3 unreadable`:
//! every font that actually carries a readable program.
//!
//! **This differs from the smaller measurement the Pass brief carried**,
//! and both are kept because they are different measurements rather than a
//! correction. A 400-file sample recorded 466 fonts / 117 embedded and put
//! `removable` at 48 % with `blocked-identity` at 34 %. Over ten times the
//! corpus the dominant blocker is not glyph-index encoding at all — it is a
//! **symbolic font with no `/Encoding`**, where §9.6.6.1 sends the codes
//! through the program's own `cmap` and the answer is genuinely unknown
//! rather than knowably unsafe. The design consequence is the same either
//! way (refuse, and say why), but anyone sizing the *value* of a future
//! re-encoding Pass should size it against `unknown-symbolic-builtin`.
//!
//! # Two decisions this module makes, and Acrobat does not answer
//!
//! ## 1. The subset tag is STRIPPED (default), and the descriptor follows
//!
//! 87 % of embedded fonts in the corpus are subsets, named `ABCDEF+Arial`
//! per §9.6.4 ("a tag followed by a plus sign… exactly six uppercase
//! letters"). Whether Acrobat strips that tag from the finished file's
//! `/BaseFont` when it unembeds is an explicit **GAP** in the parity
//! research — no source found either way — so this is pdfcer's own decision,
//! made from the standard rather than inferred from a product.
//!
//! **`ABCDEF+Arial` names a subset that no longer exists.** §9.6.4 gives
//! the tag exactly one job: it lets a reader *"recognize font subsets and
//! merge documents containing different subsets of the same font."* After
//! the program is gone there is no subset in the file to recognise, and the
//! name has silently changed role — it is now a **substitution key**, the
//! string a reader matches against installed faces. No clause of ISO 32000
//! requires a reader to strip the tag before matching, so `ABCDEF+Arial` is
//! a face name that matches nothing on any system, and what a viewer does
//! next is undefined.
//!
//! Acrobat's own Optimizer batch syntax accepts `+Helvetica` to mean "any
//! subset of Helvetica", which shows Acrobat treats the tag as noise **for
//! matching**; it says nothing about what it writes. That is corroboration
//! for the direction, not a source for the behaviour.
//!
//! **`/FontName` moves with `/BaseFont`, and that part is a `shall`.**
//! §9.8.1 Table 122: *"`FontName` … **shall be the same as the value of
//! `BaseFont`** in the font or CIDFont dictionary that refers to this font
//! descriptor."* So the two are renamed together or not at all; a stripped
//! `/BaseFont` beside a tagged `/FontName` would be a conformance defect
//! introduced by the cleanup.
//!
//! **A name that carries no tag is not renamed**, and neither is one whose
//! `+` is not a §9.6.4 tag — [`split_subset_tag`] is strict in both
//! directions (five letters, seven letters, any lowercase, or nothing after
//! the `+` all mean "no tag, this is the name"), and pdfcer mangling a font
//! genuinely called `AB+Condensed` would be pdfcer inventing data.
//!
//! The policy is overridable ([`SubsetTagPolicy::Keep`]) because a caller
//! comparing pdfcer's output against another tool's byte-for-byte has a
//! legitimate reason to want the name untouched — but the default is the
//! decision above, and the rename is always disclosed.
//!
//! ## 2. `/CIDSet` and `/CharSet` go with the program
//!
//! Both are optional descriptor entries that describe **which glyphs the
//! font program contains**. §9.9: subsetting *"may be indicated by the
//! presence of a `CharSet` or `CIDSet` entry in the font descriptor **that
//! refers to the font file**"* — a `may`, and one whose subject is the font
//! file that is being deleted.
//!
//! `/CIDSet`'s Table 124 wording settles it: *"A stream identifying which
//! CIDs are present in **the CIDFont file**. **If this entry is present,
//! the CIDFont shall contain only a subset** of the glyphs…"* That `shall`
//! is conditioned on the entry's presence, and after unembedding the
//! CIDFont contains no glyphs at all — so leaving the entry leaves a
//! `shall` the file cannot satisfy. It is also a **stream**, so removing it
//! frees an object and reclaims bytes.
//!
//! `/CharSet` (Table 122, Type 1 only) is the simple-font analogue: *"A
//! string listing the character names **defined in a font subset**."* Same
//! subject, same conclusion; it is a string rather than a stream, so it
//! costs the descriptor a key and frees no object.
//!
//! Neither is required for substitution — §9.8.1's list of what a reader
//! uses to synthesize a face does not include them — so removing them costs
//! the operation nothing and removes two assertions that have become false.
//!
//! **`/CIDSet` is unreachable in practice today**, and is handled anyway.
//! `Removable` is currently only ever produced for a *simple* font
//! (`Type1`/`MMType1`/`TrueType`), and `/CIDSet` belongs on a CIDFont
//! descriptor — so a conforming document cannot present the combination.
//! It is removed when found because a descriptor carrying it is malformed
//! in a way that says "this used to be a subset", and leaving it would
//! preserve exactly the false claim the paragraph above rejects.
//!
//! # What is NOT changed, and why each stays
//!
//! | Entry | Kept because |
//! |---|---|
//! | `/Widths`, `/FirstChar`, `/LastChar` | Table 111: the reader positions text from `/Widths`, not from the program. They are what keeps every glyph's *advance* identical after substitution. Removing them would move the text. |
//! | `/Flags`, `/FontBBox`, `/ItalicAngle`, `/StemV`, `/Ascent`, `/Descent`, `/CapHeight` | §9.8.1 — this is the substitution input. They describe the subset rather than the whole face, which is imprecise but is strictly better than nothing. |
//! | `/Encoding`, `/Differences` | The verdict `Removable` **means** these define the codes independently of the program. They are the reason removal is safe. |
//! | `/ToUnicode` | Text extraction and search are unaffected by unembedding and must stay that way. |
//! | The content streams | Not touched at all. No glyph moves; no operator changes. |
//!
//! # Appearance WILL change, and the disclosure says so as a fact
//!
//! `/Widths` are preserved, so each glyph occupies exactly the same advance
//! it did. The **glyph itself** is drawn by whatever face the reader
//! substitutes, whose own advances are not those widths. Table 111 requires
//! `/Widths` to be *"consistent with the actual widths given in the font
//! program"* — a requirement that was true of the program just deleted and
//! is not true of the substitute. The visible result is letters that sit
//! too loosely or too tightly inside correctly-placed cells, with different
//! shapes and stroke weights.
//!
//! This is stated as a certainty rather than a risk. It is not a
//! probabilistic warning; it is what the operation does.
//!
//! # Hazards this module exists to get right
//!
//! **A shared font program must not be freed.** Two font dictionaries can
//! legally point at one `/FontFile2` stream, or at one `/FontDescriptor`.
//! Unembedding one of them and freeing the shared object would silently
//! break the other. [`UnembedPlan`] resolves sharing across the **whole
//! inventory** before planning anything: a program object is freed only
//! when every font that reaches it is in the same operation, and a
//! descriptor shared with a font that is *not* in the operation blocks that
//! font outright ([`UnembedBlocker::DescriptorShared`]) rather than
//! quietly editing an object someone else owns.
//!
//! **Stated limit, in the same shape as
//! `EditSession::appearance_streams_owned_by`'s:** the sharing census is
//! over the font inventory, not over the whole object graph. A `/FontFile2`
//! stream referenced from somewhere that is not a font descriptor — which
//! no producer in the corpus emits — would not be seen. Closing that needs
//! a whole-document reference count, which pdfcer does not have; the bound
//! is stated rather than hidden.
//!
//! **A direct font dictionary cannot be edited.** A resource entry may hold
//! a font dictionary inline rather than by reference. It has no object
//! identity, so the overlay has nothing to write, and it is blocked by name
//! ([`UnembedBlocker::FontNotIndirect`]) rather than skipped.
//!
//! **Incremental save reclaims nothing.** This is the module's most
//! counter-intuitive fact and it is carried in the plan itself
//! ([`UnembedPlan::bytes_reclaimable`]'s docs). An incremental update
//! *appends* a revision; the deleted program's bytes remain in the prior
//! revision and the file gets **larger**. Only a full rewrite drops them.
//! An operator whose entire goal is a smaller file must be told which save
//! mode delivers it.
//!
//! # Spec sources
//!
//! - ISO 32000-1 §9.8.1 Table 122 — descriptor entries; `/FontName` *shall*
//!   equal `/BaseFont`; the substitution-metrics rationale; `/CharSet`
//!   - `D:\Dev\Rag-Specialized\PDF_Spec\iso32000\iso32000__s__9.8.md`
//! - ISO 32000-1 §9.8.3 Table 124 — `/CIDSet` (same file)
//! - ISO 32000-1 §9.9 Table 126/127 — `/FontFile*`; subset indication is a
//!   `may` — `iso32000__s__9.9.md`
//! - ISO 32000-1 §9.6.4 — subset tags: "exactly six uppercase letters"
//!   - `iso32000__s__9.6.md`
//! - ISO 32000-1 §9.6.2.1 Table 111 — `/Widths` and its consistency
//!   requirement (same file)
//! - ISO 32000-1 §7.5.6 — an update section carries changed objects only
//! - ISO 19005 (PDF/A, all parts) — fonts *shall* be embedded; see
//!   [`PdfaClaim`]

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_fonts::fontinfo::{
    FontInventory, FontRecord, ProgramKey, Removability, split_subset_tag,
};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::view::DocumentView;

pub use pdfcer_preflight::claim::{MAX_METADATA_SCAN_BYTES, PdfaClaim, detect_pdfa};

// ---------------------------------------------------------------------------
// The request
// ---------------------------------------------------------------------------

/// What to unembed.
///
/// Three shapes rather than one, because the three callers ask genuinely
/// different questions: a GUI has an object identity in hand, a CLI has a
/// name the operator typed, and "everything that can go" is the batch case
/// the whole feature exists for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnembedSelection {
    /// Every font whose verdict is
    /// [`Removability::Removable`].
    AllRemovable,
    /// Fonts named by `/BaseFont` **or** by the de-prefixed family name.
    ///
    /// Both spellings match, because an operator reading a font list sees
    /// the family name (`Arial`) while the file spells it `ABCDEF+Arial`,
    /// and requiring the tag would make the obvious command fail. A name
    /// that matches nothing is reported in [`UnembedPlan::unmatched`] —
    /// never silently ignored, which is how a typo becomes "the tool did
    /// nothing and said it succeeded".
    Named(Vec<String>),
    /// Fonts by font-dictionary object identity. The shape a GUI row has.
    Objects(Vec<ObjId>),
}

/// Whether the §9.6.4 subset tag is stripped from the resulting name.
///
/// See the module docs for the reasoning; the default is [`Self::Strip`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SubsetTagPolicy {
    /// Remove the six-letter tag and the `+` from `/BaseFont` and
    /// `/FontName` together. The default: the name's job after unembedding
    /// is to match an installed face, and a tagged name matches none.
    #[default]
    Strip,
    /// Leave both names exactly as the file spells them.
    ///
    /// For a caller comparing pdfcer's output against another tool
    /// byte-for-byte, or one that has already established the reader on the
    /// far end strips tags itself.
    Keep,
}

/// One unembed request: what to remove, and how to name what is left.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnembedRequest {
    /// Which fonts.
    pub selection: UnembedSelection,
    /// What happens to a subset tag on the fonts that go.
    pub subset_tag: SubsetTagPolicy,
}

impl UnembedRequest {
    /// Every font the report says can go.
    #[must_use]
    pub fn all_removable() -> Self {
        Self {
            selection: UnembedSelection::AllRemovable,
            subset_tag: SubsetTagPolicy::Strip,
        }
    }

    /// Fonts named by `/BaseFont` or family name.
    #[must_use]
    pub fn named<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            selection: UnembedSelection::Named(names.into_iter().map(Into::into).collect()),
            subset_tag: SubsetTagPolicy::Strip,
        }
    }

    /// Fonts by font-dictionary object identity.
    #[must_use]
    pub fn objects<I: IntoIterator<Item = ObjId>>(ids: I) -> Self {
        Self {
            selection: UnembedSelection::Objects(ids.into_iter().collect()),
            subset_tag: SubsetTagPolicy::Strip,
        }
    }

    /// Keep the §9.6.4 subset tag on the resulting names.
    #[must_use]
    pub const fn keeping_subset_tag(mut self) -> Self {
        self.subset_tag = SubsetTagPolicy::Keep;
        self
    }
}

// ---------------------------------------------------------------------------
// The plan
// ---------------------------------------------------------------------------

/// Why one font will not be unembedded.
///
/// Every variant is a statement about **this document**, and every one is
/// reported by name. The whole point of the type is that no font is ever
/// silently absent from a result.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnembedBlocker {
    /// The report's verdict is not
    /// [`Removability::Removable`]. Carries the verdict so the reason
    /// sentence comes from the one classifier rather than being restated
    /// here — [`Removability::reason`] is the disclosure.
    NotRemovable(Removability),
    /// The font dictionary is a **direct** object inside a resource
    /// dictionary, so it has no identity for the overlay to write.
    ///
    /// Legal (§7.3.7 permits a direct dictionary anywhere a dictionary is
    /// allowed) and rare. Blocked rather than skipped, because a font that
    /// vanished from both the "removed" and the "refused" lists is exactly
    /// the silence this module exists to prevent.
    FontNotIndirect,
    /// The `/FontDescriptor` object is shared with at least one font that
    /// is **not** part of this operation, so removing the program from it
    /// would unembed that font too.
    DescriptorShared {
        /// The other font dictionaries reaching the same descriptor.
        with: Vec<ObjId>,
    },
    /// The font's `/FontDescriptor` could not be reached as a dictionary,
    /// so there is nothing to edit.
    ///
    /// A font classified `Removable` always had a readable program (the
    /// classifier requires it), so this is a structure that changed between
    /// the inventory and the plan, or a malformation the inventory tolerated.
    DescriptorUnreadable,
    /// The `/FontDescriptor` is a **direct** dictionary somewhere pdfcer
    /// cannot address — inside a composite font's descendant rather than
    /// inside the font dictionary itself.
    ///
    /// Legal, and unreachable in practice today: a composite font is never
    /// classified `Removable`. Blocked by name rather than by a silently
    /// wrong write, because the alternative is to re-emit a chain of
    /// containing objects the operator did not touch (rule 3).
    DescriptorNotAddressable,
}

impl UnembedBlocker {
    /// A stable, locale-invariant token for a machine-readable report.
    #[must_use]
    pub fn token(&self) -> &'static str {
        match self {
            Self::NotRemovable(verdict) => verdict.token(),
            Self::FontNotIndirect => "font-not-indirect",
            Self::DescriptorShared { .. } => "descriptor-shared",
            Self::DescriptorUnreadable => "descriptor-unreadable",
            Self::DescriptorNotAddressable => "descriptor-not-addressable",
        }
    }

    /// The sentence an operator reads.
    ///
    /// For [`Self::NotRemovable`] this delegates to
    /// [`Removability::reason`] — the same words the Fonts panel and
    /// `list-fonts` already show, because a font that refused in the report
    /// and refuses here must refuse for the *same stated reason*.
    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self {
            Self::NotRemovable(verdict) => verdict.reason(),
            Self::FontNotIndirect => {
                "This font dictionary is written directly into a page's resources rather than as \
                 its own numbered object, so there is no object to rewrite without re-emitting \
                 the page."
            }
            Self::DescriptorShared { .. } => {
                "This font shares its descriptor with another font that is not being changed. \
                 Removing the program here would remove it from that font as well."
            }
            Self::DescriptorUnreadable => {
                "This font's descriptor could not be read as a dictionary, so the entry naming \
                 the embedded program cannot be removed."
            }
            Self::DescriptorNotAddressable => {
                "This font's descriptor is written inline inside another object rather than as \
                 its own numbered object, so it cannot be rewritten without re-emitting objects \
                 the operation did not touch."
            }
        }
    }
}

/// A font that will not be unembedded, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnembedBlocked {
    /// The font dictionary's identity, or `None` for a direct dictionary.
    pub id: Option<ObjId>,
    /// `/BaseFont` exactly as the file spells it.
    pub base_font: Option<String>,
    /// The bytes its embedded program occupies, or `0` when it has none.
    /// Reported so a summary can say what refusing *cost*.
    pub stored_bytes: usize,
    /// Why.
    pub blocker: UnembedBlocker,
}

/// A font that will be unembedded, and everything that changes about it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnembedTarget {
    /// The font dictionary's identity.
    pub id: ObjId,
    /// `/BaseFont` exactly as the file spells it, before any rename.
    pub base_font: Option<String>,
    /// The descriptor object, or `None` when the descriptor is a direct
    /// dictionary inside the font dictionary (in which case the font
    /// dictionary itself carries the edit).
    pub descriptor_id: Option<ObjId>,
    /// Which key carries the program.
    pub program_key: ProgramKey,
    /// The program stream's object, when it is reached by reference.
    ///
    /// `None` for a program written as a direct stream — not legal
    /// (§7.3.8: a stream *shall* be an indirect object) but tolerated by
    /// the reader, in which case removing the key removes the bytes with it.
    pub program_id: Option<ObjId>,
    /// The bytes the program occupies in this file, from the inventory's
    /// `data_span` measurement.
    pub stored_bytes: usize,
    /// Whether the program object is freed by this operation.
    ///
    /// `false` when another font that is **not** in this operation also
    /// reaches the same stream — the key still comes out of this
    /// descriptor, but the bytes stay, and
    /// [`UnembedPlan::bytes_reclaimable`] does not count them.
    pub program_freed: bool,
    /// Other font dictionaries reaching the same program stream and
    /// remaining embedded. Non-empty exactly when `program_freed` is false.
    pub program_shared_with: Vec<ObjId>,
    /// The name the font will carry afterwards, when the subset tag is
    /// being stripped. `None` when there is no tag, when the policy is
    /// [`SubsetTagPolicy::Keep`], or when stripping would leave an empty
    /// name.
    pub rename: Option<String>,
    /// Whether a `/CIDSet` entry is removed with the program.
    pub cid_set_removed: bool,
    /// The `/CIDSet` stream's object, when it is freed. Its bytes are
    /// counted in [`UnembedPlan::bytes_reclaimable`].
    pub cid_set_id: Option<ObjId>,
    /// Whether a `/CharSet` entry is removed with the program.
    pub char_set_removed: bool,
    /// 1-based page numbers the font is reachable from, from the inventory.
    pub pages: Vec<u32>,
}

impl UnembedTarget {
    /// The bytes this target actually reclaims on a **full rewrite**.
    ///
    /// Zero when the program is shared and therefore not freed. `/CIDSet`
    /// bytes are not included: they are counted by the plan, which has the
    /// stream sizes, whereas this type carries only the program's.
    #[must_use]
    pub const fn reclaimed_bytes(&self) -> usize {
        if self.program_freed {
            self.stored_bytes
        } else {
            0
        }
    }
}

/// Everything unembedding would do, computed before anything changes.
///
/// Both a preview and the record of what happened: the same value is
/// returned by the preview query and by the committing call, so a front end
/// cannot show one thing and do another.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnembedPlan {
    /// The fonts that will lose their programs.
    pub targets: Vec<UnembedTarget>,
    /// The fonts that will not, each with its reason.
    ///
    /// For [`UnembedSelection::AllRemovable`] this is **every** other font
    /// in the document, including the ones that are simply not embedded —
    /// a shorter list is not actionable, which is the divergence from
    /// Acrobat this whole feature is built around.
    pub blocked: Vec<UnembedBlocked>,
    /// Names from [`UnembedSelection::Named`] that matched no font.
    pub unmatched: Vec<String>,
    /// Whether the document identifies itself as PDF/A.
    pub pdfa: PdfaClaim,
    /// Which font-bearing surfaces the inventory searched, and which it did
    /// not — carried through unchanged from [`pdfcer_fonts::fontinfo::inventory`]
    /// so a plan states the shape of its own evidence.
    pub coverage: pdfcer_fonts::fontinfo::SurfaceCoverage,
}

impl UnembedPlan {
    /// Whether this plan would change anything.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    /// The bytes a **full rewrite** would drop from the file.
    ///
    /// Every freed program plus every freed `/CIDSet` stream. A shared
    /// program that stays behind contributes nothing.
    ///
    /// # An incremental save reclaims NONE of this
    ///
    /// §7.5.6's update section is *appended*: the deleted objects get free
    /// cross-reference entries in the new section, and their bytes remain
    /// in the prior revision, which is still in the file. An incremental
    /// save after an unembed therefore produces a **larger** file. Only
    /// `EditSession::to_full_bytes`
    /// drops the bytes.
    ///
    /// This number is what the operator is trying to recover, so it is
    /// reported — but it must never be reported without the save mode that
    /// delivers it.
    #[must_use]
    pub fn bytes_reclaimable(&self) -> u64 {
        self.targets
            .iter()
            .map(|t| t.reclaimed_bytes() as u64)
            .sum()
    }

    /// How many blocked fonts carry each reason, keyed by
    /// [`UnembedBlocker::token`].
    #[must_use]
    pub fn blocker_counts(&self) -> BTreeMap<&'static str, usize> {
        let mut out = BTreeMap::new();
        for b in &self.blocked {
            let n: &mut usize = out.entry(b.blocker.token()).or_insert(0);
            *n = n.saturating_add(1);
        }
        out
    }

    /// Whether any target's `/BaseFont` is being renamed.
    #[must_use]
    pub fn renames_any(&self) -> bool {
        self.targets.iter().any(|t| t.rename.is_some())
    }
}

// ---------------------------------------------------------------------------
// Planning
// ---------------------------------------------------------------------------

/// Build the plan for `request` over `inventory`, resolving object
/// identities against `graph`.
///
/// Pure: reads the graph, allocates a plan, changes nothing. The committing
/// side (`EditSession::unembed_fonts`)
/// calls exactly this function and then executes what it returns, so the
/// preview and the commit cannot diverge.
///
/// # The order of the work, which is the argument
///
/// 1. **Resolve every font's descriptor and program object** — for all
///    fonts, not only the selected ones, because sharing can only be
///    detected across the whole set.
/// 2. **Select** by name / identity / verdict.
/// 3. **Block** everything not selected-and-removable, by name and reason.
/// 4. **Decide freeing** — a program object is freed only when every font
///    reaching it is a target.
///
/// Steps 1 and 4 are why this is not simply "for each selected font, delete
/// its `/FontFile`": two fonts sharing one program is legal, and the naive
/// loop would free a stream another font still needs.
///
/// # Never fails
///
/// Every fault is data in the plan. A malformed descriptor becomes an
/// [`UnembedBlocker`], not an error, for the same reason
/// [`pdfcer_fonts::fontinfo::inventory`] is infallible: refusing the whole
/// operation over one damaged font would cost the operator every undamaged
/// one.
#[must_use]
pub fn plan(
    view: &DocumentView<'_>,
    inventory: &FontInventory,
    request: &UnembedRequest,
) -> UnembedPlan {
    // ---- 1. locate ------------------------------------------------------
    let located: Vec<Located> = inventory
        .fonts
        .iter()
        .map(|record| locate(view, record))
        .collect();

    // How many fonts reach each descriptor / program object. Counted over
    // the WHOLE inventory, which is the only scope in which sharing is
    // visible.
    let mut descriptor_users: BTreeMap<ObjId, Vec<ObjId>> = BTreeMap::new();
    let mut program_users: BTreeMap<ObjId, Vec<ObjId>> = BTreeMap::new();
    for l in &located {
        let Some(font_id) = l.record.id else { continue };
        if let Some(d) = l.descriptor_id {
            descriptor_users.entry(d).or_default().push(font_id);
        }
        if let Some(p) = l.program_id {
            program_users.entry(p).or_default().push(font_id);
        }
    }

    // ---- 2. select ------------------------------------------------------
    let mut unmatched: Vec<String> = Vec::new();
    let selected: BTreeSet<usize> = match &request.selection {
        UnembedSelection::AllRemovable => located
            .iter()
            .enumerate()
            .filter(|(_, l)| l.record.removability.is_removable())
            .map(|(i, _)| i)
            .collect(),
        UnembedSelection::Objects(ids) => {
            let wanted: BTreeSet<ObjId> = ids.iter().copied().collect();
            let hit: BTreeSet<usize> = located
                .iter()
                .enumerate()
                .filter(|(_, l)| l.record.id.is_some_and(|id| wanted.contains(&id)))
                .map(|(i, _)| i)
                .collect();
            // An object id that named no font is reported the same way an
            // unmatched name is: a GUI whose row went stale must not be
            // told the operation succeeded.
            let found: BTreeSet<ObjId> = hit
                .iter()
                .filter_map(|i| located.get(*i).and_then(|l| l.record.id))
                .collect();
            for id in &wanted {
                if !found.contains(id) {
                    unmatched.push(format!("{id}"));
                }
            }
            hit
        }
        UnembedSelection::Named(names) => {
            let mut hit = BTreeSet::new();
            for name in names {
                let mut any = false;
                for (i, l) in located.iter().enumerate() {
                    if matches_name(l.record, name) {
                        hit.insert(i);
                        any = true;
                    }
                }
                if !any {
                    unmatched.push(name.clone());
                }
            }
            hit
        }
    };

    // ---- 3. split into targets and blocked ------------------------------
    let mut targets: Vec<UnembedTarget> = Vec::new();
    let mut blocked: Vec<UnembedBlocked> = Vec::new();
    // Font ids that will be unembedded, needed by step 4 and computed here
    // so the freeing decision sees the final target set.
    let mut target_ids: BTreeSet<ObjId> = BTreeSet::new();

    for (i, l) in located.iter().enumerate() {
        let record = l.record;
        if !selected.contains(&i) {
            // Not asked for. Only reported as blocked when the caller asked
            // for "everything removable" — under an explicit selection a
            // font the operator did not name is not a refusal, and listing
            // it as one would bury the fonts that ARE refusals.
            if matches!(request.selection, UnembedSelection::AllRemovable) {
                blocked.push(UnembedBlocked {
                    id: record.id,
                    base_font: record.base_font.clone(),
                    stored_bytes: record.stored_bytes(),
                    blocker: UnembedBlocker::NotRemovable(record.removability.clone()),
                });
            }
            continue;
        }

        if !record.removability.is_removable() {
            blocked.push(UnembedBlocked {
                id: record.id,
                base_font: record.base_font.clone(),
                stored_bytes: record.stored_bytes(),
                blocker: UnembedBlocker::NotRemovable(record.removability.clone()),
            });
            continue;
        }
        let Some(font_id) = record.id else {
            blocked.push(UnembedBlocked {
                id: None,
                base_font: record.base_font.clone(),
                stored_bytes: record.stored_bytes(),
                blocker: UnembedBlocker::FontNotIndirect,
            });
            continue;
        };
        let Some(program_key) = l.program_key else {
            blocked.push(UnembedBlocked {
                id: record.id,
                base_font: record.base_font.clone(),
                stored_bytes: record.stored_bytes(),
                blocker: UnembedBlocker::DescriptorUnreadable,
            });
            continue;
        };
        if l.descriptor_id.is_none() && !l.descriptor_on_font_dict {
            blocked.push(UnembedBlocked {
                id: record.id,
                base_font: record.base_font.clone(),
                stored_bytes: record.stored_bytes(),
                blocker: UnembedBlocker::DescriptorNotAddressable,
            });
            continue;
        }
        target_ids.insert(font_id);
        targets.push(UnembedTarget {
            id: font_id,
            base_font: record.base_font.clone(),
            descriptor_id: l.descriptor_id,
            program_key,
            program_id: l.program_id,
            stored_bytes: record.stored_bytes(),
            // Provisional; step 4 settles both.
            program_freed: true,
            program_shared_with: Vec::new(),
            rename: rename_for(record, request.subset_tag),
            cid_set_removed: l.cid_set,
            cid_set_id: l.cid_set_id,
            char_set_removed: l.char_set,
            pages: record.pages.clone(),
        });
    }

    // ---- 4. sharing ------------------------------------------------------
    // A descriptor shared with a font NOT in the operation blocks that
    // target outright: editing the descriptor would unembed the other font
    // as a side effect, which is the definition of sneaky.
    let mut i = 0usize;
    while i < targets.len() {
        let Some(target) = targets.get(i) else { break };
        let outsiders: Vec<ObjId> = target
            .descriptor_id
            .and_then(|d| descriptor_users.get(&d))
            .map(|users| {
                users
                    .iter()
                    .copied()
                    .filter(|u| *u != target.id && !target_ids.contains(u))
                    .collect()
            })
            .unwrap_or_default();
        if outsiders.is_empty() {
            i = i.saturating_add(1);
            continue;
        }
        let t = targets.remove(i);
        target_ids.remove(&t.id);
        blocked.push(UnembedBlocked {
            id: Some(t.id),
            base_font: t.base_font,
            stored_bytes: t.stored_bytes,
            blocker: UnembedBlocker::DescriptorShared { with: outsiders },
        });
    }

    // A shared PROGRAM is not a blocker — the key still comes out of this
    // descriptor and this font really is unembedded. Only the bytes stay,
    // and the plan says whose they are.
    for t in &mut targets {
        let Some(program_id) = t.program_id else {
            // A direct stream has no object to free; its bytes leave with
            // the descriptor entry, so a full rewrite does recover them.
            continue;
        };
        let holders: Vec<ObjId> = program_users
            .get(&program_id)
            .map(|users| {
                users
                    .iter()
                    .copied()
                    .filter(|u| *u != t.id && !target_ids.contains(u))
                    .collect()
            })
            .unwrap_or_default();
        if !holders.is_empty() {
            t.program_freed = false;
            t.program_shared_with = holders;
        }
    }

    // Stable output order: by object number, so two runs over one document
    // produce identical reports and a diff of two reports is meaningful.
    targets.sort_by_key(|t| (t.id.num, t.id.generation));
    blocked.sort_by_key(|b| b.id.map_or((u32::MAX, 0), |id| (id.num, id.generation)));

    UnembedPlan {
        targets,
        blocked,
        unmatched,
        pdfa: detect_pdfa(view),
        coverage: inventory.coverage,
    }
}

/// One font's resolved object identities.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session and optimizer
pub struct Located<'a> {
    pub record: &'a FontRecord,
    /// The `/FontDescriptor` object, when it is reached by reference.
    pub descriptor_id: Option<ObjId>,
    /// Which `/FontFile*` key carries the program, when one is present and
    /// the descriptor could be read.
    pub program_key: Option<ProgramKey>,
    /// The program stream's object, when reached by reference.
    pub program_id: Option<ObjId>,
    /// Whether the descriptor carries `/CIDSet`, and its object if it is a
    /// reference.
    pub cid_set: bool,
    pub cid_set_id: Option<ObjId>,
    /// Whether the descriptor carries `/CharSet`.
    pub char_set: bool,
    /// True when the descriptor is a **direct** dictionary sitting in the
    /// font dictionary itself, so writing the font dictionary writes it.
    /// Meaningful only when `descriptor_id` is `None`.
    pub descriptor_on_font_dict: bool,
}

/// Resolve one font record's descriptor and program object identities.
///
/// **Locates, never classifies.** The verdict on the record was decided by
/// [`pdfcer_fonts::fontinfo`] and is used as given; this function only answers
/// *which objects would have to be written*. Keeping the two apart is what
/// makes "the report and the action cannot disagree" true rather than
/// aspirational.
///
/// The descriptor is looked for on the descendant CIDFont for a composite
/// font (§9.8.1: a descriptor *shall not* be used with a Type 0 font) even
/// though no composite font is currently ever classified `Removable` — the
/// lookup is correct rather than convenient, so a future classifier change
/// does not silently start editing the wrong dictionary.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session and optimizer
pub fn locate<'a>(graph: &DocumentView<'_>, record: &'a FontRecord) -> Located<'a> {
    let mut out = Located {
        record,
        descriptor_id: None,
        program_key: None,
        program_id: None,
        cid_set: false,
        cid_set_id: None,
        char_set: false,
        descriptor_on_font_dict: false,
    };
    let Some(font_id) = record.id else {
        return out;
    };
    let Some(font_dict) = graph.value(font_id).and_then(Object::as_dict).cloned() else {
        return out;
    };

    // §9.8.1 — a composite font's descriptor hangs off its descendant.
    let glyph_source = if record.subtype.is_composite() {
        descendant_dict(graph, &font_dict)
    } else {
        Some(font_dict.clone())
    };
    let Some(glyph_source) = glyph_source else {
        return out;
    };
    let Some(entry) = glyph_source.get(b"FontDescriptor") else {
        return out;
    };
    out.descriptor_id = entry.as_reference();
    out.descriptor_on_font_dict = out.descriptor_id.is_none() && !record.subtype.is_composite();
    let Some(descriptor) = graph.resolve(entry).as_dict().cloned() else {
        return out;
    };

    // §9.9 Table 126 order, matching `fontinfo::model_program` exactly so
    // the key the report measured is the key the plan removes.
    for (bytes, key) in [
        (b"FontFile".as_slice(), ProgramKey::FontFile),
        (b"FontFile2".as_slice(), ProgramKey::FontFile2),
        (b"FontFile3".as_slice(), ProgramKey::FontFile3),
    ] {
        let Some(program) = descriptor.get(bytes) else {
            continue;
        };
        out.program_key = Some(key);
        out.program_id = program.as_reference();
        break;
    }

    if let Some(cid_set) = descriptor.get(b"CIDSet") {
        out.cid_set = true;
        out.cid_set_id = cid_set.as_reference();
    }
    out.char_set = descriptor.contains_key(b"CharSet");
    out
}

/// The descendant CIDFont dictionary of a `Type0` font (§9.7.6 Table 121).
///
/// Accepts both the conforming one-element array and the bare dictionary
/// some producers write, for the same reason
/// [`pdfcer_fonts::fontinfo`]'s equivalent does: refusing the unwrapped form would
/// misreport a font over a wrapper that carries no information.
pub(crate) fn descendant_dict(graph: &DocumentView<'_>, font_dict: &Dict) -> Option<Dict> {
    let entry = font_dict.get(b"DescendantFonts")?;
    match graph.resolve(entry) {
        Object::Array(items) => graph.resolve(items.first()?).as_dict().cloned(),
        Object::Dict(d) => Some(d.clone()),
        _ => None,
    }
}

/// Whether `name` selects `record`.
///
/// Matches `/BaseFont` verbatim or the de-prefixed family name, so both
/// `ABCDEF+Arial` and `Arial` work. Comparison is exact and
/// case-**sensitive**: a PostScript font name is case-significant, and
/// case-folding `Arial` onto `ARIAL` would be pdfcer deciding two different
/// names are one.
pub(crate) fn matches_name(record: &FontRecord, name: &str) -> bool {
    let Some(base) = record.base_font.as_deref() else {
        return false;
    };
    base == name || split_subset_tag(base).1 == name
}

/// The post-unembed `/BaseFont` value, or `None` when the name does not
/// change.
///
/// See the module docs for why stripping is the default.
///
/// # The empty-family guard, and why it is unreachable
///
/// It declines when the family part is empty — and **it cannot fire**.
/// [`split_subset_tag`] requires `len() > 7` before it will call anything a
/// tag, so `ABCDEF+` (exactly seven bytes) carries no tag at all and the
/// whole string stays the name; the shortest string it *will* split is
/// `ABCDEF+X`, leaving one character. The guard was written for a case the
/// splitter forbids, and that was found by building a fixture to reach it
/// and watching it classify the other way.
///
/// It stays, in one line, for two reasons rather than out of caution. An
/// empty `/BaseFont` is the single output worse than a tagged one — a name
/// that matches nothing *and* says nothing — so this is the one postcondition
/// worth asserting in code. And the invariant it depends on lives in another
/// function, which is precisely the kind of coupling that a later relaxation
/// of §9.6.4 strictness would break silently.
fn rename_for(record: &FontRecord, policy: SubsetTagPolicy) -> Option<String> {
    if policy != SubsetTagPolicy::Strip {
        return None;
    }
    let base = record.base_font.as_deref()?;
    let (tag, family) = split_subset_tag(base);
    tag?;
    if family.is_empty() {
        return None;
    }
    Some(family.to_owned())
}

/// Apply one target's edits to a descriptor dictionary.
///
/// Separated from the session so the exact set of keys that move is written
/// once and is testable without a document: the program key, `/CIDSet`,
/// `/CharSet`, and — when the descriptor is the one carrying it —
/// `/FontName`.
///
/// Returns `true` when anything changed. A descriptor that changed nothing
/// must not be written, because §7.5.6 restricts an update section to
/// objects that *"have been changed, replaced, or deleted"* and a no-op
/// write would put an unchanged object in it.
#[doc(hidden)] // workspace-internal: pdfcer-core's edit session and optimizer
pub fn strip_descriptor(descriptor: &mut Dict, target: &UnembedTarget) -> bool {
    let mut changed = false;
    if descriptor
        .remove(target.program_key.label().as_bytes())
        .is_some()
    {
        changed = true;
    }
    if descriptor.remove(b"CIDSet").is_some() {
        changed = true;
    }
    if descriptor.remove(b"CharSet").is_some() {
        changed = true;
    }
    // Table 122: `/FontName` **shall** equal `/BaseFont`. The two move
    // together or the cleanup introduces a conformance defect.
    if let Some(new_name) = &target.rename
        && descriptor.contains_key(b"FontName")
    {
        descriptor.insert(
            Name::from(b"FontName"),
            Object::Name(Name(new_name.as_bytes().to_vec())),
        );
        changed = true;
    }
    changed
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;

    #[test]
    fn requests_default_to_stripping_the_tag() {
        assert_eq!(
            UnembedRequest::all_removable().subset_tag,
            SubsetTagPolicy::Strip
        );
        assert_eq!(
            UnembedRequest::all_removable()
                .keeping_subset_tag()
                .subset_tag,
            SubsetTagPolicy::Keep
        );
    }
}
