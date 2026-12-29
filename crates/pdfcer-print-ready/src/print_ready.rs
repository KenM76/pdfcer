//! The print-ready copy: one finished PDF for a print service that takes a
//! file and may not draw annotations itself.

use std::collections::BTreeSet;

use pdfcer_annot::annot::{Annotation, page_annotations};
use pdfcer_annot::flatten_refusal::AnnotFlattenRefusalReason;
use pdfcer_annot::options::FreeTextC;
use pdfcer_model::crypto::{AuthKind, PermissionBit};
use pdfcer_model::document::Document;
use pdfcer_model::graph::ObjectGraph as _;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::optional_content::{apply_print_usage, optional_content_default_off};
use pdfcer_model::page_tree::{self, PageSlot, PageTreeError};
use pdfcer_model::writer::{self, RebuildOptions, SaveOptions, WriteError};
use pdfcer_model::xfa_kind::{XfaFormKind, form_kind};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite, Removal};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::page_overlay;
use pdfcer_session::session::SessionCore;
use pdfcer_session::signature_status::census;

/// What `to_print_ready_bytes` produced.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PrintReadyCopy {
    /// A complete PDF with no annotations and no interactive form.
    pub bytes: Vec<u8>,
    /// What went into it and what did not.
    pub report: PrintReadyReport,
}

/// One annotation set to print that has nothing to paint.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PrintReadyLoss {
    /// Page index, 0-based.
    pub page_index: usize,
    /// The annotation's `/Subtype`.
    pub subtype: Vec<u8>,
    /// Why nothing could be painted.
    pub reason: AnnotFlattenRefusalReason,
}

/// What `to_print_ready_bytes` did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PrintReadyReport {
    /// Annotations and form fields now painted as page content.
    pub burned: usize,
    /// Of [`Self::burned`], those a viewer hides on screen (NoView).
    pub printed_not_on_screen: usize,
    /// Of [`Self::burned`], pending redaction marks: the mark prints, and the
    /// content under it is still in the copy.
    pub redaction_marks: usize,
    /// Annotations left out because they are set not to print. Pop-up notes
    /// are not counted: they never print.
    pub not_printing: usize,
    /// Annotations set to print with nothing to paint. A link and a form
    /// field with no appearance paint nothing in any viewer and are not
    /// listed.
    pub lost: Vec<PrintReadyLoss>,
    /// Markup annotations whose look pdfcer drew because the file has none.
    pub appearances_drawn: usize,
    /// Form fields whose look pdfcer generated from their values.
    pub fields_generated: usize,
    /// The source was encrypted and this copy is not.
    pub decrypted: bool,
    /// Signatures and certifications in the source, which this copy does not
    /// carry.
    pub signatures_dropped: usize,
    /// Layers with their own print setting that this copy did not apply: the
    /// document's default layer state stands, as for a batch print. Zero from
    /// `to_print_ready_bytes_with_layers`, which applies them.
    pub layers_with_print_setting: usize,
    /// Layers this copy shows or hides differently from the document's
    /// default, from `to_print_ready_bytes_with_layers`.
    pub layers_changed_for_print: usize,
    /// The source is a dynamic XFA form, so its pages hold only the
    /// placeholder written for viewers without an XFA engine.
    pub dynamic_xfa: bool,
    /// The above as sentences for the operator, one per fact.
    pub disclosures: Vec<String>,
}

/// The overlay stream's object and the `(name, xobject)` pairs it invokes.
pub type BurnOverlay = (ObjId, Vec<(Vec<u8>, ObjId)>);

/// Why a print-ready copy gave none. `E` is the host's error for a step on
/// the private copy.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PrintReadyError<E: std::error::Error + 'static> {
    /// The password that opened the document does not allow printing
    /// (ISO 32000 Table 22 bit 3).
    #[error("the password that opened this document does not allow printing")]
    PrintingForbidden,
    /// The password allows printing at low quality only (Table 22 bit 12).
    /// A PDF cannot hold a print service to that; rasterise the pages for it.
    #[error(
        "the password that opened this document allows low-quality printing only, \
         which a PDF handed to a print service cannot enforce"
    )]
    LowQualityPrintingOnly,
    /// A step on the private copy was refused.
    #[error(transparent)]
    Edit(E),
    /// The copy could not be written, including
    /// `WriteError::RedactionPending` while a redaction is staged.
    #[error(transparent)]
    Write(#[from] WriteError),
    /// A stream is still encrypted because the document was opened without
    /// its password; a decrypted print copy would carry its ciphertext.
    #[error(transparent)]
    StreamLocked(pdfcer_model::crypto::StreamLocked),
}

/// A fault in a step on the private copy, one for one with the
/// `pdfcer_core::edit::EditError` variants of the same name.
#[derive(Debug, Clone, PartialEq)]
pub enum PrintReadyFault {
    /// The page tree could not be walked.
    PageTree(PageTreeError),
    /// An object that must be a dictionary is not one.
    NotADictionary {
        /// The object.
        id: ObjId,
        /// The key being written.
        key: &'static str,
    },
    /// The object-number space is full.
    ObjectNumbersExhausted,
    /// An annotation object is also a node of the page tree, so it cannot
    /// be removed by itself.
    AnnotationInPageTree {
        /// The object number.
        object: u32,
    },
}

impl From<PageTreeError> for PrintReadyFault {
    fn from(e: PageTreeError) -> Self {
        Self::PageTree(e)
    }
}

/// A session a print-ready copy is made from. The copy is made on a private
/// fork of the same type, so every step runs on a host.
pub trait PrintReadyHost: SessionHost + Sized {
    /// The host's error; [`PrintReadyFault`] converts into it.
    type Error: std::error::Error + From<PrintReadyFault> + 'static;
    /// One annotation's appearance, ready to paint.
    type Burn;

    /// A redaction is staged, which a print-ready copy must not carry past.
    fn redaction_pending(&self) -> bool;

    /// A private copy of the session, edits included, that gains nothing on
    /// the original.
    fn fork_for_print(&self) -> Self;

    /// How many layers carry a print setting other than "when visible".
    fn layers_with_print_setting(&self) -> usize;

    /// Draw the look pdfcer would give each markup annotation that has
    /// none; how many were drawn.
    ///
    /// # Errors
    ///
    /// The host's refusal, such as exhausted object numbers.
    fn bake_missing_appearances(&mut self, free_text_c: FreeTextC) -> Result<usize, Self::Error>;

    /// Generate the look of each form field that has none, when the document
    /// has a form and the generator accepts it; how many were generated.
    fn regenerate_form_appearances(&mut self) -> Option<usize>;

    /// The burn for `a` on a page with effective `/Rotate` `rotate`, or why
    /// it has none to burn.
    ///
    /// # Errors
    ///
    /// The reason nothing can be painted.
    fn burn_of(&self, a: &Annotation, rotate: u16)
    -> Result<Self::Burn, AnnotFlattenRefusalReason>;

    /// Stage the content stream drawing `burns` in order on `page_id`:
    /// its id and the `/XObject` names the page must gain.
    ///
    /// # Errors
    ///
    /// The host's refusal, such as exhausted object numbers.
    fn burn_overlay(
        &mut self,
        burns: Vec<Self::Burn>,
        page_id: ObjId,
        slots: &[PageSlot],
        objects: &mut Vec<ObjectWrite>,
    ) -> Result<BurnOverlay, Self::Error>;
}

/// The print-ready copy of `host`; see the delegator on the edit session for
/// the contract. `current_off` is the set of layers hidden on screen now, or
/// `None` for the document's default state.
///
/// # Errors
///
/// [`PrintReadyError`].
pub fn to_print_ready<H: PrintReadyHost>(
    host: &H,
    free_text_c: FreeTextC,
    current_off: Option<&BTreeSet<ObjId>>,
) -> Result<PrintReadyCopy, PrintReadyError<H::Error>> {
    if host.redaction_pending() {
        return Err(WriteError::RedactionPending.into());
    }
    check_print_permission(&host.core().base)?;
    let mut report = PrintReadyReport::default();
    let mut fork = host.fork_for_print();
    report.signatures_dropped = {
        let found = census(fork.core());
        found.signatures.max(found.certifications)
    };
    report.dynamic_xfa = form_kind(fork.core()) == XfaFormKind::Dynamic;
    if current_off.is_none() {
        report.layers_with_print_setting = fork.layers_with_print_setting();
    }
    if host.core().base.encryption().is_some() {
        let core = fork.core_mut();
        std::sync::Arc::make_mut(&mut core.base)
            .clear_encryption()
            .map_err(PrintReadyError::StreamLocked)?;
        core.trailer.remove(b"Encrypt");
        report.decrypted = true;
    }
    catalog_without(&mut fork, &[b"Perms"]);
    if let Some(current) = current_off {
        report.layers_changed_for_print = fix_print_layers(&mut fork, current);
    }
    draw_missing_looks(&mut fork, free_text_c, &mut report).map_err(PrintReadyError::Edit)?;
    burn_every_page(&mut fork, &mut report).map_err(PrintReadyError::Edit)?;
    catalog_without(&mut fork, &[b"AcroForm"]);
    report.disclosures = disclosures(&report);
    let bytes = print_ready_file(fork.core(), report.decrypted)?;
    Ok(PrintReadyCopy { bytes, report })
}

/// The write that makes `id` hold `after`, with its current value as before.
fn write_of(core: &SessionCore, id: ObjId, after: Object) -> ObjectWrite {
    ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
        after: Some(after),
    }
}

/// The catalog's object number, when the trailer names one.
fn root_id(core: &SessionCore) -> Option<ObjId> {
    core.trailer.get(b"Root").and_then(Object::as_reference)
}

/// Apply the `Print` usage settings over `current` and write the result as
/// `/OCProperties /D`, with no `/AS` left to change it. The count of groups
/// that differ from the document's own default.
fn fix_print_layers<H: SessionHost>(host: &mut H, current: &BTreeSet<ObjId>) -> usize {
    let core = host.core();
    let Some(id) = root_id(core) else {
        return 0;
    };
    let mut off = current.clone();
    let _ = apply_print_usage(core, &mut off);
    let changed = off
        .symmetric_difference(&optional_content_default_off(core))
        .count();
    let Some(mut catalog) = core.catalog_dict().cloned() else {
        return 0;
    };
    let entry = |dict: &Dict, key: &[u8]| {
        let value = dict.get(key).unwrap_or(&Object::Null);
        core.resolve(value).as_dict().cloned()
    };
    let Some(mut properties) = entry(&catalog, b"OCProperties") else {
        return 0;
    };
    let Some(mut default) = entry(&properties, b"D") else {
        return 0;
    };
    default.remove(b"AS");
    default.remove(b"ON");
    default.insert(Name::from(b"BaseState"), Object::Name(Name::from(b"ON")));
    let off = off.into_iter().map(Object::Reference).collect();
    default.insert(Name::from(b"OFF"), Object::Array(off));
    properties.insert(Name::from(b"D"), Object::Dict(default));
    catalog.insert(Name::from(b"OCProperties"), Object::Dict(properties));
    let write = write_of(core, id, Object::Dict(catalog));
    commit_print_step(host, vec![write], Vec::new());
    changed
}

/// Commit the catalog with `keys` removed, if any is present.
fn catalog_without<H: SessionHost>(host: &mut H, keys: &[&[u8]]) {
    let core = host.core();
    let Some(id) = root_id(core) else {
        return;
    };
    let Some(Object::Dict(catalog)) = core.value(id) else {
        return;
    };
    if !keys.iter().any(|k| catalog.contains_key(k)) {
        return;
    }
    let mut updated = catalog.clone();
    for key in keys {
        updated.remove(key);
    }
    let write = write_of(core, id, Object::Dict(updated));
    commit_print_step(host, vec![write], Vec::new());
}

/// Give markup annotations and form fields with no look the one pdfcer
/// draws. A form the generator refuses keeps the looks it has; a field left
/// without one is a field that paints nothing, as in a viewer.
fn draw_missing_looks<H: PrintReadyHost>(
    host: &mut H,
    free_text_c: FreeTextC,
    report: &mut PrintReadyReport,
) -> Result<(), H::Error> {
    report.appearances_drawn = host.bake_missing_appearances(free_text_c)?;
    if let Some(regenerated) = host.regenerate_form_appearances() {
        report.fields_generated = regenerated;
    }
    Ok(())
}

fn burn_every_page<H: PrintReadyHost>(
    host: &mut H,
    report: &mut PrintReadyReport,
) -> Result<(), H::Error> {
    let slots = page_tree::page_slots(host.core()).map_err(PrintReadyFault::from)?;
    let rotations: Vec<u16> = page_tree::pages_in(host.core())
        .map_err(PrintReadyFault::from)?
        .iter()
        .map(|p| p.rotate)
        .collect();
    let mut removing: BTreeSet<ObjId> = BTreeSet::new();
    for (index, slot) in slots.iter().enumerate() {
        let rotate = rotations.get(index).copied().unwrap_or(0);
        let on_page = page_annotations(host.core(), slot.id);
        if on_page.is_empty() {
            continue;
        }
        let mut burns = Vec::new();
        for a in &on_page {
            removing.extend(a.id);
            if let Some(burn) = print_burn(host, a, rotate, index, report) {
                burns.push(burn);
            }
        }
        burn_page(host, slot.id, &slots, burns)?;
    }
    let removing: Vec<ObjId> = removing.into_iter().collect();
    let in_tree = host
        .core()
        .first_in_page_tree(&removing)
        .map_err(PrintReadyFault::from)?;
    if let Some(id) = in_tree {
        return Err(PrintReadyFault::AnnotationInPageTree { object: id.num }.into());
    }
    let core = host.core();
    let removals = removing
        .into_iter()
        .filter(|id| core.base.get(*id).is_some() || core.state.contains_key(id))
        .map(|id| Removal {
            id,
            was_deleted: core.deleted.contains(&id),
            is_deleted: true,
        })
        .collect();
    commit_print_step(host, Vec::new(), removals);
    Ok(())
}

/// The burn for `a` if it prints, recording what became of it either way.
fn print_burn<H: PrintReadyHost>(
    host: &H,
    a: &Annotation,
    rotate: u16,
    page_index: usize,
    report: &mut PrintReadyReport,
) -> Option<H::Burn> {
    if a.is_popup || a.subtype == b"Popup" {
        return None;
    }
    if !a.prints() {
        report.not_printing = report.not_printing.saturating_add(1);
        return None;
    }
    match host.burn_of(a, rotate) {
        Ok(burn) => {
            report.burned = report.burned.saturating_add(1);
            report.printed_not_on_screen = report
                .printed_not_on_screen
                .saturating_add(usize::from(a.flags.no_view()));
            report.redaction_marks = report
                .redaction_marks
                .saturating_add(usize::from(a.subtype == b"Redact"));
            Some(burn)
        }
        Err(reason) => {
            if !matches!(a.subtype.as_slice(), b"Link" | b"Widget") {
                report.lost.push(PrintReadyLoss {
                    page_index,
                    subtype: a.subtype.clone(),
                    reason,
                });
            }
            None
        }
    }
}

/// Paint `burns` over the page's content and drop its `/Annots`.
fn burn_page<H: PrintReadyHost>(
    host: &mut H,
    page_id: ObjId,
    slots: &[PageSlot],
    burns: Vec<H::Burn>,
) -> Result<(), H::Error> {
    let Some(Object::Dict(page_dict)) = host.core().value(page_id) else {
        return Err(PrintReadyFault::NotADictionary {
            id: page_id,
            key: "Annots",
        }
        .into());
    };
    let mut updated = page_dict.clone();
    updated.remove(b"Annots");
    let mut objects = Vec::new();
    if !burns.is_empty() {
        let (overlay, xobjects) = host.burn_overlay(burns, page_id, slots, &mut objects)?;
        let mut wrap = None;
        page_overlay::append_page_content(
            host.core_mut(),
            &mut updated,
            overlay,
            &mut wrap,
            &mut objects,
        )
        .ok_or(PrintReadyFault::ObjectNumbersExhausted)?;
        page_overlay::add_page_xobjects(host.core(), &mut updated, page_id, &xobjects, slots);
    }
    objects.push(host.core().dict_write(page_id, updated));
    commit_print_step(host, objects, Vec::new());
    Ok(())
}

fn commit_print_step<H: SessionHost>(
    host: &mut H,
    objects: Vec<ObjectWrite>,
    removals: Vec<Removal>,
) {
    apply::commit(
        host,
        Command {
            kind: CommandKind::FlattenAnnotations { count: 0 },
            objects,
            removals,
            trailer: None,
        },
    );
}

/// A full save, reloaded and rebuilt so nothing unreachable survives.
/// `decrypted`: the bytes under the base are ciphertext, so they are
/// re-serialised rather than copied.
fn print_ready_file(core: &SessionCore, decrypted: bool) -> Result<Vec<u8>, WriteError> {
    let options = SaveOptions::default();
    let dirty = pdfcer_session::save::save_dirty_set(core, options.edited_stream_compression);
    // bypass-exempt: this is the session saving its own state; a print copy
    // must be a full rewrite so nothing it removed stays in a prior revision.
    let (full, _) = if decrypted {
        writer::save_full_decrypted(&core.base, &dirty, &options)?
    } else {
        writer::save_full(&core.base, &dirty, &options)?
    };
    let doc = Document::from_bytes(full).map_err(|e| WriteError::RewriteReload(Box::new(e)))?;
    let structure = RebuildOptions {
        remove_unreferenced: true,
        merge_duplicates: false,
        object_streams: false,
        level: 6,
        linearize: false,
    };
    let (bytes, _) = writer::rebuild(&doc, &structure, &options)?;
    Ok(bytes)
}

/// Table 22, for a document opened with a user password. The owner password
/// allows everything.
///
/// # Errors
///
/// [`PrintReadyError::PrintingForbidden`] or
/// [`PrintReadyError::LowQualityPrintingOnly`].
pub fn check_print_permission<E: std::error::Error + 'static>(
    doc: &Document,
) -> Result<(), PrintReadyError<E>> {
    let Some(enc) = doc.encryption() else {
        return Ok(());
    };
    if !enc.grants(PermissionBit::Print) {
        return Err(PrintReadyError::PrintingForbidden);
    }
    // `None` is a revision with no such bit, where printing is printing.
    if enc.auth != AuthKind::Owner
        && enc
            .config
            .permissions()
            .granted(PermissionBit::PrintHighQuality)
            == Some(false)
    {
        return Err(PrintReadyError::LowQualityPrintingOnly);
    }
    Ok(())
}

fn disclosures(report: &PrintReadyReport) -> Vec<String> {
    let mut out = Vec::new();
    let mut say = |n: usize, text: &str| {
        if n > 0 {
            out.push(format!("{n} {text}"));
        }
    };
    say(
        report.not_printing,
        "annotation(s) set not to print were left out",
    );
    say(
        report.printed_not_on_screen,
        "annotation(s) hidden on screen but set to print were burned in",
    );
    say(
        report.redaction_marks,
        "pending redaction mark(s) were burned in; the content under them is still in this copy",
    );
    say(
        report.appearances_drawn,
        "annotation(s) with no stored look were drawn by pdfcer",
    );
    say(
        report.fields_generated,
        "form field(s) with no stored look were generated by pdfcer from their values",
    );
    say(
        report.signatures_dropped,
        "signature(s) do not carry over to this copy",
    );
    say(
        report.layers_with_print_setting,
        "layer(s) have their own print setting, not applied: the document's default layer state stands",
    );
    say(
        report.layers_changed_for_print,
        "layer(s) print shown or hidden differently from the document's default",
    );
    for loss in &report.lost {
        out.push(format!(
            "page {}: a /{} set to print has nothing to paint: {}",
            loss.page_index.saturating_add(1),
            String::from_utf8_lossy(&loss.subtype),
            loss.reason
        ));
    }
    if report.dynamic_xfa {
        out.push(
            "this is a dynamic XFA form: the copy holds its placeholder pages, not the form"
                .to_owned(),
        );
    }
    if report.decrypted {
        out.push(
            "this copy is not encrypted, and the document's permissions do not travel with it"
                .to_owned(),
        );
    }
    out
}
