//! What the CLI says, and applies, for a document opened without its key
//! (ISO 32000-1 §7.6.5: only the embedded files are encrypted), and the
//! encryption disclosures every save prints.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use pdfcer_model::document::Document;
use pdfcer_model::writer::{Rc4Append, SaveReport, UnencryptedAttachments, WriteError};

/// `--allow-rc4-append` (decision 190), set once before dispatch.
static RC4_APPEND: AtomicBool = AtomicBool::new(false);
/// `--refuse-unencrypted-attachment`, set once before dispatch.
static REFUSE_UNENCRYPTED_ATTACHMENT: AtomicBool = AtomicBool::new(false);
/// The locked embedded file streams of the last keyless open.
static LOCKED_AT_OPEN: AtomicUsize = AtomicUsize::new(0);

/// Record the two global encryption flags; every later open applies them.
pub(crate) fn set_policy(rc4_append: bool, refuse_unencrypted_attachment: bool) {
    RC4_APPEND.store(rc4_append, Ordering::Relaxed);
    REFUSE_UNENCRYPTED_ATTACHMENT.store(refuse_unencrypted_attachment, Ordering::Relaxed);
}

/// Whether `--allow-rc4-append` was given.
pub(crate) fn rc4_append_allowed() -> bool {
    RC4_APPEND.load(Ordering::Relaxed)
}

/// Apply the global encryption flags to a freshly opened document and
/// disclose a keyless open on stderr.
pub(crate) fn open_policy(mut doc: Document) -> Document {
    disclose(&doc);
    if rc4_append_allowed() {
        doc.set_rc4_append(Rc4Append::Preserve);
    }
    if REFUSE_UNENCRYPTED_ATTACHMENT.load(Ordering::Relaxed) {
        doc.set_unencrypted_attachments(UnencryptedAttachments::Refuse);
    }
    doc
}

/// The one-line note for a keyless open, or `None` for every other open.
///
/// It says how many attachments are locked, so a reader of the output never
/// mistakes a locked attachment for a missing one.
pub(crate) fn note(doc: &Document) -> Option<String> {
    let enc = doc.encryption().filter(|e| !e.has_key())?;
    let locked = enc.locked_streams().len();
    Some(format!(
        "note: opened without its password: the pages are not encrypted, but {locked} embedded \
         file stream(s) stay encrypted and cannot be read, extracted or replaced; edits are \
         saved incrementally and leave them untouched; pass --open-password or \
         --open-password-file to unlock them"
    ))
}

/// Print [`note`] to stderr.
pub(crate) fn disclose(doc: &Document) {
    let locked = doc
        .encryption()
        .filter(|e| !e.has_key())
        .map_or(0, |e| e.locked_streams().len());
    LOCKED_AT_OPEN.store(locked, Ordering::Relaxed);
    if let Some(line) = note(doc) {
        eprintln!("pdfcer: {line}");
    }
}

/// The lines a save of a keyless document discloses: what stayed locked,
/// what was removed while locked, and what was written unencrypted.
pub(crate) fn save_lines(report: &SaveReport) -> Vec<String> {
    let Some(keyless) = &report.keyless else {
        return Vec::new();
    };
    let mut lines = vec![format!(
        "saved without the document's password: {} encrypted embedded file stream(s) remain \
         locked and were carried untouched; the document is still encrypted",
        keyless.locked_carried
    )];
    if keyless.locked_removed > 0 {
        lines.push(format!(
            "{} locked embedded file stream(s) were removed without being read; an incremental \
             save keeps their encrypted bytes in the earlier revision of the file",
            keyless.locked_removed
        ));
    }
    for id in &keyless.unencrypted_attachments {
        lines.push(format!(
            "attachment stream {} {} was written NOT encrypted, because the document was \
             opened without the password that encrypts its other attachments: anyone can \
             read it without the password; --refuse-unencrypted-attachment refuses this \
             instead",
            id.num, id.generation
        ));
    }
    lines
}

/// Print every encryption disclosure of a finished save to stderr.
pub(crate) fn disclose_save(path: &Path, report: &SaveReport) {
    crate::edit_common::disclose_rc4(path, report.rc4_keystream_reused);
    for line in save_lines(report) {
        eprintln!("pdfcer: {}: {line}", path.display());
    }
}

/// [`disclose_save`] for a signing save, whose report carries no keyless
/// account: signing deletes nothing, so every stream locked at open was
/// carried.
#[cfg(feature = "signing")]
pub(crate) fn disclose_signed(path: &Path, rc4_reused: Option<usize>) {
    crate::edit_common::disclose_rc4(path, rc4_reused);
    let locked = LOCKED_AT_OPEN.load(Ordering::Relaxed);
    if locked > 0 {
        eprintln!(
            "pdfcer: {}: saved without the document's password: {locked} encrypted embedded \
             file stream(s) remain locked and were carried untouched; the document is still \
             encrypted",
            path.display()
        );
    }
}

/// Name the flag that refused a new attachment.
pub(crate) fn hint_attachment_refusal(err: &pdfcer_core::edit::EditError) {
    use pdfcer_attach::verbs::AttachmentKeyRefusal;
    if let pdfcer_core::edit::EditError::AttachmentKey(AttachmentKeyRefusal::NewAttachment) = err {
        hint_new_attachment();
    }
}

/// The same hint for a save refused over a new attachment.
pub(crate) fn hint_save_refusal(err: &WriteError) {
    if let WriteError::AttachmentKeyUnavailable { .. } = err {
        hint_new_attachment();
    }
}

fn hint_new_attachment() {
    eprintln!(
        "pdfcer: hint: refused because --refuse-unencrypted-attachment was given; without \
         that flag the attachment is stored NOT encrypted and the save says so"
    );
}

/// Report an attach verb's refusal on `input`; the exit code to return.
pub(crate) fn attach_refused(input: &Path, err: &pdfcer_core::edit::EditError) -> u8 {
    eprintln!("pdfcer: {}: {err}", input.display());
    hint_attachment_refusal(err);
    crate::exit::EDIT_REFUSED
}
