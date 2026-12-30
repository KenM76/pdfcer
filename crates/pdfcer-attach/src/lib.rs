//! # `attachments` — reading a document's embedded files, both kinds
//!
//! A PDF can carry another file inside it in **two structurally unrelated
//! ways**, and this module's whole reason to exist is that conflating them
//! is easy, tempting, and wrong:
//!
//! 1. **Document-level embedded files.** The catalog's `/Names` dictionary
//!    (§7.7.4, Table 31) has an `/EmbeddedFiles` entry holding a **name
//!    tree** (§7.9.6) whose keys are file names and whose values are
//!    **file specification dictionaries** (§7.11.3, Table 44). Each
//!    filespec's `/EF` entry points at an **embedded file stream**
//!    (§7.11.4, Table 45) that holds the actual bytes. These belong to the
//!    document as a whole. They are not on any page, no page displays
//!    them, and deleting every page in the document leaves all of them
//!    intact. A "PDF Portfolio" is this mechanism plus a `/Collection`
//!    dictionary — so a portfolio's contents show up here as ordinary
//!    document-level attachments, with nothing special about them at this
//!    layer.
//!
//! 2. **Page-level file-attachment annotations.** A `/FileAttachment`
//!    annotation (§12.5.6.15) is a markup annotation pinned to a rectangle
//!    on one specific page. Its `/FS` entry is a file specification — the
//!    same `/Type /Filespec` shape as above — and reaches an embedded file
//!    stream the same way. But it lives in that page's `/Annots` array, it
//!    draws an icon (`/Paperclip`, `/PushPin`, `/Graph`, `/Tag`) at a
//!    location, and **deleting the page deletes the attachment with it**.
//!
//! They differ in lifetime, in what a page operation does to them, in what
//! `/P`-bit tier an Acrobat-like permission model puts them behind, and in
//! where a save has to write them back. A caller that cannot tell them
//! apart will eventually delete one thinking it deleted the other. So
//! [`Attachment::kind`] is not decoration: it is the field that makes the
//! rest of the struct safe to act on.
//!
//! ## The contract
//!
//! [`list_attachments`] returns **both kinds in one list**, each labelled.
//! There is deliberately no "list document-level attachments" function and
//! no "list page attachments" function, because a caller answering *"what
//! does this document contain?"* that had to make two calls would sooner or
//! later make one. The single call is the safe default; the discrimination
//! is carried in the data.
//!
//! [`attachment_bytes`] / [`extract_attachment`] fetch the payload. They
//! need a [`DocumentView`](pdfcer_model::view::DocumentView) rather than a bare `ObjectGraph` because a
//! stream in pdfcer stores a [`ByteSpan`](pdfcer_model::span::ByteSpan) into a
//! buffer, not the bytes themselves ([`pdfcer_model::view`] explains why), and an
//! object graph alone has no buffer to slice.
//!
//! ## ⚠️ pdfcer never RUNS an attachment
//!
//! This module reads. It does not open, launch, execute, interpret,
//! shell-out-to, or hand to the operating system anything it finds. An
//! embedded file stream is an opaque byte payload here and stays one. That
//! is not an accident of scope — an attachment is fully attacker-controlled
//! content that arrived inside a document the operator merely opened, and
//! the `.exe`/`.bat`/`.js` payload delivered by PDF attachment is one of
//! the oldest live malware vectors there is. Acrobat's own posture is a
//! maintained whitelist plus a blacklist of never-openable types with an
//! explicit warning dialog on the boundary
//! (`Acrobat_Features/attachments__file_level_and_annotation_level.md`);
//! pdfcer's posture at *this* layer is simpler and stricter — there is no
//! open path at all. If a future Pass adds "open with the system handler",
//! it owns that gate in full, and it does not get to reach it through this
//! module.
//!
//! ## ⚠️ Attachment names are attacker-controlled text
//!
//! See [`Attachment::name`] and [`sanitize_attachment_name`]. The short
//! form: `name` is reported **exactly as the document spells it**,
//! including `..\..\Windows\System32\evil.exe`, an embedded NUL, or
//! `CON.txt`. Anything writing a file must go through
//! [`sanitize_attachment_name`] and must show the operator what changed.
//!
//! ## The listing is best-effort BY THE STANDARD'S OWN ADMISSION
//!
//! This is not a pdfcer limitation and cannot be engineered away. §7.11.7
//! NOTE 1 says outright that it is *"not possible, in general, to find all
//! file specification strings … there is no way to determine whether a
//! given string is a file specification string"*, and NOTE 3 adds that a
//! filespec written as a **direct** object *"may not be possible to
//! locate … neither self-typed nor necessarily reachable by any standard
//! path of object references"*. Related: §7.11.4.1's two association
//! routes are alternatives ("may"), and no `shall` requires an embedded
//! file to appear in `/EmbeddedFiles` at all.
//!
//! Three consequences, all load-bearing:
//!
//! - **Both roots must be walked, and neither is a superset of the other.**
//!   That is why [`list_attachments`] does both rather than offering a
//!   choice.
//! - A listing means *"the attachments reachable by the two standard
//!   paths"*, not *"every byte of embedded file in this document"*. A UI
//!   should not promise the latter.
//! - A cross-reference sweep for `/Type /Filespec` objects (blessed, but
//!   only conditionally, by §7.11.7 NOTE 2) would find some of the rest.
//!   pdfcer does not do it, and if it ever does it should be opt-in — it
//!   would surface filespecs that are unreferenced garbage as readily as
//!   real ones.
//!
//! ## Duplicate names are legal and are NOT a de-duplication key
//!
//! §7.11.7 NOTE 7: *"The same file name, such as `readme.txt`, may be
//! associated with different embedded files in distinct file
//! specifications."* Two rows with the same [`Attachment::name`] are
//! therefore ordinary, not a bug and not a reason to collapse them.
//! Identity, when a caller needs it, is [`Attachment::stream_id`] (or
//! [`Attachment::filespec_id`]) — never the name.
//!
//! ## `/Params /Size` is a DECLARED size, not a measured one
//!
//! §7.11.4's embedded-file parameter dictionary carries `/Size`, defined
//! as *"the size of the **uncompressed** embedded file, in bytes"*. It is
//! **Optional**, and — the part that matters — the standard attaches no
//! `shall` requiring it to agree with the stream and states **no reader
//! behaviour on a mismatch**. So a disagreement is a *fact pdfcer measured*,
//! not a conformance verdict pdfcer is entitled to pronounce. A file may
//! declare 4 GB and carry ten bytes. pdfcer reports it as
//! [`Attachment::declared_size`] — named *declared* so a caller cannot
//! mistake it for a fact — and separately reports
//! [`Attachment::size_check`], which says whether the declaration could be
//! checked cheaply and whether it held. The cheap check is exact for an
//! **unfiltered** stream (raw length == decoded length, so a disagreement
//! is proof) and is honestly `Unverified` for a filtered one, where
//! deciding would mean decoding. [`extract_attachment`] upgrades the
//! verdict once the bytes exist.
//!
//! Surfacing that disagreement rather than smoothing it over is the "fuzzy,
//! never sneaky" rule (project rule 4) applied to a *document's* claim
//! rather than to one of pdfcer's own: a file that lies about its
//! attachment's size is a fact the operator is entitled to.
//!
//! ## Never panics; degrades and counts
//!
//! Everything here is written against hostile input, per the crate-level
//! panic-free policy and `ARCHITECTURE.md` §10:
//!
//! - Name-tree traversal is **cycle-safe** (a visited set of node object
//!   ids), **depth-bounded**
//!   ([`MAX_NAME_TREE_DEPTH`](pdfcer_model::limits::MAX_NAME_TREE_DEPTH))
//!   and **node-budgeted**
//!   ([`MAX_NAME_TREE_NODES`](pdfcer_model::limits::MAX_NAME_TREE_NODES)).
//!   Those constants are borrowed from `pdfcer_pageops::references`
//!   rather than redeclared, so pdfcer has one answer to "how big may a
//!   name tree be", not two that can drift.
//! - The result list is capped at [`MAX_ATTACHMENTS`].
//! - A malformed entry is **skipped and counted**, never fatal. A document
//!   whose page tree cannot be walked still yields its document-level
//!   attachments; a name tree that cycles still yields the entries reached
//!   before the cycle.
//! - Every one of those degradations increments a field of
//!   [`AttachmentNotes`], available from [`list_attachments_with_notes`].
//!   An omission a caller cannot see is indistinguishable from an absence,
//!   which is the same "sneaky" failure the disclosure rule forbids — so
//!   the notes are the omission's disclosure channel.
//!
//! ## What this module deliberately does NOT model
//!
//! Recorded so a future reader knows these were considered and left out,
//! not overlooked:
//!
//! - **`/RF` (related files arrays)** — a filespec may carry files
//!   *related to* the main one, keyed by the same `/F`/`/UF`/… slots as
//!   `/EF`. pdfcer reads only `/EF`. A document using `/RF` will have those
//!   related files silently absent from the listing. This is a **known
//!   gap**, not a decision that they do not matter.
//! - **`/CI` (collection item data)** — a portfolio's per-file sort/display
//!   metadata. Portfolio *presentation* is a separate feature; the files
//!   themselves list here regardless.
//! - **`/ID`, `/V`, `/FS`** on the filespec — the referenced file's §14.4
//!   file identifier, the "shall not cache" volatility flag, and the file
//!   system name (only standard value: `URL`). None affects what the
//!   attachment *is*; a future `/FS /URL` feature would need `/FS`.
//! - **`/Params /Mac`** (Table 47) — the Mac OS `Subtype`/`Creator`/
//!   `ResFork` triple. A resource fork is a second payload this module
//!   does not surface.
//! - **`/CheckSum` verification.** The value is reported, never computed
//!   or compared — see [`Attachment::checksum`], where the reason is not
//!   just cost.
//! - **Decryption.** See [`AttachmentNotes::may_be_encrypted`]; this is the
//!   sharpest trap in the module, because since PDF 1.5 an *otherwise
//!   unencrypted* document can carry encrypted embedded files.
//! - **Writing anything.** No add, no replace, no delete, no extract-to-disk.
//!
//! ## Spec sources
//!
//! Sourced by `pdfcer-spec-librarian` on 2026-08-10 directly from
//! ISO 32000-1:2008; see `iso32000__ref__embedded_files.md`,
//! `iso32000__s__7.11.md`, `iso32000__s__7.7.4.md`,
//! `iso32000__s__7.9.6.md` and `iso32000__s__12.5.6.15.md` in
//! `D:\Dev\Rag-Specialized\PDF_Spec\`. Every clause number below is the
//! **ISO 32000-1** numbering; ISO 32000-2 renumbers several of these
//! subclauses and tables, so a bare "Table 44" is edition-dependent.
//!
//! - §7.11.1–7.11.3, Table 44 — file specifications and the `/Type
//!   /Filespec` dictionary. Note what is **not** there: no `/UF`-over-`/F`
//!   precedence rule (see `read::NAME_SLOT_ORDER`).
//! - §7.11.4, Tables 45/46 — embedded file streams (`/Type /EmbeddedFile`,
//!   `/Subtype` as a `#`-escaped MIME type) and the `/Params` dictionary
//!   (`/Size`, `/CreationDate`, `/ModDate`, `/CheckSum`, `/Mac`).
//! - §7.11.7 NOTES 1/2/3/7 — why a complete enumeration is impossible, and
//!   why duplicate filenames are legal.
//! - §7.7.4 Table 31 — the catalog's `/Names` dictionary and its
//!   `/EmbeddedFiles` entry (which maps keys to **file specifications**,
//!   not to streams: the stream is one `/EF` hop further).
//! - §7.9.6 Table 36 — name trees. The traversal contract lives here, not
//!   in §7.7.4.
//! - §12.5.6.15 Table 184 — file attachment annotations: `/Subtype` and
//!   `/FS` required, `/Name` optional with four standard icon names
//!   (`Graph`, `PushPin`, `Paperclip`, `Tag`) and a `PushPin` default, and
//!   the `shall` that `/Contents` is used **rather than** the filespec's
//!   `/Desc`.
//! - §12.3.5 — a PDF Portfolio's contents *are* the `/EmbeddedFiles` tree:
//!   *"All attachments in that tree are in the collection; any attachments
//!   not in that tree are not."*
//! - §7.6.1 / §7.6.5 — embedded streams are encrypted like any other, and
//!   `/EFF` + `DefEmbeddedFile` can encrypt them inside an otherwise
//!   unencrypted document.
//! - §7.3.10 — a dangling indirect reference is `null` and "shall not be
//!   considered an error", which is why every unresolvable thing here
//!   degrades rather than failing.
//! - §7.9.2 — text strings, for `/UF` and `/Desc`.
//! - §7.3.5 — name `#xx` escapes, which is how a `/` gets into a MIME type.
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

pub mod doc_metadata;
pub mod embed;
pub use pdfcer_layers::layer_edit;
/// The optional-content reader, now `pdfcer-layers`.
pub mod layers {
    pub use pdfcer_layers::{
        Layer, LayerDiagnostics, LayerIntent, LayerOutputState, LayerScan, LayerSource, Layers,
        OrderNode, list_layers, read_layers, read_layers_with,
    };
}
pub use pdfcer_password_history as password_history;
mod filter_entries;
mod read;
#[doc(hidden)]
pub mod verbs;
pub mod wrapper;

pub use read::*;
