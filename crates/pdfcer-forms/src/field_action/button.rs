//! What a push button does: [`ButtonAction`](crate::field_action::ButtonAction), its read-back state and the
//! disclosures an authored submit or hide owes the operator.

use super::{ResetScope, SubmitSpec};

/// One of the four reader-predefined actions of ISO 32000-1 §12.6.4.11,
/// Table 211.
///
/// The registry is deliberately open — *"further names may be added"* — but
/// **exactly these four are defined in both editions**, and an unrecognised
/// name is the standard's only explicit recognise-and-ignore instruction for
/// actions (*"it shall take no action"*). Authoring outside the four would be
/// authoring a button that does nothing in a conforming reader, so pdfcer
/// authors only the four.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NamedAction {
    /// `/NextPage`.
    NextPage,
    /// `/PrevPage`.
    PrevPage,
    /// `/FirstPage`.
    FirstPage,
    /// `/LastPage`.
    LastPage,
}

impl NamedAction {
    /// The `/N` name this writes, exactly as Table 211 spells it.
    #[must_use]
    pub const fn as_pdf_name(self) -> &'static [u8] {
        match self {
            Self::NextPage => b"NextPage",
            Self::PrevPage => b"PrevPage",
            Self::FirstPage => b"FirstPage",
            Self::LastPage => b"LastPage",
        }
    }
}

/// How a [`ButtonAction::GoToPage`](crate::field_action::ButtonAction::GoToPage) positions the page it lands on
/// (ISO 32000-1 §12.3.2.2, Table 151).
///
/// # Three variants, and every coordinate is COMPUTED rather than supplied
///
/// Table 151's parameterised forms take user-space coordinates, and a caller
/// who supplies them has to know the target page's box — which pdfcer knows and
/// the caller usually does not. So the parameters are derived from the page's
/// own crop box at authoring time and this enum carries none, which keeps it
/// `Copy`, `Eq`, and impossible to get half-right.
///
/// `null` is a legal Table 151 parameter meaning *"retain the current value"*,
/// and [`Self::TopLeft`] uses it for `zoom` deliberately: jumping to a
/// bookmark should not silently re-zoom the operator's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageView {
    /// `[page /Fit]` — fit the whole page in the window.
    ///
    /// Table 151: if the two magnification factors differ, the **smaller** is
    /// used and the page is centred in the other dimension.
    WholePage,
    /// `[page /FitH top]` — fit the page's full width, `top` at the top edge.
    ///
    /// `top` is the target page's crop-box upper edge.
    FullWidth,
    /// `[page /XYZ left top null]` — the page's top-left corner, current
    /// magnification retained.
    ///
    /// `left`/`top` are the crop box's `llx`/`ury`. The `null` zoom is Table
    /// 151's *"retain unchanged"*; note the standard states the
    /// `0`-means-`null` equivalence **only** for `zoom`, never for `left` or
    /// `top`, so a literal `0` left edge stays literal.
    TopLeft,
}

/// What a push button's `/A` action currently is, as read from the file.
///
/// Returned by `EditSession::button_action`. See that method for why there
/// are four states rather than the three a consuming shell proposed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ButtonActionState {
    /// No `/A` entry at all. The button does nothing when pressed.
    None,
    /// An action pdfcer models, and could write back unchanged.
    Known(ButtonAction),
    /// A subtype pdfcer **authors** but not in this instance's shape — a
    /// `GoTo` to a named destination or a view pdfcer does not write, a
    /// `SubmitForm` to a file path or with a flag combination outside
    /// [`SubmitSpec`](crate::field_action::SubmitSpec), a `Hide` naming annotations by reference, a `Named`
    /// action other than the four page moves, or a malformed dictionary.
    /// The `String` is the `/S` name, empty if `/S` was absent.
    ///
    /// Distinct from [`Self::Foreign`] on purpose: a control may offer to
    /// REPLACE this, because pdfcer can write that subtype. It must not claim
    /// to be showing it.
    Unmodelled(String),
    /// A subtype pdfcer recognises and **will not author** — `"JavaScript"`,
    /// `"Launch"`, `"GoToR"`, `"Movie"`, and anything else outside the set
    /// [`ButtonAction`](crate::field_action::ButtonAction) covers. The `String` is the `/S` name.
    ///
    /// This is the variant that carries the value. `None` and `Known` could
    /// both be synthesised by a shell that guessed; `Foreign` cannot, and it is
    /// what lets a control say *"this button runs a script — pdfcer will not
    /// change it and will not write one back"* instead of silently offering to
    /// replace it with "Nothing".
    Foreign(String),
}

/// What a push button does when clicked (`Pass 182.0`, extended `Pass 183.0`).
///
/// # The boundary this moves, and how far
///
/// `/A` reaches launch actions, network submits, embedded-file opens and
/// JavaScript. Authoring that surface is a security decision, and pdfcer's
/// standing posture (decision 009 posture A) was to author **no** action at
/// all — which is why `add_push_button` still creates a valid button that does
/// nothing, and says so.
///
/// The operator moved it twice, in five days:
///
/// - 2026-08-30, *"a reset button should actually reset"* → [`Self::ResetForm`].
/// - 2026-08-30, later: *"make the submit and other options that don't need
///   javascript available for buttons with the safeguards like we had
///   planned"* → the other five variants, and the safeguards are
///   [`ButtonActionChange::submit`](crate::field_action::ButtonActionChange::submit) plus the refusals listed on
///   `EditSession::set_button_action`.
///
/// # TWO PREDICATES, NOT ONE — and collapsing them is how this list stops
/// making sense
///
/// The operator's words were *"the … options that don't need javascript"*.
/// **Script-free** and **reaches-nothing** are different tests, and the
/// variants here do not all pass both:
///
/// | | script-free | reaches nothing |
/// |---|---|---|
/// | `ResetForm`, `GoToPage`, `Named`, `SetHidden` | ✓ | ✓ |
/// | `SubmitForm` | ✓ | **✗ — sends data to a host the file names** |
/// | `Uri` | ✓ | **✗ — names a host, though pdfcer never follows it** |
///
/// That is deliberate and it is the whole reason [`SubmitDisclosure`](crate::field_action::SubmitDisclosure) exists.
/// A reader who assumes one predicate will conclude the selection is
/// arbitrary; a reader who assumes the *other* will conclude a submit is as
/// inert as a reset.
///
/// # The closed set, so this is a selection with a boundary rather than six
/// arbitrary picks
///
/// ISO 32000-1 defines **eight** action types that are both script-free and
/// reach nothing (ISO 32000-2 adds a ninth). pdfcer authors **four** of them —
/// `GoTo`, `Hide`, `ResetForm`, `Named` — and the four it does not are
/// unbuilt for stated, sized reasons rather than by oversight:
///
/// - **`/SetOCGState`** — needs a run-length sequence grammar over
///   `/OCProperties /OCGs`, plus `/PreserveRB` against `/RBGroups`.
/// - **`/Trans`** — needs Table 162, and is **pointless standalone**: it only
///   acts *"during a sequence of actions"*, so it is a `/Next` companion
///   rather than a button's action.
/// - **`/GoTo3DView`** — needs 3D annotations pdfcer does not model.
/// - **`/GoToDp`** — PDF 2.0 only; needs the whole document-part model.
///
/// `/Sound` is **excluded from that count**, not overlooked: any stream may
/// carry `/F` (Table 5), so it can reach a file, and 2.0 deprecates it.
///
/// # What stays refused, by name and permanently
///
/// - **`/JavaScript`** — pdfcer recognises scripts, never runs them and never
///   writes them (`R53`, `NF4`). Authoring one would put bytes on disk asking
///   for a capability this project has ruled out of scope, not merely
///   deferred.
/// - **`/Launch`** — starts a program or opens a file outside the document.
///   Collides with `R13`, and there is no disclosure that makes "this button
///   runs something" safe to author blind.
/// - **`/GoToR`, `/GoToE`, `/ImportData`, `/Movie`, `/Rendition`, `/Sound`,
///   `/Thread`** — each reaches a file or a URL the same way a submit does,
///   without a submit's computable payload. Not refused on principle; simply
///   not asked for, and the disclosure work each would need has not been done.
///
/// A future variant is a decision, not an omission. Adding one should name the
/// operator sentence that authorises it, as the two above do.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ButtonAction {
    /// §12.7.5.3. Sets fields back to their `/DV` default value.
    ///
    /// Reaches nothing outside the document: the spec RAG's action-carrier
    /// survey classifies `ResetForm` as **no reach** alongside `GoTo` and
    /// `Hide`, verified against the type's own table.
    ResetForm {
        /// Which fields. See [`ResetScope`](crate::field_action::ResetScope).
        scope: ResetScope,
    },
    /// §12.7.5.2. Sends form data to a URL the **document's author** chose.
    ///
    /// The one variant here that reaches off the machine, and the reason
    /// [`ButtonActionChange::submit`](crate::field_action::ButtonActionChange::submit) exists. Authoring it sends nothing —
    /// `pdfcer-core` has no network code — but it writes a declaration that
    /// some other program may honour, so the payload is computed and disclosed
    /// at the moment it is written rather than at the moment it fires.
    SubmitForm(SubmitSpec),
    /// §12.6.4.2. Jumps to a page in **this** document.
    ///
    /// No reach: the destination is written as an indirect reference to the
    /// page object (Table 151's *"`page` is an indirect reference to a page
    /// object"*), so it survives page reordering by construction and a page
    /// deletion is counted by
    /// `crate::pageops::references::census_dangling` rather than silently
    /// breaking.
    ///
    /// `/GoToR` — the same jump into *another file* — is deliberately not
    /// offered: it names a page by **integer index** in a document pdfcer
    /// cannot see, so nothing can be validated and nothing can be disclosed.
    GoToPage {
        /// 0-based index into the current page order.
        page_index: usize,
        /// Where on the page to land. See [`PageView`](crate::field_action::PageView).
        view: PageView,
    },
    /// §12.6.4.11. One of the four reader-predefined navigation actions.
    ///
    /// No reach, no parameters, no destination to break — the cheapest working
    /// button in the format.
    Named(NamedAction),
    /// §12.6.4.10. Hide or show the widgets of named fields (`Pass 183.1`).
    ///
    /// # An ASSIGNMENT, not a toggle, and the standard chose that
    /// deliberately
    ///
    /// Table 210: the action works *"by setting or clearing their `Hidden`
    /// flags"*, and `/H` is a value rather than a verb. **A second press does
    /// not reverse it.** The standard owns a toggle — `/SetOCGState`'s
    /// `/State` has one — and did not use it here, so a genuinely toggling
    /// show/hide button requires JavaScript and is therefore out of pdfcer's
    /// scope entirely rather than merely unbuilt.
    ///
    /// # Reaches nothing
    ///
    /// `/T` names annotations in **this** document and the action carries no
    /// file specification, no URL and no script. `forms::scan_javascript`
    /// already classifies `Hide` as reaching nothing, so authoring one does
    /// not move any hazard count.
    ///
    /// # What a name in `/T` reaches, and what it does not
    ///
    /// A fully-qualified **field** name reaches *"the associated widget
    /// annotation or annotations"* — **every widget of that field**, which is
    /// sourced, not inferred. That is the useful case and is what this
    /// variant offers.
    ///
    /// Two consequences a caller should know before wiring a control:
    ///
    /// - **The name form reaches WIDGETS ONLY.** A `/Text` note, a stamp, or
    ///   a ce dimension's `/Line` is a non-widget annotation and can be named
    ///   only by indirect reference. Hiding one is therefore **not**
    ///   expressible here, deliberately: an object-id-valued target is not a
    ///   thing a form editor's UI can offer safely, and it is not what was
    ///   asked for.
    /// - **A field with no widgets is authored anyway and DISCLOSED.** The
    ///   standard states no reader rule for that case, so refusing would be
    ///   pdfcer inventing one; [`HideDisclosure::targets_without_widgets`](crate::field_action::HideDisclosure::targets_without_widgets)
    ///   names them instead.
    SetHidden {
        /// Fully-qualified names of **terminal** fields, written to `/T`.
        ///
        /// A non-terminal (grouping) name is **refused** —
        /// `EditError::ButtonActionHideTargetNotTerminal`. Unlike
        /// `/ResetForm`'s and `/SubmitForm`'s `/Fields`, whose flag rows
        /// state descendant expansion explicitly, **Table 210 says nothing
        /// about descendants**, so what a grouping name means here is
        /// undefined and pdfcer will not pick a meaning silently.
        targets: Vec<String>,
        /// `/H` — `true` hides, `false` shows.
        ///
        /// **Written explicitly in every case, because the default is
        /// `true`.** Table 210's own row: *"A flag indicating whether to hide
        /// the annotation (true) or show it (false). **Default value:
        /// true.**"* An implementation that omits the key for the `false`
        /// case — the "absent means off" reflex — authors a button that does
        /// the **opposite** of its caption.
        hidden: bool,
    },
    /// §12.6.4.7. A URI for the reader to resolve — authored as **data only**.
    ///
    /// **pdfcer never follows one.** Recognising a `/URI` and refusing to
    /// resolve it is existing, shipped behaviour; this writes one, and the two
    /// halves are deliberately asymmetric because authoring is a file edit and
    /// following is a network act.
    ///
    /// Relative URIs are **refused** (`EditError::ButtonActionDestination`).
    /// §12.6.4.8's `/Base` machinery resolves them, but ISO issue #256 records
    /// that readers disagree on the trailing-slash rule badly enough that
    /// *"only the host portion gets used"* in some — so the destination of a
    /// relative `/URI` is implementation-dependent, and authoring one would be
    /// authoring a button whose target pdfcer cannot state.
    Uri {
        /// An absolute, 7-bit-ASCII URI. Written to `/URI` verbatim.
        uri: String,
    },
}

/// **What a `/SubmitForm` button would send, computed when it is authored**
/// (`Pass 183.0`, ISO 32000-1 §12.7.5.2).
///
/// # This is the safeguard. It is the whole safeguard available at authoring
/// time, and it is where pdfcer exceeds Acrobat.
///
/// Measured against the Acrobat Reader on this machine, 2026-08-26: its submit
/// warning names **scheme and host only** — not the port, not the path — and
/// says **nothing whatever about the payload**. No field count, no whole-file
/// indication, no mention of hidden fields. Its own button *tooltip* is more
/// informative than its security prompt.
///
/// pdfcer states the full destination and the payload, and it states them at
/// the moment the button is written, because that is the moment a person is
/// deciding. Every field below answers a question an operator cannot answer by
/// any other means:
///
/// | fact | why it is invisible otherwise |
/// |---|---|
/// | [`Self::hidden_fields`] | a `Hidden` widget's value submits exactly like a visible one — `Hidden` is an **annotation** flag and every submit selector addresses **field** dictionaries, so the two are simply on different objects |
/// | [`Self::password_fields`] | the `Password` flag's NOTE constrains *storage*, not transmission |
/// | [`Self::file_select_fields`] | §12.7.4.3 makes such a field's text *"the pathname of a file whose contents shall be submitted"* — a local file walks out |
/// | [`Self::includes_document_path`] | the baseline FDF payload carries the source document's **path** and trailer `/ID`, with no flag set |
/// | [`Self::includes_incremental_updates`] | the submit performs a **save** first and ships every byte since open, signatures included |
/// | [`Self::whole_document`] | `SubmitPDF` ignores `/Fields` entirely; there is no partial-PDF submission |
///
/// # And every one of these controls is pdfcer's, not the standard's
///
/// The spec ingestion recorded sixteen explicit negatives: **no consent rule,
/// no privacy rule, no TLS rule, no redirect rule, no timeout, no size limit,
/// no failure-handling rule**, and `https` appears zero times in ISO 32000-1.
/// Disclosure here is a product decision with a named conformance cost, and
/// saying so is part of making it honestly.
///
/// # Ordering, which is load-bearing
///
/// `NoExport` has **explicit precedence** over `/Fields` and the
/// `Include/Exclude` flag, so it is applied **last** when computing
/// [`Self::fields`]. An implementation that applies it earlier silently
/// exports a field its author marked non-exportable — and the disclosure would
/// then be wrong in the one direction that matters.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SubmitDisclosure {
    /// The destination, in full — scheme, host, **port and path included**.
    pub url: String,
    /// The URL's scheme, lowercased (`"https"`, `"http"`, `"file"`, …).
    pub scheme: String,
    /// Whether the transport encrypts. `true` only for `https`.
    ///
    /// A plain `http` destination sends filled form data in the clear. pdfcer
    /// **allows** it — the operator ruled the default open, *"wherever the
    /// document's author said"* — and says so rather than blocking, which is
    /// the same disclose-don't-block posture the rest of the ladder takes.
    pub encrypted: bool,
    /// The payload format, in an operator's words: `"FDF"`, `"HTML Form"`,
    /// `"XFDF"` or `"the entire document (PDF)"`.
    pub format: &'static str,
    /// `"POST"` or `"GET"`.
    pub method: &'static str,
    /// `true` when the whole file goes ([`SubmitFormat::WholeDocument`](crate::field_action::SubmitFormat::WholeDocument)).
    ///
    /// When set, [`Self::fields`] is **empty and meaningless** — not "no
    /// fields are sent", but "field selection does not apply". Say the
    /// categorical thing, never a count.
    pub whole_document: bool,
    /// The fully-qualified names that would be transmitted, in document order,
    /// after every selection rule and `NoExport` have been applied.
    pub fields: Vec<String>,
    /// Of [`Self::fields`], those whose widget carries the `Hidden`
    /// annotation flag.
    ///
    /// **The killer case, and the feature's real justification.** These values
    /// were never shown to the operator and they leave anyway.
    pub hidden_fields: Vec<String>,
    /// Of [`Self::fields`], those with the `Password` field flag set.
    pub password_fields: Vec<String>,
    /// Of [`Self::fields`], those with the `FileSelect` flag — each of which
    /// submits **the contents of a local file** named by its own text.
    pub file_select_fields: Vec<String>,
    /// Of [`Self::fields`], those included by name only because
    /// [`SubmitSpec::include_no_value_fields`](crate::field_action::SubmitSpec::include_no_value_fields) is set.
    ///
    /// Form *structure* rather than form data.
    pub valueless_fields: Vec<String>,
    /// Fields the selection would have sent that `NoExport` vetoed.
    ///
    /// Reported because a silent veto and a silent inclusion are equally
    /// surprising: an operator who expects a field to be sent should be told
    /// it will not be.
    pub excluded_by_no_export: Vec<String>,
    /// Fields with the `Required` flag that currently have no value.
    ///
    /// `Required` is a **submit-time** obligation — *"the field shall have a
    /// value at the time it is exported by a submit-form action"* — and the
    /// standard states the obligation with **no consequence** for breaking it.
    /// So this is a heads-up, not a refusal.
    pub required_without_value: Vec<String>,
    /// Whether the payload carries the source document's local path and
    /// trailer `/ID` fingerprint (FDF, unless `ExclFKey`).
    pub includes_document_path: bool,
    /// Whether the payload carries `/Differences` — every incremental update
    /// since the document was opened.
    pub includes_incremental_updates: bool,
    /// Whether the payload carries the document's markup annotations.
    pub includes_annotations: bool,
    /// Whether the payload embeds the whole source PDF inside the FDF
    /// (`EmbedForm`).
    pub embeds_source_document: bool,
    /// Whether the mouse click's coordinates travel with the data
    /// (`SubmitCoordinates`).
    pub includes_click_coordinates: bool,
}

impl SubmitDisclosure {
    /// **The one line a shell shows without being asked** — the always-on
    /// summary, with the itemised lists one gesture away.
    ///
    /// The proposal this implements was originally *"payload disclosure off by
    /// default, one gesture away"*, and the engineer withdrew it as too weak
    /// once the spec ingestion established that four of the six payload facts
    /// are undetectable by any other means. What survives from that proposal
    /// is the *itemisation* being one gesture away — not the summary.
    ///
    /// Deliberately never empty and never silent: even the narrowest submit
    /// gets a destination and a count.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut s = format!("sends to {} ({})", self.url, self.format);
        if !self.encrypted {
            s.push_str(", UNENCRYPTED");
        }
        if self.whole_document {
            s.push_str(
                "; the ENTIRE document file, including attachments, metadata and prior revisions",
            );
        } else {
            s.push_str(&format!("; {} field value(s)", self.fields.len()));
        }
        if !self.hidden_fields.is_empty() {
            s.push_str(&format!(
                "; {} HIDDEN field(s) you were never shown",
                self.hidden_fields.len()
            ));
        }
        if !self.password_fields.is_empty() {
            s.push_str(&format!(
                "; {} password field(s)",
                self.password_fields.len()
            ));
        }
        if !self.file_select_fields.is_empty() {
            s.push_str(&format!(
                "; {} LOCAL FILE(s) named by a file-select field",
                self.file_select_fields.len()
            ));
        }
        if self.includes_document_path {
            s.push_str("; this document's own file path and identity fingerprint");
        }
        if self.includes_incremental_updates {
            s.push_str("; every saved change since it was opened (a SAVE happens first)");
        }
        if self.embeds_source_document {
            s.push_str("; a copy of this whole document embedded in the payload");
        }
        if self.includes_annotations {
            s.push_str("; all markup annotations, whoever wrote them");
        }
        if self.includes_click_coordinates {
            s.push_str("; where you clicked");
        }
        s
    }
}

/// **What a `/Hide` button would affect**, computed when it is authored
/// (`Pass 183.1`, ISO 32000-1 §12.6.4.10 Table 210).
///
/// Much smaller than [`SubmitDisclosure`](crate::field_action::SubmitDisclosure) because a hide action reaches
/// nothing and sends nothing. What it still owes the operator is the gap
/// between *what they named* and *what will move*, and there are exactly two
/// ways those differ.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HideDisclosure {
    /// The field names written into `/T`, in the order given.
    pub targets: Vec<String>,
    /// `true` when the button hides, `false` when it shows.
    ///
    /// Worth stating back rather than assuming the caller remembers, because
    /// `/H`'s **default is `true`** — a file that omits the key hides — and
    /// an operator reading a "Show section" caption has no way to check which
    /// was written.
    pub shows: bool,
    /// How many widget annotations the named fields own between them.
    ///
    /// The number of things that will actually change on screen. A field can
    /// own widgets on several pages and all of them move together (Table 210:
    /// *"whose associated widget annotation **or annotations** are to be
    /// affected"*), which is rarely what a caller pictures from one name.
    pub widgets_affected: usize,
    /// Named fields that own **no widget at all**.
    ///
    /// The action is still authored — the standard states no reader rule for
    /// this case and refusing would be pdfcer inventing one — but for these
    /// names the button does nothing, and that is exactly the kind of silence
    /// an operator discovers by clicking.
    pub targets_without_widgets: Vec<String>,
}
