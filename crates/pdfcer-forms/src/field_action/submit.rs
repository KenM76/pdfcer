//! `/ResetForm` and `/SubmitForm` scope, format and flag-word encoding
//! (ISO 32000-1 §12.7.5.2–§12.7.5.3, Tables 236–239).

/// Which fields a [`ButtonAction::ResetForm`](crate::field_action::ButtonAction::ResetForm) touches
/// (ISO 32000-1 §12.7.5.3, Tables 238–239).
///
/// The spec expresses this as an optional `/Fields` array plus an
/// `Include/Exclude` flag, with the array's absence meaning "everything". That
/// is three states carried by two keys, and a caller who set `/Fields` without
/// the flag would silently get the opposite of `Except`. Modelling it as one
/// enum makes the illegal combinations unrepresentable.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResetScope {
    /// Every field in the document's interactive form.
    ///
    /// Written by **omitting** `/Fields`, which §12.7.5.3 defines as
    /// resetting everything and — explicitly — as making the
    /// `Include/Exclude` flag ignored. pdfcer therefore writes neither key,
    /// rather than writing an empty array, which would mean "reset exactly
    /// these zero fields" and is a different document.
    All,
    /// Only these fields, by fully-qualified name.
    ///
    /// `/Fields` with the flag CLEAR. Note §12.7.5.3's own parenthesis: *"All
    /// descendants of the specified fields in the field hierarchy are reset as
    /// well"* — naming a grouping node resets its whole subtree, which is
    /// usually what an operator means and is worth knowing before it surprises
    /// them.
    Only(Vec<String>),
    /// Everything EXCEPT these fields.
    ///
    /// `/Fields` with the `Include/Exclude` flag SET (bit 1, value 1).
    Except(Vec<String>),
}

/// Which fields a [`ButtonAction::SubmitForm`](crate::field_action::ButtonAction::SubmitForm) sends
/// (ISO 32000-1 §12.7.5.2, Table 236 `/Fields` + Table 237 bit 1).
///
/// # Why this is NOT [`ResetScope`](crate::field_action::ResetScope), despite the identical shape
///
/// The two `/Fields` arrays have the same *grammar* — indirect references or
/// PDF-1.3 fully-qualified-name strings, mixed — and genuinely different
/// *semantics*. Modelling them as one type would import the wrong meaning at
/// every use site. The divergences, all from the spec corpus's side-by-side
/// (`iso32000__s__12.7.5.2.md` §2.1):
///
/// | | Reset (Table 238) | Submit (Table 236) |
/// |---|---|---|
/// | entry omitted | **all** fields reset | all fields **except `NoExport` ones**, and except valueless ones unless `IncludeNoValueFields` is set |
/// | descendant expansion, exclude mode | unspecified in 1.7 | **unspecified in both editions** |
/// | out-of-band veto | none | **`NoExport` (`/Ff` bit 3) overrides the array AND the flag** |
/// | push buttons | *"the action has no effect"* | **submitted, with `/AP` as the value — but only when `/Fields` is present** |
///
/// That last row is the trap: [`Self::All`] omits `/Fields`, and omitting it
/// **excludes push buttons by a `shall`**. Naming fields explicitly pulls the
/// buttons back in. Two spellings of "everything" that are not the same
/// document.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubmitScope {
    /// Every field that has a value, minus every field whose `NoExport` flag
    /// is set.
    ///
    /// Written by **omitting** `/Fields`, which Table 236 defines as *"all
    /// fields in the document's interactive form shall be submitted except
    /// those whose `NoExport` flag … is set"* and as making the
    /// `Include/Exclude` flag ignored. Push buttons are excluded — see the
    /// type's own table.
    All,
    /// Only these fields, by fully-qualified name, **and their descendants**.
    ///
    /// `/Fields` with the flag CLEAR. Table 237 bit 1 states the descendant
    /// expansion with a `shall`, which Reset's parallel sentence does not, so
    /// naming a grouping node submits its whole subtree.
    Only(Vec<String>),
    /// Everything EXCEPT these fields (and their descendants).
    ///
    /// `/Fields` with the `Include/Exclude` flag SET (bit 1, value 1).
    Except(Vec<String>),
}

/// The FDF-only submit flags (ISO 32000-1 Table 237 bits 7, 8, 11, 12, 14).
///
/// Every bit here carries a *"shall be used only when the form is being
/// submitted in Forms Data Format"* clause, so they live on the FDF variant of
/// [`SubmitFormat`](crate::field_action::SubmitFormat) rather than beside it — a gate the standard states as a
/// `shall` becomes unrepresentable rather than merely discouraged.
///
/// # Constructing one
///
/// `#[non_exhaustive]`, so build it as
/// `let mut o = FdfOptions::default(); o.include_annotations = true;` — the
/// same shape `ResizeOptions` uses, and for the same reason recorded there:
/// a struct literal from outside the crate will not compile.
///
/// **Every field defaults to `false`, and every `false` is the narrower
/// payload.** That is deliberate: each of these bits *adds* something to what
/// leaves the machine, and [`SubmitDisclosure`](crate::field_action::SubmitDisclosure) has to say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct FdfOptions {
    /// Bit 7 `IncludeAppendSaves` — ship `/Differences`, *"the contents of all
    /// incremental updates to the underlying PDF document"*.
    ///
    /// # This turns a submit into a SAVE
    ///
    /// Nothing in the word "submit" says so.
    ///
    /// §12.7.5.2 requires an incremental update to be written *immediately
    /// before* transmission, so the payload is **every byte since the document
    /// was opened** — signatures included, and re-sending what an earlier
    /// submit already sent. The largest non-`SubmitPDF` item in the payload
    /// table, and [`SubmitDisclosure::includes_incremental_updates`](crate::field_action::SubmitDisclosure::includes_incremental_updates) exists
    /// for it alone.
    pub include_incremental_updates: bool,
    /// Bit 8 `IncludeAnnotations` — ship **all** markup annotations
    /// (§12.5.6.2), whoever authored them.
    pub include_annotations: bool,
    /// Bit 11 `ExclNonUserAnnots` — narrow bit 8 to annotations whose `/T`
    /// matches *"the current user, as determined by the remote server"*.
    ///
    /// Legal only when [`Self::include_annotations`] is also set; the standard
    /// says so with a `shall` and states no reader recovery, so
    /// `EditSession::set_button_action` refuses the combination by name
    /// rather than writing a non-conforming flag word.
    ///
    /// Note who decides: **the server**. A narrowing whose criterion lives at
    /// the destination is not a narrowing the operator can verify.
    pub only_current_user_annotations: bool,
    /// Bit 12 `ExclFKey` — omit the FDF `/F` entry, i.e. **suppress the source
    /// document's local path**.
    ///
    /// The only privacy-*narrowing* flag in the whole word. Off by default
    /// because that is what `/Flags 0` means, not because the path should be
    /// sent — see [`SubmitDisclosure::includes_document_path`](crate::field_action::SubmitDisclosure::includes_document_path).
    pub exclude_document_path: bool,
    /// Bit 14 `EmbedForm` — make the FDF `/F` a file specification carrying an
    /// **embedded file stream of the source PDF**.
    ///
    /// The whole document again, inside the FDF.
    pub embed_form: bool,
}

/// Which of the four submission formats a [`ButtonAction::SubmitForm`](crate::field_action::ButtonAction::SubmitForm) selects
/// (ISO 32000-1 §12.7.5.2, Table 237 bits 3, 4, 5, 6, 9).
///
/// # An enum, because format selection is a precedence chain
///
/// It is not a set of independent bits, and modelling it as one is the error.
///
/// `SubmitPDF`(9) ≻ `XFDF`(6) ≻ `ExportFormat`(3), stated with a `shall`
/// (*"If set, all other flags shall be ignored except `GetMethod`"*). Nine
/// further bits carry *"shall be used only when …"* gates, and **not one of
/// them states what a reader does when the gate is violated**. Modelling the
/// flag word as a `u32` of independent bools would make a dozen
/// non-conforming files trivially authorable and would push the decision onto
/// every caller; modelling it as this enum makes most of them unrepresentable.
///
/// `/Flags 0` — the absent-or-zero case — is **FDF by POST**, which is a
/// decision the standard makes rather than an absence of one. pdfcer therefore
/// writes `/Flags` explicitly on every submit it authors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubmitFormat {
    /// Forms Data Format, by POST. Bits 3, 6 and 9 all clear — the baseline.
    ///
    /// **The baseline payload is not just field values.** It also carries the
    /// FDF `/F` (the source document's *file path*) and `/ID` (its trailer
    /// fingerprint), with no flag set at all. See
    /// [`SubmitDisclosure::includes_document_path`](crate::field_action::SubmitDisclosure::includes_document_path).
    Fdf(FdfOptions),
    /// HTML Form format. Bit 3 `ExportFormat` set.
    Html {
        /// Bit 4 `GetMethod` — submit by HTTP GET instead of POST.
        ///
        /// Legal **only** in this variant: bit 4's own text says *"if
        /// `ExportFormat` is clear, this flag shall also be clear"*, which is
        /// why it is not a field of [`SubmitFormat`](crate::field_action::SubmitFormat) itself.
        get: bool,
        /// Bit 5 `SubmitCoordinates` — also transmit the mouse click's `x`/`y`
        /// relative to the widget's `/Rect` upper-left corner.
        ///
        /// An interaction datum, not form data. Same `ExportFormat` gate as
        /// `get` above — bit 5 carries the identical *"shall also be clear"*
        /// sentence.
        coordinates: bool,
    },
    /// XFDF (XML-based FDF). Bit 6 set.
    Xfdf,
    /// **The entire document file**, MIME `application/pdf`. Bit 9
    /// `SubmitPDF` set.
    ///
    /// # `/Fields` is DEAD under this flag, and the disclosure is categorical
    ///
    /// Bit 9 says all other flags *shall be ignored*, `Include/Exclude`
    /// among them. **There is no such thing as a partial PDF submission** —
    /// whole file or nothing, including attachments, metadata, prior
    /// incremental-update history and private `/PieceInfo`.
    ///
    /// # Why no `get` here
    ///
    /// Bit 9 exempts `GetMethod` from being ignored, so the standard
    /// *contemplates* `/Flags 264`; bit 4 forbids `GetMethod` while
    /// `ExportFormat` is clear, with a `shall`. **Two `shall`s, no stated
    /// precedence** (`SF-A3`). Both spellings are non-conforming under one
    /// clause or the other, so pdfcer authors neither and this variant is
    /// POST-only. The refusal is by omission and this paragraph is its record.
    WholeDocument,
}

/// A `/SubmitForm` action to author (ISO 32000-1 §12.7.5.2, Table 236).
///
/// # Constructing one
///
/// [`SubmitSpec::new`](crate::field_action::SubmitSpec::new), then assign fields — `#[non_exhaustive]`, so a struct
/// literal from outside `pdfcer-forms` will not compile.
///
/// ```no_run
/// use pdfcer_forms::field_action::{FdfOptions, SubmitFormat, SubmitScope, SubmitSpec};
///
/// let mut spec = SubmitSpec::new("https://example.com/collect");
/// spec.format = SubmitFormat::Fdf(FdfOptions::default());
/// spec.scope = SubmitScope::Only(vec!["Name".to_owned(), "Email".to_owned()]);
/// ```
///
/// # What authoring one does NOT do
///
/// **Nothing leaves this machine.** `pdfcer-core` has no network code and
/// cannot acquire any (`R12`, permanently, for core and render); this writes a
/// declaration into a file, and `R54` governs whether anything ever fires it.
/// The safeguard that applies at *authoring* time is
/// [`ButtonActionChange::submit`](crate::field_action::ButtonActionChange::submit) — a computed statement of what this button
/// would send if some other program honoured it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SubmitSpec {
    /// The destination, written as `/F << /Type /Filespec /FS /URL /F (…) >>`.
    ///
    /// # Never a bare string, whatever real files do
    ///
    /// Table 236 types `/F` as a *file specification* and only constrains it
    /// to a URL in prose. §7.11.1 lets a file specification be a bare string —
    /// and a bare string, by §7.11.2, is a **file-system path**, not a URL.
    /// The standard states no reader rule for that case (`SF-A1`), so pdfcer
    /// writes the one unambiguous form: the dictionary with `/FS /URL`
    /// (`SF-0.6`, and §13.3's minimum conformant object).
    ///
    /// Must be absolute and 7-bit ASCII; both are checked before anything is
    /// written. See `EditError::ButtonActionDestination`.
    pub url: String,
    /// Which of the four formats, and the format-specific flags.
    pub format: SubmitFormat,
    /// Which fields. See [`SubmitScope`](crate::field_action::SubmitScope), and note that
    /// [`SubmitFormat::WholeDocument`](crate::field_action::SubmitFormat::WholeDocument) ignores it entirely.
    pub scope: SubmitScope,
    /// Bit 2 `IncludeNoValueFields` — send empty fields *by name only*.
    ///
    /// Sends form **structure**, not just data. No gating clause, so it
    /// applies in every format.
    pub include_no_value_fields: bool,
    /// Bit 10 `CanonicalFormat` — normalise date-looking values to §7.9.4.
    ///
    /// Also ungated, so it applies in every format. The standard's own NOTE
    /// admits it cannot tell which field is a date: *"the interpretation of a
    /// form field as a date is not specified explicitly in the field itself
    /// but only in the JavaScript code that processes it."*
    pub canonical_dates: bool,
}

impl SubmitSpec {
    /// A submit to `url` with the baseline payload: FDF, POST, every field
    /// that has a value, minus `NoExport`.
    ///
    /// That baseline is `/Flags 0` — and it is not empty. See
    /// [`SubmitFormat::Fdf`](crate::field_action::SubmitFormat::Fdf) for what it carries beyond the field values.
    #[must_use]
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            format: SubmitFormat::Fdf(FdfOptions::default()),
            scope: SubmitScope::All,
            include_no_value_fields: false,
            canonical_dates: false,
        }
    }
}

/// The `/Flags` word for a submit spec (Table 237).
///
/// Every bit is derived from the typed spec, so a gate the type system
/// closes cannot be violated here: [`SubmitFormat`](crate::field_action::SubmitFormat) is what keeps
/// `GetMethod` out of an FDF submit and `IncludeAnnotations` out of an
/// HTML one, rather than a check somebody has to remember to write.
///
/// Bit 13 is never set — it has **no row** in either edition's table and
/// falls under the clause's *"all undefined flag bits shall be reserved
/// and shall be set to 0"*.
pub(crate) fn submit_flag_word(spec: &SubmitSpec) -> u32 {
    let mut flags = 0u32;
    match &spec.scope {
        SubmitScope::All | SubmitScope::Only(_) => {}
        // Bit 1 SET = the array says what to EXCLUDE. One integer apart
        // from Only, and it inverts the meaning.
        SubmitScope::Except(_) => flags |= 1,
    }
    if spec.include_no_value_fields {
        flags |= 1 << 1; // bit 2
    }
    if spec.canonical_dates {
        flags |= 1 << 9; // bit 10
    }
    match &spec.format {
        SubmitFormat::Fdf(opts) => {
            if opts.include_incremental_updates {
                flags |= 1 << 6; // bit 7
            }
            if opts.include_annotations {
                flags |= 1 << 7; // bit 8
            }
            if opts.only_current_user_annotations {
                flags |= 1 << 10; // bit 11
            }
            if opts.exclude_document_path {
                flags |= 1 << 11; // bit 12
            }
            if opts.embed_form {
                flags |= 1 << 13; // bit 14
            }
        }
        SubmitFormat::Html { get, coordinates } => {
            flags |= 1 << 2; // bit 3 ExportFormat
            if *get {
                flags |= 1 << 3; // bit 4
            }
            if *coordinates {
                flags |= 1 << 4; // bit 5
            }
        }
        SubmitFormat::Xfdf => flags |= 1 << 5, // bit 6
        SubmitFormat::WholeDocument => flags |= 1 << 8, // bit 9
    }
    flags
}
