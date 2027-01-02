# `pdfcer-core` consumer API, part 2 — editing and saving

> **★ `crates/pdfce-gui/...` citations.** That crate was removed from this
> workspace in `Pass 247.0`. Every `pdfce@cce414e:crates/pdfce-gui/...`
> reference below is a *reference implementation* frozen at the last commit
> that carried it — read it with
> `git -C D:\Dev\pdfce show cce414e:crates/pdfce-gui/src/<file>` (the
> untouched backup repository) or on GitHub at `KenM76/pdfce` (archived). The shipping
> GUI is the separate `pdfcer-gui` project.

**Audience:** an engineer or agent building a NEW GUI shell (`D:\dev\pdfcer-gui`)
against `pdfcer-core`, in a session that cannot ask questions here.
**This is not rustdoc.** Rustdoc answers *"what does this function do."* This
answers *"I want to do X — what do I call, in what order, and what will bite me."*

| | |
|---|---|
| **Date** | 2026-08-29 |
| **Verified against** | `5c37c7c` (`git rev-parse --short HEAD`) — *"he gave no reason" was a claim, and it has been corrected* |
| **Primary subject** | `crates/pdfcer-core/src/edit.rs` (35655) |
| **Covers** | `EditSession` end to end: construction, the command/undo/redo model, **all 49 public methods**, the `EditError` taxonomy, the save path (incremental vs full rewrite), the guard/refusal model (encryption, certification, sidecar version, `/Size` suppression), object allocation and byte staging |
| **Does NOT cover** | Document loading and the read-only object model → **`01-reading-and-model.md`**. Per-feature capability guides (ce dimensions, forms, annotations, redaction, OCR, printing) → **`03-capabilities.md`**. This document covers the *session mechanics* those features flow through; part 3 covers the features. |
| **Terminology** | Project rule 15. **ce dimensions** = the dimension objects pdfcer authors (a measurement annotation per `pdfcer_dimension::annot_form` + baked `/AP` + `/PieceInfo` sidecar). **pdf dimensions** = dimensions already present in the page content, exported by CAD. Never bare "dimension". This document only concerns ce dimensions. |

Every `file:line` below was read at `5c37c7c`. Where a fact could not be
established it is marked `UNVERIFIED — <what to check>` rather than guessed.

---

## 0. The mental model, in one screen

```
Document (BASE revision)             ← immutable for the session's life
   buf: retained source bytes        ← every ByteSpan indexes into this
   objects: ObjId -> parsed value
   trailer
        │  EditSession::new(doc)  — takes the Document BY VALUE
        ▼
EditSession                                         edit.rs (feature verbs)
 └ core: SessionCore                                pdfcer-session/src/session.rs
   base:        Document                            ← never mutated
   state:       BTreeMap<ObjId, Object>             ← overlay: touched objects only
   deleted:     BTreeSet<ObjId>                     ← existence changes
   trailer:     Dict                                ← working copy
   next_number: Option<u32>                         ← object-number allocator
   staging:     Vec<u8>                             ← authored stream bytes (R45)
   undo:        Vec<Entry>                          ← each command carries its own inverse
   redo:        Vec<Entry>
        │  dirty_set()  (pdfcer-session/src/save.rs)  =  structural diff(state, base) COMPUTED AT SAVE TIME
        ▼
DirtySet ──► writer::save_incremental / writer::save_full ──► (Vec<u8>, SaveReport)
```

Five consequences a GUI author must internalise before writing any code:

1. **There is no `EditSession::save()`.** Saving is `to_incremental_bytes` /
   `to_full_bytes`, which return `(Vec<u8>, SaveReport)`. Writing the file is
   the shell's job. (`edit.rs`, `edit.rs`.)
2. **`session.document()` is the BASE, not the edited state.** Rendering it
   shows the file as loaded, with none of the operator's edits. Use
   `session.view()`. This exact defect shipped for 13 Passes — see trap T-01.
3. **The dirty set is a diff, not a log.** Edit-then-undo saves byte-identical.
   A "modified?" indicator derived from undo depth will disagree with the file.
4. **Every mutating verb is one undo entry** — with named exceptions
   (`import_form_data` is N entries; see §3.4).
5. **`EditSession` is the only mutation path in the whole project.** Module doc,
   `edit.rs`: *"the CLI and the GUI both edit through it, and nothing else
   builds a `DirtySet` with real changes."* The document-generic half
   (overlay, history, commit/undo/redo, checkpoint, save diff, signature
   census) lives in `pdfcer-session` (decision 230); `EditSession` delegates
   to it, and every type a consumer names is re-exported from `pdfcer_core`
   unchanged.

### 0.1 The dirty set is a diff, and commands store the prior value

`ARCHITECTURE.md` §11.1:

> "the 'dirty set' … is computed as a **structural diff against the
> base revision at save time** — it is *not* the union of every object
> any command ever touched during the session. If a user edits an
> object and then undoes that specific edit before saving, that object
> must **not** appear in the incremental update."

ISO 32000-2:2020 §7.5.6 requirement 1 is the spec-side reason: an update section
*"shall contain entries **only for** objects that have been changed,
replaced, or deleted"*. `EditSession::dirty_set` compares values and never
consults history, so edit, undo, save is byte-identical. Three consequences
follow: the undo stack can be bounded (`MAX_UNDO_DEPTH`), N edits to one
object coalesce into one written object, and `is_modified` cannot disagree
with a save.

The base document is never mutated. An edit writes into the overlay `state`;
an undo writes the recorded prior value back. Every untouched object keeps
its original bytes and `ByteSpan`, so §5's verbatim re-emission works while
edits are in flight.

Each command stores the **prior value**, not an operation: for a value
replacement the inverse is the prior value, and a recomputed inverse can
drift. A structural operation with a large before-image (a page reorder) is
one more command on the same stack (§11.3), never a second undo system.

---

## 1. Verb index — all 49 public `EditSession` methods

**Count: 49.** Established by brace-matched extraction of the
`impl EditSession` blocks in `edit.rs` and its `edit/` child modules, matching
`pub fn` / `pub const fn`, and checked on every run by
`tools/check-core-api-verbs.py`, which fails if this file omits a public method
or states a count that does not match. Every other editing verb is a method of
a feature handle (§1.30a, §1.30b, §1.32); the tables below write it as
`<verb>(&self, …)` or `handle().<verb>(…)` and mean the handle call.
There are no `EditSession` methods in any other file
(`grep -rn "impl EditSession" crates/pdfcer-core/src/` returns those lines only).

Read the columns as: **I want to…** → **call this** → **returns / what that means**.

### 1.1 Construct and dispose (2)

| I want to… | Call | Returns — and what it means |
|---|---|---|
| Open an editing session | `new(doc: Document) -> Self` | The session **is** the open document now. Takes `Document` **by value**; a second handle would be a stale view. |
| Give the document back, throwing away unsaved edits | `into_document(self) -> Document` | The **base** document. Edits are discarded — this is not a commit. |

### 1.2 Read the current state (7)

| I want to… | Call | Returns — and what it means |
|---|---|---|
| Read the file *as loaded* | `document(&self) -> &Document` | ⚠️ The **base revision**. Not the edited state. |
| Read one object's *current* value | `value(&self, id: ObjId) -> Option<&Object>` | Overlay if touched, else base. A deleted object reads `None`. |
| Walk the edited object graph | `graph(&self) -> SessionGraph<'_>` | Base + overlay, deletions honoured. `impl ObjectGraph`. |
| Render / hit-test / decompose the edited document | `view(&self) -> DocumentView<'_>` | Graph **plus stream bytes** via `StreamSource::Split{base,staged}`. **This is what the canvas draws.** Read-only — must never reach the writer. |
| Resolve a staged span from one flat buffer | `authored_source(&self) -> Cow<'_,[u8]>` | `base` borrowed when nothing authored; `base ++ staging` **owned** otherwise. ⚠️ ~14 MB memcpy per call once anything is authored — never per frame. |
| List pages as the operator has them | `pages(&self) -> Result<Vec<Page>, PageTreeError>` | Document order, all unsaved structural + rotation edits applied. |
| List pages as *structural slots* | `page_slots(&self) -> Result<Vec<PageSlot>, PageTreeError>` | Parent node, index within it, ancestor chain, inherited raw attributes. Survives a damaged file that `pages()` cannot resolve. |

### 1.3 Dirty state (2)

| I want to… | Call | Returns |
|---|---|---|
| Compute what a save would write | `dirty_set(&self) -> DirtySet` | Structural diff vs base, **right now**. Never consults history. |
| Show an "unsaved changes" indicator | `history().is_modified(&self) -> bool` | `!self.dirty_set().is_empty()`. Cannot disagree with the writer. |

### 1.4 Undo / redo (12)

| I want to… | Call | Returns |
|---|---|---|
| Enable/disable the Undo control | `history().can_undo(&self) -> bool` | |
| Enable/disable the Redo control | `history().can_redo(&self) -> bool` | |
| Label the Undo control | `undo_kind(&self) -> Option<CommandKind>` | Peeks; does not undo. |
| Label the Redo control | `redo_kind(&self) -> Option<CommandKind>` | |
| Undo | `history_mut().undo(&mut self) -> Option<CommandKind>` | What was undone. `None` ⇒ stack empty. |
| Redo | `history_mut().redo(&mut self) -> Option<CommandKind>` | What was redone. |
| Show history depth | `history().undo_depth(&self) -> usize` | Bounded by `MAX_UNDO_DEPTH` = **256** (`pdfcer-session/src/apply.rs`). |
| Show redo depth | `redo_depth(&self) -> usize` | Emptied by any new edit. |
| List the whole undo history | `undo_kinds(&self) -> impl ExactSizeIterator<Item = CommandKind>` | Newest first: item `n` (0-based) is reached by `n + 1` undos. The page each touched is not carried. |
| List the whole redo history | `redo_kinds(&self) -> impl ExactSizeIterator<Item = CommandKind>` | Newest first, as `undo_kinds`. |
| **Hand the session, history included, to another process** | `export_history(&self) -> Vec<u8>` | `Pass 579.0`, pdfcer-gui G184. The unsaved overlay (touched objects, deletions, working trailer, authored stream bytes, the pending-redaction flag) plus both stacks, keyed to the base by length + SHA-256. Does **not** contain the base document. Holds every value still undoable, so content a later edit removed is in it: treat it like the unsaved document. Evicted commands and checkpoints do not travel. Format `PDFCERHIST` v1. |
| **Restore it there** | `import_history(&mut self, bytes: &[u8]) -> Result<HistoryImport, HistoryError>` | The receiver opens the **same base bytes** in a fresh session, then imports: afterwards content, saves, undo/redo steps and `has_pending_redaction` match the exporter's. `HistoryImport { undo_steps, redo_steps }`. Refusals, all leaving the session unchanged: `SessionNotPristine` (any edit or history), `BaseMismatch`, `UnknownCommand { name }` (a build whose `CommandKind` set differs; kinds travel by variant name), `NotAHistory`, `UnsupportedVersion { found, supported }`, `Malformed { offset }`. Untrusted-input safe (bounded counts and nesting; fuzz target `import_history`). No CLI (a session does not outlive one invocation). |

### 1.5 Save (5)

| I want to… | Call | Returns |
|---|---|---|
| Save (the default) | `to_incremental_bytes(&self, &SaveOptions) -> Result<(Vec<u8>, SaveReport), WriteError>` | Bytes + report. §7.5.6 append. **Superseded objects stay in the file.** |
| Save as one revision | `to_full_bytes(&self, &SaveOptions) -> Result<(Vec<u8>, SaveReport), WriteError>` | Bytes + report. ⚠️ Destroys every existing signature. |
| Save as one revision, unpacking touched object streams | `to_full_bytes_decomposing_containers(&self, &SaveOptions) -> Result<(Vec<u8>, SaveReport, ContainerDecomposition), WriteError>` | As `to_full_bytes`, but drops every §7.5.7 object stream holding an edited or removed object and promotes its other objects to file level, so no stale copy of an edited compressed object survives. `ContainerDecomposition { containers, objects_promoted }` (`#[non_exhaustive]`). Refuses while a redaction is pending, as `to_full_bytes`. Use after `purge_password_values`. ⚠️ Destroys every existing signature. |
| Encrypt on save (AES-256 /R6) | `set_encryption(&self, &EncryptionSettings, &SaveOptions) -> Result<(Vec<u8>, SaveReport), EncryptError>` | Plaintext ⇒ encrypted. §5.5. Refuses a signed doc by name, and (`Pass 250.3`) a pending deferred redaction (`EncryptError::RedactionPending`) — else it would encrypt the un-redacted content. |
| Re-key permissions (owner-only) | `set_permissions(&mut self, &EncryptionSettings, &SaveOptions) -> Result<(Vec<u8>, SaveReport), EncryptError>` | New /P on an encrypted doc; `&mut self`. §5.5. Refuses a pending deferred redaction (`EncryptError::RedactionPending`, `Pass 250.3`). |
| Remove encryption (owner-only) | `remove_encryption(&mut self, &SaveOptions) -> Result<(Vec<u8>, SaveReport), EncryptError>` | Plaintext full rewrite; `&mut self`. §5.5. Refuses a pending deferred redaction (`EncryptError::RedactionPending`, `Pass 250.3`). |
| Allow an RC4 append | `set_rc4_append(&mut self, policy: writer::Rc4Append)` | `Refuse` (default) or `Preserve`: whether edits to an RC4 document may be saved under its existing RC4 key (keeps signatures valid; weak). No effect when unencrypted or AES. Not an undoable command — a session setting. Disclose `SaveReport::rc4_keystream_reused`. §5.2, decision 190. |
| Read the RC4 append policy | `rc4_append(&self) -> Option<writer::Rc4Append>` | `None` when the document is unencrypted. |
| Ask whether an edit would be refused for encryption | `encryption_refusal(&self, bits: &[crypto::PermissionBit]) -> Option<document::EncryptedRefusal>` | The verbs' own test, with its cause; `None` = allowed. §5.2. |
| Explain an encryption refusal | `encryption_refusal_cause(&self) -> Option<document::EncryptedRefusal>` | After a verb returned its `Encrypted` variant: `Rc4NotAllowed` or `PermissionDenied`. `None` when unencrypted. §5.2. |

The first two take `&self`; the two mutating encryption verbs take `&mut self`
(they drop the old `/Encrypt` state before re-serialising). Saving does not
clear the undo stack or the dirty set, and none write to disk. **Detail: §5.5.**

### 1.6 Signature / structure queries (3)

| I want to… | Call | Returns |
|---|---|---|
| Ask what saving would do to signatures | `signature_impact_of_save(&self, mode: SaveMode) -> SignatureImpact` | `None` / `ByteRangePreserved` / `Invalidated`. Ask **immediately before Save**, not at edit time. |
| Census the document's signatures | `signature_census(&self) -> SignatureCensus` | Counts + `/P` + `perms_enforced`. |
| Ask whether pages were added/removed/moved | `history().changes_structure(&self) -> bool` | Computed from the page tree, not from history. |

### 1.7 Document metadata (7)

| I want to… | Call | Returns |
|---|---|---|
| Set or clear `/Title`, `/Author`, `/Subject`, `/Keywords`, `/Creator` | `set_info_field(&mut self, field: InfoField, value: Option<&str>) -> Result<InfoEditOutcome, EditError>` | `Some` sets, `None` **removes the key**. Creates `/Info` if absent. Mirrors the value into the XMP packet in the **same undo entry** (below). **A no-op records no command** (`outcome.recorded() == false`). Refuses on an encrypted document without modify permission. |
| Set or clear **any** `/Info` entry | `set_info_entry(&mut self, key: &[u8], value: Option<&str>) -> Result<InfoEditOutcome, EditError>` | `key` is the decoded name bytes without `/`. Standard keys behave exactly as `set_info_field` (and record `SetInfoField`/`ClearInfoField`); any other key records `SetInfoEntry`/`ClearInfoEntry`. Values are written as text strings. Refuses `Producer`, `CreationDate`, `ModDate`, `Trapped` → `EditError::InfoKeyReserved { key: ReservedInfoKey }`; an empty key, one holding NUL, or one over 127 bytes → `EditError::InvalidInfoKey { problem: InfoKeyProblem }`. One undo entry; a no-op records nothing. |
| List every `/Info` entry | `info_entries(&self) -> Vec<InfoEntry>` | `InfoEntry { key: Vec<u8>, value: InfoValue }` in dictionary order, **full values**, unsaved edits included. `InfoValue::Text(InfoText)` / `Name(Vec<u8>)` (e.g. `/Trapped`) / `Other`. One level of indirect value is resolved. |
| Choose how `/Info` edits treat XMP | `set_xmp_sync(&mut self, options: XmpSyncOptions)` / `xmp_sync(&self) -> XmpSyncOptions` | Session setting, not an edit (no undo entry). Defaults below. |
| Name the pages, making a stamp collection | `set_named_pages(&mut self, names: Vec<Object>) -> Result<(), EditError>` | Writes the catalog's `/Names` → `/Pages` name tree (§7.7.4 Table 31) — the structure that makes a PDF an **Acrobat-compatible stamp collection** (`Pass 288.0`, §12 of `03-capabilities.md`). `names` is the flattened tree, **already sorted lexicographically** (§7.9.6 requires it; Adobe's own files obey it, so page order is *not* tree order). ⚠️ **Preserves an existing `/Names` dictionary's other trees** — `Dynamic.pdf` carries `/JavaScript` beside `/Pages`, and replacing the dictionary wholesale would delete the document-level JavaScript its dynamic stamps need. Refuses on an encrypted document. Prefer `stamp_file::name_stamp_pages`, which sorts and validates page indices for you. |
| Read a field's raw bytes | `info_bytes(&self, field: InfoField) -> Option<Vec<u8>>` | Reflects unsaved edits. |
| Read a field as text | `info_text(&self, field: InfoField) -> Option<InfoText>` | `InfoText{ text, exact }`. `exact == false` ⇒ **do not write it back** unless the operator changed it. |

`InfoField` (`edit.rs`, `#[non_exhaustive]`) deliberately **excludes**
`/Producer` (R41 fingerprint rule) and `/CreationDate`/`/ModDate` (§7.9.4 dates
need their own policy); `set_info_entry` refuses the same keys plus `/Trapped`
(a name, not text).

**Ask before drawing a row:** `ReservedInfoKey::from_key(key: &[u8]) ->
Option<ReservedInfoKey>` (`pdfcer-metadata/src/info.rs`, not an `EditSession` verb)
is `Some` for exactly the keys `set_info_entry` refuses with
`InfoKeyReserved` — `set_info_entry` asks it, so the two cannot drift. `key` is
`InfoEntry::key` (no `/`), matched exactly and case-sensitively. Draw a
`Some` row read-only. `ReservedInfoKey::all() -> &'static [ReservedInfoKey]`
lists them and `.key() -> &'static [u8]` names one; do not mirror the list in
the shell.

**XMP kept in step** (`pdfcer-metadata`: `info.rs`, `xmp_rewrite.rs`, `verbs.rs`). Each
`/Info` edit rewrites the catalog's `/Metadata` packet in the same command, so
one Ctrl+Z restores both. Mapping: `Title` → `dc:title` (Alt, `x-default`),
`Author` → `dc:creator` (Seq), `Subject` → `dc:description` (Alt), `Keywords`
→ `pdf:Keywords`, `Creator` → `xmp:CreatorTool`, any other key → `pdfx:<key>`
(`http://ns.adobe.com/pdfx/1.3/`, non-NCName characters escaped as U+2182 +
four hex digits, XMP Part 3 §2.2.1). Only the property's bytes change; the
`<?xpacket?>` wrapper, padding and every other property stay byte-identical,
and the rewritten stream is written **unfiltered**. Dates are never written.

`InfoEditOutcome { info_changed: bool, xmp: XmpSync }` — `XmpSync::NoPacket`
(no `/Metadata`), `Updated { property }`, `InStep { property }` (the packet
already said it; an XMP-only fix of a stale packet is `Updated` with
`info_changed == false` and still one undo entry), or `Skipped { property,
reason: XmpSkip }`. ★ **The UI must disclose every `Skipped`** — the packet now
disagrees with `/Info`: `Off` (setting), `Signed` (document is signed and
`SignedPacket::Leave`), `PdfaCustomKey { part }` (a custom key under a PDF/A-1,
-2 or -3 claim, where `pdfx:` without an extension schema breaks conformance;
`/Info` is still written), `Unrepresentable` (a character XML 1.0 cannot carry,
or a non-UTF-8 key), `Unreadable` (not a stream, undecodable, UTF-16, not XML,
or no `rdf:RDF`). `XmpSkip::token()` gives a stable kebab-case word.

`XmpSyncOptions` (plain struct, `Default`): `mirror: XmpMirror` (`Always`* /
`Never`), `signed: SignedPacket` (`Leave`* / `Update`), `languages:
AltLanguages` (`ReplaceDuplicates`* drops the other-language item that repeated
the old value / `Keep` / `Drop`), `authors: AuthorItems` (`Whole`* one item /
`SplitOnSemicolons`, forced back to `Whole` under PDF/A-1). `*` = default. CLI:
`set-info --set KEY=VALUE --remove KEY --creator --xmp --xmp-signed
--xmp-languages --xmp-authors`, `list-info [--json]`.

### 1.8 Page rotation, geometry and organisation (9)

**The call shape: a page handle (decision 234, `Pass 805.0` step f).**
Every page verb in this section, plus `set_page_boxes`, `scale_pages`,
`set_page_tabs`, `page_tab_sequence`, `cut_pages`, `copy_pages` and
`paste_pages`, lives on a handle:

- `session.page_ops()` returns `PageOps<'_>` (`Copy`, shared borrow) for
  the 2 read verbs: `page_tab_sequence`, `copy_pages`.
- `session.page_ops_mut()` returns `PageOpsMut<'_>` (exclusive borrow) for
  the 24 mutating verbs: rotation, boxes and resize, scale, labels and
  named pages, delete, reorder, insert and merge, tab order, cut and paste.

The handle is `page_ops`, not `pages`: `EditSession::pages()` (the page
list) and `page_slots()` stay on the session. Names, arguments, returns and
errors are unchanged. Tables below that write `<verb>(&mut self, …)`
mean the handle call.

| I want to… | Call | Returns |
|---|---|---|
| Set one page's absolute rotation | `set_page_rotation(&mut self, page_index, degrees: i32) -> Result<(), EditError>` | Refuses non-multiples of 90 (`RotationNotMultipleOf90`). |
| Turn one page relative to its current rotation | `rotate_page_by(&mut self, page_index, delta: i32) -> Result<(), EditError>` | Delegates to `set_page_rotation`. |
| Delete pages | `delete_pages(&mut self, indices: &[usize]) -> Result<DeleteOutcome, EditError>` | See `DeleteOutcome`, §1.25. |
| Delete pages, answering the pre-separation question | `delete_pages_with(&mut self, indices, separations: SeparationPolicy) -> Result<DeleteOutcome, EditError>` | |
| Delete pages, choosing how `/PageLabels` follows | `delete_pages_with_labels(&mut self, indices, separations: SeparationPolicy, labels: DeletedPageLabels) -> Result<DeleteOutcome, EditError>` | `/PageLabels` is rewritten in the same undo step, never left stale. `DeletedPageLabels::Renumber` (default, used by the two verbs above): each section keeps its style/prefix and numbers on from its own first surviving page; a section whose pages were all deleted is dropped. `KeepEach`: every surviving page keeps the exact label it had. `DeleteOutcome::page_label_ranges` = ranges written (0 = no tree). `dangling.page_labels_stale` is now always `false` for delete. §12.4.2. |
| Number pages: set a page range's labels | `set_page_labels(&mut self, first: usize, last: usize, format: &page_labels::LabelFormat) -> Result<usize, EditError>` | 0-based inclusive. Returns the range count the `/PageLabels` tree then holds. Every page outside the range keeps the label it showed: the range covering `last + 1` re-opens there with `/St` advanced; keys inside the range are removed. A document without a tree gains one (decimal from 1 outside). `InvertedPageRange` if `first > last`, `PageOutOfRange` for `last`. ONE undo entry, `CommandKind::SetPageLabels { ranges }`. Writes the catalog only. §12.4.2. |
| Remove page labels | `clear_page_labels(&mut self) -> Result<bool, EditError>` | `false`, committing nothing, when there is no tree. `CommandKind::ClearPageLabels`. |
| Reorder pages | `reorder_pages(&mut self, new_order: &[usize]) -> Result<(), EditError>` | `NotAPermutation` if `new_order` is not one. ONE undo entry. Page labels stay with positions (`ReorderedPageLabels::Positional`, what Acrobat does). |
| Reorder pages, choosing how `/PageLabels` follows | `reorder_pages_with_labels(&mut self, new_order: &[usize], labels: pageops::ReorderedPageLabels) -> Result<usize, EditError>` | `Positional` (default): tree untouched, numbering stays in sequence. `FollowPages`: each page carries the label it showed; the tree is rewritten in the SAME undo entry (`CommandKind::ReorderPages`). Returns ranges written; `0` = tree left alone (positional, no tree, or identity order). A document without a tree never gains one. §12.4.2. |
| Rotate several pages | `rotate_pages(&mut self, indices: &[usize], delta: i32) -> Result<usize, EditError>` | Count of pages turned. ONE undo entry. |
| Set one page's `/MediaBox` | `set_media_box(&mut self, page_index: usize, rect: page_tree::Rect) -> Result<MediaBoxChange, EditError>` | |
| Set several pages' `/MediaBox` | `set_media_boxes(&mut self, indices: &[usize], rect: page_tree::Rect) -> Result<Vec<MediaBoxChange>, EditError>` | Leaves `/CropBox` alone: growing a sheet whose crop box equals it shows nothing new. For "make the page this size" call `resize_pages`. |
| **Resize pages, crop box following** (`G056`) | `resize_pages(&mut self, indices: &[usize], rect: page_tree::Rect, follow: CropFollow) -> Result<Vec<PageResize>, EditError>` | `CropFollow::{Keep, WhenItMatched (default), Always}` — only pages that carry a crop box are affected; `WhenItMatched` moves it when the effective crop equalled the old sheet (the Word/Acrobat/CAD shape). `PageResize { media: MediaBoxChange, crop: Option<CropBoxChange> }`; `media.crop_box_outside` describes the crop AFTER the follow. `media.{bleed,trim,art}_box_outside: Option<page_tree::Rect>` (`G136`, also on `set_media_box(es)`): the page's OWN box when the new sheet does not contain it, else `None` (not inheritable; absent, it defaults to the crop box, already reported). Disclosed, never repaired; CLI `set-page-size` notes each and counts `boxes_outside=`. One write per page carrying both entries; ONE undo entry, `CommandKind::ResizePages { count }`. Errors as `set_media_boxes`. |
| **Set / reset pages' `/CropBox`** (`G056`) | `set_crop_boxes(&mut self, indices: &[usize], edit: CropBoxEdit) -> Result<Vec<CropBoxChange>, EditError>` | `CropBoxEdit::{Set(Rect), Reset}` (`non_exhaustive`). Written on the leaf page; an inherited `Pages` value is never edited. `Reset` removes the own entry, or writes the media box when an ancestor crop would otherwise show. `CropBoxChange { page_index, before, after, entry, overhangs_media_box }` — `before`/`after` are EFFECTIVE (∩ media, §14.11.2.1); `entry: CropBoxEntry::{BaseSpellingKept, InheritedSoOwnEntryRemoved, ExplicitWritten, Absent}`. An overhanging rect is written and flagged; zero-area, non-finite or off-sheet is `EditError::CropBoxEmpty { page_index }`, raised before anything commits. ONE undo entry, `CommandKind::SetCropBoxes { count }`; set-then-reset is net zero. CLI: `set-crop-box`, `set-page-size --crop`. |
| **Set / reset any page box, per page** (Pass 694.2) | `set_page_boxes(&mut self, edits: &[PageBoxEdit]) -> Result<Vec<PageBoxChange>, EditError>` | `PageBoxEdit::new(page_index, target: PageBox, edit: CropBoxEdit)`; `PageBox::{Crop, Bleed, Trim, Art}` (`non_exhaustive`, `key()` = `"CropBox"` etc.). Each edit carries its own rect, so a per-page fit (white-margin removal) is one call. `Crop` follows `set_crop_boxes`' rules (inheritable); Bleed/Trim/Art are not inheritable and default to the crop box, so `Reset` removes the own entry (§14.11.2, Table 30). `PageBoxChange { page_index, target, before, after, entry, overhangs_media_box }`, effective (∩ media) values. Two edits to one (page, box) are `EditError::PageBoxRepeated { page_index, target }`; zero-area/non-finite/off-sheet is `EditError::PageBoxEmpty { page_index, target }`, both raised before anything commits. ONE undo entry, `CommandKind::SetPageBoxes { count }`. CLI: `set-crop-box --box`, `--odd`/`--even`, `--remove-white-margins`. The white-margin rect per page comes from `pdfcer_render::white_margin_crop` (capabilities, "Remove white margins"). |
| **Scale pages' content onto a new sheet** | `scale_pages(&mut self, indices: &[usize], request: &pageops::ScaleRequest) -> Result<pageops::ScaleReport, EditError>` | `ScaleRequest::new(w, h)` in points, displayed orientation; `.with_mode(ScaleMode::Fit / Fill)`, `.with_orientation(OrientationPolicy::Match / Exact)`, `.with_shared_measure(SharedMeasure::NewCopy / Reuse(ObjId))` — a `/Measure` (a pdf dimension's or ce dimension's scale) that a page outside the selection also uses is left as it is: `NewCopy` (default) gives the scaled pages a rescaled copy, `Reuse` points them at an existing measure whose factor already equals the new one (else `ScaleRefusal::ReuseMismatch` / `ReuseNotAMeasure`); a measure only scaled pages use is rescaled in place; a new factor a PDF real cannot hold is `ScaleRefusal::MeasureFactor`. A viewport or annotation object (or an indirect `/VP`/`/Annots` array) that a page outside the selection also holds is never moved in place: the scaled page gets a copy (`/P` names it; a copied annotation drops `/StructParent` and `/NM`), the unscaled page keeps the original byte for byte, and the report counts `viewports_copied` / `annotations_copied`; a shared annotation linked to a pop-up, reply or field (`/Popup`, `/IRT`, `/Parent`, pop-up or widget) is `ScaleRefusal::SharedAnnotation { page_index, object }`; a reply (`/IRT`) or pop-up (`/Parent`) among the scaled page's own annotations that names a copied annotation is pointed at the copy (`annotation_links_repointed`); an article bead (or `/B` array) that an unscaled page also lists is `ScaleRefusal::SharedBead { page_index, object }` (a bead is chained to its neighbours, so a copy would dangle), while a thread spanning scaled and unscaled pages moves only the scaled page's beads' `/R`. `PageOps::matching_measures(&self, factor: f64) -> Result<Vec<pageops::MatchingMeasure { id, factor, unit, pages }>, EditError>` lists, read-only, the measures reachable from page viewports and annotations whose factor equals `factor` (relative 1e-5). `PageOps::shared_measures(&self, pages: &[usize], request: &pageops::ScaleRequest) -> Result<Vec<pageops::SharedMeasureFinding { id, unit, factor, scaled_pages, outside_pages }>, EditError>` is the read-only question to ask before `scale_pages`: one finding per indirect rectilinear `/Measure` that a page in `pages` shares with a page outside it, per factor the scaled pages need (`factor` is exactly what `scale_pages` computes, `/UserUnit` and placement included, so hand it to `matching_measures`); `scaled_pages` and `outside_pages` are 0-based, ascending. An empty result means nothing is shared: do not ask. Errors: `MediaBoxDegenerate`, `PageOutOfRange`, `PageTree`. Content streams are wrapped (`q cm clip` … `Q`), never rewritten; every page box becomes the sheet; annotations, `/Measure` factors, viewports, beads and destinations naming the page move with it. Page-level patterns (own or inherited) get a copy whose `/Matrix` is the old one followed by the placement, named from the page's own new `/Resources` (a pattern maps to the page's default space, not the CTM, so the wrapper alone would leave fills behind); the originals, shared or not, are untouched, and patterns inside form XObjects need nothing. `ScaleReport { pages: Vec<PageScaled { page_index, source, placement: PagePlacement { target, scale, offset_x, offset_y, orientation_flipped }, mode, annotations, measures, patterns }>, destinations, geo_measures_unchanged, measures_rescaled_in_place, measures_copied, measures_reused, viewports_copied, annotations_copied, annotation_links_repointed, patterns_unchanged }` — `patterns_unchanged` counts patterns whose `/Matrix` could not be read, left as they were — show the per-page scale, offset and mode (rule 4). Refuses `ScaleRefusedCeDimensions { page_index, count }` on a page with ce dimensions and `ScaleRefused(ScaleRefusal::Redaction { page_index })` on a page whose `/Redact` mark's `/Rect` or `/QuadPoints` cannot be mapped in full (a `/Redact` is never NoZoom, so both always follow the content); `MediaBoxDegenerate` for a bad size. ONE undo entry, `CommandKind::ScalePages { count }`. |
| **Insert pages from another document** | `insert_pages(&mut self, source: &DocumentView<'_>, source_pages: &[usize], position: pageops::InsertPosition) -> Result<InsertOutcome, EditError>` | `InsertOutcome { pages_inserted, fields_carried, fields_renamed, fields_split, acroform_created, orphaned_widgets, orphaned_widgets_unrecoverable, .. }`. **Read the warning below before writing a disclosure about it.** |
| **Insert pages, choosing their labels** | `insert_pages_with(&mut self, source: &DocumentView<'_>, source_pages: &[usize], position: pageops::InsertPosition, labels: pageops::InsertedPageLabels) -> Result<InsertOutcome, EditError>` | As `insert_pages`, which uses `InsertedPageLabels::Source`. See *Page labels on insert*. |
| **Insert pages with the source's bookmarks and named destinations** | `insert_pages_with_options(&mut self, source: &DocumentView<'_>, source_pages: &[usize], position: pageops::InsertPosition, opts: &pageops::InsertOptions) -> Result<InsertOutcome, EditError>` | G319. `InsertOptions { labels, outline: InsertedOutline, named_destinations: bool, separations: SeparationPolicy }` (builders `with_labels`, `with_outline`, `with_named_destinations`, `with_separations`; default = `insert_pages`). `separations` (default `Repair`) is what a split preseparated set gets; see *Preseparated sets on insert*. `InsertedOutline::Drop` (default) / `Append` (top level, after the target's last item) / `UnderParent(title)` (one new heading aimed at the first inserted page `/Fit`, written even when nothing arrives). Only items whose destination (explicit, named, or a `/GoTo` action) reaches an inserted page arrive, rebound to the copy with their view; an ancestor of one arrives without a destination; every arriving item is closed; `/C` and `/F` kept. `named_destinations`: each `/Dests` or `/Names /Dests` entry naming an inserted page is written into the target's `/Names /Dests` tree, renamed `key_2`, `key_3`… on collision, and carried bookmarks and the inserted pages' links (`/Dest`, `/A /D`) are re-keyed to the final name. One command, one undo. Outcome: `outline_items_carried` (heading included), `dests_carried`, `dests_renamed`; `source_outline_dropped` is true only when none of an existing source outline arrived. |

> #### ★★ `insert_pages`: which form fields arrive fillable, and which arrive inert
>
> A page's `/Annots` reaches its widget annotations; a **field definition**
> lives in the document-level `/AcroForm` `/Fields` (ISO 32000-1 §12.7.3).
> `insert_pages` (and `paste_pages`) copies the widgets with the page, then
> walks the source's field tree:
>
> | the field's widgets | result | counted in |
> |---|---|---|
> | all on inserted pages | the field is carried into the target's `/AcroForm` (created if absent) with `/Parent` re-pointed at every depth; fillable | `fields_carried` (terminal fields) |
> | none on inserted pages | nothing comes across | — |
> | some on inserted pages, some not | the field is **not** carried — carrying half of it would fracture one field into two | `fields_split`; its arrived widgets in `orphaned_widgets` |
>
> A non-terminal field (a group such as `Person` above `Person.Name`) whose
> kids are partly covered arrives as a **pruned copy** holding only the
> wholly-covered kids, so inherited `/FT`, `/Ff`, `/V`, `/DV`, `/DA`, `/Q`
> (§12.7.3.2) still resolve. A carried root whose name is already a root
> name in the target is renamed with a numeric suffix (`fields_renamed`):
> two roots with one name are one field (§12.7.3.1). `/SigFlags` is carried
> only when a signature field is; `/NeedAppearances` is ORed; `/DR` merges
> with the target winning; `/DA` is copied when the target has none.
>
> `orphaned_widgets` also counts widgets whose field the source never listed
> in `/AcroForm`. An orphan is **a box that draws exactly like a form field
> and that nothing can fill** — not an absence. **Do not paraphrase it as
> "form fields did not come across."** An operator given that sentence goes
> looking for missing fields instead of at the inert ones in front of them.
> `orphaned_widgets_unrecoverable` is the subset `adopt_widget` cannot
> register (see below).
>
> One undo entry reverts the pages and the fields together.
>
> Not merged, and these ARE plain absences: outlines and named destinations
> (unless `insert_pages_with_options` asks), page labels (unless `insert_pages_with` asks), optional-content
> configuration. [`pageops::insert`] merges all of it and returns a new
> document; it drops a split root field whole rather than pruning it.

### 1.9 Page-text editing (5) — detail in part 3

**The call shape: a text handle (decision 234, `Pass 805.0` step g).**
Every page-content text verb — replace, add, place, restyle, reflow,
block text, run surgery, form-XObject run surgery and find — lives on a
handle. FreeText annotation verbs stay on `annotations_mut()` (§1.15).

- `session.text()` returns `TextEdits<'_>` (`Copy`, shared borrow) for
  the 14 read verbs: `edit_text_preview`, `edit_capability`,
  `edit_capability_for`, `preview_style_resolution`,
  `preview_style_ladder`, `preview_style_ladder_with_donors`,
  `preview_font_resources`, `preview_font_resources_for`,
  `run_repertoire`, `run_repertoire_with`, `block_at_point`,
  `edit_block_text_preview`, `recognised_block_at_point`,
  `edit_recognised_block_text_preview`.
- `session.text_mut()` returns `TextEditsMut<'_>` (exclusive borrow) for
  the 26 others: `edit_text`, `format_text`, `format_texts`,
  `reflow_block`, `add_text`, `place_text`, `edit_block_text`,
  `edit_recognised_block_text`, `delete_text_run`, `move_text_run`,
  `move_text_runs`, `set_text_run_width`, `merge_text_runs`,
  `split_text_object`, `text_object_split_refusal`,
  `text_object_split_plan`, their `_in_form` twins
  (`delete_text_run_in_form`, `move_text_run_in_form`,
  `move_text_runs_in_form`, `set_text_run_width_in_form`,
  `merge_text_runs_in_form`, `split_text_object_in_form`,
  `text_object_split_plan_in_form`), and `find_text`, `find_text_with`,
  `search_text` (§1.17).

`TextEditsMut<'_>` is `pdfcer_text_edit::verbs::handle::TextEditsMut<'_, EditSession>`;
the handle is generic over the `TextMutHost` trait, which `EditSession` implements
(its `Error` is `EditError`). The public path `edit::TextEditsMut` is unchanged.

The names `text`/`text_mut` collide with no existing `EditSession` method.
Names, arguments, returns and errors are unchanged. Tables that write
`<verb>(&self, …)`/`(&mut self, …)` for these verbs mean the handle call.

> ### ★★ FORM-XOBJECT TEXT IS EDITABLE AS OF `Pass 119.0` — and the old warning here is REVERSED
>
> **This block used to say the opposite.** Until 2026-08-20 it read *"editing
> reaches PAGE-STREAM text only"* and told you to refuse a caret on
> `Editability::InsideForm`. That is now wrong in the most expensive direction
> — a shell that still refuses is refusing on **99 % of the text on a CAD
> drawing**, which is the operator's own estimate and the reason this Pass was
> escalated ahead of everything else.
>
> **What changed.** `edit_text` (and `format_text`'s sibling path is *not* yet
> included — see the limits below) now resolves the target stream instead of
> assuming the page's. `EditRequest::target` selects it:
>
> | `EditTarget` | what it edits |
> |---|---|
> | `Auto` (**default**, and what every existing caller already gets) | the page's own `/Contents` first, then each form XObject the page paints, **in `Do` order** — i.e. paint order, so when two streams both contain the text the one drawn first wins, which is predictable without knowing anything about PDF structure |
> | `PageContents` | the page's own content ONLY — the pre-119.0 reach, for a batch caller that wants a hard failure rather than a widened search |
> | `Form { object }` | that form XObject's stream, by object number. A form that is not painted by the page is an **error**, not a widened search |
>
> **`TextRun::editability()` now answers `Editable` for form content**, exactly
> as `Pass 118.0`'s documentation promised it would when the capability landed.
> `Editability::InsideForm` is **`#[deprecated]` and never returned** — delete
> the arm that matches it. The deprecation is deliberate: a silent change would
> have left your guard refusing carets forever, and deleting the variant would
> have broken your build with a message that said nothing about what to do.
>
> ### ★ THE ONE THING TO PUT IN FRONT OF THE OPERATOR: shared content
>
> A form XObject may legally be painted **from several pages and several times
> on one page** — ISO 32000-1 §8.10.1 states that as the *purpose* of the
> feature — and **no clause in either edition binds a form to a page.** That is
> a confirmed permanent negative result in pdfcer's spec corpus (`FX-N1`), argued
> three independent ways.
>
> **So editing text inside a shared form changes every place it appears, and
> there is nothing pdfcer can do about it: there is exactly one stream holding
> those glyphs.** The default is therefore edit-in-place, disclosed — chosen
> over copy-on-write because copy-on-write is *not always expressible* (a form
> invoked from inside another form cannot be re-bound without editing the
> parent, which may itself be shared), and a default whose semantics silently
> depend on document structure is worse than one that always means the same
> thing. **Adobe's behaviour here is unsourceable** — an `Acrobat_Features`
> sweep found no documentation of what Acrobat does to a shared form, from
> Adobe or from its competitors — so this is pdfcer's own reasoned choice, not
> a parity claim.
>
> `EditReport` carries the fan-out:
>
> | field | meaning |
> |---|---|
> | `form_object: Option<u32>` | the form stream that was rewritten; `None` = the edit was in the page's own `/Contents` |
> | `form_invocations: u64` | **how many places in the DOCUMENT paint it**, transitively through nesting. `1` is the ordinary case; `0` means the edit was not in a form |
> | `form_pages: Vec<usize>` | the zero-based page indices it appears on |
>
> **Do not drop `form_invocations`.** A shell that ignores it is a shell that
> changes six drawing sheets while showing one. The matching disclosure string
> (`"SHARED CONTENT: ..."`) is in `report.disclosures` and is worded for direct
> display.
>
> To enumerate targets *before* an edit: `pdfcer_core::text_edit::forms` —
> `scan_page_forms(doc, view, page)` returns every form the page paints with its
> object number, nesting depth, effective resources and dictionary;
> `invocation_map(doc, view)` answers the fan-out for all of them in **one**
> document walk. `pdfcer inspect --forms` prints the same thing.
>
> **A shared PAGE content stream is the opposite case.** A page's `/Contents`
> can always be re-pointed, so when an edit (text edit, format, reflow, merge,
> vector move/delete) lands on a page whose content stream another page also
> draws, the edited page gets its own stream and every other page renders
> byte-identically. Shared streams are never rewritten or emptied. The report's
> `disclosures` gets one line containing `"shared a content stream"`; undo
> restores the page's original `/Contents`. The edit, format and reflow reports'
> `content_object` names the stream actually written (it may be a new object),
> and `extra_objects_emptied` counts only streams really emptied — re-read
> `content_object` after an edit rather than caching it.
>
> ### Limits, so you do not find them by pressing
>
> - **A `/Ref` reference XObject or an OPI proxy is refused by name.** Its
>   visible content is a placeholder a conforming reader may substitute
>   wholesale, so an edit there can appear to work and never reach what is
>   printed.
> - **A form whose `/Resources` is present but does not declare the font its own
>   text selects is refused**, not guessed at. Filling the gap from the page
>   would resolve a font `pdfcer-render`'s interpreter does not, and the advance
>   arithmetic would then be computed from `/Widths` nothing else consults.
> - **A form that omits `/Resources` entirely IS editable** — §7.8.3's fourth
>   bullet makes inheritance from the page a `shall` on the reader, and PDF 2.0
>   removed the sentence calling it obsolete. The inheritance is disclosed.
> - **Nesting is guarded at 64 levels.** Deeper is *conforming* content pdfcer
>   refuses; the refusal says so, because it is pdfcer's limit and not the file's
>   defect.
> - **`format_text` was retargeted too (`Pass 119.2`)** — same `target`
>   selector, same default, same `form_object` / `form_invocations` /
>   `form_pages` on its report, same `"SHARED CONTENT: ..."` disclosure. It is
>   `FormatRequest::target`, and the type is deliberately the identical
>   `EditTarget`: a shell that has decided which stream a caret is in should not
>   have to translate that decision between two verbs acting on the same run.
>   A family change (`set_font`) resolves its target face against the **form's**
>   resource dictionary, which is the correct one — `/F1` inside a form is a
>   different font from `/F1` on the page. **★ It is no longer read-only about
>   that dictionary — see `Pass 162.0` below.**
> - **★★ `set_font` can now ADD a font resource (`Pass 162.0`).** Until this
>   Pass the verb refused any face the target's `/Resources` did not already
>   carry, with `TargetFontMissing` naming the deferral code `FF-C`. That made
>   *"restyle this to a face the document lacks"* unreachable through **any**
>   verb: `embed_font` supplies a missing font **program** for a face the file
>   already **references**, and cannot introduce one.
>
>   A **standard-14** face (§9.6.2.2) needs no font program, so it is authored
>   on demand: a `/Type1` dictionary with `/FirstChar`, `/LastChar` and
>   `/Widths` from pdfcer's compiled Core-14 metrics, `/Encoding
>   /WinAnsiEncoding` for the twelve Latin faces and **no `/Encoding`** for
>   `Symbol`/`ZapfDingbats` (built-in, Annex D.5/D.6). No `/FontDescriptor`, no
>   embedded bytes. **Anything outside the standard 14 still refuses with
>   `FF-C`** — that needs subsetting and embedding, which is `Pass 142.0`.
>
>   Four things a shell must know:
>
>   1. **It is disclosed, always.** The report names the face and the key it
>      was bound under (`pdfceF1`, `pdfceF2`, … — the `pdfcer` prefix keeps it
>      clear of the `/F{n}` producer convention, and the first unused name is
>      taken so it can never shadow a font the original content depends on).
>   2. **The coverage gate is unchanged.** A synthesized face that cannot show
>      the run is refused by name exactly like a page font that cannot — never
>      `.notdef`, never a silent substitution. `Symbol` on Latin text refuses
>      on *coverage*, not on *missing resource*, and the two messages differ.
>   3. **A shared `/Resources` is patched, not cloned.** Page resources are
>      routinely one object shared by every page. The new entry is
>      **unreferenced** on the others and changes nothing about how they
>      render; cloning would silently restructure the document as a side effect
>      of a restyle (rule 3). The report says when this happened.
>   4. **★ Inherited resources are patched on the ancestor that holds them.**
>      §7.8.3: a page's own `/Resources` *replaces* the inherited one rather
>      than merging, so giving an inheriting page a direct `/Resources`
>      containing only the new font would orphan every font its existing
>      content already names. pdfcer walks `/Parent` to the holder instead.
>
>   Undo removes the resource with the restyle — they are one command.
> - **`reflow_block` and `add_text` still reach page-stream text only.**
>   `editability()` reports `edit_text`'s reach, so for those two it is now
>   optimistic — check `GlyphProvenance::content_stream` directly if you gate on
>   them. `add_text` in particular is not merely unfinished work: appending to a
>   form's content stream changes what **every** invocation site paints, which
>   is a different disclosure from an in-place edit's and needs its own thinking.
>
> A pinned request that names no operator in the buffer reports
> `EditError::PinnedSpanNotFound { start, end }` rather than `NoMatch(find)` —
> the old message blamed the operator's own text for a pin pointing at the
> wrong buffer, and **it misled twice** before it was split (`Pass 118.0`).
>
> The measurement that drove all of this, on a CAD-exported sheet:
>
> | | where |
> |---|---|
> | 3,007 single-character `Tj` spelling the producer's watermark | the **page** stream — editable, and nobody wants to edit it |
> | 1,696 show operators: every label, the title block, every *pdf dimension* callout | a **form XObject** — editable as of `Pass 119.0` |

| I want to… | Call | Returns |
|---|---|---|
| Replace text in place | `edit_text(&mut self, &EditRequest, &EditOptions) -> Result<EditReport, text_edit::EditError>` | Report, **not** saved bytes. One undo entry. **`Pass 256.0`:** `find` may span CONSECUTIVE show operators of one text object that share font resource, size, spacing and baseline (the one-glyph-per-`Tj` producer shape, and `TJ`-element splits); the replacement lands in the operator holding the match END, earlier matched glyphs are removed (an emptied operator stays as `() Tj`), and the following `Td`/`Tm` steps on the line are re-spaced by the net advance — with a new line's `Td` compensated so it stays put. `EditReport::operators_spanned` (1 for the old single-operator case) discloses it. A `Tf`/size/MCID change or `ET` inside the would-be span is still `NoMatch`. `Td` steps are NOT re-spaced when a later line of the same text object uses `T*`/`'`/`"` (uncompensatable) — disclosed. **`Pass 256.1`:** a composite font whose `/ToUnicode` has a collision is no longer refused wholesale — the unambiguous characters edit, and a replacement needing an ambiguous one is refused per character (`RInvTrigger::Ambiguous`, message names the codes); the report discloses the font's ambiguous characters. **`Pass 507.0`**, G129: an ambiguous character the edit leaves in place keeps the code it is drawn with — the common prefix and suffix of the matched text and the replacement, the trim a span edit already makes — so `<0001> Tj` (A, codes 1/2 ambiguous) edited to `AB` writes `<00010003>`. Only an ambiguous character the replacement ADDS is refused (`AAB` names `A`). Applies when the match occurs once in its show operator and each of its codes is one character; otherwise every ambiguous character is refused as before. Lower level: `CompositeEncoding::encode_str_carrying(&self, target, carried: &[Option<u32>])`, where `carried[i]` is the code the `i`-th character keeps (ignored unless the map gives that code to that character). |
| Change size / colour / family in place | `format_text(&mut self, &FormatRequest, &FormatOptions) -> Result<FormatReport, text_edit::FormatError>` | One undo entry. **Size, `Pass 609.0`:** `.size(points)` writes the `Tf` operand as given; `.drawn_size(points)` (field `set_drawn_size`) sets the size the page SHOWS and the engine solves the operand through the run's `Tm` and CTM — use it for any operator-typed size. Both set → `FormatError::Unsupported`. `FormatReport::size_change` reports `Tf` operands either way. A size change on a composite (`Identity-H`) run keeps its two-byte codes (`Pass 608.0`). **`Pass 179.0`:** `FormatRequest::set_style: Option<StyleTarget>` (builder `.style(impl Into<StyleTarget>)`; a `StyleSynthesis` still converts, meaning its axes ON and the rest kept) asks for bold/italic WITHOUT naming a face — the ladder binds a real page face (rung 1, through the `set_font` coverage gate), else the standard-14 sibling of the run's own family (rung 2, nothing embedded), else — **`Pass 142.3`**, only when the caller offers donors with `FormatRequest::style_donor(FontEmbedPlan)` (field `style_donors: Vec<FontEmbedPlan>`) — a donor of the run's own family whose name claims exactly the requested axes, subset and embedded (rung 3, `StyleRung::SuppliedFaceEmbedded`; not posture-gated, it fakes nothing; a donor that cannot show the run lands in `passed_over`), else synthesises (rung 4; `style_policy = refuse` → `FormatError::SynthesisRefusedByPosture`). Core has no font parser: build each donor in the shell with `pdfcer_render::font::subset::plan_subset`. Offer donors only on an explicit per-action operator choice (R108) — the CLI's `--embed-styled-face`. Per axis. Outcome on `FormatReport::style_ladder: Option<StyleLadder>` (`rung: StyleRung`, `bound`, `synthesised`, `passed_over`, and `G086`'s `removed` / `unsynthesised`) and in the disclosures. **`G086` — taking an axis OFF:** `StyleTarget::new(Some(false), None)` (`bold`/`italic` are `Option<bool>`: on, off, keep). This walks rungs 1–3 to a face of the run's OWN family whose name lacks the axis, e.g. `Helvetica-Bold` → `Helvetica` at rung 1 or 2; an axis the face keeps stays. A synthetic axis (a `Tr 2` stroke or a `Tm` shear, re-detected from the bytes) is removed instead: `Tr` goes back to 0 (or 4 from 6), or the shear is taken out of `Tm`, and `rung` is `StyleRung::SynthesisRemoved`. If the face carries the axis and no plain face of its family can show the run, the result is `FormatError::NoFaceWithoutStyle { run_font, style }`. Removing a shear is refused in the same cases as adding one (`ShearUnsupported`). `set_synthetic` stays as the explicit override; not combinable with `set_font` or an overlapping `set_synthetic` axis (`Unsupported`). |
| Restyle many runs as one gesture | `format_texts(&mut self, &[FormatRequest], &FormatOptions) -> Result<FormatBatch, text_edit::FormatBatchError>` | **`Pass 646.0`, request G227.** One command, one undo entry; the result equals `format_text` per request in descending pinned-span order. When every request is pinned to the same page's own `/Contents` with disjoint spans, the stream is walked once and rewritten once (`FormatBatch::planned_once == true`; 146 whole-operator restyles on a CAD sheet: 12 ms against 365 ms one at a time, release build). A request that creates a font or opacity resource, draws a decoration, adds or removes a synthetic italic, lands in a form XObject or is unpinned makes the batch apply them one at a time, still one undo entry (`planned_once == false`; over `MAX_UNDO_DEPTH` requests that path refuses with `FormatBatchError::TooManyForOneUndo`). `FormatBatch::reports` is one `FormatReport` per request in the caller's order; batch-wide disclosures (a decoupled shared content stream, structure notes) are in `FormatBatch::disclosures`. A refusal applies nothing and is `FormatBatchError::Request { index, error }` (`.index()`), `index` into the caller's slice; an empty slice is `Ok` with no command. Do not `coalesce_last` after it. |
| Restyle into a face the file lacks, embedding it | `FormatRequest::embedded_font(FontEmbedPlan)` on `format_text` / `set_format` | **`Pass 142.0`.** The shell builds the plan (`pdfcer_render::font::subset::plan_subset(&donor, 0, &chars, &stem, &subset_tag_for(&stem))`) for exactly the run's characters, sorted and deduplicated; core has no font parser. Sets `set_font` to the plan's `base_name`. Used when no page resource matches that name, or when the matching one is a subset lacking a glyph. Emits five objects (Type0 wrapper, CIDFontType2 with `/W`, descriptor, FontFile2, ToUnicode) for a `glyf` donor; a CFF donor (`OutlineKind::Cff`, **`Pass 436.5`**) gets `/CIDFontType0` with no `/CIDToGIDMap`, `/FontFile3 /Subtype /CIDFontType0C` holding the bare CID-keyed CFF program, and a Type0 `/BaseFont` of `<descendant>-Identity-H` (ISO 32000-2 §9.7.6.1, §9.9). `FontEmbedPlan::font_file_dict(len)` gives the font-file stream's dictionary for either kind. A CFF2 (variable) face is refused at planning: `SubsetError::Cff2NotSupported`; retags the subset so the tag is unique in the file (ISO 32000-1 §9.6.4), and re-encodes the run as two-byte Identity-H CIDs (§9.7.6.2). One undo entry removes all five. A character the plan has no glyph for → `FormatError::CoverageFailure`, nothing applied. `FormatReport::subset` is `true` and the disclosures say `EMBEDDED a subset` with glyph and byte counts. |
| Ask what synthetic bold/italic *would* do | `preview_style_resolution(&self, page_index, find, pinned_span, want) -> Result<StyleResolution, FormatError>` | Pure query. **Decides where a style button routes** — see below; an empty `find` is not a wildcard here. |
| Ask which fonts `set_font` would ACCEPT for a run | `preview_font_resources(&self, page_index, find, pinned_span) -> Result<FontPreflight, FormatError>` | Pure query. **Per RUN, not per page** — see below. `FontPreflight` now also carries `standard_14: Vec<Std14Entry>` (every standard-14 face coverage-tested for the same text, `presence` = `OnPage { resource }` / `WouldBeAdded`) and `candidate: None` (`Pass 142.2`). |
| Ask which fonts can hold the text ABOUT TO BE TYPED | `preview_font_resources_for(&self, page_index, find, pinned_span, candidate: &str) -> Result<FontPreflight, FormatError>` | **`Pass 142.2`**, pdfcer-gui request 2026-09-05. `find`/`pinned_span` locate the run; every `FontAcceptance` — page faces AND the standard 14 — is computed against `candidate` through the same gate `set_font` applies (embedded-subset floor included), so `Refused { character }` names the first character a face cannot hold. `candidate == ""` behaves exactly as `preview_font_resources`. CLI: `font-preflight --candidate TEXT`. |
| **Ask which characters this run will accept, before the first keystroke** | `run_repertoire(&self, page_index, find, pinned_span) -> Result<RunRepertoire, FormatError>` | **`Pass 280.0`**, pdfcer-gui request 2026-09-09. A character in `accepted` is one `edit_text` will not refuse for that run — decided by calling the accepting code, not by describing it (`R221`). Strict: an embedded subset is narrowed to the codes this page carries. A run with no usable encoding is an EMPTY answer with a `reason`, not an `Err`, so an editor can decline to open. **Not** `preview_font_resources_for` per keystroke — that walks the whole page content stream per call. CLI: `run-repertoire [--list]`. See below. |
| **Type a glyph an embedded subset outlines but never showed** | `EditOptions::with_embedded_glyphs(&'static dyn EmbeddedGlyphs)` on `edit_text` / `edit_text_preview`; `run_repertoire_with(&self, page_index, find, pinned_span, &EditOptions) -> Result<RunRepertoire, FormatError>` | **`Pass 430.0`**, pdfcer-gui request G075, decision 172. Core has no font parser, so the shell supplies the reader: `pdfcer_render::font::embedded_glyphs::EmbeddedProgramGlyphs`. With it, a simple nonsymbolic `/TrueType` subset (WinAnsi/MacRoman, no `/ToUnicode`, indirect font dict) takes a character its program outlines via the `(3,1)` cmap: the code's width from `hmtx` is added to `/Widths` (copy-on-write font dict, one undo entry with the content; the program is untouched) and disclosed. Refused, with the reason appended to the subset-floor message: no outline (an empty slot), or the code already shown elsewhere in the document at another width. Without a reader, behaviour is unchanged. `run_repertoire_with` given the same options accepts exactly those characters; `run_repertoire` is the reader-less form. **Allocation (`Pass 430.2`):** a character the program outlines but the encoding has no code for (e.g. U+0394 under WinAnsi) is given a code the document never shows, never defines in `/Differences` and never maps in `/ToUnicode` (WinAnsi/MacRoman undefined codes first, then control codes; never 0, 9, 10, 13 or 32), named after the character in an inline `/Encoding` dictionary that keeps `/BaseEncoding`, and disclosed (`unused code N was named /name`). A shared `/ToUnicode` refuses it. Refusals add `could not be given an unused code: U+XXXX 'c': reason`. Trait: `EmbeddedGlyphs::unicode_glyph(&self, program: &[u8], ch) -> Option<ProgramGlyph { gid, advance }>` (advance in 1000/em) and `unicode_chars(&self, program) -> Vec<char>` (every character the program's `cmap` outlines; default empty, so a reader without it never allocates in the repertoire). **Composite (`Pass 430.2`):** a `/Type0` `/Identity-H` font over a `/CIDFontType2` descendant with `/CIDToGIDMap /Identity` (or absent; CID = glyph id) takes a character the `/ToUnicode` maps to an unshown CID, or one the program's `cmap` outlines and the map lacks (CID = its glyph id; a two-byte `bfchar` entry is added). A width differing from `/DW` appends `cid [w]` to `/W` in a copy-on-write descendant. Refused: `/W` already gives the CID another width; the CID is shown elsewhere and would be widened or newly mapped; a shared descendant or shared `/ToUnicode`; a stream `/CIDToGIDMap`; any other encoding or descendant subtype. Disclosed as `typed as CID N, glyph N`. Trait: `EmbeddedGlyphs::glyph_by_id(&self, program, gid, ch) -> Option<ProgramGlyph>` (default `None`, so a reader without it never extends a composite font). **Post names (`Pass 430.2`):** when the program's `cmap` does not reach a character, its glyph is looked up by `post` name (ISO 32000-2 §9.6.6.4's last resort): the name the encoding gives the code, or for an allocated code or a composite CID the first `post` name the Adobe Glyph List reads as the character, which also becomes the allocated `/Differences` name. Glyph names are not normative, so each such match adds `found by the program's glyph name /name, an inference: ...` to the disclosure. Trait: `glyph_named(&self, program, name, ch) -> Option<ProgramGlyph>` and `glyph_names(&self, program) -> Vec<String>` (defaults `None`/empty, so a reader without them never infers). CLI: `edit-text` and `run-repertoire` use the reader always. |
| **Type a glyph an embedded subset has no outline for, from the installed face** | `EditOptions::with_subset_augment(SubsetAugment)` on `edit_text` / `EditSession::edit_text`; `SubsetAugment::new(&'static dyn SubsetAugmenter).with_outline_check(OutlineCheck).with_hinting_mismatch(HintingMismatch)` | **`Pass 430.1`**, pdfcer-gui request G075(b), decision 173. Opt-in (the operator's "workarounds" setting). Tried only when every other route refused because the subset has no outline. Font scope: a simple nonsymbolic `/TrueType` subset, or a `/Type0` `/Identity-H` font over a `CIDFontType2` subset with `/CIDToGIDMap` `/Identity`, absent or a stream. Core asks the shell's `SubsetAugmenter::augment(&AugmentRequest { program, base_font, chars, shown, outline_check, hinting_mismatch, addressing }) -> Result<AugmentedProgram, AugmentRefusal>`; `addressing: ProgramAddressing::Cmap` (simple: the subset's `(3,1)` cmap names its glyphs and gains the new characters) or `ProgramAddressing::CidKeyed(&[(gid, char)])` (composite: a CIDFontType2 program carries no cmap, ISO 32000-2 Table 126, so core passes the glyph each known character reaches through `/ToUnicode` and the CID map; any cmap present is copied unchanged). `AugmentedProgram.glyph_ids: Vec<(char, u32)>` (builder `with_glyph_ids`) says which new glyph id draws each appended character; core needs it to give a CID. `SubsetAugmenter::candidates(&AugmentRequest) -> Vec<char>` (**required**, no default: an empty default silently dropped composite fonts from the repertoire, G210) lists a face's characters for the composite repertoire, which has no code range to enumerate; a shell testing its augmenter builds a request with `AugmentRequest::new(program, base_font, chars)` and the `with_shown` / `with_outline_check` / `with_hinting_mismatch` / `with_addressing` builders (**`Pass 615.0`**); the shipped one is `pdfcer_render::font::InstalledFaceAugmenter` (`from_environment(&FontEnvironment)` = every named face, i.e. `--font-dir`/system folders; `insert(label, FontData)`). A face qualifies only when its PostScript name equals the subset's `/BaseFont` without the tag, its `unitsPerEm` matches, and every shared glyph's outline and advance are byte-identical (`OutlineCheck::AllShared`, default) or every shown one (`ShownOnly`). Differing `fpgm`/`prep`/`cvt`: `HintingMismatch::Strip` (default; added glyphs lose instructions, disclosed) or `Refuse`. Writes a new `/FontFile2` (Flate, `/Length1`) and a copy-on-write descriptor with `/FontBBox`/`/MaxWidth` widened; `/FontName` and `/BaseFont` take a fresh subset tag together. A second edit in the same session replaces the program it minted (no stacked copies); undo nets to the original bytes. Composite: under `/Identity` the new glyph's CID is its glyph id; under a map stream it is the first CID from the glyph id upward (then from 1) that the map leaves at glyph 0, nothing shows and `/ToUnicode` does not read, and a new Flate `/CIDToGIDMap` stream carries the entry (disclosed). `/W` and `/ToUnicode` gain the CID; a descriptor `/CIDSet` is copied with the new bits (§9.8 Table 124); the Type0 `/BaseFont` is re-tagged when it begins with the descendant's name (§9.7.6.1 Table 121). A `/FontFile2` another font shares is copied, never changed; the descendant and `/ToUnicode` must be the font's own. Refused by name: a CFF `CIDFontType0` descendant (`the descendant is a CFF-based CIDFontType0 …`), an `/Encoding` other than `/Identity-H` (`only an /Identity-H composite font can be extended so far`; an embedded CMap stream is refused earlier, by font classification), a CID `/ToUnicode` already gives the character whose glyph is empty. Refused (`cannot be added from an installed font: …`): no face of that name, a face that draws a shared glyph differently, a hinting mismatch under `Refuse`, or a code the document already shows elsewhere that would change meaning (`would change`). Disclosure names the face and the evidence, and calls it an inference. Preview: `edit_text_preview` with the same options returns `TextEditPreview.font_program: Some(decoded sfnt)` and `font` with an inline `/FontDescriptor` (its `/FontFile2` resolves only after commit); `pdfcer_render::edit_preview::preview_outlines` draws from that program, so typed glyphs show in the subset's own face. `font_program` is `None` whenever the document's own program is used. `TextEditPreview.cid_to_gid: Option<Vec<u8>>` is the extended `/CIDToGIDMap` (big-endian `u16` per CID) when a composite edit extends a map stream, else `None`; the inline descendant's `/CIDToGIDMap` still names the old stream, so a preview must read glyphs through this (`preview_outlines` does). Repertoire: `run_repertoire_with` with the same options accepts the characters augmentation can add (`SubsetAugmenter::addable`, default = all-or-nothing via `augment`; `InstalledFaceAugmenter` answers per character), confirmed by planning the edit, so a key it accepts is one the commit takes. CLI: `edit-text --augment-subset [--augment-check all-shared\|shown-only] [--augment-hinting strip\|refuse]` over `--font-dir` faces. |
| **Set a replacement the run's font refuses in another font on the page of the same face** | `EditOptions::with_sibling_fonts(bool)` (field `sibling_fonts`) on `edit_text` / `EditSession::edit_text` / `edit_text_preview` / `run_repertoire_with` | **`Pass 430.1`** (sibling slice), pdfcer-gui request G075, decision 174. Opt-in (the operator's "workarounds" setting). Tried only after every route that keeps the run's own font refused. A sibling is another `/Font` resource of the same content stream whose `/BaseFont` minus the subset tag equals the run's, in the same writing mode; first by resource key that encodes the whole replacement wins. Only when one `Tj`/`TJ` holds the whole match (not `'`/`"`, not a span across operators or text objects). The operator is rewritten `pre /Sib size Tf (new) Tj /Own size Tf post [pin]`; no font object changes. The whole replacement goes into the sibling, so mixing own-only and sibling-only characters refuses. Disclosure names both fonts and the resource, and says the face match is by name. Preview: `TextEditPreview.font_resource`/`font`/`base_font` are the sibling's. Repertoire: adds every character a sibling accepts. CLI: `edit-text --sibling-fonts`. |
| **Set just the characters the run's font cannot encode in a fallback face, keeping the rest in the run's font** | `EditOptions::with_fallback(&'static FallbackFace)` (field `fallback: Option<&'static FallbackFace>`) on `edit_text` / `EditSession::edit_text` / `edit_text_preview` / `run_repertoire_with`; `text_edit::{FallbackFace, FallbackSource, FallbackUse, PreviewFallback}` | **`Pass 431.0`**, pdfcer-gui request G078. Opt-in; tried only after every route that keeps the run's font (including `sibling_fonts`) refused. `FallbackFace::Named(String)`: a `/Font` resource key on the page, or a `/BaseFont` there (exact, or with the subset tag stripped); failing those, a standard-14 name adds a non-embedded simple resource (§9.6.2.2). `FallbackFace::Embedded(Box<FontEmbedPlan>)`: a new `/Type0` `Identity-H` subset (§9.7.4); build it with `pdfcer_render::font::subset::plan_subset` for the characters it may set. Each distinct character is offered to the run's font alone; those it refuses go to the face, the rest stay in the run's own codes. The show operator is split `pre (own) Tj /Fb size Tf (fb) Tj /Own size Tf (own) Tj post [pin]` at the run's size and baseline (§9.3.1, §9.4.3); advances come from each glyph's own face (§9.4.4) and followers move per `disposition`. An existing page resource must already carry a code with a width for the character (a subset only the codes it shows; a simple font only `/FirstChar`..`/LastChar`); otherwise, or when the face lacks a character, the refusal names it (`... The fallback face was not used: ...`). When the match spans several show operators of one text object (`operators_spanned > 1`; **`Pass 732.0`**, G318) the split goes into the operator holding the match end, where a spanning edit writes the whole replacement; the anchor must be a `Tj`/`TJ`. A match joined across `ET` is still refused as without a fallback. A resource added to `/Resources` shared with other pages or forms is disclosed as such. One undo entry. Report: `EditReport.fallback: Option<FallbackUse { characters, base_font, font_resource, source }>` plus a `fallback:` line in `disclosures` naming each character (`U+20AC '€'`), the face, the resource and its source. Preview: `PreviewGlyph.fallback: bool` per glyph; `TextEditPreview.fallback: Option<PreviewFallback { font_resource, font, base_font, font_program }>` is the face those glyphs come from; `preview_outlines` draws them from it. Repertoire: `RunRepertoire.via_fallback`. CLI: `edit-text --fallback-font NAME` or `--fallback-font-file PATH` (subset for the replacement's characters the file covers); prints `fallback=U+.... face=... resource=/... source=...`; `run-repertoire --fallback-font NAME` adds ` fallback=N` (and ` fallback_chars=` with `--list`). |
| **Set a character the run's embedded TrueType program outlines but its font cannot encode, through a CID font over the same program** | `EditOptions::with_cid_font_program(CidFontProgram)` (field `cid_font_program`, default `StripCmap`) with `with_embedded_glyphs` set, on `edit_text` / `EditSession::edit_text` / `edit_text_preview` / `run_repertoire_with`; `text_edit::{CidFontProgram, CidProgramUse}`; `FallbackSource::SameProgram`; `FallbackUse.cid_program: Option<CidProgramUse>` | **`Pass 430.3`**, decisions 172 (route B) and 187. Tried after the run's own font and `sibling_fonts` refuse and before `fallback`/`replacement_faces`; same split, report, preview and undo shape as the fallback row above. Adds a `/Type0` `/Identity-H` + `/CIDFontType2` (`/CIDToGIDMap /Identity`, CID = GID, `Symbolic` descriptor with the run's metrics, same `/BaseFont`) for the characters the program outlines (by `cmap`, else `post` name). `StripCmap`: shares the run's `FontFile2` when the program has no `cmap`, else embeds a new copy with only `cmap` removed (`CidProgramUse::Shared` / `StrippedCopy`; §9.9). `ShareStream`: always shares (`SharedWithCmap` when it has a `cmap`, and a `route B:` disclosure states the §9.9 non-conformance). `Off`: route B is not taken. A document claiming PDF/A (or with unreadable XMP) turns `ShareStream` into a strip; a program whose `OS/2.fsType` is restricted (usage 2) or that is not a single TrueType sfnt is shared and disclosed. The original program stream is never modified. Trait: `EmbeddedGlyphs::program_without_cmap(&self, program) -> Option<Vec<u8>>` (default `None`: the program is shared). Repertoire: adds every character route B can set when the mode is not `Off`. CLI: `edit-text` / `edit-block-text --cid-font-program strip|share|off` (default `strip`); prints `source=same-program` and `cid_font_program=shared|shared-with-cmap|stripped-copy`. **`Pass 430.4`:** the same mode governs the new program written when a `/CIDFontType2` subset is extended from an installed face (`with_subset_augment`, decision 177): that stream is always new, so `StripCmap` and `Off` leave out its `cmap`, `ShareStream` keeps it (PDF/A forces the strip); the augmentation disclosure gains one sentence saying which. |
| **Edit a run the exact edit refuses, by a disclosed workaround** | `EditOptions::with_workarounds(WorkaroundPolicy)` (field `workarounds`, default `WorkaroundPolicy::Refuse`) on `edit_text` / `EditSession::edit_text` / `edit_text_preview`; `text_edit::{WorkaroundPolicy, Workaround, WorkaroundUse}`; `EditError::workaround() -> Option<Workaround>`, `UnsupportedCause::workaround()`, `NotFoundReason::workaround()`; `EditError::WorkaroundRefused { refused: Box<EditError>, workaround, why }`; `NotFoundReason::SplitRun { operators }` | **`Pass 436.0`**, decision 175 (`docs/decisions/175-text-edit-workarounds.md`). **Off by default:** a refusal is exactly what it was, but its `Display` ends `-- a workaround is on offer when workarounds are enabled: <what it does>` and `workaround()` names it, so a shell can offer the option. `Workaround::JoinTextObjects` (exact; `NoMatch { SpansTextObjects }`): the match is re-planned as one span across the text objects. `Workaround::RewriteQuoteOperator` (exact; `Unsupported(QuoteOperator)`): `'` becomes `T* Tj`, `"` becomes `aw Tw ac Tc T* Tj` (ISO 32000-2 §9.4.3), then the ordinary edit. `Workaround::Retype` (approximate; `NoMatch { SplitRun }`, `CrossElementTj`, `FontUnresolvable`, `EncodingNotInvertible`, `CompositeWithoutToUnicode`, `FontMapNotInvertible`, `VerticalWriting`, and a run-level font refusal — `Refused` with trigger `Composite`/`SymbolicNoEncoding`/`ToUnicodeOnly` and no `character`): the run's show operators are removed (their strings deleted, as redaction removes them) and the replacement is set as one new `Tj` at the run's origin, size, colour and text state, in the run's own font when it can encode every character, else the `with_fallback` face, else the face the replacement-face ladder picks (next row; with no `replacement_faces` provider, the non-embedded standard-14 face nearest the run's class — Times/Helvetica/Courier, bold and italic as the run is) (vertical runs are set horizontally); text that followed on the line is held in place by a compensating `TJ` number. A join that fails falls back to retype; so does a quote rewrite whose inner edit offers it. **No workaround** for `ReferenceXObject`, `OpiProxy`, `ObjectNumbersExhausted`, `CommitFailed`, `StateNotRestorable`, `InsideFormXObject`, a one-character coverage refusal (its route is `with_fallback`) or any other cause. Success: one undo entry; `EditReport.workaround: Option<WorkaroundUse { workaround, refusal }>` and `disclosures[0]` = `workaround (<label>, exact|approximate): the exact edit was refused (...), so pdfcer applied: ...`; a retype also sets `EditReport.fallback` when it used a face. Preview runs the same path, so its glyphs and disclosures equal the commit's (it has no typed `workaround` field; read the disclosure). Failure: `WorkaroundRefused` names both refusals; `RefusalFormat`/`refusal_kind` treat it as its `refused`. `edit_capability` reports the plain refusal (it takes no options). The old bytes leave the content stream but an incremental save keeps the prior revision; use a full rewrite (or redaction) to remove them from the file. CLI: `edit-text --workaround` prints `  workaround=<label>` then the disclosures; without it, a refusal that offers one adds `pdfcer: re-run with --workaround to apply it` (exit 9). |
| **Let pdfcer pick the replacement face from the installed fonts** | `EditOptions::with_replacement_faces(&'static dyn ReplacementFaces)` (field `replacement_faces`) on `edit_text` / `EditSession::edit_text` / `edit_text_preview`; `text_edit::{ReplacementFaces, FaceCandidate, FaceClass, FaceRequest, FaceRung, FaceLadder, SkippedFace, FaceMatch, rank_replacement_faces, embedding_refusal, strip_subset_tag, postscript_name_matches, standard14_for}`; `FallbackUse.chosen_by: Option<FaceMatch>`; `pdfcer_render::font::{InstalledFaces, FaceCatalog}` | **`Pass 436.2`**, decision 178 (`docs/decisions/178-replacement-face-ladder.md`). Used by the fallback route (previous rows) when `fallback` is `None` and this is set, and always by the retype workaround. Core is filesystem-free: the shell's `ReplacementFaces::candidates(chars) -> Vec<FaceCandidate>` describes each face (`id`, `source` label, `postscript_name`, `family`, `class: FaceClass { fixed_pitch, serif: Option<bool>, italic, weight, width }`, `missing` chars, `fs_type: Option<FsTypeBits>`, `name_derived` -- set via `with_derived_name()` when the face has no name ID 6 and `postscript_name` was derived from the family name) and `plan(&FaceCandidate, chars) -> Result<FontEmbedPlan, String>` subsets one. The shipped provider is `InstalledFaces` (`new()`, `from_environment(&FontEnvironment)`, `insert(label, FontData)` — every collection member is a face; `len`/`is_empty`); it reads `name` 16/1/6, `OS/2` and `post`, and derives a name from the family when name ID 6 is absent. For a long-lived shell, `FaceCatalog` (`Pass 470.0`, G111) gives the same candidates without holding font bytes: `FaceCatalog::new(loader)` where `loader: Fn(&str) -> Result<Vec<u8>, String> + Send + Sync + 'static` reads the bytes behind a label; `add(label, &[u8]) -> usize` describes every face in the file once (names, class, `fsType`, cmap coverage as ranges) and drops the bytes; `len`/`is_empty`. `candidates` reads nothing; `plan` calls the loader for the picked face only and refuses (`"<label>: the file changed since it was catalogued"`) when the file no longer holds a face of that PostScript name. The CLI's `--fallback-font auto` uses it. Ladder (`rank_replacement_faces`, pure): only a face covering every needed character qualifies; rungs `FaceRung::ExactName` (PostScript name = `/BaseFont` minus the subset tag, as 430.1 matches) > `FamilyClass` (same `/FontFamily`, or `/BaseFont` up to `-`/`,`, compared ignoring case, spaces and an `MT`/`PS`/`PSMT` suffix) > `MetricEquivalent` (label `metric-equivalent`, **`Pass 469.0`**, G110: the run's tag-stripped `/BaseFont` is a standard-14 Helvetica/Times/Courier face and the candidate's family is a metric-compatible equivalent -- Arial, Liberation Sans, Nimbus Sans(L) / Times New Roman, Liberation Serif, Nimbus Roman (No9 L) / Courier New, Liberation Mono, Nimbus Mono (L); ranked by that preference, then class; Symbol and ZapfDingbats have none) > `Coverage` > `Standard14` (`standard14_for(&FaceClass)`, the floor, always present); within a rung `FaceClass::distance` (fixed pitch 100, serif 50, italic 20, weight/20, 3 per width step) then `id`. The request's class is read from the run font's descriptor (`/Flags` FixedPitch/Serif/Italic, `/ItalicAngle`, `/FontStretch`, `/FontFamily`; the descendant's for a `Type0`) and the extracted weight; `/StemV`/`/ForceBold` are not used (§14.8). **Licence bits:** a face whose `fsType` is Restricted, Preview & Print, ambiguous, no-subsetting or bitmap-only (`embedding_refusal`; bits 8–9 only from `OS/2` v2) is skipped, recorded in `FaceLadder.skipped` with its rung — **no override exists** (decision 178 §3). A face with no `OS/2` qualifies. Core walks the ranking calling `plan` until one succeeds; failures go to `FaceMatch.failed` and the next face is tried. `FaceMatch { rung, face, source: Option<String> (None = standard 14), skipped (only those ranked at or above the pick), failed, name_derived }`; `disclosure()` = `replacement face: '<face>' (<rung label>) from <source>` (plus, when `name_derived`, a clause saying the name is derived and, on an exact-name match, that the derived name is what matched; the CLI prints `face_name=derived`) naming up to five skips (`'<name>' (<file>: <reason>)`) then `and N more`; it is added to `EditReport.disclosures`. CLI: `edit-text --fallback-font auto` (faces from `--font-dir` plus the settings file's font folders) prints `  face_match=<face> rung=<label> skipped=<n> failed=<n> source=<path\|standard-14>` after the `fallback=` line; `run-repertoire --fallback-font auto` is refused (exit 9). |
| **Draw typed text in the run's own font before Enter** | `edit_text_preview(&self, req: &EditRequest, opts: &EditOptions) -> Result<TextEditPreview, text_edit::EditError>` | **`Pass 366.0`**, pdfcer-gui request G046. Runs `edit_text`'s own plan without the splice, so codes, positions, refusals and disclosures are what the commit produces; writes nothing, no undo entry. Returns the font resource key and dict, per-glyph `PreviewGlyph { ch, code, matrix }` (matrix: glyph space in text-space units → page user space, §9.4.4 `Trm` including the CTM), the advance-by-ascent/descent `bbox` (page space), `fill`/`stroke` as `PreviewColour`, `render_mode`, `disclosures`, and `rewritten: Option<(Range<usize>, String)>` (**`Pass 437.0`**, request G082): when a match spanning several operators is narrowed to the part that differs (the `span:` disclosure), the byte range of `find` replaced and the replacement text laid out — `glyphs`/`bbox` cover that text only, so place them at that range of the line; `None` when the whole `replace` was laid out. Sourced from the commit's own trim, so a shell need not repeat it. **Cost:** first call on a page decodes and walks its content (~350 ms on a large CAD page); later calls ~10 ms, cached in the session and invalidated by any change to the page's content, resources or reachable font objects. **`&self`** (request G048): the cache sits behind a `Mutex` inside the session, so a shell can preview through a shared `Arc<EditSession>` while a render worker holds another clone, and the session stays `Send + Sync`. **Scope:** page content; `EditTarget::Form` → `Unsupported`, and `Auto` does not fall through to form XObjects. Outlines: `pdfcer_render::edit_preview::preview_outlines(&view, &preview, &env) -> PreviewOutlines { glyphs: Vec<Option<Path>>, source: Option<GlyphSource>, skipped: Option<OutlineSkip> }` — page-space paths through the renderer's font loading (~0.2 ms); a `Bundled`/`Supplied` source is disclosed off-canvas; Type 3 → `skipped`. No CLI (interactive only). |
| **Ask whether a run can be edited at all, at caret placement** | `edit_capability(&self, page_index, span: ByteSpan) -> Result<(), text_edit::EditError>` | **`Pass 427.0`**, pdfcer-gui request G081. Plans a deletion of the pinned operator through `edit_text_preview`'s path and discards it, so every run-level refusal `edit_text` would give arrives first, as the same value (vertical writing, unreadable font map, rotated run, encrypted file, stale pin → `PinnedSpanNotFound`). Per-character refusals are `run_repertoire`'s answer, not this one. A test holds the two in agreement across the text-edit fixture corpus. No CLI (interactive only). See *Refusal causes as data* below. |
| **Ask the same for a run inside a form XObject** | `edit_capability_for(&self, page_index, span: ByteSpan, target: text_edit::EditTarget) -> Result<(), text_edit::EditError>` | **`Pass 731.0`**, G317. `target` is the run's buffer: `EditTarget::Form { object }` (from `GlyphProvenance::content_stream`) plans against that form's decoded content, with `span` indexing it; `PageContents`/`Auto` answer as `edit_capability`. Same values `edit_text` gives for a form-targeted `EditRequest`, form-only refusals included; a form the page does not paint is `NoMatch`. A test holds the two in agreement over every form run of the text-edit corpus. `edit_text_preview` still refuses a form target (its glyph matrices would be in form space). No CLI (interactive only). |
| Re-wrap a recognised paragraph | `reflow_block(&mut self, page_index, block_index, &ReflowRequest) -> Result<ReflowApplyReport, ReflowApplyError>` | One undo entry. **Planned against the SESSION VIEW** since `Pass 257.0` — composes with an earlier `edit_text`/`format_text` on the same page and with structural page edits (T-14 records the refusals that stood before). Still refuses (not silently deletes) a page carrying a run appended this session (`Pass 251.0`): the plan re-emits the first content object only and the sweep would drop the extra. **Cells (`Pass 434.0`):** `block_index` is resolved against the cell-aware model (`recognize_with_cells` + `reflow_recognition_options()` + `detect_cell_regions`), so on a ruled-table page indices differ from plain `recognize`; a table-cell block wraps at its cell's inner width by default, and text that outgrows the cell is written and reported in `cell_overflow`, never resized. See 01 §8.4.4a. |
| **Replace a paragraph's whole text and re-wrap it** | `edit_block_text(&mut self, page_index, block_index, text: &str, &BlockEditOptions) -> Result<BlockEditReport, BlockEditError>` | **`Pass 433.0`**, pdfcer-gui request G076. One undo entry (`CommandKind::EditBlockText { lines_before, lines_after }`); all-or-nothing. `block_index` as `reflow_block` numbers it. Every character keeps the look (font, size, text state, colours) of the old character it survives from, by a diff of the old and new non-space text; an inserted character takes the look of the character before it, or after it at the start (**`Pass 596.0`**, G199; `BlockEditReport::inherited_characters` counts them). Each font's characters are encoded as `edit_text` of that font's first run would (glyphs added, `with_sibling_fonts` honoured via `BlockEditOptions::with_edit_options`), wrapped at the block's width or `with_wrap_width` (a line fits up to `pdfcer_fonts::linebreak::FIT_TOLERANCE`, 0.01 pt, over the width, so a paragraph rewritten with its own text keeps its own lines: `G162`), under its detected alignment and leading; the first line keeps its origin. `
` is a paragraph break; other whitespace runs collapse to one gap (disclosed). The block's text objects become one `BT … ET` with a `Tm` + `TJ` per line (§9.4.2, §9.4.3). Errors: `Text(EditError::Refused)` naming **every** unencodable character (first one in the main message, the rest after `Also refused:`), `Block(ReflowApplyError)` for every `reflow_block` refusal plus `OperatorInBlock { operator: "BDC/EMC (unbalanced)" }`, `EmptyText`. |
| See exactly what `edit_block_text` would write | `edit_block_text_preview(&self, page_index, block_index, text, &BlockEditOptions) -> Result<BlockEditPreview, BlockEditError>` | **`Pass 433.0`**. The same plan the commit runs, so `lines` (text, `origin_x`, `baseline_y`, width), `old_bbox`/`new_bbox`, `leading`, the positioned `runs` (`Vec<TextEditPreview>`, one per look the new text uses, each drawable in its own font and colours; `Pass 596.0` replaced the single `glyphs` field) and `report` equal the commit's. Session untouched. |
| Find the paragraph under a click | `block_at_point(&self, page_index, x, y) -> Result<Option<BlockHit>, BlockEditError>` | **`Pass 433.0`**. `BlockHit { block_index, text, line_ends, line_end_source, line_gaps, bbox, looks }` from the cell-aware model (`hit_test` → `block_at`) with the page's `LineMarks`; `text` is `block_text_with_breaks` — a wrapped line joins the next with a space, a typed break with `\n` — and `line_ends` the `LineEnd` per line (`G163`, 01 §8.4.4b): exact for a block `edit_block_text` wrote (`line_end_source == Marked`, `Pass 559.0`), else inferred and disclosed as such; `None` when no line is near. `looks: Option<usize>` (G101) is `BlockEditReport::looks` for the block, `None` when `edit_block_text` would refuse it; above 1 is a mixed-look paragraph, which an edit keeps per character (`Pass 596.0`). Feed `block_index` to `edit_block_text` / `reflow_block`. |
| **Edit an OCR (invisible-text) paragraph word by word, nothing moving off the scan** | `edit_recognised_block_text(&mut self, page_index, block_index, text: &str, &EditOptions) -> Result<RecognisedBlockEditReport, BlockEditError>` | **`Pass 599.0`**, pdfcer-gui request G203. One undo entry (`CommandKind::EditRecognisedText { words_changed }`); all-or-nothing; unchanged text commits nothing. Reads only the page's invisible text (render mode 3/7, ISO 32000-2 §9.3.6), so blocks are numbered as `recognised_block_at_point` numbers them, never as `block_at_point` does. `text` splits on whitespace and is diffed by word (LCS) against the block's words: a kept word keeps its bytes and position; a replaced word starts at the old word's first-glyph origin in its font and size, `Tz` (§9.3.4) fitted so it spans the old width, clamped to 25%..400% of the original scaling (clamp disclosed, `WordFit::clamped`); a removed word's glyphs go; a new word with no old word joins its neighbour's replacement (`words_merged`, disclosed). No re-wrap. Only the show operators holding a changed word are rewritten, each ending with the original text matrix, font and `Tz`, so no other glyph moves (§9.4.3). Characters encode as `edit_text` would (`glyphs_added`). The write lands in the one `/Contents` stream holding the block; a pdfcer OCR layer stays its own stream (`find_ocr_layers` still sees it) and nothing folds. Report: `block_index`, `words_kept`, `words_replaced`, `words_deleted`, `words_merged`, `fits: Vec<WordFit { old_text, new_text, origin, horizontal_scale, clamped }>`, `glyphs_added`, `content_object`, `disclosures`. Refusals (`BlockEditError`): `EmptyText`; `Text` (unencodable characters); `Block` with `ShowOperatorsNotFound` (bad index), `InsideFormXObject`, `QuoteOperator`, `VerticalWriting`, `FontUnresolvable`, `EditSpansStreams` (the change would touch two `/Contents` streams), or an encrypted document. |
| See exactly what `edit_recognised_block_text` would leave, drawable | `edit_recognised_block_text_preview(&self, page_index, block_index, text, &EditOptions) -> Result<RecognisedBlockEditPreview, BlockEditError>` | **`Pass 599.0`**, layout **`Pass 601.0`** (G204). The commit's own plan: `lines` (`BlockEditLine`: text, `origin_x`, `baseline_y`, width), `old_bbox`, `new_bbox` (the surviving glyphs' box; `old_bbox` when none survives), `runs` (`Vec<TextEditPreview>`, one per font resource, each drawable by `pdfcer_render::edit_preview`; render mode 3 for an OCR layer) and `report` (`content_object` names the stream the plan edits). Kept words stay where they are; a replaced word is laid out from its old word's origin at its `WordFit` scaling. Unchanged `text` lays the block out as it is, so a shell can draw the paragraph the moment it opens. Session untouched; the same refusals. |
| Find the OCR paragraph under a click | `recognised_block_at_point(&self, page_index, x, y) -> Result<Option<RecognisedBlockHit>, BlockEditError>` | **`Pass 599.0`**. `RecognisedBlockHit { block_index, text, words: Vec<RecognisedWord { text, bbox, line }>, bbox }` over the page's invisible text only, so visible text never joins it. A word ends at whitespace, a derived gap, or where its show operators are separated by `Tm`/`Td`/`ET`, so an OCR layer's per-word placement is kept even when two word boxes touch. `text` joins words with spaces and lines with `
`; passing it back edits nothing. `None` when no invisible text is near. |
| Add a new text run at coordinates | `add_text(&mut self, &AddTextRequest) -> Result<AddTextReport, AddTextError>` | Appends a new content stream; originals stay byte-verbatim. `NewTextColor` (`#[non_exhaustive]`) is `Black`, `Rgb`, `Gray` or `Cmyk`, written as `g`, `rg` or `k` in the space it names (G219); `NewTextColor::from(&NewFill)` takes a Format colour, so one picker serves both. CLI: `--color r,g,b` or `--color MODEL:comps` (`gray:0.5`, `cmyk:0,1,1,0`) on `add-text` and `place-text`. The run carries the `pdfc_TextBlock` / `pdfc_Break` line marks (`Pass 574.0`, G182), so it re-opens `LineEndSource::Marked` with its typed breaks and blank lines. `AddTextRequest::into_ocr_layer()` / `with_ocr_layer(engine)` (`Pass 500.4`, G123) writes the run into the page's OCR layer: the stream is wrapped in the `/pdfc_OCR` marker with `/Engine (manual)` (or `engine`), and `render_mode` becomes 3 (a later `with_render_mode` overrides it). `find_ocr_layers` then lists it, `remove_ocr_layer` takes it, and an `add_ocr_layer` re-run under `Replace` replaces it. With `on_layer(group)` the group's `/OC` section sits inside the marker. The free `text_edit::add_text` refuses it with `AddTextError::OcrLayerNeedsSession` (`RefusalKind::Other`). CLI: `add-text --ocr-layer [ENGINE]`. |
| Add an invisible OCR text layer to one or more pages | `add_ocr_layer(&mut self, &[OcrPageLayer<'_>], &OcrLayerOptions) -> Result<Vec<OcrLayerReport>, OcrLayerError>` | **ONE undo entry for the whole run**, however many pages. Reads the SESSION graph, not the base. A page already carrying a pdfcer layer is handled per `OcrLayerOptions::existing` (default `Replace`; the replaced layer comes off in the same undo entry). `OcrLayerOptions::with_output(OcrOutput::EditableText(..))` (G234) writes Acrobat's "Editable Text and Images" output instead: recognised words leave the scan as visible text, suspects stay; see `03-capabilities.md`. CLI: `ocr --output-type editable [--min-confidence N] [--image-codec match\|flate]`. |
| List the OCR layers pdfcer wrote | `find_ocr_layers(&self) -> Result<Vec<ocr::marker::OcrLayerRef>, PageTreeError>` | **`Pass 318.0`**, pdfcer-gui request G036. Pure query over the session state. Only layers carrying pdfcer's `/pdfc_OCR` marker are listed; invisible text other software wrote is never reported. |
| Remove one OCR layer pdfcer wrote | `remove_ocr_layer(&mut self, &OcrLayerRef) -> Result<OcrLayerRemoval, OcrLayerError>` | **`Pass 318.0`**; the `OcrLayerRemoval` outcome (`Pass 500.3`, G122) names the group the text was on and whether that group is now empty, so a shell can offer to delete it; `region_groups` (G173) does the same for each `on_region_layer` group the layer used. One undo entry, `CommandKind::RemoveOcrLayer`. The layer's stream leaves `/Contents`; its font leaves `/Font` unless the page's remaining content still selects that name; both objects are freed when no other page references them. A reference that no longer matches the page is refused (`LayerNotFound`), never applied to whatever sits there now. |
| Give ONE page a private copy of a shared form XObject | `objects_mut().unshare_form(page_index, form: ObjId) -> Result<UnshareFormReport, EditError>` | Copy-on-write. Refuses a **nested** invocation by name. |

#### ★ The FOUR entry points that take a `find` and a pin all resolve it the same way (`Pass 148.0`)

There are exactly four, and after three Passes they finally agree. Listed
together because the whole class of defect below was *"one of them didn't"*:

| entry point | kind |
|---|---|
| `format_text` / `set_format` (`FormatRequest`) | commit |
| `edit_text` (`EditRequest`) | commit |
| `preview_font_resources` | query |
| `preview_style_resolution` | query |

**The rule, on all four:**

- **empty `find` + `pinned_span` ⇒ the whole pinned operator.** Resolved by
  one shared function, so a preview and the commit it previews cannot describe
  different characters.
- **empty `find`, no pin ⇒ refused**, `Unsupported(UnsupportedCause::EmptyFind)`. It is
  *not* a wildcard and *not* a no-op: every string contains the empty string,
  so an unpinned empty `find` would otherwise silently name the page's **first
  show operator** — an answer about something the caller never asked about.

★★ **`preview_style_resolution`'s unpinned refusal is a behaviour change**
(`Pass 148.0`). It previously answered about that first operator. If you have a
call site passing an empty `find` with no pin, it now returns an error — which
is the point: that call was returning a **routing decision** (does Bold go to
`set_font` or `set_synthetic`?) about an arbitrary operator. On
`fixtures/synthetic/textedit/format_family.pdf` it named `Times-Bold`, the one
face on the page that cannot show the run, so a Bold button following it got a
refusal and there was **no bold by either route**.

★ **Why this is worth a section rather than a footnote.** One defect took three
Passes to close because each fix enumerated routes from the *function being
fixed*: `145.0` fixed the two commit paths, `147.0` fixed one query (reported
by a consuming project), `148.0` fixed the other (found by an unrelated sweep).
`crates/pdfcer-core/tests/route_enumeration.rs` now asserts, as a **source
scan**, that every function calling `find_anchor` also calls the resolver — the
only assertion in this area that can fail on a **fifth** entry point added
later. If pdfcer grows one, that test goes red before you see it.

#### `FormatRequest`'s `find` — and how to say "the whole operator" instead (`Pass 145.0`)

`FormatRequest::new(page, find)` takes `find` as *"the text to locate within
one show operator's decoded run"*. **It stayed required even when the
operator was already located by `pinned_span`** — so a caller holding an
operator had to hand back a string for pdfcer to search for inside that very
operator. That round trip is where three consecutive attempts failed:

| attempt | outcome |
|---|---|
| `find: ""` with a pin | refused — *"empty find text"* |
| `find` = the run's `text` | `NoMatch` |
| `find` = the glyph-covered bytes | `NoMatch` on some runs |

The middle row is the one that will catch you: a run's `text` is **not** in
1:1 correspondence with its glyphs (`/ToUnicode` may map one glyph to several
characters — `01-reading-and-model.md` §8.4.0), so a rebuilt `find` need not
match the operator's own decoded text. It fails **invisibly on unligatured
test text** and **routinely on real typeset copy**.

**Use this instead:**

```rust
let span = model.provenance(gref)?.operator_span;
let req  = FormatRequest::whole_operator(page_index, span).size(24.0);
```

`FormatRequest::whole_operator(page_index, span)` ≡
`FormatRequest::new(page_index, "").pinned(span)`. Both spellings work and
produce identical bytes (pinned by a test); the named one says what it means.

**And the same for replacing the text, not just restyling it:**

```rust
let span = model.provenance(gref)?.operator_span;
let req  = EditRequest::whole_operator(page_index, span, "Rev B");
session.edit_text(&req, &EditOptions::default())?;
```

`EditRequest::whole_operator(page_index, span, replace)` ≡
`EditRequest::find_replace(page_index, "", replace).pinned(span)`, and
`EditRequest::pinned(span)` is the builder — both added in `Pass 152.0`.

> ### ★★ Why the edit half has its own example instead of a sentence
>
> Because it used to be a sentence, and the sentence did not work. This
> paragraph read: *"`EditRequest` gets the same affordance by setting
> `pinned_span` with an empty `find`."* True, accurate, and at the end of a
> section headed `FormatRequest`.
>
> On 2026-08-28 `pdfcer-gui` filed a defect saying a pinned `edit_text` can only
> be addressed by `find`. **Their report cites `Pass 145.0` and
> `FormatRequest::whole_operator` by name** — they had read this section — and
> they went on to list three ways they had tried to *reconstruct* a `find` for
> an operator they had already *located*, on the operator's own CAD drawing,
> where `text_extract`'s synthesised inter-glyph spacing means a rebuilt
> `find` can never match.
>
> ★ **No gate in this project can catch this.** The code was right, the tests
> were green, the sentence was true. The only symptom of an undiscoverable
> capability is a consumer asking for what they already have — so the remedy
> is a **symbol they can grep for and an example they can copy**, not more
> prose. `R197`'s shape, one level up: there, a verb missing from these
> documents had only a chat reply describing it; here, a verb present in them
> had only a subordinate clause.

**Three things about it:**

1. **An empty `find` with NO pin is still refused**, by the same name it
   always was. A caller who forgot to pin gets a refusal, not silent
   whole-operator behaviour on an operator pdfcer chose for them.
2. **It targets the pinned OPERATOR, not the run.** 13 % of runs over pdfcer's
   corpus carry glyphs from more than one show operator. The report carries a
   `whole operator:` disclosure stating the extent taken and naming that case
   — the extent was pdfcer's choice, so rule 4 applies.
3. **The font-coverage gate sees the resolved text.** A whole-operator request
   combined with `set_font` checks the target against the operator's actual
   characters, not against the empty string — which every face would have
   "covered".

CLI: `format-text --pin-span START:LEN` with an empty (or omitted) `--find`.
Get the numbers from `extract-text --json --spans`.

#### Restyling the n-th match inside an operator — `FormatRequest::occurrence`

`find` takes the first match in the located operator. To restyle a later one
(the second `the` in `the cat and the dog`), name it:

```rust
let req = FormatRequest::new(page_index, "the")
    .pinned(span)
    .occurrence(1) // 0-based: the second `the`
    .style(StyleTarget::new(Some(true), None));
session.format_text(&req, &FormatOptions::default())?;
```

- Counted as **non-overlapping** matches of `find` in the operator's decoded
  text — the same text `find` matches. A shell holding a selection counts the
  matches of its cut that start before the selection in that operator.
- Past the last match is `FormatError::NoMatch(find)`.
- Ignored for a whole-operator request (empty `find`).
- It is an occurrence, not a byte range, because the operator's decoded text
  need not equal extracted text byte-for-byte (`/ToUnicode` ligatures,
  §9.10.3); a count of matches survives that, an offset does not.

CLI: `format-text --find the --occurrence 2` (1-based on the command line).

#### Underline and strikethrough — `FormatRequest::decoration`

```rust
use pdfcer_core::text_edit::decoration::{DecorationSet, page_decorations};

let req = FormatRequest::new(page_index, "Total").pinned(span)
    .decoration(DecorationSet::UNDERLINE.with_strikethrough(true));
session.format_text(&req, &FormatOptions::default())?;

// Read: which lines a glyph carries.
let decos = page_decorations(&session.view(), &page)?;
let set = decos.of(glyph.provenance.as_ref().unwrap()); // DecorationSet
```

- `set_decoration` is the **exact** set the slice carries afterwards;
  `DecorationSet::NONE` clears. Clearing the middle of a longer decorated
  stretch splits it into two (new `/Id`s). It composes with every other
  `FormatRequest` field, `occurrence`, `pinned` and `whole_operator`.
- **Tied to the text.** The decorated show operator is wrapped in
  `/pdfc_Deco <</Line /Underline|/StrikeOut|[both] /Id n>> BDC … EMC`, and
  each line is a filled `re` after the `ET`, inside
  `/pdfc_Deco <</Rule n>> BDC … EMC`. The rules are **recomputed from the
  marker's glyphs after every committed command** that rewrites the page's
  content stream, in the same undo entry: move a run → its rule moves; delete
  it → the rule is gone; reflow it onto two lines → two rules. Do not draw or
  move rules yourself.
- **Inside a form XObject** (a CAD title block) the marker and rules go in the
  form's own stream, so a shared form shows the line everywhere it is painted
  and its `*_in_form` edits carry the rule the same way. A form painted twice
  on a page still gets one rule set.
- **Tagged documents.** When the catalog has `/StructTreeRoot` or
  `/MarkInfo /Marked true` and no `/MCID` or `Artifact` sequence is open at
  that `ET`, each rule is also wrapped in `/Artifact <</Type /Layout>> BDC …
  EMC`, so it is not untagged real content (ISO 14289-1 7.1). Inside an
  `/MCID` sequence the rule stays part of that element's content.
- **Structure tree** (only with `/StructTreeRoot`): after the same refresh,
  each structure element that owns a marked-content sequence on a rewritten
  page gets `/A <</O /Layout /TextDecorationType /Underline|/LineThrough>>`
  (ISO 32000-1 14.8.5.4.4) when the decoration covers **all** its text: its
  own sequences, any marked-content references, and nested inline elements
  (`Span`, `Link`, `Em`, ... after `/RoleMap`), across pages; nested block
  elements are not its text. One value only, so line-through wins. Written
  copy-on-write: merged into a direct Layout dictionary, else appended
  (followed by the element's `/R` when non-zero); an indirect attribute
  object is never changed. The value is rebuilt from the base revision's
  `/A` on every refresh, so clearing or shrinking the decoration removes it,
  and undo or a net-zero edit leaves the element clean. Every other case is
  a disclosure in the verb's report, never a split element: partial
  coverage, untagged text, the dropped underline when both lines apply, an
  authored attribute that now over-claims, a decoration inside a form
  XObject.
- Geometry, `FormatRequest::decoration_metrics(DecorationMetrics)`:
  - `FontTables` (default): the embedded TrueType/OpenType program's
    `post` underline and `OS/2` strikeout position and thickness; each
    falls back to `Standard` on its own when the font lacks it.
  - `Standard`: underline centre 0.1 em below the baseline, 0.05 em thick
    (the standard-14 AFM values); strikethrough centre at half the font
    descriptor's `/XHeight` (an unembedded standard-14 font: its AFM
    `XHeight`), else a quarter em, as thick as the underline.
  - The choice is stored on the marker (`/M /Standard`; absent = font
    tables), so later refreshes draw the same rule.
  - **Which source this text got (`Pass 508.0`, the unnumbered strike-source request):**
    `FormatReport::strike_source: Option<decoration::StrikeSource>` is
    `FontTable` (the font's `OS/2` strikeout), `XHeight` (half its x-height)
    or `QuarterEm` (guessed) for the face the struck text is drawn in (the
    new face on a font change). It is `None` unless the request sets a
    strikethrough. The decoration disclosure ends with a clause naming the
    same source (rule 4); show it.
- Optional marker keys a producer may set: `/C` (rule colour components, 1/3/4
  for gray/RGB/CMYK; default the run's fill colour) and `/W` (thickness in
  thousandths of an em, overriding either source).
- Read: `PageDecorations::of` answers for page and form glyphs alike
  (`PageDecorations::forms` holds each painted form's spans by object number).
  `PageDecorations::forms_unread` counts form invocations whose decorations
  were not read (unresolved, undecodable, or past `MAX_FORM_DEPTH`); their
  text reads as undecorated, so show the count when it is non-zero.

**Refusals:** `FormatError::DecorationOnInvisibleText { mode }` for rendering
mode 3 or 7 (requested or in force).

**Traps:**
- The refresh runs only when the page's other `/Contents` streams are empty
  (any session text edit folds them into the first), so decorate through the
  session, not by splicing content yourself.
- A decoration covering part of an element is not recorded: pdfcer does
  not split structure elements (that waits for a structure-tree writer).

CLI: `format-text --find Total --underline [--strikethrough]
[--decoration-metrics font|standard]`; `--no-decoration` clears. A
strikethrough prints `strike_source=font_table|x_height|quarter_em`.

#### `EditRequest::spanning_from` — when the text REPEATS on the page

`Pass 272.0`. The disambiguating form: **`find` says *what*, the pin says
*which one*.**

```rust
let span = model.provenance(gref)?.operator_span;
let req  = EditRequest::spanning_from(page_index, span, "12 3/4", "13 1/4");
session.edit_text(&req, &EditOptions::default())?;
```

**Reach for it whenever the run you are editing may not be unique on the
page** — a bill-of-materials quantity column, a revision block, a repeated
callout. Until this existed there were only two spellings and neither could
express that case:

| you have | you could say | and |
|---|---|---|
| the text | `find_replace` | pdfcer picks an occurrence for you |
| the operator | `pinned` / `whole_operator` | the match must lie **inside** that one operator |
| **both** | — | **there was no spelling** |

A click-driven shell has exactly what the first lacks. `spanning_from` lets
the match **begin** at the pinned operator and run on across the following
spannable ones — same `spannable` test, same `same_line` tolerance, same
trim-to-the-operators-the-match-touches rule as the ordinary span search. The
only thing that differs is where the search starts.

> ### ★ Two things measured while building this, both of which change advice
>
> **1. `find_replace` does not edit "the first occurrence."** The locator tries
> a single-operator match across the whole page *before* trying a spanning
> one, so a **single-operator** occurrence anywhere beats a **spanning** one
> above it. Consequence for a shell: a spanning run is **unreachable by `find`
> alone** whenever a single-operator twin exists anywhere on the page. If you
> have a pin, use it.
>
> **2. A plain pin plus a non-matching `find` used to resolve to byte 0.**
> `find_anchor` returns the pinned operator without consulting `find` at all,
> and the caller then fell back to position 0 when the text was not in it —
> an anchor pointing at bytes nobody asked about, which failed further down
> with a message blaming the *text*. **That is now a named refusal**
> (`EditError::NoMatch`) at the point it is detected. Behaviour for existing
> callers is unchanged in kind — a plain pin still confines the match to one
> operator — but the refusal is deliberate rather than accidental, and it
> arrives earlier.
>
> Keeping the plain-pin meaning was a deliberate choice, asked for by
> `pdfcer-gui`: silently widening `pinned` would have changed what every
> existing caller's refusal means. Hence a separate constructor and an
> explicit `EditRequest::span_from_pin` flag.

##### Across text objects (Word's line shape)

A `spanning_from` request — and only that form — may also continue **past
`ET`** into the next text object, when that object's first show operator
continues the same line: same font resource and size, `Tc`/`Tw`/`Tz`/`Ts`/`Tr`,
fill colour (and stroke colour when the mode strokes), CTM, text-space row, and
not starting left of the previous one. The marked-content sequence may differ.
This reaches Word's per-fragment objects (`"Driver-Side"` written as three
`BDC q BT … ET Q EMC` objects) and its space-only object at the end of a line.

- The replacement goes into the **first** operator at the match start; later
  operators lose their matched glyphs, and every `BT`/`ET`, `q`/`Q`,
  `BDC`/`EMC` stays in place, so MCIDs still resolve.
- Text left in the **last** operator after the match follows the replacement
  under `Reflow`, keeps its position under `Pin`. Later text objects are not
  moved.
- The report's `disclosures` carries one `span: … across N text objects …`
  line, and an MCID sentence when the later fragments were in other marked
  content.
- **Not crossed:** a different font resource (a font seam, e.g. a curly
  apostrophe in a `Type0` face) or any other mismatch. The request then gets
  `NoMatch { reason: SpansTextObjects { objects } }`, as an unpinned request
  always does.
- `run_repertoire(page, find, Some(pin))` answers for the pinned (first) run.
- The edit is one undo entry; the preview equals the commit.

**Errors:** `EditError::PinnedSpanNotFound` if the span names no operator —
distinct from `NoMatch`, and the distinction matters: the first means the pin
is wrong, the second means the pin is fine and the text does not begin there.

CLI: `edit-text --pin-span START:LEN --span-from-pin --find TEXT --replace TEXT`.
The flag is refused without a pin, since it has nothing to start from.

#### `preview_font_resources` — read this before wiring a font or style control

`Pass 142.1`. A `&self` query that answers, for **one located run**, which of
the page's `/Font` resources `format_text`'s `set_font` would actually accept
— by calling the accepting code, not by describing it.

Three things it tells you that nothing else can, and each one has bitten
somebody:

1. **`selector` is the string to pass to `FontSelector::new`, and it is not
   always the `/BaseFont`.** A page routinely carries two `/Font` resources
   with the *same* `/BaseFont` — two independent subsets of one face, present
   in 87 % of embedding files by `pdfcer-gui`'s own survey — and `set_font`'s
   name match reaches exactly one of them. When that happens `selector` falls
   back to the **resource key** and `base_font_ambiguous` is `true`. Display
   the `/BaseFont`; *select* with `selector`.

2. **Acceptance is per RUN.** The same face, on the same page, accepts
   `"hell"` and refuses `"hello world"` when its `/Encoding /Differences`
   reassigns the code for `o`. Any answer cached against a page rather than a
   selection is wrong for half the selections on it.

   ★ **An empty `find` with a `pinned_span` means the whole pinned operator**,
   exactly as it does for `FormatRequest` (`Pass 145.0`) and by the same call —
   the two cannot disagree about what an empty `find` means. `FontPreflight::text`
   reports the **resolved** characters, so you can read back what was tested.
   An empty `find` with **no** pin is **refused** by name. Before `Pass 147.0`
   neither held: the query tested coverage against zero characters and reported
   **every face on the page as accepted**, which looks like a richer list rather
   than a broken one.

3. **`real_bold()` / `real_italic()` decide where a style button routes.**
   `Some(sibling)` → call `format_text` with `set_font(sibling.selector)`.
   `None` → call it with `set_synthetic`. **`None` is not a reason to disable
   the control** — synthesis is a real route, and `03-capabilities.md` §3.6's
   *"do not grey out a bold button"* still stands. An entry that **is** the
   family's real bold reports **itself**, so a run already in a real bold face
   is never told to synthesize on top of one.

`FontAcceptance` is `#[non_exhaustive]`: use `is_accepted()` for the yes/no
and an `if let FontAcceptance::Refused { message, character }` when you want
the reason. `message` is the sentence `set_font` itself would produce,
verbatim — if it ever disagrees with the real attempt, that is a defect in
pdfcer, not something for a shell to paper over.

**Errors are location failures only.** A font that would refuse is an
*answer*, never an `Err`.

These five return `text_edit`'s own error types, **not** `EditError`;
`add_ocr_layer` returns `ocr::layer::OcrLayerError`.

#### ★★ `add_ocr_layer` — the three things a caller must know

1. **It is an EDIT, and that is the entire point.** `ocr::layer::add_ocr_layer`
   (the free function) takes an immutable `&Document` and returns **a whole new
   PDF**, which made recognition the one capability that was not an edit: a
   shell holding an open session could only offer *"here is a different file,
   somewhere else"*, because its in-place save path cannot be used on a document
   it does not have. The session verb lands in the session and saves through the
   caller's ordinary path.

2. **★★★ It reads the SESSION graph, not the base — and this is not a
   refinement, it is the reason the verb exists.** The free function reads the
   **base** revision, so running it after any edit yields a recognised copy that
   **silently omits that edit**. The correct defence against that is a refusal,
   and a consuming shell duly refused to run OCR once the session was dirty —
   but a session never becomes clean again, *not even after a successful save*,
   so **OCR died for the rest of the session the first time anything was
   edited.** Planning against the session graph removes the divergence instead
   of policing it. Pinned by
   `crates/pdfcer-core/tests/ocr_session.rs::session_ocr_sees_an_edit_made_earlier_in_the_session`,
   which was **verified to fail** against a base-reading build.

3. **★ A duplicated page index is REFUSED (`OcrLayerError::DuplicatePage`), and
   that is a correctness refusal.** Every page is planned against the graph as
   it stands *before* the commit — that is what makes a multi-page run one undo
   entry. Two entries for one page would both append to that page's *original*
   `/Contents`, and the second page-dictionary write would clobber the first:
   one layer written, one lost, and a report claiming both. Merge the word lists
   before calling if you want two sets of words on one page.

4. **Re-running OCR on a page pdfcer already OCR'd replaces the old layer by
   default** (`Pass 318.0`, G036). Each layer pdfcer writes is ONE content stream
   wrapped in `/pdfc_OCR << /Producer (pdfcer) /Version 1 /Engine (…) >> BDC …
   EMC`; a stream is a layer only if that tag, that producer entry, and a final
   matching `EMC` are all present. `OcrLayerOptions::with_existing` picks
   `Replace` (default), `Refuse` (`OcrLayerError::LayerPresent`, nothing
   changes) or `Stack` (keep both). `OcrLayerReport::layers_replaced` counts
   what came off, and `disclosures()` says so. `OcrLayerOptions::on_layer(group)`
   (`Pass 500.3`) puts the text on a Layers-panel group: its `/OC` section sits
   inside the marker, so the stream is still one layer. The one-shot free function
   applies the same policy but cannot free objects: the old stream stays in
   the file, unreferenced.

An empty slice is a **no-op that commits nothing** — no undo entry that would
undo nothing. Every refusal happens before any object is allocated, so a
rejected run leaves the session, its bytes and its undo stack exactly as they
were.

#### ★★ `unshare_form` — the "option" half of the shared-form edit default

A form XObject may legally be invoked from **more than one page and more than
once from one page** (§8.10.1 names CAD output as its own illustration). So
editing content inside one **necessarily changes every sheet that invokes it**
— there is exactly one stream object to write, and pdfcer cannot prevent that
structurally.

That is the **default**: edit in place, disclosed, with
`EditReport::form_invocations` reporting every site the edit will reach
**before** the write. `unshare_form` is the separate, explicit act of
**breaking the sharing first**, so the edit that follows lands on one page only.

**★ Two things are privatised on the way, and skipping either produces a
"private" copy that is still shared:**

1. **`/Resources`, if inherited** (§7.7.3.4). A page with no `/Resources` of
   its own uses an ancestor's; re-pointing a name there re-points it for
   **every page under that ancestor**.
2. **The `/XObject` subdictionary, if shared** — commonly one indirect
   reference held by several pages. It is written back as a **direct**
   dictionary on this page's own `/Resources`.

**Refusals**, all before anything is allocated:

| error | when | what to do instead |
|---|---|---|
| `FormNestedInAnotherForm` | the form is reached only from **inside another form** | unshare the outer form, or edit in place and accept the blast radius |
| `FormNotOnPage` | nothing on that page names it | check the page or the object number |

★ The nested refusal is principled, not lazy: re-binding there means editing the
**parent** form, which may itself be shared, so the operation's reach would
depend on the document's nesting structure — the same reason decision 076 gives
for rejecting copy-on-write as the *default*.

**Granularity is the PAGE, not the invocation.** If a page invokes the form
under several names, all of them move to the one copy (`references_moved` says
how many). Splitting two invocations on one page would need a per-invocation
identity the object model does not carry.

★★ **Historical note worth keeping**, because it is why this verb's absence
went unnoticed: decision 076 argued its own `R206` compliance ("ship both
options, pick a default") on the premise that **both had shipped**. This one had
not — it was filed the same day and built a week later. A decision can certify
its compliance with a standing rule using a fact that is not true, and nothing
downstream checks it.


### Refusal causes as data (`Pass 427.0`, request G081)

`EditError::Unsupported`, `ReflowApplyError::Unsupported` and
`AddTextError::Unsupported` carry `text_edit::UnsupportedCause`, a
`#[non_exhaustive]` enum (`Debug, Clone, PartialEq, Eq, Hash`) whose `Display`
is the CLI's sentence. Switch on the variant, never on the text. Variants:
`NoContents`, `EmptyFind`, `QuoteOperator`, `CrossElementTj` (format path),
`FontUnresolvable`, `EncodingNotInvertible`, `CompositeWithoutToUnicode`,
`FontMapNotInvertible { detail }`, `VerticalWriting`, `FormNotOnPage { object }`,
`FormUndecodable { object }`, `InsideFormXObject { object }`, `ReferenceXObject`,
`OpiProxy`, `ObjectNumbersExhausted`, `PageNotDictionary`, and the reflow set
`JustifyWithSpacing`, `MixedFonts`, `ShowWithoutFont`, `NoFont`,
`NoShowOperators`, `RotatedOrSkewed { matrix }`, `MixedScale { matrix }`,
`DegenerateCtm`, `ShowOutsideTextObject`, `SharedTextObject`,
`NonContiguousTextObjects`, `TextObjectNotSeparable { detail }`,
`ShowOperatorsNotFound`,
`StateNotRestorable { detail }`, `OperatorInBlock { operator }`,
`NoSpaceGlyph { font }`, `EditSpansStreams`, `CommitFailed { detail }`.

- **`reflow_block` carries each glyph's look** (`Pass 432.0`, request G079):
  every glyph keeps its own code, font resource, `Tf` size, `Tc`/`Tw`/`Tz`/
  `Ts`/`Tr` and fill/stroke colour, and the source's `TJ` positioning inside
  each word (ISO 32000-2 §9.4.3); state changes are written only at style
  boundaries and the state after the block is restored by value. Composite
  (Type 0) and multi-font blocks reflow. `JustifyWithSpacing`, `MixedFonts`
  and `NoFont` are no longer produced. What a re-emitted block cannot carry
  is refused by name: `OperatorInBlock { operator }` for a path, image,
  XObject, inline image (`"BI"`) or unbalanced `q`/`Q` (`"q/Q (unbalanced)"`)
  inside the block's byte region; `MixedScale` for more than one text-matrix
  or CTM scale. A gap the block never showed is written as code 32 when the
  font is simple and maps code 32 to a space with a width; otherwise it is a
  `TJ` displacement of the space width. Both are disclosed. `NoSpaceGlyph`
  is no longer produced.
- **`reflow_block` breaks at a derived word space** (G200): a word boundary
  the extractor read from geometry (a `TJ` offset or a new `Tm` between words,
  `TextOrigin::DerivedWordSpace`) is a break point like a space glyph, and the
  producer's gap feeds the measured space width.
  `ReflowDiagnostics::derived_word_breaks` counts them, and a disclosure names
  the count.
- **`edit_block_text` and its report** (`Pass 433.0`, G076):
  `BlockEditReport` (`#[non_exhaustive]`) carries `lines_before`/`lines_after`,
  `wrap_width`, `alignment`, `looks`, `inherited_characters`, `height_delta`, `overflow_pt` (below the old
  bottom), `page_overflow`, `base_font`, `font_substituted_from`,
  `glyphs_added`, `tagged_mcid`, `marked_content_removed`, `content_object`,
  `extra_objects_emptied` and `disclosures` — every sentence the UI must show
  off-canvas (rule 4: the breaks are derived; overflow, font substitution,
  added glyphs and a stale `/ActualText` on a tagged block are stated).
  Marked-content sequences (§14.6) that *enclose* the block are kept;
  sequences *inside* its byte region go with the old lines and are counted;
  an unbalanced one refuses. **Mixed looks are kept** (`Pass 596.0`, G199):
  a surviving character keeps its own look, an inserted one takes its
  neighbour's, and a disclosure says so with the inherited count. Only when
  the looks cannot all take the text (one font refuses a character, or two
  fonts would both gain a new program) is the whole text set in the first
  run's look, disclosed as `the block mixed N looks, but they could not all
  set the new text (<reason>)`. `looks` (G101) is N, on the preview's
  `report` and on `BlockHit`: distinct runs by font, size, fill, stroke and
  every text-state parameter except leading. Enter-in-a-paragraph no longer
  needs gating on `looks == 1`.
- **Justification spacing is re-done, not carried.** A `Tw` or `Tc` that
  differs between the block's source lines is taken as the old lines'
  stretch: it is set to the last source line's value, the new lines are
  re-justified by `TJ` gap displacement, and the new last line is ragged at
  that natural spacing. A `Tw`/`Tc` equal on every line is kept as style.
  Disclosed in the preview's and the report's disclosures (the line starts
  `reflow: the source lines were stretched to the margin by per-line`).
- **A list item keeps its marker and hanging indent.** For a
  `BlockKind::ListItem` block the marker (bullet or enumerator) is word 0
  even with no space glyph after it; `ReflowPreview::lines[0]` is the marker
  alone at its source x on the first baseline, and the text lines from
  `lines[1]` wrap starting at the hanging indent (the x of the first glyph
  after the marker), the text width shrunk by the indent. `lines_after`
  counts text lines only, so it compares with `lines_before`. The marker's
  trailing space glyph is not re-shown — the gap is made by positioning —
  and that is disclosed (`reflow: list item — the marker ...`). An indent
  that leaves no positive width is `ReflowError::BadWidth`.
- **Line spacing alone: `ReflowRequest::with_line_breaks(LineBreaks::Keep)`**
  (G364). `LineBreaks` (`#[non_exhaustive]`; `Copy`, `Eq`, `Default`,
  `as_str()` → `"refill"` / `"keep"`) is the field
  `ReflowRequest::line_breaks`; `Refill`, the default, is the re-wrap
  described above. Under `Keep` each source line keeps its words and every
  word its x; only the baselines move, to `leading` apart (or to the
  block's median source gap when none is given, which is disclosed). No
  alignment is detected or applied: `ReflowPreview::alignment.source` is
  `AlignmentSource::NotApplied` and its `alignment` a placeholder, as is
  `ReflowApplyReport::alignment`. Both `ReflowPreview::line_breaks` and
  `ReflowApplyReport::line_breaks` say which mode ran. Per-line `Tw`/`Tc`
  is kept, not read as justification; a word gap the source made by
  positioning is re-made by a `TJ` displacement, counted in the report's
  disclosures. A list item's marker stays a word of its line. A space
  glyph may sit on the other side of such a displacement than it did; it
  draws nothing. `Keep` with `alignment` set is
  `ReflowError::KeepWithAlignment` and with `wrap_width` set
  `ReflowError::KeepWithWrapWidth`: both ask for a refill. CLI: `reflow
  --keep-lines` and `inspect --reflow-preview --keep-lines`; the report
  line prints `line_breaks=keep align=kept`.
- **A leading that cannot be used is refused, never replaced.** A
  requested leading that is not positive and finite is
  `ReflowError::BadLeading(f64)` from the preview and from `reflow_block`
  (as `ReflowApplyError::Preview`), in both modes. Fresh text follows the
  same rule: `AddTextError::InvalidLeading(f64)` from `add_text` and
  `preview_wrap` (`RefusalKind::Other`), at a point as well as in a box,
  and `PlaceTextError::InvalidLeading(f64)` from `place_text`. `None`
  still means the measured or derived leading, disclosed.
- **Point-anchored `add_text` is one line and says what it did not apply.**
  A line break in point text is refused by name, so there is no second
  line for a leading to space. A `leading`, or an `alignment` other than
  `Left`, on a request with no box is named in
  `AddTextReport::disclosures` as not applied (`add-text: the requested
  leading ... was NOT applied`); the run starts at the anchor. CLI:
  `add-text --at` passes `--leading` / `--align` through so the same lines
  print.

- **Vertical writing is refused** with `VerticalWriting` on `edit_text`, its
  preview, `edit_capability`, `run_repertoire` (an empty answer with
  `cause: Some(VerticalWriting)`) and `reflow_block`: a Type 0 font whose
  `/Encoding` is a predefined CMap named `…-V` or a CMap stream with
  `/WMode 1` (ISO 32000-2 §9.7.5.2, Table 120). Lifted when vertical layout is
  supported.
- **A block sharing its text objects is lifted out of them** (`Pass 644.0`,
  G226) — the CAD case: a note interleaved with balloon letters and dimension
  values in one `BT … ET`, or a block whose text objects are not adjacent.
  `reflow_block`, `edit_block_text` and its preview delete the block's show
  operators in place (`Tj`/`TJ` → nothing, `'` → `T*`, `"` → `aw Tw ac Tc T*`)
  and write the block as its own `BT … ET` right after the last such object,
  under that object's text state and CTM. Every other operator keeps its
  bytes, so the other labels keep their positions and the text state they
  inherit. The block now paints after the content between, which the report
  discloses ("shared its text object"). `SharedTextObject` and
  `NonContiguousTextObjects` are no longer produced; what cannot be lifted is
  `TextObjectNotSeparable { detail }`: a show of other content continuing
  straight after a block show (no `Td`/`TD`/`Tm`/`T*` between), a clipping
  render mode (`Tr` ≥ 4) on the block, or a block show inside marked content
  (a tag or an optional-content layer) that does not enclose the insertion
  point.
- **`EditError::NoMatch { find, reason: NotFoundReason }`** (was
  `NoMatch(String)`). `NoSuchText`, or `SpansTextObjects { objects }` when the
  find appears only by joining show operators across `ET` (the Word line whose
  trailing space is its own text object). A stale pin is
  `PinnedSpanNotFound`, not `NoMatch`.
- **`RunRepertoire::cause: Option<UnsupportedCause>`** — the structured twin of
  `reason` when the empty answer is a cause `edit_text` would also name.
- **Type 3 / custom glyph names** need no separate cause: they arrive as
  `EditError::Refused(r)` with the structured `r.trigger: RInvTrigger`.
- `FormatError::Unsupported` is still a `String` (the format verbs' own
  refusals); it carries `UnsupportedCause`'s `Display` when the cause came
  from the shared edit path.

### 1.10 Vector geometry (25) — detail in part 3

**The vector verbs take a handle (decision 234, `Pass 805.0` step l).**
Node editing — `move_node(s)`, `move_handle`, `delete_node`,
`delete_subpath`, `move_subpath`, `insert_node`, `convert_node`,
`convert_segment`, `extend_path`, `open_subpath`, the `can_*` preflights and
every `_in_form` twin — is called on `objects_mut().nodes()` (`NodesMut<'_>`,
exclusive borrow; there is no read handle). Object verbs — move, transform,
delete, paint, stroke style, group/ungroup, restack, cut/paste,
`page_objects` and their `_in_form` twins — are on `objects_mut()`
(`ObjectsMut<'_>`); `copy_objects`, `copy_selection`, `paste_preview` and
`transform_preview` are on `objects()` (`Objects<'_>`, `Copy`). Examples
below still show the receiver as `session.`; read it as the handle.

Eleven of the thirteen return `Result<Vec<String>, EditError>`. **The
`Vec<String>` is the disclosure list**
(`crate::vector::PlannedEdit::disclosures`) — operator-facing strings the
surgery owes under project rule 4, usually empty. **They must be surfaced**; an
empty vector is the normal case, a non-empty one means the gesture changed an
operator's *form* (an `re` rectangle expanded to explicit segments, an implicit
`m` materialised, a curve discarded with a node).

The two exceptions are `transform_objects` / `transform_preview`
(`Pass 113.0`/`113.1`), which return a `TransformOutcome` — see below.

> ### ★★ `transform_objects` — the verb that is NOT `move_objects` with a matrix
>
> ```rust
> session.transform_objects(page, &[3, 4, 7], matrix, TransformOptions::default())
>     -> Result<TransformOutcome, EditError>
> session.transform_preview(page, &[3, 4, 7], matrix, TransformOptions::default())
>     -> Result<TransformOutcome, EditError>   // &self, commits nothing
> ```
>
> **You asked for this on the reasoning that `move_objects` just needed a
> matrix. It could not.** Operand rewriting expresses translation and nothing
> else:
>
> - a **rotated rectangle has no `re` spelling** — `re` carries an origin and a
>   size, so a rotate would have to expand every rectangle to four lines,
>   changing the file's shape to express a gesture that changed nothing about
>   what is drawn;
> - **`line_width` is a user-space scalar**, so a scaled path would keep its
>   original stroke weight;
> - **an image has no coordinate operand at all**, which is why
>   `move_objects` refuses it with `NotAPath`; text it can only *translate*
>   (through `Tm`/`Td`, `G029`), never rotate or scale.
>
> So each object's operator run is wrapped in `q <cm> … Q`. That never looks at
> an operand, and is therefore **kind-agnostic by construction** — your own
> argument that *"a placed image and a placed text run are the same shape"*,
> granted by the mechanism rather than by a match arm per kind. Path, text,
> image XObject, form XObject and inline image are all just a byte span with a
> CTM.
>
> #### ★ `matrix` is in PAGE space, and it is NOT what gets emitted
>
> `cm` composes into the CTM in force at that point in the stream (§8.3.4:
> `CTM′ = M × CTM`), which is the object's **user** space. Emitting your matrix
> directly would be correct only where an object's CTM is the identity and
> **silently wrong at every scale or slant the producer left in force** — an
> object moved twice as far as the pointer went, with nothing erroring.
>
> pdfcer emits `X = CTM × M × CTM⁻¹`, per object, from **that object's own**
> captured CTM. A selection spanning two local spaces gets two different `cm`
> operands for one gesture and both land in the same place on the page. **You
> pass page-space; that is the whole contract.**
>
> Use `Matrix::about(pivot)` (`Pass 112.0`) — the pivot is yours to choose, by
> your own request, and pdfcer does not invent one.
>
> #### Two refusals, distinguished because you said they drive different UI
>
> | error | means | UI |
> |---|---|---|
> | `DegenerateCtm` | **this object cannot be transformed at all** (its own CTM is singular) | do not offer a handle |
> | `SingularTransform` | **this drag is degenerate** (the requested matrix maps area to zero) | offer the handle, refuse on release |
>
> ★ **A negative scale is NOT singular.** `scale(-1.0, 1.0)` is a mirror and is
> perfectly invertible, so dragging a grip through the *opposite* edge is an
> ordinary transform. Only exactly zero is degenerate — which a
> commit-on-release gesture makes nearly unreachable, so the default costs a
> well-behaved shell nothing.
>
> #### Both options ship, per the operator's own ruling (`R206`)
>
> He answered both of my design questions before you read them: *"make things
> work both ways as options. default it to your best guess as to what would be
> normally expected."*
>
> | question | **default** | option |
> |---|---|---|
> | mixed selection | **transform whole**, one command, one undo | `MixedSelection::RefuseHeterogeneous` |
> | singular matrix | **refuse by name** | `SingularPolicy::Clamp { min }` — clamps and discloses |
>
> `R168` is unaffected: if an object in the selection cannot be transformed at
> all, the whole call refuses with a stated reason rather than transforming the
> part that qualified.
>
> #### `TransformOutcome`
>
> | field | meaning |
> |---|---|
> | `objects_transformed: u64` | **not necessarily your index count** — duplicates, and an object whose span is contained inside another selected object's, are collapsed, because wrapping a contained span twice applies the transform to those marks twice |
> | `clamped: bool` | a singular transform was clamped rather than applied; the selection is not the size the gesture asked for |
> | `disclosures: Vec<String>` | as everywhere |
> | `stroke_width_changed: Vec<usize>` | your indices whose line weight could not be kept under `scale_stroke_width: false` (they scaled anyway); always empty at the default. `FormSurgeryOutcome` carries the same field for the in-form transform verbs, in leaf indices |
>
> #### Keeping the line weight (`G344`)
>
> `TransformOptions::default().with_scale_stroke_width(false)` resizes the
> geometry and leaves each stroked path's `w` and dash at their drawn size.
> The default stays `true` (the `q <cm> … Q` wrap above, stroke scales with
> the shape). With `false`, a stroked path whose local matrix changes some
> length has its construction operands rewritten instead of wrapped — an `re`
> under a rotation or shear becomes `m l l l h` (§8.5.2.1). A pure rotation,
> mirror or move changes no length and keeps the wrap. What cannot be
> rewritten still wraps and is listed in `stroke_width_changed`, with one
> disclosure: a form XObject, and a path whose run holds another operator.
> Text stroke modes are not checked. Applies to all five transform verbs and
> the preview. CLI: `pdfcer object-transform --keep-line-weight`.
>
> #### The preflight you asked for three times
>
> `transform_preview` is `&self`, side-effect-free, and **shares one body with
> the verb** — so `preview(..).is_ok()` *is* the predicate, and a preview that
> says yes where the call then refuses is not a reachable state. Four cases
> (good transform, singular, stale index, refused mixed selection) are pinned
> equal by a test, because "they agree on the happy path" is what a second
> implementation would also manage.
>
> CLI equivalent: `pdfcer object-transform --objects 3,4,7 --scale 1.5
> --rotate 15 --translate 10,0 [--pivot X,Y] [--preview]`.
>
> #### `transform_objects_each` — each object by its OWN matrix
>
> ```rust
> session.transform_objects_each(page, &[(3, m3), (4, m4)], TransformOptions::default())
>     -> Result<TransformOutcome, EditError>
> ```
>
> For a gesture where every object gets a different matrix — arrange on a
> circle and turn each to its tangent, per-object rotate about its own centre.
> Same mechanism as `transform_objects` (one `q <cm> … Q` per object, the
> emitted `cm` built from that object's own CTM, matrices in PAGE space), and
> **one undo entry, all-or-nothing**. Where it differs:
>
> - **An object named twice refuses** with
>   `VectorEditError::DuplicateObjectInMove { index }` (the page index) —
>   two matrices for one object have no single meaning.
> - **A contained or overlapping span refuses** with `OverlappingObjectSpans`,
>   where `transform_objects` collapses it: under one shared matrix the outer
>   wrap already carries the inner object, under two it would apply both.
> - `options.singular` applies to each matrix; a clamp is disclosed once.
>   `options.mixed` judges the whole selection.
> - An empty list changes nothing and records no undo entry.
> - **Indices are stable across it** (a wrap adds operators around an
>   object, never between two objects' runs).
>
> The planner is `vector::plan_transform_each(content, &[(&obj, m)], options)`;
> it names a repeat by its **list position**. CLI:
> `pdfcer object-transform-each IN --page N --transform INDEX,A,B,C,D,E,F …`.

> ### ★★ The object clipboard — and the half of it that is NOT `import_object`
>
> ```rust
> session.copy_objects(page, &[3, 4, 7])      -> Result<ObjectClip, EditError>   // &self
> session.cut_objects(page, &[3, 4, 7])       -> Result<ObjectClip, EditError>   // ONE undo entry
> session.paste_objects(page, &clip, at)      -> Result<PasteOutcome, EditError>
> session.paste_objects_on_layer(page, &clip, at, layer: Option<ObjId>) -> Result<PasteOutcome, EditError>
> session.paste_preview(page, &clip, at)      -> Result<PasteOutcome, EditError> // &self
>
> clip.to_bytes()                             -> Vec<u8>
> ObjectClip::from_bytes(&bytes)              -> Result<ObjectClip, ClipError>
> ```
>
> **Your reading of `import_object` was right, and it is the smaller half.**
> That function copies *indirect objects*. A page's content objects are **byte
> ranges inside a content stream**, and the operators in those bytes name their
> resources **by page-local name** — `/F1 12 Tf`, `/Im1 Do`.
>
> **On the destination page, `/F1` is a different font.** Pasting the bytes
> verbatim draws the right shapes in the wrong typeface, or draws nothing, and
> **neither failure errors.** So copy records which names each item consumes
> and carries the objects behind them; paste re-binds every one to a fresh
> `pdfceP*` name on the destination page and rewrites the names inside the
> copied bytes. That is the part you would have had to build, and it is done.
>
> #### The clip owns its resources
>
> `ObjectClip` carries the transitive closure of everything its items
> reference, **by value**, with stream payloads owned as bytes rather than as
> spans into a document that may already be closed. So:
>
> - **copy → close the source → paste** works;
> - **cross-document paste is the same code path** as same-document paste —
>   there is no source to consult at paste time, so there is no case to
>   special-case;
> - **`to_bytes` was a serialisation problem, not a design one**, which is why
>   it shipped in the same session.
>
> #### Placement
>
> `paste_objects` takes `at`, a **page-space** matrix — the same contract
> `transform_objects` takes.
> `Matrix::IDENTITY` is paste-in-place, `Matrix::translate` is
> paste-with-offset, `Matrix::about` gives paste-scaled and paste-rotated. One
> verb, four gestures.
>
> `PasteOutcome::bbox` is what you draw your paste outline from — it maps **all
> four corners**, so it is right under a rotation and not only under a
> translation. Ask `paste_preview` for it before committing.
>
> #### `PasteOutcome`
>
> | field | meaning |
> |---|---|
> | `objects_pasted: u64` | how many arrived |
> | `resources_added: u64` | how many `/Resources` bindings the page gained — **worth showing somewhere**: every paste adds fresh entries, so a shell that pastes the same clip forty times and wonders why the file grew has the answer here |
> | `bbox` | page-space bounds after `at` |
> | `replies_unthreaded: u64` | pasted replies whose `/IRT` link was not carried (below) |
> | `dropped_keys: BTreeMap<String, u64>` | source-bound keys the pasted annotations lost, by key name (`StructParent`, `Popup`, `IRT`), with how many lost each. Non-zero `StructParent` or `Popup` adds a disclosure; `IRT` is disclosed through `replies_unthreaded` |
> | `disclosures` | as everywhere; empty for an ordinary paste |
>
> #### Cut is one undo entry, and the ORDER is load-bearing
>
> You asked for exactly this: *"otherwise Ctrl+X then Ctrl+Z gives the operator
> their objects back but leaves the clipboard changed, or takes two presses."*
> `copy_objects` is `&self` and commits nothing, so only the deletion reaches
> the undo stack.
>
> **Copy runs first**, deliberately: a selection that cannot be copied is
> refused with **nothing deleted**. Reversed, a cut whose copy half failed
> would take the objects away with nothing on the clipboard — the one outcome
> the operator cannot recover from by pasting.
>
> **pdfcer holds no clipboard state.** `cut_objects` *returns* the clip. If you
> want Ctrl+Z to restore the previous clip contents, you are holding the only
> stack that could.
>
> #### Serialisation, and the refusals on the way back in
>
> `to_bytes` writes a magic-prefixed, versioned, length-prefixed payload.
> Numbers are **bit-exact** — a matrix that changed in the last place on every
> copy/paste cycle would drift a shape visibly after enough of them. Object
> values go through the crate's own writer and come back through its own
> parser, so the COS grammar has one implementation per side.
>
> `from_bytes` refuses, by name: `ClipError::NotAClip` (checked **before** any
> length prefix is read, so an unrelated payload from the OS clipboard is
> refused with a sentence), `Truncated`, `NewerFormat`. A truncation sweep over
> **every** prefix length is pinned by a test.
>
> #### ★ Annotations are on the clipboard too (`Pass 120.4`) — a SECOND address space
>
> ```rust
> session.copy_annotations(page, &[0, 2])            // /Annots order
> session.copy_selection(page, &[3, 4], &[0, 2])     // both, one gesture
> ```
>
> `copy_annotations` takes the `/Annots` numbering; `copy_selection` takes
> both lists at once and is the verb to call when a marquee caught content and
> a comment, which on a marked-up drawing is the ordinary case.
>
> **Two index lists, not one, because they are genuinely different
> numberings.** An annotation is not content, so it has no paint-order index.
> Merging them into a tagged list would put you in the business of remembering
> which numbering a given index came from; this signature makes that mistake
> impossible.
>
> Every annotation but a ce dimension travels **raw**
> (`ClipAnnotation::Raw`): its dictionary and closure, cloned and patched for
> its new place (decision 228), so every key arrives, including ones pdfcer
> does not model (`/CA`, `/T`, `/Subj`, `/IT`, private keys, a foreign `/AP`).
> Only the source-bound keys are dropped and counted (`dropped_keys`,
> `disclosures`). A ce dimension travels through its `DimensionKind` **plus
> its group's name and unit**, so the destination re-registers the sidecar and
> a pasted ce dimension keeps measuring the thing it measured at home. A
> `GroupId` means nothing in another document; the group is matched **by
> name**, and created if absent.
>
> | kind | what happens |
> |---|---|
> | markup (`Square`, `Circle`, `Line`, `Ink`, `Polygon`, `Cloud`, `PolyLine`, text markup) | pasted raw; `/AP` kept byte-for-byte under a translation, redrawn from the geometry under a rotation or scale (disclosed, `REDREW`); the redraw writes back no key the source lacked (`/BS`, `/BM`, `/C`, `/LE` stay absent), and a scale patches the border width where the source holds it (`/BS /W`, else `/Border`), adding `/BS` only when neither does (disclosed, `ADDED`); one undo entry |
> | any other annotation pdfcer does not refuse | pasted raw; under a rotation or scale it is moved, not transformed, and that is disclosed |
> | **ce dimension** | pasted, with its group |
> | **widget**, pop-up, pending redaction | **refused by name, with the reason** — a widget carries an `/AcroForm` field registration, and a *renamed* field is a **different field**: any script, calculation order or parent-child relationship naming the old one breaks silently. That is a decision about your form, not a copy |
>
> `PasteOutcome::annotations_pasted` counts only the ones that landed, so it
> disagreeing with `clip.annotation_count()` **is** the signal that something
> was refused. The refusal text is in `disclosures`.
>
> **A rotated `Square` or `Circle` ENCLOSES rather than refusing, and says
> so.** `/Rect` is axis-aligned by definition (§12.5.2), so a rotated
> rectangle has no spelling; enclosing is the only shape the format admits.
> Point-based markup and every ce dimension rotate faithfully.
>
> ★★ **`to_bytes` CARRIES annotations as of `Pass 169.0`** (clip format
> version 2). This paragraph used to say the opposite, and the change is worth
> stating plainly rather than editing away: until then the clip file dropped
> every annotation, `clip.annotations_survive_serialisation()` answered `false`
> whenever the clip held one, and the annotation half of the clipboard was
> reachable **in-process only** — `pdfcer` could never paste an annotation
> of any kind, because the CLI only ever has the file.
>
> `annotations_survive_serialisation()` now answers `true` for every clip. It
> is **kept, not removed**: it is public, a shell may be branching on it, and a
> caller that still checks simply always takes the survives branch. Deleting it
> would be a breaking change made to announce good news.
>
> **What makes it exact.** A raw annotation travels as its own COS
> dictionary and closure, a ce dimension's geometry as `dimension::sidecar`'s
> COS object, both written and read by the same `write_object`/`Parser` pair
> every resource object takes. There is no second byte format.
>
> ★ **A version-1 payload still reads**, carrying its content and no
> annotations, so a clip written by an older build is not refused.
>
> ★★ **THE VERSION IS CONTENT-DEPENDENT, AND A SHELL MUST NOT ASSUME IT IS
> `CLIP_VERSION`.** `ObjectClip::needed_version` returns the *lowest* version
> that fully represents the clip's annotations: `2` for ordinary content,
> `5` (`CLIP_VERSION_PRE_ANCHORS`) when the clip broke a reply link (see
> `replies_unthreaded` below), and `7` (`CLIP_VERSION`, `Pass 781.4`)
> whenever it holds a ce dimension. Versions `3`, `4` and `6` are no longer
> written (`CLIP_VERSION_PRE_MARKUP_CARRY`, `CLIP_VERSION_PRE_REPLY_COUNT`,
> `CLIP_VERSION_PRE_DIMENSION_CARRY` name them).
>
> ★ **A ce dimension clip from a build before `7` is REFUSED on paste**
> (`ClipError::Content`, text ending *"copy it again with this build"*): it
> carried the measurement but not the annotation's other keys, so pasting it
> would silently lose them. Surface the error; there is nothing to retry.
>
> `ClipAnnotation::Dimension` carries the model (`group_name`, `format`,
> `scale`, `standard`, **`group_style`**, `style`, `kind`, `label_override`,
> `source`, `anchors`) AND **`raw: Box<RawAnnotation>`**, the annotation's
> own dictionary and closure stripped as `ClipAnnotation::Raw` is. Paste
> re-registers the sidecar from the model, then plants every carried key
> (flags, `/T`, private keys…) over what it authored, regenerating `/NM` and
> dropping `/Popup`, `/IRT` and `/StructParent`. **The carried `/AP` is kept
> byte-for-byte** when the placement is a translation and the destination
> group's scale, format, standard and style equal the copied ones; otherwise
> it is redrawn from the model and a `paste:` disclosure containing
> *"REDREW"* is pushed. Either way the paste is ONE undo entry. The variant
> is `#[non_exhaustive]`-constructed only by core; match it with `..`.
> Anchors (`source`, `anchors`): on paste an anchor whose target was in the
> same clip is re-pointed at the pasted copy; one whose target was not is
> dropped, its ce dimension listed `detached` in `last_anchor_resolutions()`
> and a `paste:` disclosure pushed. An anchored paste is ONE undo entry. The
> copy verb sets the version; the reason is the
> operator's: he runs two builds side by side out of two folders and copies in
> one to paste in the other, so writing the newest version unconditionally
> would break every paste between them to protect a field most clips do not
> have.
>
> **A clip holding the retired modelled-markup form (tag 0) is refused**
> with `ClipError::Content` naming the remedy (copy it again with this
> build): its length cannot be skipped, so reading on would mis-parse every
> annotation after it.
>
> The general rule for anything appended here: **a positional field is not a
> droppable key.** A reader that misses an optional dictionary key still knows
> where it is; a reader that takes, or fails to take, a positional object is
> off by one for the rest of the payload. Every append needs a version and a
> gate on both sides, and `tests/clip_version_gating.rs` is the shape of test
> that proves one.
>
> ★★ **A ce dimension carries its group's SCALE, number format and drafting
> standard, and its own style overrides** (`Pass 173.1`).
>
> This paragraph used to say the opposite, and the change is the whole point
> of that Pass: a ce dimension's label is **derived** from its group's scale,
> so landing in a freshly created uncalibrated group **changed the number on
> the page** — nothing erroring, nothing marked, the drawing simply saying
> something else. That is the worst shape a defect can take in a measuring
> tool, and it was the unmet half of `Pass 120.5`'s acceptance criteria.
>
> **The group is matched by NAME.** When the destination has no group of that
> name, one is created carrying the clip's scale, format and standard. When it
> **has** one, the **destination's** settings win and the paste **discloses
> that the label may now read differently** — because adopting the clip's
> scale into an existing group would change the label of every ce dimension
> already in it, objects that were not part of the paste.
>
> The per-ce-dimension style overrides are the bottom tier of the cascade and
> belong to that object alone, so they are applied either way.
>
> #### ★★ Almost every annotation is copyable now (`Pass 170.0`)
>
> `ClipAnnotation` gained a **`Raw`** variant: any annotation with **no
> registration outside the page** travels as its own dictionary plus the
> closure it reaches — appearance streams, action dictionaries, embedded file
> specifications and all. No model, no reader, no per-subtype work.
>
> That is what makes **sticky notes, text boxes and stamps** copyable. pdfcer
> could always *author* those (`TextAnnotSpec`) and had no reader that turned
> one back into a spec, so each was refused. It is also what makes `/Link`,
> `/FileAttachment`, `/Caret`, `/Screen` and every exotic subtype work, and it
> carries the `/CA` opacity, `/T` author, `/Contents` note and `/M` date that
> the model route dropped on the kinds it *did* handle.
>
> **Stripped at copy time**, each because it names something that exists only
> in the source: `/P`, `/Parent`, `/StructParent`, `/NM`, `/Popup`, `/IRT`.
> `/P` and `/Parent` go silently (the paste rebinds `/P`). The other four
> leave a `/Key null` marker in the clip dict, which reads as absent
> (ISO 32000-1 §7.3.7), so the clip format is unchanged; the paste removes
> each marker, counts it into `PasteOutcome::dropped_keys` and, for `/NM`,
> writes a fresh name unique among the destination page's annotations
> (§12.5.2 Table 164: `/NM` identifies an annotation on its page).
>
> **A stripped `/IRT` is counted, not silent** (`Pass 253.4`):
> `ObjectClip::replies_unthreaded: u64` is how many copied annotations were
> replies, and `PasteOutcome::replies_unthreaded` echoes it from both
> `paste_objects` and `paste_preview`. Non-zero adds the disclosure
> `paste: N annotation(s) were replies; the reply link was not carried, so they
> arrive as separate comments`. The link is not remapped, even when the parent
> was copied too. CLI: `object-paste` prints `replies_unthreaded=N` and
> `dropped_keys=Key:N,...` (or `none`).
>
> **Four subtypes are still refused, by policy rather than for want of a
> model** — ask the clip and grey the control rather than letting a paste fail:
>
> | subtype | why |
> |---|---|
> | `/Widget` | has its own clipboard (`copy_field`), which asks the naming question a raw copy would guess at |
> | `/Popup` | not an independent annotation (§12.5.6.14) — it belongs to the comment that opens it and travels with it |
> | `/Redact` | a pending destructive operation, not artwork; pasting one arms a redaction nobody reviewed |
> | a ce dimension whose sidecar record is missing | pasting the outline without the measurement is the silently-wrong outcome (`R204`) |
>
> ★ **A `/Link` is carried, and its destination is checked on paste.** Only a
> `/Dest` or a `/GoTo` action names a target in the source document
> (§12.6.4.2); a `/URI`, `/Launch`, `/GoToR` or JavaScript action is carried
> as is. If a `/Dest` or `/GoTo` target does not resolve in the destination
> document, `/Dest` and `/A` are **dropped and disclosed** — a link that looks clickable and goes nowhere is
> worse than a rectangle that plainly does nothing. Acrobat's own
> cross-document link paste drops the target at an arbitrary place instead.
>
> ★ **A raw annotation is MOVED, never rotated or scaled.** It travels with its
> baked `/AP`, and §12.5.5 maps that appearance's `/BBox` into `/Rect` — so
> changing the rectangle's shape would stretch the artwork rather than
> transform the annotation. Disclosed when the paste matrix asks for more than
> a translation. A modelled markup still re-bakes and rotates faithfully.
>
> #### One more limit, named so you do not find it by pressing
>
> - **A resource that does not resolve on the SOURCE page refuses the copy**,
>   not the paste. That is the earliest point the operator can be told, and
>   their selection is still on screen.
>
> CLI equivalent: `pdfcer object-copy --objects 3,4,7 --clip sel.pdfceclip
> [--cut out.pdf]` then `pdfcer object-paste --clip sel.pdfceclip
> --translate 10,20 -o out.pdf [--preview]`.

#### ★ 1.10.1 Object indices across an edit — which verbs RENUMBER

**All eleven verbs address objects by `decompose_page`'s paint-order index.
An index is a POSITION, not an identity, and a position is only an identity
while nothing moves.** So the question a shell holding a live selection must
be able to answer is: *does my index still name the same object after that
edit?*

There are three possible outcomes and only one of them is dangerous:

| outcome | consequence |
|---|---|
| resolves to the same object | correct |
| resolves to nothing | correct — clear the selection |
| **resolves to a DIFFERENT object** | **the outline redraws around the wrong thing and the next Delete removes it. Nothing errors.** |

**The answer, measured** (`crates/pdfcer-core/tests/object_identity_across_edits.rs`
decomposes, edits, and decomposes again — this is not read off the planners):

| family | mechanism | renumbers? |
|---|---|---|
| `move_object` · `move_objects` · `move_subpath` · `move_node` · `move_nodes` · `move_handle` | rewrites operator **operands** in place | **NO** |
| `move_objects_each` · `move_objects_each_in_form` | rewrites operands for a path or text object; wraps an image in `q <cm> … Q` | **NO** |
| `move_text_run` | rewrites operands, and where there are none to rewrite **inserts** a `Td` | **NO** — measured in `crates/pdfcer-core/tests/text_run_move.rs` |
| `move_text_runs` | the same, over a set; a run displaced only because an earlier run moved is put back | **NO** — measured over every subset in `crates/pdfcer-core/tests/text_run_set_move.rs` |
| `delete_object` · `delete_objects` · `delete_subpath` · `delete_node` · `delete_text_run` | excises byte **spans** | **YES** |

**A move changes numbers inside existing operators**, so no operator is added
or removed, the decomposition walks the same operators in the same order, and
indices are stable. **Build move, resize and node editing on indices — a
selection survives them unchanged.**

★ **`move_text_run` is the one move that can add an operator, and it still
does not renumber.** Where the producer wrote nothing adjustable — a `TD`,
whose second operand *is* the leading, or a bare `T*` — it inserts a `Td`
rather than nudging something that means two things at once. An inserted
positioning operator is not a show operator, so `TextObject::runs` has the
same length in the same order and **run N is still run N**. That is asserted,
not asserted-about: `moving_a_run_renumbers_neither_the_objects_nor_the_runs`
runs against the fixture that takes the insert path, because the fixture that
only rewrites operands could not fail it.

**For the delete family, remap:**

```rust
use pdfcer_vector::remap_index_after_delete;

remap_index_after_delete(0, &[1]) == Some(0)   // below the hole — unmoved
remap_index_after_delete(1, &[1]) == None      // it WAS the hole
remap_index_after_delete(2, &[1]) == Some(1)   // shifted down
remap_index_after_delete(4, &[1, 3]) == Some(2)
```

`None` means *gone*. It never returns a different object's index. `deleted`
need not be sorted, and duplicates are handled — a shell unioning two
overlapping selections would otherwise shift a survivor twice.

**On durable tokens.** `VectorObject` already exposes `tokens() -> TokenRange`
(operator indices — **stable across a move**, since the operator count is
unchanged) and `bytes() -> ByteSpan` (**not** stable: rewriting `10` to `100`
lengthens the operand and shifts everything after it). Neither survives a
delete. A generation-tagged whole-stream handle is *possible* but is not built,
deliberately — given the table above it would buy nothing indices do not
already give for the move family.

**If `reorder` or `paste` are ever added, they must be checked against that
test file and this table extended.** A new verb that renumbers without saying
so re-opens exactly this hazard, silently.

*Raised by the `pdfcer-gui` session, 2026-08-13, which correctly declined to
build move/resize until it was answered. Part 1 covers picking and snapping and
said nothing about identity across edits — this section is that gap closed.*

| I want to… | Call |
|---|---|
| Move one object | `move_object(page_index, object_index, dx, dy)` |
| Delete one object | `delete_object(page_index, object_index)` |
| Move a multi-object selection, ONE undo entry — paths **and text** (`G029`); an image refuses the whole call with `NotAPath { kind: "image", index }`, so grey it with `vector::object_move_refusal(obj, index)` | `move_objects(page_index, object_indices: &[usize], dx, dy)` |
| Move a multi-object selection **each by its own delta** (align, distribute, arrange — `G071`), ONE undo entry, **any kind**: paths and text by operand rewrite, an image by a `q <cm> … Q` wrap. All-or-nothing; returns `move_objects`' disclosures. One object named twice refuses with `VectorEditError::DuplicateObjectInMove { index }` (the page index) | `move_objects_each(page_index, moves: &[(usize, f64, f64)]) -> Result<Vec<String>, EditError>` |
| Transform a selection **each by its own page-space matrix** (arrange on a circle with rotate, per-object turn about its own centre), ONE undo entry, any kind, all-or-nothing. An object named twice refuses with `DuplicateObjectInMove { index }`; a contained/overlapping span with `OverlappingObjectSpans`. See the `transform_objects` section | `transform_objects_each(page_index, transforms: &[(usize, Matrix)], options: TransformOptions) -> Result<TransformOutcome, EditError>` |
| Delete a multi-object selection, ONE undo entry | `delete_objects(page_index, object_indices: &[usize])` |
| Delete one anchor node | `delete_node(page_index, object_index, node_index)` |
| **Add a node** on the segment leaving `node_index`, shape unchanged (`G154`); `t` in (0, 1) is the curve parameter; later nodes renumber up by one | `insert_node(page_index, object_index, node_index, t) -> Result<Vec<String>, EditError>` |
| **Make a node a corner, smooth or symmetric** (`G154`); the anchor stays, only its two handles change | `convert_node(page_index, object_index, node_index, NodeKind) -> Result<Vec<String>, EditError>` |
| **Make the segment leaving a node a line or a curve** (`G154`) | `convert_segment(page_index, object_index, node_index, SegmentKind) -> Result<Vec<String>, EditError>` |
| **Continue an open path** from its first or last node with page-space segments (`Pass 722.0`) | `extend_path(page_index, object_index, node_index, segments: &[Segment]) -> Result<Vec<String>, EditError>` |
| **Open a closed path** at a node, drawing unchanged (`Pass 722.0`) | `open_subpath(page_index, object_index, node_index) -> Result<Vec<String>, EditError>` |
| **Ask whether a node can be continued**, staging nothing (`G295`) | `can_extend_path(page_index, object_index, node_index) -> Result<(), EditError>` |
| **Ask whether a node can be opened**, staging nothing (`G295`) | `can_open_subpath(page_index, object_index, node_index) -> Result<(), EditError>` |
| Delete one subpath | `delete_subpath(page_index, object_index, subpath_index)` |
| Delete one show operator (text run) | `delete_text_run(page_index, object_index, run_index)` |
| Move one subpath | `move_subpath(page_index, object_index, subpath_index, dx, dy)` |
| Move one show operator (text run) | `move_text_run(page_index, object_index, run_index, dx, dy)` |
| Ask whether that move will be refused, and why | `vector::text_run_move_refusal(&TextObject, run_index) -> Option<VectorEditError>` |
| **Fit one show operator to a page width** (through `Tz`, render mode kept, nothing after it moves) | `set_text_run_width(page_index, object_index, run_index, width_pts) -> Result<FormatReport, FormatError>` |
| Ask whether that fit will be refused, and why | `vector::text_run_width_refusal(&TextObject, run_index) -> Option<VectorEditError>` |
| **Merge consecutive show operators into one** (text joined with a separator, first run's state kept, scaled to span the originals by default) | `merge_text_runs(page_index, object_index, runs: &[usize], &MergeOptions) -> Result<MergeReport, FormatError>` |
| Ask whether that merge will be refused on structure alone | `vector::text_merge_refusal(&TextObject, runs) -> Option<VectorEditError>` |
| **Move several show operators as one edit** (a whole line) | `move_text_runs(page_index, object_index, runs: &[usize], dx, dy) -> Vec<String>` |
| Ask whether that set move will be refused, and why | `vector::text_run_move_refusal_of_set(&TextObject, runs) -> Option<VectorEditError>` |
| **Cut one text object into several** | `split_text_object(page_index, object_index, before_runs: &[usize])` |
| Ask where a bulk split would cut, and what was inferred | `text_object_split_plan(page_index, object_index, granularity) -> (Vec<usize>, Vec<String>)` |
| Ask whether one cut will be refused, and why | `vector::text_split_refusal(&ContentStream, &TextObject, index) -> Option<VectorEditError>` |
| Ask, from a session, whether a split will be refused, and why — nothing mutated | `text_object_split_refusal(page_index, object_index, before_runs: &[usize]) -> Result<Option<VectorEditError>, EditError>` |
| Drag one anchor node | `move_node(page_index, object_index, node_index, to: Point)` |
| Drag a multi-node selection, ONE undo entry | `move_nodes(page_index, object_index, moves: &[(usize, Point)])` |
| Drag a Bézier control point | `move_handle(page_index, object_index, node_index, handle: Handle, to: Point)` |

⚠️ **Never loop the singular verbs over a selection.** Indices go stale between
iterations because each call re-splices the content stream, and N calls are N
undo entries. Use `move_objects` / `delete_objects` / `move_nodes`
(`edit.rs`).

#### 1.10.0a From a clicked glyph to a run index — `vector::locate_text_run` (`G037`)

Extraction (`text_extract::PageText`) is what a shell hit-tests, selects and
searches; decomposition (`vector::PageObjects`) is what every text verb above
indexes. They share no index space. **Do not join them yourself** — use:

| Function | Returns |
|---|---|
| `vector::locate_text_run(&PageObjects, &GlyphProvenance) -> Option<TextRunRef>` | the run that shows one glyph |
| `vector::locate_text_runs(&PageObjects, &text_extract::TextRun) -> Vec<TextRunRef>` | the distinct runs behind one extracted run, in glyph order (an extracted run can span several show operators) |

`TextRunRef::Page { object_index, run_index }` feeds `move_text_run`,
`move_text_runs`, `delete_text_run`, `split_text_object`;
`TextRunRef::Form { leaf_index, run_index }` feeds the `*_in_form` verbs.

- **Extract with `ExtractOptions::default().with_provenance(true)`** — glyphs
  carry no provenance otherwise, and every lookup is `None`.
- **Precondition:** both models from the SAME revision — e.g. both from
  `EditSession::view()`, re-read after every edit. Spans from two revisions
  index two different buffers.
- **A form drawn more than once** gives one leaf per `Do`; the glyph's CTM
  picks the placement. If none agrees, `None` — never a guess.
- **`None`** also for a glyph from a buffer the model does not describe (a
  Type 3 glyph procedure, an unreached form) or a stale span. Treat it as
  "not editable here", not as an error.
- Pinned by `crates/pdfcer-core/tests/text_run_locate.rs`: every show operator
  kind, `TJ`, marked content, an inline image between objects, a repeated form,
  and a session view after an edit.
- CLI twin: `pdfcer text-locate FILE --page N --find TEXT` prints, per
  occurrence, the `object=I/run=J` / `leaf=I/run=J` operands in the page's
  text as `extract-text --include-artifacts` prints it — a word drawn by
  several objects lists every piece. Use it as an oracle when a shell's join
  disagrees.

#### ★ 1.10.0 `split_text_object` — when "move this line" names nothing (`Pass 306.0`)

A CAD exporter may put every string on a sheet inside ONE `BT`…`ET`. The
operator's SolidWorks drawing does: its whole set of dimension labels is one
text object placed by a single absolute `Tm` and then a chain of ~236 relative
`Td` steps, and its general notes are a second such object. Two consequences,
and a shell meets both immediately:

* **A line is not addressable.** The object is the whole sheet; a run is one
  show operator. Between them there is no handle, so the gesture a title block
  invites — *drag this line* — resolves to nothing callable.
* **Neighbours are coupled.** `Td` translates the LINE matrix, so a verb that
  adjusts one step perturbs every step after it. `move_text_run` compensates
  the successor for exactly this reason and refuses outright when the successor
  has no position of its own.

`split_text_object` removes the coupling rather than compensating for it. After
a split each piece is an ordinary text object: `move_objects` it, recolour it,
delete it, or reflow it — and reflow in particular was *blocked* on this, since
`reflow_block` refuses a block that shares a `BT`…`ET` with other content.

**Mechanism:** `ET BT <the run's own six-coefficient Tm>` is inserted before
each named run and **nothing else changes**. Correct because `BT` resets only
`Tm`/`Tlm` (§9.4.1 Table 107) — and an `Explicit` run was placed by an operator
that sets those two equal (Table 108) — while `Tf`, `Tc`, `Tw`, `Tz`, `TL`,
`Ts`, `Tr`, colour and the CTM are graphics state `ET`/`BT` do not touch
(§9.3). No preamble, no restore.

**Choosing the cuts.** `text_object_split_plan` returns them for
`SplitGranularity::Run` (one object per show operator) or
`SplitGranularity::Line` (a new object wherever the baseline changes between
consecutive operators, in stream order, **or** clear space separates them —
more than one line height of gap, or a jump back of more than half a line
height, so a BOM row splits into its cells and zone letters split apart).
For other thresholds, `vector::edit::text_object_line_split_points(obj,
LineSplitOptions)` returns the same cuts with the caller's `max_gap` /
`max_backward` (in line heights), and `text_runs_share_a_line(obj, i, opts)`
answers for one pair. The gap test is skipped for `TextBoundsBasis::EmBox`
objects. `Line` is an **inference** — an
untagged stream does not record where its lines are (§14.8) — so the plan call
returns the disclosure sentence with it. A shell with its own selection skips
the plan and passes run indices straight to `split_text_object`.

**★ Indices after `object_index` SHIFT.** A split at `n` points leaves the
original at `object_index`, puts the new pieces at `object_index + 1 ..=
object_index + n`, and renumbers every later object on the page by `+n`. Unlike
a delete there is no `remap` helper, because the arithmetic is unconditional:
any index `> object_index` gains `n`. Re-resolve a held selection across the
call.

**Refusals**, all before any mutation and each naming its own reason:
`SplitAtObjectStart` (a cut before run 0 divides nothing),
`SplitRunInheritsPosition` (§9.4.2 — the run has no origin to restate),
`SplitAtLineShowOperator` (`'`/`"` move then show, so an injected `Tm` would
move twice), `SplitInsideMarkedContent` (§14.6 — `BDC … ET BT … EMC` overlaps
rather than nests), `TextRunOutOfRange`, `EmptySplit`. One bad index refuses
the **whole** list, not the good half of it.

**The rendering is preserved bit for bit.** The injected `Tm` is the relative
chain summed in `f64`, and `pdfcer-render` composes `Tm`/`Tlm` and reads their
operands in `f64`, so both land on the same position (measured: seven cuts into
a 237-run SolidWorks label object, 0 pixels differing at 1×/2×/4×).

#### ★★★ 1.10.1 Editing INSIDE a form XObject — `Pass 188.0`

Every verb above addresses an index into `PageObjects::objects`. **A leaf — an
object drawn inside a form XObject — has no such index**, and that is
deliberate: leaves are kept out of that list so the page-surgery verbs cannot
apply a form-relative token range to the page's stream and corrupt it silently.

Until this Pass the consequence was that **nothing inside a form could be
edited at all**. `pdfcer-gui` measured what that costs on real drawings: a
print-conformance composite has 28 page objects and **242 leaves**; a CAD
drawing has 129,758 and **10,256**; a 36-sheet SolidWorks set has 5,903 and
**none**. On two of three fixtures almost nothing visible was node-editable,
and on the operator's own drawings everything was — which is why this had never
been reported as a defect.

These verbs are addressed by an index into `PageObjects::leaves`:

| I want to… | Call |
|---|---|
| Drag one node inside a form | `move_node_in_form(page_index, leaf_index, node_index, to: Point)` |
| Drag several, ONE undo entry | `move_nodes_in_form(page_index, leaf_index, moves: &[(usize, Point)])` |
| Drag a Bézier handle | `move_handle_in_form(page_index, leaf_index, node_index, handle, to: Point)` |
| Move one subpath | `move_subpath_in_form(page_index, leaf_index, subpath_index, dx, dy)` |
| Move whole objects | `move_objects_in_form(page_index, leaf_indices: &[usize], dx, dy)` |
| Move whole objects, **each by its own delta**, any kind (`G071`) | `move_objects_each_in_form(page_index, moves: &[(leaf_index, dx, dy)]) -> Result<FormSurgeryOutcome, EditError>` |
| **Move one show operator (text run)** | `move_text_run_in_form(page_index, leaf_index, run_index, dx, dy)` |
| **Move several show operators as one edit** | `move_text_runs_in_form(page_index, leaf_index, runs: &[usize], dx, dy)` |
| Delete objects | `delete_objects_in_form(page_index, leaf_indices: &[usize])` |
| **Delete one subpath** | `delete_subpath_in_form(page_index, leaf_index, subpath_index)` |
| **Delete one anchor node** | `delete_node_in_form(page_index, leaf_index, node_index)` |
| **Add a node** (`G154`) | `insert_node_in_form(page_index, leaf_index, node_index, t) -> Result<FormSurgeryOutcome, EditError>` |
| **Make a node corner / smooth / symmetric** (`G154`) | `convert_node_in_form(page_index, leaf_index, node_index, NodeKind) -> Result<FormSurgeryOutcome, EditError>` |
| **Make a segment a line or a curve** (`G154`) | `convert_segment_in_form(page_index, leaf_index, node_index, SegmentKind) -> Result<FormSurgeryOutcome, EditError>` |
| **Continue an open path** (`Pass 722.0`) | `extend_path_in_form(page_index, leaf_index, node_index, segments: &[Segment]) -> Result<FormSurgeryOutcome, EditError>` |
| **Open a closed path** (`Pass 722.0`) | `open_subpath_in_form(page_index, leaf_index, node_index) -> Result<FormSurgeryOutcome, EditError>` |
| **Ask whether a node can be continued** (`G295`) | `can_extend_path_in_form(page_index, leaf_index, node_index) -> Result<(), EditError>` |
| **Ask whether a node can be opened** (`G295`) | `can_open_subpath_in_form(page_index, leaf_index, node_index) -> Result<(), EditError>` |
| **Delete one show operator (text run)** | `delete_text_run_in_form(page_index, leaf_index, run_index)` |
| **Fit one show operator to a width** (`G158`) | `set_text_run_width_in_form(page_index, leaf_index, run_index, width_pts) -> Result<FormTextOutcome<FormatReport>, FormatError>` |
| **Merge consecutive show operators** (`G158`) | `merge_text_runs_in_form(page_index, leaf_index, runs: &[usize], &MergeOptions) -> Result<FormTextOutcome<MergeReport>, FormatError>` |
| **Cut one text object into several** (`G158`) | `split_text_object_in_form(page_index, leaf_index, before_runs: &[usize]) -> Result<FormSurgeryOutcome, EditError>` |
| **Ask where a split would cut, and what was inferred** (`G175`) | `text_object_split_plan_in_form(page_index, leaf_index, granularity) -> Result<(Vec<usize>, Vec<String>), EditError>` |

**Node shape (`G154`).** Node numbering is `delete_node`'s and `move_node`'s
(decomposition order across subpaths). `insert_node` splits the segment by de
Casteljau at `t` (a line at the point `t` of the way along), so the drawing is
unchanged; the new node is `node_index + 1`. `convert_node`: `Corner` collapses
both handles onto the anchor (the original `c` is respelled `v`/`y` where a
handle now equals its end point); `Smooth` makes the two handles collinear
through the anchor, each keeping its length, and beside a straight side aligns
the curve's handle with the line; `Symmetric` also equalises their lengths
(the mean). A straight side that must become a curve for this is promoted to a
straight-looking cubic (handles at thirds), and that is disclosed.
`convert_segment(.., Curve)` is that same promotion; `Line` drops a curve's
handles. Every verb returns disclosures (the form twins in
`FormSurgeryOutcome::disclosures`): a `re` rewritten as `m l l l h`, a line
promoted to a curve, a clipping path whose region changes. Converting the
closing edge of a closed subpath to a curve inserts a `c` before its `h`.
Enums `vector::NodeKind { Corner, Smooth, Symmetric }` and
`vector::SegmentKind { Line, Curve }` are `#[non_exhaustive]`. Pure planners:
`vector::plan_insert_node`, `plan_convert_node`, `plan_convert_segment`
(`&ContentStream, &PathObject, ..) -> Result<PlannedEdit, VectorEditError>`).
Refusals (`VectorEditError`, new): `InvalidSegmentParameter` (`t` not strictly
inside (0, 1) or not finite), `NoSegmentHere { index }` (the last node of an
open subpath), `NodeHasOneSide { index }` (smooth/symmetric at an open end);
plus the existing `NodeOutOfRange`, `NotAPath`, `ObjectOutOfRange`. Undo kinds
`CommandKind::InsertNode`, `ConvertNode`, `ConvertSegment`, one entry each.
CLI: `pdfcer node-insert IN (--object I | --leaf L) --node N --at T -o OUT`,
`node-convert .. --kind corner|smooth|symmetric`, `segment-convert .. --to
line|curve`; stdout `<cmd> IN page P object=I|leaf=L node=N at=T|kind=K|to=K
mode=M -> OUT; changed= objects= appended= out_bytes= undo_verified=
undo_identical=`; disclosures and a form's reach on stderr.

**Continue and open a path (`Pass 722.0`).** Same node numbering.
`extend_path` draws `segments` (`vector::Segment::Line { to }` /
`Cubic { c1, c2, to }`, in order, **page space** on both routes) onward from
`node_index`, which must be the first or last node of an **open** subpath.
From the last node the new operators are inserted after it and nothing else
in the stream changes. From the first node only the subpath's `m` is
rewritten: it moves to the last segment's end and the new segments are written
back toward the old first node (a cubic's `c1` and `c2` swap on the way), so
the far end becomes node 0 of the subpath and every node from `node_index` on
renumbers up by `segments.len()`. `open_subpath` opens a closed subpath at
`node_index` with every edge still drawn, so fill and clip are unchanged: the
node becomes both ends, and the subpath gains one node unless its last node
already sat on its first. At the first node only the `h` is rewritten (to an
explicit `l`); elsewhere the subpath is rewritten starting at that node, later
nodes of the subpath renumbering by rotation. A `re` is rewritten as lines
(disclosed); a closing paint operator on the last subpath (`s`, `b`, `b*`)
becomes `S`, `B`, `B*`; a following subpath that started implicitly at the
`h` gets an explicit `m`. Refusals (`VectorEditError`, new): `NoSegmentsGiven`,
`NonFinitePoint`, `SubpathClosed { index }` (extend on a closed subpath: open
it first), `NotAnEndNode { index }`, `SubpathAlreadyOpen { index }`,
`SubpathStartsImplicitly { index }` (the edit must rewrite an `m` the subpath
does not have). Pure planners `vector::plan_extend_path(&ContentStream,
&PathObject, node_index, &[Segment])` and `plan_open_subpath(.., node_index)`.
Undo kinds `CommandKind::ExtendPath`, `OpenSubpath`, one entry each. CLI:
`pdfcer path-extend IN (--object I | --leaf L) --node N --to X,Y|X1,Y1,X2,Y2,X,Y
[--to ..] -o OUT` and `path-open IN (--object I | --leaf L) --node N -o OUT`;
stdout as above with `segments=COUNT` / `opened=1` in the detail position.
Not shipped: joining two open ends, and closing an open path.

**Preflight (`G295`).** `can_extend_path` / `can_open_subpath` and their
`_in_form` twins answer, for one node, with exactly the refusal the verb
would return (`SubpathClosed`, `NotAnEndNode`, `SubpathAlreadyOpen`,
`SubpathStartsImplicitly`, `NodeOutOfRange`, `ObjectOutOfRange`,
`NotAPath`, the page, encryption and certification guards,
`FormLeafOutOfRange`), or `Ok(())`. They stage nothing and push no undo
entry. `can_extend_path` never returns `NoSegmentsGiven` or
`NonFinitePoint`: those are about the run of points, which a preflight
does not have. A per-press question, not a per-frame one: each call reads
the page's memoised decomposition, so it costs what `page_objects` costs.

The width and merge twins return the page verb's report inside
`FormTextOutcome<R> { report, form, invocations, pages }` (`#[non_exhaustive]`)
and keep the page verb's `FormatError`, which gains
`FormatError::FormLeafOutOfRange { index, count }`. `width_pts` is page points
at THIS placement; every other placement scales by the same `Tz`. Undo kinds:
`FormatText`, `MergeTextRuns`, `SplitTextObject`. Refusals are the page
verbs', checked before anything changes. A text edit through `format_text`
with `EditTarget::Form` now records `CommandKind::FormatText` (it recorded
`EditText`). `text_object_split_plan_in_form` is `text_object_split_plan` for
a leaf: the same cuts and the same disclosures, including the line-inference
sentence for `SplitGranularity::Line`. Show those disclosures, and feed the
cuts to `split_text_object_in_form`. CLI: `--leaf N` on `text-run-width`, `text-run-merge` and
`text-object-split` (the last needs `--before`).

★★ **The bottom four arrived together (`G017`), and the reason is the shape of
what was missing.** The original six were *five moves plus one whole-object
delete*, so inside a form the Part and Node rungs could **move and not
delete**, while the same rungs on page content could do both — and text had
neither half. An asymmetry in one direction is a gap; an asymmetry that runs
the opposite way inside a different container is a trap, because the operator
learns a rule on page content and it stops being true the moment the same
content is inside a title block.

⚠ **On a SolidWorks set the title block IS a form**, drawn on every sheet, so
this is not an edge of the API — it is where most of a drawing's text lives.

The rest return `FormSurgeryOutcome` rather than `Vec<String>`, because there is
one more thing to say — see below.

**Coordinates stay in PAGE space.** `to`, `dx` and `dy` mean exactly what they
mean for the page verbs. The conversion into the form's own space happens
inside, from `FormLeaf::placement` — the CTM in force at the form's `Do`,
composed with its `/Matrix` and with every enclosing form's placement. Do not
pre-convert.

**`FormLeaf` gained two fields** that a shell may find useful and that the
verbs depend on: `placement` (above) and `form_object_index` (the object's
index in its own form's decomposition, which is **not** derivable from the
leaf's position in `leaves` once nesting is involved).

**`FormLeaf::is_editable()` changed meaning.** It was a hard `false` — *"editing
through the recursion is not built"*. It is built, so it now answers about the
**object**: `true` for a path, `false` for anything with no node, handle or
subpath to drag. `pdfcer-gui` asked to be able to *"ask YOUR predicate instead of
our proxy for it"*; this is it. A shell that greys out a node handle on `false`
is still right; one that greys out the whole container is now wrong. (Text
inside a form has been editable since `Pass 119.0` via `edit_text` with
`EditTarget::Form`.)

##### ★★ The write semantics: decision 076, and it did not need a new ruling

A form XObject has **one set of bytes**, and §8.10.1 explicitly allows it to be
drawn many times — naming CAD output as its own illustration. So an edit inside
one **changes every place that form appears, on every page.** pdfcer cannot
prevent that structurally: there is one stream object to write.

`pdfcer-gui` asked which of two contracts we wanted — require `unshare_form`
first, or edit in place with a disclosure — and said *"what we cannot do is
guess."* It does not need a new ruling: **decision 076 already decided exactly
this for text editing inside a form**, and the argument does not change because
the operand is a node instead of a glyph. **Edit in place, disclose, with
`unshare_form` as the option rather than the precondition.** Two reasons that
answer carries over rather than being re-opened:

- **One rule per container beats two.** Under require-unshare-first, editing a
  word in a title block would change all twelve sheets and dragging a line two
  pixels would refuse until the operator ran a structural command.
- **Refusing is not neutral.** `unshare_form` rewrites the document's structure
  as a precondition of a drag. Project rule 3 exists to stop pdfcer
  restructuring a file as a side effect of an edit; making that restructure
  *mandatory* is the same thing with a confirmation step.

##### The disclosure is DATA, not prose — read `invocations` and `pages`

`FormSurgeryOutcome::invocations` is how many `Do`s of that form the document
contains; `pages` is across how many pages they fall. They are reported
separately because they answer different operator questions: a title block on
each of twelve sheets is **12 / 12** (*"you changed every sheet"*), and a hatch
pattern drawn forty times on one sheet is **40 / 1** (*"you changed one sheet
forty times over"*), which is not alarming.

They are deliberately **not** pushed onto `disclosures` as a sentence. An
earlier cut did both and the CLI printed the reach twice; more importantly, a
sentence generated in the core could never have become `pdfcer-gui`'s one-click
offer — *"this drawing is used on 12 pages; make this page's copy separate?"* —
which is the good outcome and is available precisely **because** the unshare is
not compulsory. `disclosures` carries the planner's own notes (a rectangle
rewritten as four lines, and so on) and nothing else.

Per project rule 4 the edit is not gated on that offer and the drawn result is
not marked: the disclosure lives off-canvas and Save is the commit point.

##### Two refusals

- `EditError::FormLeafOutOfRange { index, count }` — counts **leaves**, not
  page objects. Named separately from `ObjectOutOfRange` because a shell told
  "object 4 of 28" after asking about leaf 4 of 242 would look for the wrong
  bug.
- `EditError::FormLeafSelectionSpansForms { first, other }` — a multi-leaf
  selection must be confined to **one invocation of one form**. ★ Requiring the
  same *form* is not enough: two invocations produce leaves that name the same
  form with different placements, and their `form_object_index` values
  **collide** (leaf 0 of the first and leaf 3 of the second can be the same
  bytes). Accepting such a selection would ask to move one object twice,
  through two different matrices.
- `EditError::FormInheritsResources { form }` — opacity asked of paths in a
  form with no `/Resources` of its own (`set_object_stroke_style_in_form`).

##### ⚠️ `EditSession::page_objects` had NO leaves until this Pass

Worth its own warning because the row above recommends that method. It claimed
to return *"the same model `vector::decompose_page` returns for
`self.view()`"*. It did not — the descent into forms happens **after**
`decompose_with_fonts` returns, and this cache never ran it. So a shell that
took the advice and the 385 ms → 0 ms win **silently lost its entire
deep-selection model**. Fixed; the memo's key now also tracks every form the
page paints, so an edit to a form invalidates it.

##### CLI

`subpath-move` and `node-move` take `--leaf N` as an alternative to
`--object N`; exactly one is required and passing both is refused by name.
`object-list` prints `leaf` rows carrying `index=`, `in_form_index=`,
`placement=` and a real `editable=` — it was a hard-coded `editable=false`,
which became a false claim in shipped output the day these verbs landed.

### 1.11 Form-field authoring (5) — see also §1.26, the field clipboard

All five return `Result<FieldAuthorOutcome, EditError>` and are **ONE undo
entry** each — field dict + widget + baked `/AP` + page `/Annots` + `/AcroForm
/Fields` registration land together.

| I want to… | Call |
|---|---|
| Add a text field | `add_text_field(&mut self, spec: &NewTextField)` — `.with_appearance(FieldAppearance)` states `/DA` at creation (also on `NewChoiceField`) |
| Add a check box | `add_check_box(&mut self, spec: &NewCheckBox)` |
| Add one member of a radio group | `add_radio_button(&mut self, spec: &NewRadioButton)` — `spec.style: CheckStyle` picks the mark (G115). Default `Circle` is the centre dot and writes no `/MK /CA`; any other style is recorded in `/MK /CA` and survives a resize. |
| Add a push button | `add_push_button(&mut self, spec: &NewPushButton)` |
| Add a list box / combo box | `add_choice_field(&mut self, spec: &NewChoiceField)` |

`FieldAuthorOutcome` (`edit.rs`): `field_id: ObjId`, `merged: bool`,
`disclosures: FieldAuthorDisclosures`. **Read the disclosures** —
`edit.rs` records that a successful push-button creation yields *"the
only creation verb whose successful result is a control that does not work"*
(no action attached).

### 1.12 Form-field structure (7)

| I want to… | Call | Returns |
|---|---|---|
| Delete a whole field | `delete_field(&mut self, fqn: &str) -> Result<FieldDeletion, EditError>` | Every widget + dict + registration + emptied grouping nodes. ⚠️ **Refuses with `FieldObjectIsInPageTree` when the field (or a widget, or an emptied node) is ALSO a page-tree node** (`Pass 185.1`) — a malformed `/AcroForm` can name a `/Page` in its `/Fields`, and deleting it produced a file pdfcer could not reopen. Same guard on `delete_field_group` and `delete_widget`. ⚠️ **That variant's MESSAGE changed at `Pass 191.1`** — it no longer says "a form field", because the guard now protects seven other carriers; `name` carries a phrase such as `the form field "Order.Qty"` or `the outline item`. **No API break; re-read the string if you display it.** §6.8. ★ **`action_targets_orphaned` (`Pass 184.0`) — button actions left naming a field that is gone.** Reset, submit and show/hide targets are fully-qualified **name strings**, so a deletion strands them. **Counted, never repaired**, and the asymmetry with `rename_field` is deliberate: a rename supplies the new name so the rewrite is a substitution, while *"what should this button reset instead?"* has no correct answer. **`census_dangling` cannot see it** — a name is not a reference. JavaScript is not counted, so this is a floor for scripted forms. |
| Preview a grouping-node deletion | `field_group_deletion_preview(&mut self, fqn) -> Result<FieldGroupDeletion, EditError>` | ⚠️ Takes `&mut self` although it writes nothing. |
| Delete a grouping node and its subtree | `delete_field_group(&mut self, fqn) -> Result<FieldGroupDeletion, EditError>` | Refuses a terminal with `NotAGroupingNode` — deliberately **not** redirected to `delete_field`. ★ **`action_targets_orphaned` (`Pass 184.0`) — button actions left naming a field that is gone.** Reset, submit and show/hide targets are fully-qualified **name strings**, so a deletion strands them. **Counted, never repaired**, and the asymmetry with `rename_field` is deliberate: a rename supplies the new name so the rewrite is a substitution, while *"what should this button reset instead?"* has no correct answer. **`census_dangling` cannot see it** — a name is not a reference. JavaScript is not counted, so this is a floor for scripted forms. Matched by **prefix** here, since the node takes its subtree. ⚠️ **`0` on the PREVIEW is *not measured***, not a count of zero. |
| Delete ONE widget of a field | `delete_widget(&mut self, fqn, index: usize) -> Result<FieldDeletion, EditError>` | Siblings survive. `action_targets_orphaned` is **always `0` and that is a fact, not a not-tracked**: the field, its name and every action naming it survive a deleted appearance. |
| Rename a field | `rename_field(&mut self, fqn, new_partial: &str) -> Result<FieldRename, EditError>` | `new_partial` is **one path segment**, never an FQN; a period is refused. ★ **`FieldRename::action_targets_retargeted` (`Pass 184.0`) — a rename REPAIRS the buttons that named the field**, in the **same undoable command**, and this is how many name strings it rewrote. Reset, submit and show/hide targets are fully-qualified **name strings**, so a rename would otherwise leave them pointing at nothing. Counts **name strings**, not buttons. **Descendants included** — renaming `Address` rewrites an action naming `Address.City` — and a same-prefix sibling like `Addressed` is **not** touched. **JavaScript is NOT rewritten** (`R55`), so a form whose logic lives in a script is not fixed by this. ⚠️ **This field replaced `actions_not_retargeted`**, which existed for six hours as a categorical upper bound; the old name will not compile. **`census_dangling` cannot see any of this** — a name string leaves no dangling object reference. |
| Move one widget's `/Rect` | `move_widget(&mut self, fqn, index, dx, dy) -> Result<WidgetMove, EditError>` | **No appearance regeneration** — §12.5.5 step b makes matrix **A** a pure translation. |
| **Move several widgets**, across fields, as ONE undo entry | `move_widgets_each(&mut self, moves: &[(&str, usize, f64, f64)]) -> Result<Vec<WidgetMove>, EditError>` | `Pass 583.0` (`G189`). Each entry `(fqn, index, dx, dy)` goes through `move_widget`; all-or-nothing (the first refusal returns with nothing moved); results in input order. `siblings_left_behind` counts only boxes of the field **not** in this batch, so moving every box of a field together reports none left behind. `CommandKind::MoveWidget`. `SelectionTooLargeForOneUndo` above `MAX_UNDO_DEPTH` entries. |
| **Delete several widgets**, across fields, as ONE undo entry | `delete_widgets(&mut self, boxes: &[(&str, usize)]) -> Result<Vec<FieldDeletion>, EditError>` | `Pass 586.0` (`G192`). Indices are **as the caller selected them**, before any deletion: the verb deletes each field's boxes highest index first, so `delete_widget`'s renumbering never shifts a target. A box named twice is deleted once; one `FieldDeletion` per distinct box, input order; a field's last box takes the field with it. `FieldNotFound` / `WidgetIndexOutOfRange` are checked for every entry before anything is deleted. `CommandKind::DeleteFormField`. |
| **Move a radio button into another radio group** | `move_widget_to_field(&mut self, fqn, index: usize, target_fqn: &str) -> Result<WidgetRegroup, EditError>` | `Pass 582.0` (`G188`), §12.7.4.2.3. ONE undo entry (`CommandKind::MoveWidgetToField`); the widget keeps its object number and its `/Annots` slot. **A taken on-state is renamed on the moved button only** (`Red` → `Red1`): a shared indirect `/AP` sub-dictionary is copied inline first, so the button that stays keeps its state. It shows selected only if the target's `/V` is its state, else `/AS /Off`. A merged widget sheds its field keys (`/T /FT /Ff /V /DV /Opt /TU /TM /MaxLen /Q /DS /RV /TI /I`; `/AA` stays). A merged **target** is split first, as `merge_widget_into_field` does, keeping its page slot. The **source**: if this was its last button it is removed from the form (with any grouping node it empties; `source_removed`, `action_targets_orphaned` as `delete_field`); otherwise, if its `/V` named the moved button's state, it becomes `/V /Off`. **A `target_fqn` naming no field creates it** (`G314`): a new radio group (`/Kids []`, the source's `/Ff`, `/V` the button's state if the source was selected on it, else `/Off`; grouping nodes created as `add_radio_button` does) with this button its only member, still ONE undo entry; `target_created` is set and a disclosure says so. A name under an existing terminal or naming a grouping node refuses (`FormAuthorError` via `EditError`) and writes nothing. `WidgetRegroup { widget, on_state: Option<String>, source_removed, target_created, action_targets_orphaned, disclosures: Vec<String> }` (`#[non_exhaustive]`) — show every disclosure off-canvas. Refusals: `NotARadioGroup { fqn }` for either field, `RadioGroupUsesPositionalOpt` for either, `WidgetAlreadyInField { fqn }` when source and target are one field, plus `deletion_preflight`'s (`FieldNotFound`, `WidgetIndexOutOfRange`, encryption, certification). `rename_field` onto another radio group still refuses with `RenameCollision`: this is the verb for moving a member. CLI: `pdfcer move-widget-to-field IN --name F --index N --into G -o OUT [--mode] [--verify-undo]`. |
| **Give a push button an action** | `set_button_action(&mut self, fqn, action: Option<ButtonAction>) -> Result<ButtonActionChange, EditError>` | ✅ **`ResetForm`** (`Pass 182.0`) **+ `SubmitForm` / `GoToPage` / `Named` / `Uri`** (`Pass 183.0`, second operator ruling the same day). **`/JavaScript` and `/Launch` are refused permanently.** `None` removes any action, including one pdfcer would never author — `ButtonActionChange::replaced` NAMES it, so a form editor knows it destroyed a script. A submit fills `ButtonActionChange::submit` with what the button *would* send — read §1.12b before wiring one. Refuses a non-push-button, a reset/submit target that does not exist, an undecidable destination, a Table 237 flag gate, and a page index past the end — all before writing. |
| **Recolour page objects** | `set_object_paint(&mut self, page, objects, fill: Option<annot_author::Color>, stroke: Option<annot_author::Color>) -> Result<PaintOutcome, EditError>` | **`Pass 219.0`, at pdfcer-gui's request.** The colour is written in the device space it names (`g`/`rg`/`k`, `G`/`RG`/`K`; `Pass 617.4`, G220), so a CMYK or grey path stays in its space; a `vector::Rgb` swatch passes as `rgb.into()`, a Format `NewFill` as `Color::from(&fill)`. CLI `--fill`/`--stroke` take `r,g,b`, `#rrggbb` or `MODEL:comps` (`gray:0.5`, `cmyk:0,1,1,0`). The first colour verb for PAGE CONTENT — every previous one coloured an annotation, a ce dimension, a redaction mark or a text run, so a line or a CAD stroke was movable and deletable but not recolourable. `fill` and `stroke` are INDEPENDENT; `None` leaves that channel alone, and passing neither is a no-op that still reports what it WOULD refuse, so a shell can drive the control's enabled state without making an edit. ★★ **REFUSES a spot ink by name rather than converting it.** An object whose paint is in a space pdfcer does not decode (`/Separation`, `/DeviceN`, `/ICCBased`, `/Indexed`, `/Lab`) is left alone and listed in `PaintOutcome::refused` with its `cs` resource name — writing `DeviceRGB` over a named ink looks right on screen and destroys the printing plate, invisibly. Patterns refuse separately (§8.7.3 — a pattern has no colour at all). Refusal is per CHANNEL: recolouring the fill of an object whose stroke is a spot ink is legitimate and is not blocked. ★ The refusal is DATA, not an error — the call succeeds and reports 'nine of twelve changed'. Implemented by wrapping each object's own bytes in `q <colour> … Q` rather than rewriting the operand it inherits: one `0 0 1 RG` commonly governs every stroke on a sheet, so rewriting it would recolour a thousand objects when the operator selected one. Every other byte stays verbatim. One undoable command. **The READER is `page_objects`** — `PathObject::fill_paint`/`stroke_paint` carry the honest answer including `PathPaint::Other`, so no separate colour reader ships; open the swatch on `PathPaint::rgb()` and show the ink's name when that is `None`. CLI: `pdfcer set-object-paint --objects 0,3 --fill/--stroke` (refusals on stderr). |
| **Set line width, dash, opacity** | `set_object_stroke_style(&mut self, page, objects, &StrokeStyle) -> Result<PaintOutcome, EditError>` | Pass 534.0, pdfcer-gui G143. `StrokeStyle { width, dash: Option<Dash>, stroke_alpha, fill_alpha, units: StrokeUnits }` (plain struct, construct it with `..StrokeStyle::default()`); `None` leaves that parameter alone, a value set REPLACES the one in force (alphas do not multiply). `width` and `Dash { array, phase }` are in `units`: `StrokeUnits::UserSpace` (default) is the path's own user space (§8.4.3.2, §8.4.3.6), the units of `PathObject::line_width`; **`StrokeUnits::Page` is points** (Pass 576.0, pdfcer-gui G174) — each path's lengths are divided by its own `PathObject::stroke_scale()` (sqrt\|det CTM\|) before writing, so ONE call strokes a selection under mixed CTM scales alike; no grouping by scale. A path whose CTM scales its axes differently (`stroke_scale_is_uniform() == false`) gets the geometric mean and `PaintOutcome::disclosures` counts them. Readers in points: `PathObject::line_width_pt()`, `dash_pt()`; `Dash::default()` (empty array) makes the stroke solid. Alphas are `f64` in `0..=1` (§11.6.4.4). Same `q … Q` wrap as `set_object_paint`, so shared operators are never rewritten; the alphas go in ONE new `/ExtGState` (`/CA`, `/ca`) bound in the page's `/Resources` under a free `pdfcerGS<n>` name — a width/dash-only call adds no resource. A `/Resources` shared with other pages gets a disclosure (the entry is inert there). **Images and forms take the opacity only** (Pass 542.0, pdfcer-gui G155): an image or form for which `StrokeStyle::fades(source)` holds is wrapped `q /pdfcerGS<n> gs <Do or inline image> Q` — width and dash are never written to it, so a form's own content does not inherit them. An image reads `fill_alpha` only (§11.6.4.4: `Do` on an image is non-stroking); a form reads either. Read the current values from `ImageObject::fill_alpha`/`stroke_alpha`. Text, and an image or form the style would not change (an image given only width, dash or `stroke_alpha`), land in `PaintOutcome::refused` as `NotAPath`. **Fading again reuses the wrapper** (request X125): an image or form directly inside the engine's own `… /pdfcerGS<n> gs <obj> Q` (that state holding only `/Type`, `/ca`, `/CA`) has the `gs` operand renamed to the new state, never a second `q … Q`; when the state OUTSIDE the wrapper already has the target alphas the `gs` is removed instead, with its `q`/`Q` when they hold nothing else, so 0.5 then 1.0 restores the pre-fade bytes; the `/ExtGState` is allocated only when some object names it. An image or form whose alphas in force already equal the ones set is refused as `PaintRefusalReason::Unchanged` (no command when every target is). The in-form verb and paths still wrap. An empty style is a no-op that still reports refusals. `PaintOutcome::disclosures` carries the page route's notices (shared `/Resources`, stretched paths); the in-form verb puts them on `reach.disclosures`. Errors: `VectorEditError::InvalidStrokeStyle { reason }` (negative/non-finite width, alpha outside 0..=1, negative or all-zero dash, non-finite phase) and `ObjectOutOfRange` — both before anything changes. One undo entry, `CommandKind::SetObjectStrokeStyle`. **The READERS are on `PathObject`**: `line_width`, `dash`, `stroke_alpha`, `fill_alpha` — the decomposer tracks `d`, ExtGState `/D`, and clamps `/CA`/`/ca` into 0..=1. CLI: `pdfcer set-object-stroke-style --objects 0,3 --width 2 --dash 3,1 --dash-phase 0 --stroke-alpha 0.5 --fill-alpha 0.5` (`--dash solid` clears; `--points` for `StrokeUnits::Page`). |
| **Recolour paths inside a form XObject** | `set_object_paint_in_form(&mut self, page, leaf_indices: &[usize], fill: Option<annot_author::Color>, stroke: Option<annot_author::Color>) -> Result<FormPaintOutcome, EditError>` | Pass 535.0, pdfcer-gui G142. `set_object_paint` addressed by `PageObjects::leaves` index. The whole selection must lie in one invocation of one form (`FormLeafSelectionSpansForms`, `FormLeafOutOfRange` — before anything changes). Same per-channel refusals as the page verb (`NotAPath`, `Pattern`, `UndecodedColourSpace` with the space name), reported by LEAF index. Edits the form IN PLACE (decision 076): every place it is drawn changes. `FormPaintOutcome { paint: PaintOutcome, reach: Option<FormSurgeryOutcome> }` (`#[non_exhaustive]`); `reach` is `None` when nothing changed, otherwise carries `invocations`/`pages` for the unshare offer (`unshare_form`). One undo entry, `CommandKind::SetObjectPaint`. CLI: `pdfcer set-object-paint --objects 0,1 --leaf --stroke #0000ff`. |
| **Set line width, dash, opacity inside a form XObject** | `set_object_stroke_style_in_form(&mut self, page, leaf_indices: &[usize], &StrokeStyle) -> Result<FormPaintOutcome, EditError>` | Pass 535.0, pdfcer-gui G142. `set_object_stroke_style` by leaf index; addressing, refusals and reach as `set_object_paint_in_form`. Opacity's new `/ExtGState` is bound in the FORM's own `/Resources` (§7.8.3) so every invocation resolves it; a direct `/Resources` is rewritten inside the form dictionary in the same undo step. A form with NO `/Resources` of its own refuses opacity with `EditError::FormInheritsResources { form }` (it borrows each invoker's, so no single binding reaches all of them); width and dash need no resource and still work. Images and nested forms inside the form fade exactly as on the page (opacity only). With `StrokeUnits::Page` the scale is each leaf's PAGE-space CTM (form matrix and placement included), so points mean points on the sheet. One undo entry, `CommandKind::SetObjectStrokeStyle`. CLI: `pdfcer set-object-stroke-style --objects 0 --leaf --width 2 --stroke-alpha 0.5`. |
| **Widen hairlines (preflight fixup)** | `fix_hairlines(&mut self, pages: &[usize], min_width_pt: f64) -> Result<HairlineFixReport, EditError>` | Pass 748.2. Every stroke `preflight::hairlines` finds on `pages` (0-based, duplicates ignored) is set to print exactly `min_width_pt` points on its thinnest axis: `q <min/axis_scale> w … Q` around its own bytes, in the page stream for a page object and in the form's own stream for a form leaf, one form invocation `(form, placement)` at a time. A shared form is edited in place, so it widens everywhere it is drawn; `HairlineFixReport::forms` holds each `FormSurgeryOutcome` (reach). **ONE undo entry for the whole run**, `CommandKind::FixHairlines`. `HairlineFixReport { changed, zero_width, per_page: Vec<(page, n)>, forms, skipped: Vec<(page, reason)>, disclosures }` (`#[non_exhaustive]`, `Default`). **Disclose** every entry off-canvas: it always holds `HAIRLINES_NOT_COVERED` (Type 3 glyphs, tiling patterns, annotation appearances, stroked text are not changed) and, when anything changed, that any pdf dimensions among the strokes now print at the new lineweight. A page with no content is skipped silently; one whose content cannot be read or planned lands in `skipped` and nothing on it changes. Errors before anything changes: `VectorEditError::InvalidStrokeStyle` (minimum not finite and > 0), `PageOutOfRange`, encryption, certification. A second run changes nothing. CLI: `pdfcer fix-hairlines IN [--pages all\|1,3-5] [--min-width 0.25] -o OUT [--mode] [--verify-undo]`. |
| **Bring to front / send to back / forward / backward** | `restack_objects(&mut self, page, objects: &[usize], how: StackMove) -> Result<RestackOutcome, EditError>` | Pass 543.0, pdfcer-gui G157. `StackMove::{Front, Back, Forward, Backward}` (`#[non_exhaustive]`); `Forward`/`Backward` step past the nearest UNSELECTED object whose `page_bbox` overlaps, and leave an object with none where it is. Several objects keep their relative order; a repeated index moves once. Each moved object's bytes are cut and re-spliced as `q [cm] <replayed state> <bytes> Q` rebuilding the state it was painted under (CTM, colours, line/text parameters, its own `gs` ops, §8.4), and the old position gets the state changes those bytes made, so NOTHING ELSE renders differently. A destination under `gs` operations the object never saw gets ONE new `/ExtGState` undoing them — each parameter they set goes back to its value in the shared history, else its page-start value (§8.4.5 Table 57; `/Default` for `BG2`/`UCR2`/`TR2`/`HT`) — bound in the page's `/Resources` under a free `pdfcerRS<n>` name. `RestackOutcome { indices, moved, limited }` (`#[non_exhaustive]`, read-only): `indices[i]` is `objects[i]`'s new index, valid for the NEXT `page_objects`; `moved` the old indices that moved; `limited: Vec<RestackLimit { object, reason }>`. `RestackLimitReason::Scope` — the asked-for position is under a different clip, marked-content section (`/OC` layer, tagged element) or state no wrapper can rebuild (an `/ExtGState` `SM`/`HTO`/`Font` with no earlier value, a soft mask under a different CTM): the object went to the nearest position that can hold it, or stayed. `Entangled` — its own bytes set a clip, marked content or unbalanced `q`/`Q` later objects depend on: it stayed. Nothing moving commits nothing and adds no undo entry (`moved` empty). Errors: `VectorEditError::ObjectOutOfRange`, `OverlappingObjectSpans`, `PageOutOfRange`, `VectorEditNoContents`, encryption/certification guards — all before anything changes. One undo entry, `CommandKind::RestackObjects`. Page objects only; no `_in_form` twin yet. CLI: `pdfcer restack-objects --page 1 --objects 0,3 --to front` (prints `indices=`, `moved=`, `limited=`; a stderr line per limited object). |
| **Group page objects** | `group_objects(&mut self, page_index, objects: &[usize]) -> Result<GroupOutcome, EditError>` | Pass 717.0, pdfcer-gui G280. The objects become ONE form XObject drawn at the front-most member's paint position; the page renders the same except that a member now paints above anything it used to be under that the front-most member is above. Each member is rebuilt inside the form with the state it was painted under (the `restack_objects` wrapper). The form gets `/BBox` = the members' painted bounds plus stroke outset, `/Matrix` identity, `/Resources` holding ONLY what the members use, and a `/PieceInfo` `/pdfcer` marker; it is bound in the page's `/Resources` under a free `pdfcerG<n>` name. Read side: `edit::is_group_form(&graph, form) -> bool` (also `vector::is_group_form`) tells a pdfcer group from an imported form, `form` being `ImageObject::xobject`; it survives save and reopen. A group is an ordinary form object afterwards: transform, restack, delete and nest it (a group may be a member). `GroupOutcome { index, form, members }` (`#[non_exhaustive]`): `index` is valid for the NEXT `page_objects`. Errors, all before anything changes: `EditError::Group(GroupError::NoObjects)`; `MemberCannotJoin { object, reason }` — the member is under a different clip, marked-content section or unrebuildable state than the front-most member (`Scope`), or its own bytes set one (`Entangled`); `NotInvertible`; `GroupError::Edit(VectorEditError::ObjectOutOfRange)`; encryption and certification guards. One undo entry, `CommandKind::GroupObjects`. Page objects only; no `_in_form` twin yet (Pass 717.1). CLI: `pdfcer group-objects --page 1 --objects 0,3`. |
| **Ungroup a form** | `ungroup_form(&mut self, page_index, object_index) -> Result<UngroupOutcome, EditError>` | Pass 717.0, G280. The `Do` at `object_index` is replaced by the form's content as `q <Matrix> cm [<BBox> re W n] <content> Q`, so the page renders the same. Works on a pdfcer group and on an imported form. The `/BBox` clip is dropped only when the form is a pdfcer group AND everything it paints lies inside the box. Every resource the content names is added to the page's `/Resources`; one whose name the page already binds to a DIFFERENT object is renamed in the inlined bytes to a free `pdfcerU<n>` (same object: the name is reused). A form drawn elsewhere too is NOT refused: only this `Do` is inlined, the form object and its page binding stay, so no `unshare_form` is needed first. `UngroupOutcome { indices: Range<usize>, form, clipped, renamed }` (`#[non_exhaustive]`): `indices` are the replacing objects in the NEXT `page_objects`. Errors, all before anything changes: `GroupError::NotAForm { index }`; `TransparencyGroup` (a `/Group` form composites as a unit, inlining changes pixels); `OptionalContent` (the form has `/OC`); `Unportable { reason }` (content that does not parse, an unbalanced `q`/`Q` or marked-content pair, a resource the form does not define); `ObjectOutOfRange`; the guards. One undo entry, `CommandKind::UngroupForm`. CLI: `pdfcer ungroup-form --page 1 --object 0`. |
| **Group inside a form (a group within a group)** | `group_objects_in_form(&mut self, page_index, leaf_indices: &[usize]) -> Result<FormGroupOutcome, EditError>` | Pass 717.1. `leaf_indices` index `PageObjects::leaves` and must all lie in ONE invocation of ONE form (the `move_objects_in_form` rule). The members become a new group form, built exactly as `group_objects` builds one, painted from the containing form and bound in that form's own `/Resources`. They stay leaves; `FormLeaf::containment` gains the new group as its last entry. The group's `/BBox` is the container's own, carried into the group's space (a stroke width inherited at the container's `Do` is not known inside the form, so a measured box could clip). **In place (decision 076):** every place the container is drawn changes, and renders as before. `FormGroupOutcome { group, container, members, invocations, pages, disclosures }` - show `invocations`/`pages` and print `disclosures` (one is made when the binding went into a resource dictionary held as its own object). One undo entry, `CommandKind::GroupObjects`. Refuses: `GroupError::NoObjects`, `FormLeafOutOfRange`, `FormLeafSelectionSpansForms`, `FormInheritsResources` (the container has no `/Resources` of its own), `GroupError::TooDeep { limit }` (the members are already `MAX_FORM_DEPTH` forms deep - one more level would paint them but put them out of reach of every editing verb), `GroupError::MemberCannotJoin` / `NotInvertible` (index = the member's index in the form's own content), encryption and certification guards. Nothing changes on a refusal. |
| **Ungroup inside a form** | `ungroup_form_in_form(&mut self, page_index, leaf_index) -> Result<FormUngroupOutcome, EditError>` | Pass 717.1. Dissolves the form the leaf is DIRECTLY inside into the form that paints it; call it again on a leaf to go up another level. When the page itself paints that form this is `ungroup_form` and `container` is `None`. `FormUngroupOutcome { form, container: Option<ObjId>, clipped, renamed, invocations, pages, disclosures }`. In place (decision 076); a form painted more than once inside its container is inlined at this `Do` only. Leaf indices are stale afterwards - re-read `page_objects`. One undo entry, `CommandKind::UngroupForm`. Refuses: `FormLeafOutOfRange`, `GroupError::TransparencyGroup` / `OptionalContent` / `Unportable`, `FormInheritsResources`, encryption and certification guards. |
| **Group markup annotations** | `group_annotations(&mut self, primary: ObjId, members: &[ObjId]) -> Result<AnnotationGroupChange, EditError>` | Pass 717.0, G280. Each member gets `/IRT primary` and `/RT /Group` (ISO 32000-1 12.5.6.2); nothing else is written, so the members' own `Contents`/`T`/`C` stay in the file and are in force again after ungrouping. Repeats and members already under `primary` are skipped and not reported; nothing to write commits nothing. `AnnotationGroupChange { primary, members }` (`#[non_exhaustive]`). Errors (`EditError::AnnotationGroup(AnnotationGroupError::..)`), all before anything changes: `NoMembers`, `MemberIsPrimary`, `NotMarkup { id, subtype }` (Link, Widget, Popup and the like), `CeDimension` (a ce dimension groups through its dimension group), `DifferentPage`, `AlreadyLinked { id, target }` (a reply, or a member of another group, on either side), `MemberHasGroup` (the member is another group's primary); `AnnotationNotFound`; the guards. One undo entry, `CommandKind::GroupAnnotations`. Read side: `Annotation::in_reply_to` + `is_group_subordinate()`. CLI: `pdfcer group-annotations --page 1 --primary 0 --members 1,2`. |
| **Ungroup markup annotations** | `ungroup_annotations(&mut self, annotation: ObjId) -> Result<AnnotationGroupChange, EditError>` | Pass 717.0, G280. Takes the primary or any member; removes `/IRT` and `/RT` from every `/RT /Group` subordinate of that primary. Replies (`/RT /R`, or `/IRT` alone) are left alone. A subordinate that `merge_annotation_groups` recorded an earlier group on goes back under that group's primary instead of being released, so one call dissolves one level; `AnnotationGroupChange::restored` lists the primaries of the groups put back and `members` is every annotation rewritten. A recorded primary no longer in the document releases its annotation and `disclosures` says how many. Errors: `AnnotationGroupError::NotGrouped { id }`, `AnnotationNotFound`, the guards. One undo entry, `CommandKind::UngroupAnnotations`. CLI: `pdfcer ungroup-annotations --page 1 --index 1` (line gains `restored=`). |
| **Merge annotation groups (a group of groups)** | `merge_annotation_groups(&mut self, primary: ObjId, others: &[ObjId], nesting: GroupNesting) -> Result<AnnotationGroupChange, EditError>` | Pass 717.2. Each of `others` brings the whole group it is in (primary and members), or itself when it is in none; `primary` may be a member, and its group's primary is the one kept and returned. ISO 32000-1 12.5.6.2 has no group of groups, so the file holds ONE flat `/IRT` + `/RT /Group` group either way and every viewer treats it as one. `GroupNesting::Recorded` (the default; `#[non_exhaustive]`) also writes the pdfcer-private annotation entry `/pdfcer_Groups` (an array of references to earlier primaries, outermost last) on every annotation of a merged group, the kept primary's own members included, and `ungroup_annotations` reads it back; `GroupNesting::Flat` records nothing and removes any record. Merging several levels nests: each ungroup undoes the latest merge. `disclosures` states which of the two happened whenever an existing group was merged; print it. `AnnotationGroupChange` gains `restored: Vec<ObjId>` and `disclosures: Vec<String>` (both empty from `group_annotations`, which also removes a stale record from what it joins). Everything already in one group writes nothing and commits nothing. Errors, all before anything changes: `NoMembers`, `NotMarkup`, `CeDimension`, `DifferentPage`, `AlreadyLinked` (a reply, or a group primary that is itself a reply); `AnnotationNotFound`; the guards. One undo entry, `CommandKind::GroupAnnotations`. The record is read only by pdfcer: another application that regroups the annotations leaves it stale, and it is then followed as written. CLI: `pdfcer group-annotations --page 1 --primary 0 --members 3 --merge [--flat]`. |
| **Resize, rotate, mirror or move objects inside a form XObject** | `transform_objects_in_form(&mut self, page, leaf_indices: &[usize], matrix: Matrix, options: TransformOptions) -> Result<FormSurgeryOutcome, EditError>` | Pass 536.0, pdfcer-gui G144. `transform_objects` by leaf index: `matrix` is PAGE space exactly as for the page verb (compose the pivot with `Matrix::about`); the form model is decomposed from the matrix that placed it, so the result lands where the operator dragged. Each object is wrapped `q <cm> … Q` inside the form’s stream; `options` and the refusals (`DegenerateCtm`, `SingularTransform`, as `EditError::VectorEdit`) are the page verb’s. All leaves must be in one invocation of one form (`FormLeafSelectionSpansForms`); an empty selection or a bad index is `FormLeafOutOfRange`. In place (decision 076): `invocations` and `pages` say how many places changed, a clamped stroke width is in `disclosures`. No preview twin. One undo entry, `CommandKind::TransformObjects`. CLI: `pdfcer object-transform --objects 0 --leaf --scale 2 --rotate 90` (default pivot: the leaves’ centre). |
| **Transform objects inside a form XObject, each by its own matrix** | `transform_objects_each_in_form(&mut self, page, transforms: &[(usize, Matrix)], options: TransformOptions) -> Result<FormSurgeryOutcome, EditError>` | Pass 577.0, pdfcer-gui G180. `transform_objects_each` by leaf index: each `(leaf_index, matrix)` matrix is PAGE space as for `transform_objects_in_form` (per-leaf pivot via `Matrix::about`), so arrange-on-a-circle and per-part turns work inside a placed form. ONE undo entry (`CommandKind::TransformObjects`), all-or-nothing: every leaf is planned before anything is written. Leaf scoping, refusals, in-place reach (`invocations`, `pages`) and `disclosures` are `transform_objects_in_form`'s; a leaf named twice is `DuplicateObjectInMove` (in-form index), a contained span `OverlappingObjectSpans`. No preview twin. CLI: `pdfcer object-transform-each --leaf --transform 0,0,-1,1,0,40,10` (output adds ` invocations= pages=`). |
| **Copy objects inside a form XObject** | `copy_objects_in_form(&mut self, page, leaf_indices: &[usize]) -> Result<ObjectClip, EditError>` | Pass 537.0, pdfcer-gui G145. `copy_objects` by leaf index, returning the same `ObjectClip`, so `paste_objects` (and `to_bytes`/`to_pdf`) need nothing new. Each item’s CTM is the leaf’s page-space CTM, the form’s placement baked in: a paste lands as page content where, and as large as, the leaf was drawn. Resource names resolve through the form’s own `/Resources`, else the page’s (ISO 32000-1 §7.8.3), and travel with the clip. No form-invocation argument: the leaf indices name it. All leaves in one invocation of one form (`FormLeafSelectionSpansForms`); empty or bad index is `FormLeafOutOfRange`; an undefined resource name is `EditError::Clip`. Reads only — no undo entry; `&mut` only for the cached page model. No annotations and no cut twin (delete with `delete_objects_in_form`). CLI: `pdfcer object-copy --objects 0,1 --leaf --clip sel.clip`. |
| **Read what a push button DOES** | `button_action(&self, fqn) -> Result<ButtonActionState, EditError>` | **`Pass 212.0`, added at pdfcer-gui's request.** The read half of `set_button_action`, which shipped write-only -- so the control that SETS an action could not show what it was SET TO. Returns four states, not three: `None` (no `/A`), `Known(ButtonAction)` (modelled, and writable back unchanged), `Unmodelled(String)` (a subtype pdfcer AUTHORS but did not decode this instance of -- a `GoTo` to a named destination or a view pdfcer does not write, a `SubmitForm` to a file path or with flags outside `SubmitSpec`, a `Hide` naming annotations by reference, or a malformed one; every action `set_button_action` writes reads back as `Known`, Pass 411.0), and `Foreign(String)` (a subtype pdfcer recognises and will NOT author -- `JavaScript`, `Launch`, `GoToR`, `Movie`). ★★ **`Unmodelled` and `Foreign` differ in whether a control should OFFER TO REPLACE**, which is the decision the operator is actually being asked to make -- a three-state shape would have had to call an unread `SubmitForm` 'Foreign' and tell the shell pdfcer will not touch an action it writes happily. Answers for the field's FIRST widget: §12.7.3.1 lets one field own widgets on several pages and nothing requires their `/A` entries to agree, so this picks rather than reconciles, and says so. Refused on the same footing as the writer -- a non-push-button is `ButtonActionWrongFieldType`, so a shell cannot learn through the reader about a field it would be refused permission to change. |
| **Set a field's FORMAT script** | `set_field_format(&mut self, fqn, helper: Option<FormatHelper>) -> Result<FieldScriptChange, EditError>` | **`Pass 308.6`**, request `G024`. Writes `/AA` `/F` **and the paired `AF*_Keystroke` filter into `/AA` `/K`** — Acrobat's Format tab emits both, and a file with one is not one Acrobat authored. `None` clears both. Six `FormatHelper` variants; **no `&str` route**, so arbitrary JavaScript stays unrepresentable. Never touches `/V`: a format is display-only and a writer is a new chance to break that. Refuses any kind but a text field or a **combo** choice field — a LIST BOX carries none of the three. `FieldScriptChange::replaced` classifies what was displaced. |
| **Set a field's VALIDATE script** | `set_field_validation(&mut self, fqn, helper: Option<AdvisoryHelper>) -> Result<FieldScriptChange, EditError>` | **`Pass 308.6`.** Writes `/AA` `/V`. Only `AdvisoryHelper::RangeValidate` is authorable — a `Keystroke` is **refused by name**, because the classifier keeps such a helper's name and discards its arguments, so re-emitting one would drop the filter while reporting success. ★ pdfcer writes a constraint it will not ENFORCE (decision 009 §6 makes validation advisory): it is authoring a rule for other readers, not starting to keep one. |
| **Set a field's CALCULATE script** | `set_field_calculation(&mut self, fqn, helper: Option<CalcHelper>) -> Result<FieldScriptChange, EditError>` | **`Pass 308.6`.** Writes `/AA` `/C` **and the AcroForm `/CO` entry**, in ONE undoable command — a calculate action absent from `/CO` is one Acrobat will not run, a field that looks calculated everywhere and computes nothing. Set appends, clear prunes, and an emptied `/CO` is removed rather than left behind. `CalcOrderChange` reports position, count, and array created/removed. Appended at the end and disclosed; Acrobat's own ordering is documented as silently reordered, so there is no rule to match. Refuses an operand that names no field or names a grouping node, before writing anything. |
| **Fold N commands into one undo entry** | `history_mut().coalesce_last(&mut self, count, kind: CommandKind) -> bool` | **`Pass 212.0`, made public at pdfcer-gui's request.** Was private; `cut_field` already used it internally (`copy_field` + `delete_field` + `coalesce_last`). A shell gesture that needs TWO verbs -- place a button, then give it an action -- otherwise costs TWO undos, so `Ctrl+Z` leaves an inert button on the page. ★ **Check the return.** `false` means every change was applied and only the GROUPING failed (the stack was shorter than `count`); disclose that the gesture takes more than one undo rather than retrying. `count` counts commands YOU just pushed, most recent first -- overcounting folds an unrelated earlier edit in, and nothing guards that. Fold immediately, before anything else can push a command. `0` and `1` are no-ops returning `true`. |
| **Mark the history before a gesture** | `checkpoint(&self) -> Checkpoint` | Request `G083`. Records the undo top, the redo stack (cloned) and a serial mark. `#[must_use]`; cheap except for the redo clone. Take it immediately before the gesture's first verb. |
| **Fold a run of one verb into one undo entry** | `history_mut().coalesce_last_same(&mut self, count, kind: CommandKind) -> bool` | `Pass 563.0` (G171). `coalesce_last`, but only when each of the last `count` entries is already `kind` (e.g. one `deskew_image` per page). Returns `false` with the undo stack **unchanged** when the stack is shorter than `count` or any of them is another kind, so an edit the operator made mid-run is never swallowed; disclose that the run takes more than one undo. Replaces an `undo_kinds().take(n)` pre-check. `0` returns `true`. `coalesce_last` itself still folds mixed kinds (a gesture of two verbs). |
| **Abandon a gesture that failed part-way** | `rollback(&mut self, checkpoint: Checkpoint) -> Result<Rollback, CheckpointError>` | Undoes every command pushed since the checkpoint **without putting it on Redo**, then restores the redo stack the first verb cleared — the document bytes and both stacks are as they were. Entries are found by serial, not depth, so it is right at full depth (up to 16 entries the depth bound evicted during the gesture are put back; `Rollback::history_lost` counts any beyond that) and after a `coalesce_last` fold inside the gesture (`Rollback::undone` counts entries, so a fold counts as one). Refuses, changing nothing: `ForeignSession`; `HistoryChanged` (an undo, redo-over or fold crossed the checkpoint); `GestureEvicted { evicted }` (the gesture pushed more than `MAX_UNDO_DEPTH` commands). ★ Replaces any "undo N times, then pop Redo N times" loop — that leaves Redo entries and is wrong at full depth. |
| **Rotate one widget** | `rotate_widget(&mut self, fqn, index, degrees: i64) -> Result<WidgetRotation, EditError>` | ✅ **`/MK /R` + a REDRAWN appearance** (`Pass 177.0`). ⚠️ **COUNTERCLOCKWISE** — the page's `/Rotate` is the clockwise one. Multiples of 90 only, reduced into `[0, 360)` and the reduction reported. **`/Rect` does not move**; the appearance is redrawn into a `w`/`h`-swapped `/BBox` and stood upright by `/Matrix`. Rotating to `0` **removes** the key. Refuses a non-multiple of 90 with `WidgetRotationNotQuarterTurn`. |
| Read an existing field's copyable properties | `field_defaults(&self, source: &str) -> Result<FieldDefaults, EditError>` | For `--defaults-from` / "copy style from". |
| **Turn one widget to any angle** (`G160`) | `turn_widget(&mut self, fqn, index, degrees: f64) -> Result<WidgetTurn, EditError>` | Counterclockwise, ABSOLUTE (twice to 30 stays 30; `0.0` stands it up), on top of `/MK /R`. Every `/AP` stream gets the turn in its `/Matrix`; `/Rect` becomes the upright bound of the turned normal appearance, centred where it was. Nothing is redrawn, so foreign artwork turns too. **Read side** (`Pass 570.0`, G177): `forms::Widget::free_angle` (what `WidgetTurn::was` would report; add a grip delta to it), `forms::Widget::free_size` (G316: the unturned `(w, h)` in the `/Rect` frame before `/MK /R`'s swap, from the appearance's `/BBox`; `Some` exactly when `free_angle` is; the turned `/Rect` cannot give it back) and `forms::Widget::opacity` (`/CA`). See "Free-angle widgets" below. |
| **Change a field's field-scope properties** | `edit_field(&mut self, fqn, edit: &FieldEdit) -> Result<FieldEditOutcome, EditError>` | `Pass 134.0`. Flags, `/MaxLen`, `/TU`, `/Opt`. **Shared by every widget the field owns.** Setting `password` on a text field removes its own `/V` (`password_value_removed`) and redraws it masked. `appearance_stale: Option<String>` is `Some` when a property was written and nothing was drawn (a `/DA` edit on a check box or radio, whose artwork is shapes, not text) — **show it**. A button redraw that reproduces its artwork exactly writes nothing and reports `appearance_regenerated: false`, on this verb, `edit_widget` and `rotate_widget`. A `/MK /CA` caption edit on a text or choice widget is `AppearanceOutcome::RecordedNotPainted`; on a check box or radio it redraws the mark. |
| **Change ONE widget's properties** | `edit_widget(&mut self, fqn, index, edit: &WidgetEdit) -> Result<WidgetEditOutcome, EditError>` | `Pass 134.0`. `/Rect` (move **and resize**), `/BS`, `/F`, `/MK` `/CA`. **Per placement.** ★ All four are **readable** too since `Pass 146.0` — `forms::Widget::rect` / `border` / `visibility` + `annot_flags` / `caption`. This row listed four writable properties for months while only two could be read, which is how a consuming shell ended up with two controls it could not honestly populate. See `03-capabilities.md`'s `Widget` block. An **unsigned** signature widget (no `/V`) is redrawn as its empty box after a border/colour edit (`Regenerated`); a signed one keeps its bytes (`RecordedNotPainted`). `WidgetEdit::with_foreign_appearance(ForeignAppearance::Replace)` lets a check box or radio whose `/AP` another producer drew be replaced with pdfcer's own (the default, `ReplaceOnIconEdit`, replaces a foreign push button on an icon or caption-position edit) (`WidgetEditOutcome::foreign_appearance_replaced`) — see "Foreign button artwork" below. **Push-button icon** (`Pass 443.0`, G097): `with_button_icon(&ImportedImage)` / `without_button_icon()` / `with_caption_position(CaptionPosition)` — see "Push-button icons" below; on any other field type they are `EditError::NotAPushButton { name }`. **Opacity** (`G160`, `G360`): `with_opacity(f64)` / `clearing_opacity()` write or remove the widget's `/CA`; outside `0.0..=1.0` is `EditError::WidgetOpacityOutOfRange`. A reader does not apply `/CA` over an appearance stream (ISO 32000-1 Table 170), so the edit also draws it into every stream the widget's `/AP` names -- `/N`, `/R`, `/D`, and each state of a check box or radio -- by the same wrapper `set_annot_opacity` uses (isolated group under an `ExtGState` `/CA`+`/ca`); 1.0 or `clearing_opacity()` unwraps every stream back to its look and drops the group forms the session created. Setting the same value twice nests nothing. Any later regeneration of a translucent widget's appearance (fill, a border or rotation edit) draws the new stream at its `/CA` too. `WidgetEditOutcome::opacity_appearance: Option<OpacityAppearance>` (`None` when the edit did not touch `/CA`) says where it shows: `Drawn`, `NoAppearance`, or `NotDrawn(OpacityNotDrawn::ForeignAppearance)` (a button whose artwork pdfcer did not draw, or a signed signature: left as drawn), `NotDrawn(OwnTransparency)` (the look already sets its own transparency), `NotDrawn(SharedAppearance)` (the stream is shared with another annotation through an `/AP` that is its own object). `OpacityAppearance` and `OpacityNotDrawn` now live in `pdfcer_annot::verbs::ap_opacity` (still re-exported where they were) and gained the last two variants. `opacity_disclosure` is set only when the widget is left translucent and some stream is not drawn, and says which. CLI: `edit-widget --opacity A` / `--clear-opacity`, printing that disclosure. |

#### ★ 1.12b Button actions (`Pass 183.0`/`Pass 183.1`) — and the one disclosure a shell MUST surface

`ButtonAction` is `#[non_exhaustive]`. Six variants:

| variant | writes | notes |
|---|---|---|
| `ResetForm { scope: ResetScope }` | `/S /ResetForm` | `ResetScope::All` **omits** `/Fields` — an empty array means "reset zero fields". |
| `SubmitForm(SubmitSpec)` | `/S /SubmitForm` | See below. |
| `GoToPage { page_index, view: PageView }` | `/S /GoTo` | The page is written as an **indirect reference**, so it survives a reorder. `PageView` is `WholePage` / `FullWidth` / `TopLeft`; coordinates are computed from the target page's crop box, so you supply none. |
| `Named(NamedAction)` | `/S /Named` | The four of Table 211: `NextPage`, `PrevPage`, `FirstPage`, `LastPage`. |
| `Uri { uri }` | `/S /URI` | **Authored as data. pdfcer never follows one.** |
| `SetHidden { targets, hidden }` | `/S /Hide` | See below. Reaches nothing. |

**★ `SetHidden` has two traps and both are in Table 210's three rows.**

- **`/H`'s default is `true`.** An action that omits the key **hides**. pdfcer
  writes `/H` explicitly in both directions, so a Show button cannot become a
  Hide button by omission — but a shell reading somebody *else's* file must
  not read an absent `/H` as "show". `HideDisclosure::shows` states the
  direction back.
- **A grouping (non-terminal) field name is REFUSED**
  (`ButtonActionHideTargetNotTerminal`). `/ResetForm` and `/SubmitForm` state
  descendant expansion in their flag rows; **Table 210 states nothing**, so
  "hide the subtree" and "hide nothing" are both readings and one of them is
  a button that silently does nothing. Name the terminals.

It is an **assignment, not a toggle** — Table 210 works *"by setting or
clearing their `Hidden` flags"*, and the standard owns a toggle elsewhere
(`/SetOCGState`'s `/State`) and did not use it here. A genuinely toggling
show/hide button needs JavaScript and is therefore out of scope, not unbuilt.

A name in `/T` reaches **every widget of that field**, including ones on other
pages — `HideDisclosure::widgets_affected` is the number that will actually
move, and it is usually larger than the number of names.
`targets_without_widgets` names fields the button will do nothing for.

**The name form reaches widgets only.** A `/Text` note, a stamp or a ce
dimension's `/Line` can be named only by indirect reference, so hiding one is
not expressible here — deliberately.

**`SubmitSpec` is `#[non_exhaustive]`** — build it with `SubmitSpec::new(url)`
and assign fields; a struct literal will not compile from outside the crate.
`format` is a `SubmitFormat` enum (`Fdf(FdfOptions)` / `Html { get,
coordinates }` / `Xfdf` / `WholeDocument`) rather than a flag word, because
ISO 32000-1's format selection is a **precedence chain** and nine of its flags
carry *"shall be used only when…"* gates. Most illegal combinations are
therefore unrepresentable; the one that is not (`only_current_user_annotations`
without `include_annotations`) is refused with `ButtonActionSubmitFlags`.

**★ `ButtonActionChange::submit` is not optional to surface.** It is `Some`
exactly when the action is a submit, and every field on it describes something
the operator **cannot see any other way**:

- **hidden fields submit exactly like visible ones** — `Hidden` is an
  *annotation* flag and every submit selector addresses *field* dictionaries,
  so they are simply on different objects;
- **`Password` values are submitted** — that flag's NOTE constrains storage,
  not transmission;
- **a `FileSelect` field sends the CONTENTS of a local file** it names;
- **the baseline FDF payload carries this document's own path** and its
  trailer `/ID`, with no flag set at all;
- **`include_incremental_updates` performs a SAVE first** and ships every byte
  since the document was opened, signatures included;
- **`WholeDocument` ignores field selection entirely** — there is no partial
  PDF submission, so show the categorical sentence, never a count.

`SubmitDisclosure::summary()` is the always-on one-liner; the itemised lists
are the "one gesture away" half. Acrobat's own warning names **scheme and host
only** — not the port, not the path — and says nothing whatever about the
payload, so this is a deliberate parity-plus, not a copy.

**Nothing is sent by authoring one.** `pdfcer-core` has no network code and
fires no trigger; honouring a button press is a different feature under
different rules. A submit destination must be **absolute and 7-bit ASCII**
(`ButtonActionDestination` otherwise) — that is a *decidability* rule, not a
whitelist. **No host, scheme or port is refused anywhere**: destination policy
is open by operator ruling, and every safety control here is a pdfcer product
decision with a named conformance cost, because the standard states no consent
rule, no TLS rule and no redirect rule at all.

#### ★ 1.12a Editing a field after it exists (`Pass 134.0`) — read this before wiring a properties pane

Until this Pass every property was settable **only at creation**, and the
only way to change one was to delete the field and place a new one — losing
its position, its name, its tab order and any value in it.

**The verbs come in two, and the split is not pdfcer's invention.** Acrobat's
own scripting model states it: some properties *"apply to all widgets that
are children of that field"*, others *"are specific to individual widgets"*.

| scope | verb | what lives there |
|---|---|---|
| **field** — one write, every widget | `edit_field` | `required`, `read_only`, `tooltip`, `multiline`, `password`, `comb`, `max_len`, `no_toggle_to_off`, `radios_in_unison`, `combo`, `editable`, `multi_select`, `sort`, `options` |
| **widget** — per placement | `edit_widget` | `rect`, `border`, `visibility`, `caption` |

Getting it backwards is **invisible on the ordinary one-widget field and
wrong on every radio group**, where "the border" can only mean one button and
"required" can only mean the group.

**Both specs are `#[non_exhaustive]`, so use the builders**, not struct
literals — `FieldEdit::new().with_required(true).with_max_len(Some(8))`. A
property you do not name is **left alone**; there is no "reset to default",
because a default is not a thing a file records.

**★ The standard's producer gates are checked against the RESULT, not against
your request.** This is the part that is easy to get wrong from outside:

- `edit_field(f, FieldEdit::new().with_max_len(None))` on a **comb** field is
  refused with `CombPreconditionUnmet` — Table 228 permits `Comb` only when
  `/MaxLen` is present, and your request never mentioned comb.
- `edit_field(f, FieldEdit::new().with_combo(false))` on an **editable**
  drop-down is refused with `ChoiceEditWithoutCombo` — Table 230 permits
  `Edit` only alongside `Combo`.
- Supplying both halves in **one** edit is accepted: `with_comb(true)` plus
  `with_max_len(Some(8))` is exactly the precondition met.

**There is no type change and there never will be.** Acrobat has offered none
since Acrobat 6; pdfcer makes it *unrepresentable* rather than returning an
error for it. Delete and re-place.

**★ What you must surface (rule 4).** Three property changes leave the stored
value inconsistent, and **Acrobat performs all three silently**:

| change | what happens |
|---|---|
| `/MaxLen` shortened below the current value | the field is over its own limit |
| a selected choice option removed | the selection points at nothing |
| a check box's export value changed while checked | it renders **unchecked** |

pdfcer neither truncates the operator's data nor re-points their selection —
both would be inventing document state — and does not refuse the edit, because
shortening a limit is a legitimate authoring act. It reports
`FieldEditOutcome::value_no_longer_fits`, a ready-made sentence. **Show it.**

Replacing a choice field's options keeps the selection that is still in the
list selected: `/I` (multi-select) and `/TI` (list-box scroll) are positions in
`/Opt`, so they are re-derived for the new list rather than left pointing at
other items.

Also surface `widgets_affected` when it is `> 1` ("one field, three things on
screen changed"), `siblings_untouched` from `edit_widget` for the same reason
in reverse, and `sort_claim_unmet` — setting `Sort` over an unsorted `/Opt`
makes the file claim something untrue, and pdfcer will not silently reorder a
list whose order Table 230 makes significant.

**On geometry, `edit_widget` vs `move_widget`.** `move_widget` takes a delta
and regenerates nothing, because §12.5.5 makes a pure translation exact for
free. `edit_widget`'s `rect` **replaces**, so it both moves and resizes — and
a changed *extent* rebuilds the appearance, because the same clause would
otherwise SCALE the old artwork into the new box (a text field dragged twice
as wide would render its text twice as wide rather than gaining room).
`WidgetEditOutcome::resized` says which happened; a translation through
`edit_widget` takes the cheap path automatically.

`WidgetEditOutcome::appearance_stale` is non-empty when a resize could not
rebuild the artwork. The widget renders **distorted**, and that string says so.

### ★★★ `edit_widget` changed in four ways — `Pass 187.0`

Read this before wiring a resize. Three of the four were defects nobody had
reported, and one is a **behaviour change** that can turn a call that used to
return `Ok` into an `Err`.

**1. A `/Btn` appearance is now rebuilt.** `regen_after_property_change`
answered `Ok(false)` for every field type except Text and Choice, so a check
box, radio button or push button was **never redrawn** — the old stream was
kept and §12.5.5 scaled it into the new `/Rect`. Drag a 12 pt check box to
40 pt and its 1 pt border drew at ~3.3 pt. Reported by `pdfcer-gui`:
*"Form shape outlines of checkboxes and such scale when I drag them larger."*

**2. ★★ Text and Choice were rebuilt at the OLD size.** The regenerator read
`field.widgets[i].rect`, a snapshot taken *before* the caller staged its
`/Rect` write. A text field dragged from 100×24 to 300×100 came back with
`/AP` `/BBox [0 0 100 24]` — a regeneration that faithfully reproduced the
defect it existed to prevent. `appearance_regenerated` was `true` throughout,
which is why nothing caught it. **If your shell asserted on that flag, it was
asserting on the wrong thing;** assert on the `/BBox`.

**3. ★★★ On a Shape-B widget the resize was silently DISCARDED.** A widget
that is a separate dictionary under a `/Kids` parent — what a field placed on
three pages looks like — took a second whole-dictionary write for `/AP`, built
from the pre-command dictionary, which `commit` applied last and which
therefore threw away the `/Rect`. Measured on a three-widget field: `/Rect`
stayed 140×22, the artwork was rebuilt at 380×100, and the outcome reported
`resized: true` with a `rect_after` naming a box that was never written. **The
outcome was a lie**, so no assertion on it could have found this. Shape A (the
one-widget field, where the field dictionary *is* the widget) took a different
branch and was always correct.

**4. A push button's caption now redraws its plate.** The caption is drawn
*into* the artwork, and `/MK` `/CA` changed without triggering a rebuild, so
the button kept showing its previous word.

#### The behaviour change: `WidgetEdit::resize`

`WidgetEdit` now carries a whole `ResizeOptions` — the same type
`resize_annotation` takes, deliberately reused rather than copied so a shell
cannot mirror `keep_rect_differences`' opt-**out** spelling backwards. Set it
with `.with_resize(..)`; pass the operator's answer through unchanged and do
not derive it.

- `scale_stroke_width` scales `/BS` `/W` (geometric mean under a non-uniform
  scale), reported in the new `WidgetEditOutcome::stroke_width`.
- `keep_rect_differences` reaches `/RD`, reported in the new
  `WidgetEditOutcome::rect_differences_scaled`. A widget rarely has an `/RD`;
  the option is accepted anyway so the two verbs take identical inputs.
- **`allow_appearance_distortion` changes the default answer.** `edit_widget`
  used to *proceed and disclose* where `resize_annotation` *refuses*.
  `pdfcer-gui` flagged that asymmetry without asking us to resolve it; it is
  resolved, and **the two verbs now agree**. A resize that would stretch an
  appearance pdfcer cannot rebuild returns
  `EditError::ResizeAppearanceNotRebuildable { subtype: "Widget", .. }`. Set
  this flag to proceed.

The refusal is **narrow by construction** and will not fire on the ordinary
case. It requires all of: a real change of extent, artwork pdfcer did not draw
(a foreign `/AP` on a button not opted into replacement, or a **signed**
signature field — an unsigned one is redrawn), *and* neither escape —
because a uniform scale with `scale_stroke_width` on is satisfied exactly by
§12.5.5's matrix and refusing it would refuse a resize that comes out right.
A border or caption change on an unrebuildable field still proceeds with a
disclosure: nothing is stretched when the geometry did not move.

**Ownership is decided by bytes, not by parsing.** pdfcer rebuilds a button's
artwork only when the existing `/AP` is byte-identical to what pdfcer would
draw for those properties **at the size it is currently drawn at** — the same
test `resize_annotation` and `set_markup_style` already use. "Could pdfcer draw
a check box like this?" is true of every conforming check box in existence,
which is precisely the set that must not be touched.

**One thing deliberately not consulted:** `/BS` `/W` does not change a check
box's or radio button's drawn border, which pdfcer authors at a fixed 1.0. That
is the artwork's existing contract, not an oversight of this Pass; changing it
would alter how every pdfcer-authored check box already in the wild renders.

### 1.13 Form-field values (10)

| I want to… | Call | Returns |
|---|---|---|
| Fill a text or choice field | `fill_text_field(&mut self, fqn, text) -> Result<FillOutcome, EditError>` | Refuses a rich-text field (`FieldIsRichText`; use `fill_rich_text_field` or the downgrade). A **Password** field (`/Ff` bit 14) is drawn as one `*` per character and its value is **not** stored in `/V` (§12.7.4.3); `password_value_withheld` says so. A value longer than `/MaxLen` is stored whole and flagged in `exceeds_max_len`; a **comb** field (bit 25) draws one character per `/MaxLen` cell, up to the limit. |
| Fill a password field, storing the value | `fill_text_field_storing_password(&mut self, fqn, text) -> Result<FillOutcome, EditError>` | As `fill_text_field`, but writes the plaintext `/V`. Appearance still masked. For forms whose saved file must carry the password. |
| Find password values left in earlier revisions | free fn `password_history::scan_stored_password_values(bytes, open) -> PasswordValueScan` | Not on `EditSession`: reads the file's raw bytes, opening each `%%EOF`-delimited prefix with `open` (pass the same password/options as for the whole file). Returns `revisions`, `unreadable_revisions` (a revision the scan could not fully look at is counted, not guessed: a prefix that does not open — e.g. a linearized first-page section —, a catalog or `/AcroForm` that will not load, a form read that stopped short (`AcroForm::cut_short`), or a password field's value that will not load or decode; a dangling reference is not unreadable, §7.3.10) and `stored: Vec<StoredPasswordValue { field, revision }>` (a value is stored when the field's inherited `/V` is a non-empty string, a name, a stream that decodes to text, or an array holding one; empty, BOM-only and empty-stream values are not; stream decoding is capped at `MAX_VALUE_BYTES` per revision); `in_latest()` / `in_superseded()` split it. An incremental save cannot remove a superseded value (§7.5.6); a shell should say so when it saves incrementally after `password_value_withheld`. Never returns the value. |
| Remove stored password values | `purge_password_values(&mut self) -> Result<PasswordPurgeOutcome, EditError>` | §12.7.4.3 Table 228 bit 14. For each Password text field whose OWN dict holds a non-empty `/V`: removes `/V`, redraws every widget appearance empty, and removes superseded appearance objects no live object still references. ONE undoable command; nothing to purge commits nothing. `PasswordPurgeOutcome { fields_purged, read_only_purged, inherited_not_removed, appearance_objects_removed, layout }` (`#[non_exhaustive]`, `changed()`): read-only fields ARE purged and named; a value inherited from an ancestor's `/V` (§12.7.3.1) is NOT removed (the ancestor may carry other values) and is named. Cleans the session only — save with `to_full_bytes_decomposing_containers`, then re-check the bytes with `scan_stored_password_values`. Errors: the fill guards (certification/encryption). |
| Make inline `/DR` fonts indirect | `promote_inline_dr_fonts(&mut self) -> Result<usize, EditError>` | Moves each inline dictionary in `/AcroForm /DR /Font` into a new indirect object and points the key at it; returns how many moved. Acrobat draws nothing for a filled text field whose `/DA` font is an inline `/DR` dictionary (G068); this repairs forms saved before pdfcer made its own `/DR` fonts indirect, or by another producer. Keys, font dictionaries and every `/DA` resolution are unchanged, so rendering is unchanged; the only other visible effect is the incremental revision itself (one new object per font, plus a rewrite of whichever object holds `/DR /Font`), which a signature viewer reports like any post-signing change. Entries already indirect are left alone. ONE undoable command (`CommandKind::PromoteInlineDrFonts`); nothing inline commits nothing and returns 0. Errors: the fill guards (encryption, enforced certification, hidden objects), `ObjectNumbersExhausted`. CLI: `promote-dr-fonts`. |
| Fill a rich-text field, downgrading it | `fill_text_field_downgrading_rich_text(&mut self, fqn, text) -> Result<FillOutcome, EditError>` | **Lossy and deliberate** — clears `/Ff` bit 26, deletes `/RV`. |
| Fill a rich-text field with rich text | `fill_rich_text_field(&mut self, fqn, rv: &str, flat: richtext::FlatText) -> Result<RichFillOutcome, EditError>` | §12.7.3.4. Writes `rv` (XHTML) as `/RV` and its plain text as `/V` (`FlatText::ParagraphLines`, the default: one line per paragraph; `Concatenated`: XFA's derivation), keeps `/Ff` bit 26 and `/DS`, and draws the appearance from the runs: per-run face, size, RGB fill, underline/line-through, per-paragraph alignment, plain multiline layout. A run's `font-family` resolves first against the AcroForm `/DR /Font` by BaseFont (subset tag stripped, style suffix `-Bold`/`,Bold`/`-Italic`/`-BoldItalic`/`Oblique` split off, case-insensitive) in the run's own bold/italic, then to a standard-14 face, then to the `/DS` and `/DA` font, with a `rich_fonts` note for any substitution. Which of `/DS` and `/DA` fills a font, size or colour the run leaves unset is the `set_rich_style_precedence` setting (RT-A6; default `/DS` first); a run's own style always wins. A stored `/RV` may be a string or a text stream (Table 228); a stream is decoded through its filters and `FieldInfo::rich_value` holds the decoded bytes (`None` when it will not decode). `RichFillOutcome { fill: FillOutcome, notes: DisplayNotes }` (`#[non_exhaustive]`): **show** `notes.rich_ignored` (unsupported tags/CSS, text kept in the inherited style) and `notes.rich_fonts` (`"from -> to"` substitutions) off-canvas (rule 4). Errors: `FieldNotRichText` (bit 26 clear — not converted), `InvalidRichText { source: RichTextError }` (`MalformedXml`, `TooDeep` past `MAX_RICH_DEPTH` = 32, `TooLarge` past `MAX_RICH_BYTES` = 1 MiB); a refusal commits nothing. A password field's `/RV` is withheld like `/V`. `regenerate_appearances` and the view-time synthesizer draw a stored `/RV` the same way; one that does not parse is drawn plain and counted in `DisplayCounts::rich_unreadable`. CLI: `fill-field --rich-text [--rich-plain-concatenated] [--rich-style-precedence rich-style-first\|default-appearance-first]`. |
| Fill a rich-text field from styled runs | `fill_rich_text_field_runs(&mut self, fqn, runs: &[richtext::Run], flat: richtext::FlatText) -> Result<RichFillOutcome, EditError>` | `fill_rich_text_field(fqn, &richtext::to_xhtml(runs), flat)` and nothing else: one undo entry, same outcome, notes and errors (`InvalidRichText` only when the written value passes `MAX_RICH_BYTES`). Reading the stored `/RV` back with `richtext::parse` returns `runs` in `to_xhtml`'s normal form, so an edit can change some runs' text and keep the other runs' styles. The writer, `richtext::to_xhtml(&[Run]) -> String`: one `<p>` per paragraph, one `<span style>` per styled run, every set `Style` field as its Table 225 declaration, a paragraph-wide `text-align` on the `<p>`, the four Table 224 `<body>` attributes (`xfa:spec="2.4"`, `xfa:APIVersion="pdfcer:<version>"`). `parse(&to_xhtml(&runs), None) == Ok(runs)` for any `parse` output; other input is written in normal form: paragraphs kept by index (a first paragraph past 0 and a gap become blank `<p></p>`s, a decrease starts the next paragraph, no runs at all write one `<p></p>`); an empty run makes its paragraph exist and is then dropped, except that a last paragraph with no text reads back as one empty run, the only empty run `parse` returns (so one run per typed line keeps its line count: `[a p0, "" p1]` round-trips, `[]` reads back as `["" p0]`, and `flat_text` writes one line feed per paragraph index advanced, so `/V` is the typed text); off-scale weight and non-finite size/shift omitted; colour quantised to `#rrggbb`; family names lose `,` `;` and surrounding quotes/whitespace; a decoration `false` beside an unset partner reads back as both `false`. Equal-style neighbours stay separate runs. XML-1.0-illegal characters and CR are written as character references (kept; a strict XML 1.0 reader may refuse them). CLI: none — `fill-field --rich-text` takes the XHTML directly. |
| Keep a static-XFA hybrid's XFA data in step | (automatic in `fill_text_field*`, `set_choice_value`, `set_button_state`) | G343. When `xfa::form_kind` is `XfaFormKind::Static`, the AcroForm fill also writes the value into the data node bound to the template field named by the AcroForm field's fully qualified name (`xfa::template_path_for_field`), as `fill_xfa_field` would with default `MergeOptions`, inside the SAME undo command. `FillOutcome::xfa` / `ButtonOutcome::xfa` is `XfaSync` (`#[non_exhaustive]`): `NotApplicable` (no XFA, or dynamic), `Written(XfaFillOutcome)`, `NoTemplateField`, `PasswordWithheld` (a withheld password is withheld here too), `StateNotMapped { state }` (a button state that is no on value of the check button / group members), `Refused(XfaFillError)`. A failed XFA half never blocks the AcroForm fill. `FillOutcome::xfa_may_disagree` = an `/XFA` is present and `xfa` is not `Written` — show it, with the reason, when true. A choice writes its export values joined by a line feed. CLI: `fill-field` prints `also wrote the form's XFA data` or the reason it did not. |
| Fill an **XFA** field | `fill_xfa_field(&mut self, path: &[usize], value, &MergeOptions) -> Result<XfaFillOutcome, EditError>` | `path` is the template path (`LayoutItem::path`, as `xfa-layout` prints it). Writes `value` (XML-escaped, no picture formatting) into the data node the field or exclusion group is bound to under the options (XFA 3.3 Ch.9 p.343), so it reads back through `merge_data`; only that node's text in the `datasets` packet changes, every other XDP byte is kept, and a packet stream keeps a UTF-8 BOM. The rewritten stream is FlateDecode if it had any filter, else unfiltered. A `multiSelect` choice list takes its selections' save values one per line, joined by `\n` (XFA 3.3 p.198); Form preview and the fillable `/V` read it the same way, and a one-line value that is not itself a save value is read space-separated (p.485 example). ONE undoable command (`CommandKind::FillXfaField`). A field bound to nothing gets its data node CREATED unless `MergeOptions::data_creation` is `DataCreation::Refuse` (gaps G-B12/G-B16): a value named as the field, appended last to its nearest bound ancestor's data group, with a group inserted per unmatched ancestor subform (re-normalization, pp.209-210); a `global` field's value goes under the record and every copy shares it; with no data the record group, `xfa:data` and if needed a `datasets` packet are created. A field bound by an explicit `dataRef` that resolves to nothing gets the node the reference names, with any missing ancestor groups (XFA 3.3 p.199 Q11; `[*]` adds one more instance); a reference that cannot say where (`..` or other unresolved SOM, an index that skips siblings, a group target, a value on the path) is refused as `DataRefAbsent { reference }`. The outcome is read back from the edited XDP. `XfaFillOutcome { stream, data, shared_with, created }` (`#[non_exhaustive]`): `shared_with` lists the other bound containers on the same node (global binding, a shared `dataRef`), which show the value too; `created` names the created nodes outermost first (empty when bound already) — disclose it, it is data the operator did not type. Errors: `EditError::XfaFill(XfaFillError)` = `NoXfa`, `Unbound` (nothing to bind and nothing created), `DataRefAbsent { reference }` (G299), `NoDatasetsPacket` (creation needs a `datasets` stream the `/XFA` array lacks), `Utf16`, `SplitAcrossStreams`, `DirectStream`, `Xfa`, plus the per-page errors below. CLI: `xfa-fill`. |
| Fill one page's instance of an **XFA** page-background field | `fill_xfa_field_at(&mut self, field: &XfaFieldRef, value, &MergeOptions) -> Result<XfaFillOutcome, EditError>` | `XfaFieldRef { template, page_instance }` (`#[non_exhaustive]`; `XfaFieldRef::new(path).with_page_instance(n)`); `fill_xfa_field(path, ..)` is this with no instance. A field that keeps a value per page (`PageBackgroundData::PerPage`, decision 229) writes `record/<pageAreaName>[n]/…/<name>`; missing groups are created, padding earlier instances with empty groups, appended last, and named in `created`. A `global` or data-reference field on the page background ignores the instance and shares its value. Errors: `PageInstanceRequired` (per-page field, no instance), `NotPageBackground` (instance for a field outside every `pageArea`), `PageDataCollision { name }` (a container outside the page set binds by the page area's name), `Unbound` (setting `Unbound`, or an unnamed page area). CLI: `xfa-fill --set PATH@N=VALUE`, `--page-background per-page|unbound`. |
| Write an **XFA** form's pages into the file | `materialize_xfa(&mut self, &Template, &[LayoutPage], &PaintOptions, &XfaFonts, XfaSignatures) -> Result<XfaMaterializeOutcome, EditError>` | Replaces a dynamic form's placeholder pages with the layout's pages, drawn flat (values are not fillable) with images as image XObjects and text in the `XfaFonts` faces (lay out with the same `XfaFonts`; each supplied face written once, shared across pages, its program embedded per `PaintOptions::with_font_embedding`), and removes the XFA layer: catalog `/NeedsRendering` and `/Perms /UR3`, AcroForm `/XFA`, `/NeedsRendering` and `/Fields`. ONE undoable command (`CommandKind::MaterializeXfa { pages }`); committed at Save. A signed or certified form is refused under `XfaSignatures::Refuse` (default) and has its `/Perms` and `/SigFlags` removed under `Remove`. Outcome and errors (`XfaNotDynamic`, `XfaSigned { signatures }`, `DocumentEncrypted`, `CertificationForbidsChange`): 03-capabilities, *XFA*. Disclose that every page is inferred. CLI: `xfa-materialize`. |
| Write an **XFA** form's pages with its fields **fillable** | `materialize_merged_xfa(&mut self, &MergedForm, &[LayoutPage], &PaintOptions, &XfaFonts, XfaSignatures) -> Result<XfaMaterializeOutcome, EditError>` | `materialize_xfa` with the merge's `bound` values, so fields bound to one data value share one AcroForm field. Under `PaintOptions::with_fields(FieldOutput::Fillable)` each field's value leaves the page content and becomes a widget whose `/AP` is exactly what the flat page drew (ISO 32000-1 §12.7.3, §12.5.6.19): text/numeric/date/password → `/Tx`, checkButton → check `/Btn`, exclGroup → radio `/Btn`, choiceList → `/Ch`, signature (interactive medium) → `/Sig`. Names are the template path (`form1[0].name[0]`, nonterminal fields above). Access readOnly/protected → ReadOnly; `nullTest="error"` → Required; comb/multiline/maxChars carried. Invisible → hidden widget (`/F 2`). Image, button and barcode fields and fields split across pages stay flat; scripts and pictures are not carried — each is an `XfaFieldNote` in `out.field_notes`; `out.fields_written` counts fields. Disclose both. CLI: `xfa-materialize --fillable`. |
| Select a check box / radio state | `set_button_state(&mut self, fqn, on_state) -> Result<ButtonOutcome, EditError>` | Sets `/V` + every widget `/AS`. No regeneration. `ButtonOutcome { xfa: XfaSync }` (`#[non_exhaustive]`): on a static-XFA hybrid the bound XFA value is written in the same command (a check button's on or off value; an exclusion group the state, empty for `Off`), see the XFA sync row. |
| Preview a form reset | `reset_preview(&self, only: Option<&[String]>) -> Vec<ResetPreviewRow>` | Rows for **every** field in scope, including ineligible and already-at-default ones. Filtering is the shell's job. |
| List the document's **metadata** (`G164`) | `metadata_inventory(&self) -> doc_metadata::MetadataInventory` | Read-only; also `pdfcer_attach::doc_metadata::metadata_inventory(&DocumentView, file_bytes)`. One `MetadataItem { id, kind, location, preview, bytes }` per removable carrier, in this order: each `/Info` entry (§14.3.3), the catalog's XMP `/Metadata` (§14.3.2), every other object's `/Metadata` (`ObjectXmp`), `/PieceInfo` (§14.5), page `/Thumb` (§12.3.4), JavaScript in `/OpenAction`, `/A` and `/AA` (following `/Next`, §12.6.4.17) and the `/Names /JavaScript` tree, embedded files (§7.11.4), comments (every annotation except Link, Widget, Popup, PrinterMark, TrapNet, Watermark, 3D, RichMedia, Screen, Movie, Sound), optional-content groups hidden in the default configuration (§8.11.4.3), filled form data, earlier revisions (incremental updates, §7.5.6) and the trailer `/ID` (§14.4). `MetadataKind` (12 variants, `as_str()` → `info`, `document-xmp`, `object-xmp`, `pieceinfo`, `thumbnail`, `javascript`, `attachment`, `comment`, `hidden-layer`, `form-data`, `earlier-revisions`, `document-id`; `MetadataKind::ALL`). `preview` is at most 80 characters of decoded text; `bytes` the serialised (or decoded stream) size. `MetadataItemId` is a stable text id (`info/<key>`, `xmp/N-G`, `pieceinfo/N-G`, `thumb/N-G`, `js/N-G/OpenAction`, `js/N-G/A`, `js/N-G/AA/<key>`, `js/names`, `attachment/<name>`, `comment/N-G`, `layer/N-G`, `form-data`, `revisions`, `document-id`), `Display`/`as_str()`/`new()`, so a shell can store it and pass it back. `MetadataInventory { items, truncated }` (`#[non_exhaustive]`); `truncated` = the object walk hit its budget. CLI: `pdfcer list-metadata IN [--json]`. |
| **Remove** listed metadata (`G164`) | `remove_metadata(&mut self, ids: &[MetadataItemId], options: &MetadataRemoveOptions) -> Result<MetadataRemoval, EditError>` | Comments, attachments, hidden layers and form data go through `delete_annotation`, `detach_file`, `delete_layer(RemoveContent)` and `reset_form(None)` with their own refusals and disclosures, except that an attachment's data goes even when something else uses it (§1.18); every other id is staged into one direct edit with an orphan sweep (objects no longer reachable are freed); an `/Info` emptied key by key is dropped from the trailer. Everything folds into ONE undo entry (`CommandKind::RemoveMetadata`). `document-id` follows `MetadataRemoveOptions::with_document_id(DocumentIdAction)`: `Regenerate` (default; a fresh random pair, refused under `/Encrypt` because the key derives from `/ID[0]`) or `Remove` (PDF 2.0 requires `/ID`; disclosed). `revisions` is removed by the save, not the session: only a full rewrite drops earlier revisions. `MetadataRemoval { removed, not_found, not_removed: Vec<NotRemoved { id, reason }>, objects_freed, disclosures, needs_full_rewrite }` (`#[non_exhaustive]`); an unknown or stale id lands in `not_found`, never an error. `disclosures` are operator sentences (a field's default value left, a skipped signature field, more than one undo) — show them as they are. `needs_full_rewrite` is set whenever anything was removed: a caller saving incrementally shows `doc_metadata::FULL_REWRITE_NOTE`; one saving with `to_full_bytes_decomposing_containers` need not (`G172`; the note is never in `disclosures`). ⚠️ **The data leaves the file only on `to_full_bytes_decomposing_containers`**: an incremental save keeps it in the earlier revision, and a plain full rewrite copies object streams verbatim, so an edited compressed `/Info` keeps its old value inside its container. Save with `ProducerPolicy::Preserve` to avoid stamping a new `/Producer`. Errors: `EditError` from a sub-verb's guard. CLI: `pdfcer remove-metadata IN (--item ID | --kind KIND | --all) [--document-id regenerate|remove] [--mode full|incremental] [--apply -o OUT]` — dry run without `--apply`; exit 9 when anything was not found or not removed. |
| Reset fields to defaults | `reset_form(&mut self, only: Option<&[String]>) -> Result<ResetOutcome, EditError>` | `/V` is **removed**, not blanked. Never writes `/DV`. Never recomputes calculated fields. A choice field's `/I` and `/TI` follow the default (Table 231) and a list box draws it one selection per line, as `set_choice_value` does. |
| Set a choice selection | `set_choice_value(&mut self, fqn, selections: &[&str]) -> Result<FillOutcome, EditError>` | `/V` + `/I` + regenerated `/AP`. |
| Export filled data | `export_form_data(&self) -> Option<fdf::FormData>` | `None` ⇒ no interactive form. |
| Import data | `import_form_data(&mut self, data: &fdf::FormData) -> Result<ImportOutcome, EditError>` | ⚠️ **Each field is its own undo entry.** Unknown names are counted and skipped, never an error. |
| Regenerate appearances, clear `/NeedAppearances` | `regenerate_appearances(&mut self) -> Result<RegenOutcome, EditError>` | ONE undo entry. |
| **Bake** the drawn look of `/AP`-less markup into `/AP` (`G236`, decision 203) | `bake_missing_appearances(&mut self, free_text_c: annot_author::FreeTextC) -> Result<BakeAppearancesOutcome, EditError>` | `Pass 646.23`. Opt-in: render already draws these without writing anything; call this for a consumer that does not. For every indirect annotation of a `DERIVED_SUBTYPES` subtype with no `/AP /N`, writes `annot_author::derive_appearance`'s look as a new form XObject and adds `/AP << /N ref >>`; every other key is kept. `/Rect` changes only when the look extends past it (`rect_changed`, e.g. line caps), placed by `DerivedAppearance::place` — the same placement render uses, so the page renders identically before and after. An annotation with `/CA` < 1 gets its look as an isolated transparency group painted at that alpha inside the `/AP` (two streams; ISO 32000-1 Table 170 lets a regenerated appearance incorporate `CA`, and a reader does not apply `/CA` over an `/AP`), `/CA` kept. `free_text_c` is written in (the reading becomes the file's). `BakeAppearancesOutcome { baked: Vec<BakedAppearance { annot_id, subtype, ap_id, rect_changed, notes }>, skipped: Vec<SkippedAppearance { annot_id, subtype, reason }> }` (all `#[non_exhaustive]`). `notes` are what was settled rather than read (font substitution, the `/C` reading) — show them (rule 4). Skipped: locked (`/F` bit 8) and everything `derive_appearance` declines (pdf dimensions, no colour; a callout with an unreadable `/CL` is baked as its box alone, noted); out-of-class subtypes are not listed. Already-baked annotations are not candidates, so a second call is a no-op. ONE undo entry, `CommandKind::BakeAppearances { count }`; nothing to bake commits nothing. Errors: `DocumentEncrypted` (no annotate permission), the certification gate, `ObjectCreationWouldExposeHiddenObjects` (only when something would be baked), `ObjectNumbersExhausted`. Pass `Settings::free_text_c` for the operator's persisted reading. CLI: `pdfcer bake-appearances IN -o OUT [--free-text-c fill|border] [--mode incremental|full]` (no flag: the setting) — one `baked`/`skipped` line per annotation with its notes or reason. |
| Flatten fields into page content | `flatten_fields(&mut self, names: Option<&[&str]>) -> Result<FlattenOutcome, EditError>` | **Destructive.** ONE undo entry. Burns by overlay-append (§5.8). ⚠️ **Refuses with `FieldObjectIsInPageTree` since `Pass 191.1`** — `Pass 185.1`'s exact input against a verb that never received that fix, and it reached further than the original: the `emptied_parents` cascade read a page's `/Parent` (the `/Pages` node) as a field's `/Kids`, found no survivors, and **deleted the page-tree root**. The guard runs over the whole delete list **after** the cascade, because the cascade is what adds the ids nobody named. §6.8. |
| Flatten annotations into page content | `flatten_annotations(&mut self, page_index: usize, ids: Option<&[ObjId]>) -> Result<AnnotFlattenOutcome, EditError>` | `Pass 360.0`. Burns each annotation's normal appearance (§12.5.5 placement, the same as render) into ONE new content stream appended to the page, in `/Annots` order, and deletes the annotation. `None` = every burnable one, the rest in `skipped: Vec<AnnotFlattenRefusal { id, subtype, reason }>`; `Some(ids)` = exactly those, each on that page (`AnnotationNotFound`) and burnable (`AnnotationNotFlattenable { id, reason }`, nothing written). `AnnotFlattenRefusalReason` (`#[non_exhaustive]`, `Display`): `NotIndirect`, `Widget` (use `flatten_fields`), `Popup`, `Link`, `Redact`, `FileAttachment`, `Media`, `Locked`, `HasAction`, `Hidden`, `NoView`, `NoAppearance`, `StateUnresolved`, `DegenerateAppearance`, `NoRotateOnRotatedPage` (never returned: an annotation that stays upright on a rotated page -- `NoRotate`, or any `/Text` -- is burned upright about its `/Rect` upper-left corner, §12.5.3; the variant goes in a later release). The annotation's `/CA` is NOT applied to the burn: with an appearance stream "the appearance stream shall specify any transparency" (ISO 32000-1 Table 170), which is also what a default render draws (`AnnotationOpacity::AppearanceStreamOnly`, `03` §7.2), so `grouped` is always 0; `/OC` → inside a form carrying that `/OC`, so it stays on its layer (`layered`). Its `/Popup` is deleted too (`popups_removed`); replies anywhere whose `/IRT` names it lose `/IRT` and `/RT` (`replies_unlinked`). Appearance streams are kept. A flattened ce dimension leaves the ce dimension model (`ce_dimensions_flattened`); a ce dimension anchored to one that is not itself flattened is detached and keeps its position (`ce_dimension_anchors_detached`), in the same undo entry. Disclosures (rule 4): pop-ups, replies, dangling `/StructParent`, unprinted annotations that now print, `NoZoom` ones that now scale, and that an incremental save keeps the previous revision. One undo entry, `CommandKind::FlattenAnnotations { count }`; nothing burnable → `changed: false`, no entry. `AnnotFlattenOutcome { changed, flattened, grouped, layered, popups_removed, replies_unlinked, ce_dimensions_flattened, ce_dimension_anchors_detached, skipped, disclosures }` (`#[non_exhaustive]`, `Default`). CLI: `pdfcer flatten-annotations IN --page N [--index I]... [--dry-run] -o OUT`. |
| Flatten transparency into opaque content | `flatten_transparency(&mut self, pages: &[usize], options: &FlattenOptions, flattener: &dyn TransparencyFlattener) -> Result<FlattenTransparencyReport, EditError>` | `Pass 748.1`, ISO 32000-2 §11. `pdfcer_preflight::transparency`; the scan, `has_transparency`, is in `03-capabilities.md` §18. **The drawing is injected** — core cannot depend on render — and the shipped implementation is `pdfcer_emf::RecordingFlattener::new()` (records the page at `raster_ppi`, resolves composited flat colours into opaque vector regions through `pdfcer-flatten`, crops what is still not flat from the page rendered with its transparency). `FlattenOptions { keep_text: true, keep_strokes: true, raster_ppi: 300.0 }` (`new()`, `with_keep_text`, `with_keep_strokes`, `with_raster_ppi`; `MIN_PPI` 36, `MAX_PPI` 2400). `keep_text` → `FlattenMode::Overlay`: the page keeps its content, an opaque drawing of the flattened area is appended on top, and the transparency the page selects is switched off **copy-on-write** (an `ExtGState` → a direct opaque copy, an image → a copy without its soft mask, a form → a copy without its `/Group`), so an object another page shares is never changed. `keep_text: false` → `FlattenMode::Rebuilt`: the whole page is redrawn, text as outlines. `keep_strokes: false` draws strokes as filled outlines (dashed strokes are always outlined; a note says so). A page whose content uses no transparency is untouched, `mode: None`. Annotations are never flattened here: `annotations_left` lists those using transparency — call `flatten_annotations` first to include them. Every page is drawn before the first write, so a failure writes nothing. ONE undo entry, `CommandKind::FlattenTransparency { pages }`; nothing to flatten → `changed: false`, no entry. `FlattenTransparencyReport { changed, pages: Vec<PageFlattenReport>, disclosures }`; `PageFlattenReport { page, found: TransparencyUse, mode: Option<FlattenMode>, vector_regions, rasterised: Vec<RasterisedRegion { rect, reason }>, text_runs_outlined, strokes_outlined, spot_inks, annotations_left, notes }`; `RasterReason` `Image` / `Shading` / `Group` / `NotModelled` (`as_str()`). Disclosures (rule 4): rasterised areas with ppi and reason, text outlined, spot inks redrawn in process colour, annotations left. Errors: `FlattenPpiOutOfRange { ppi, min, max }`, `PageOutOfRange`, `TransparencyFlattenFailed { page, reason }`. Implementing `TransparencyFlattener` yourself: return `FlattenedPage { content, images: Vec<RasterPatch { name, width, height, rgb }>, .. }`; `content` is a balanced `q … Q` in default user space naming each patch by `/name Do`. All report types are `#[non_exhaustive]`. CLI: `pdfcer flatten-transparency IN [--pages LIST] [--outline-text] [--outline-strokes] [--ppi N] -o OUT [--mode] [--verify-undo]`. |
| Which annotations cannot be flattened | `annotation_flatten_refusals(&self, page_index: usize) -> Result<Vec<AnnotFlattenRefusal>, EditError>` | `Pass 360.0`. Pure query: every non-pop-up annotation on the page `flatten_annotations` would refuse, and why. Document-level refusals are `flatten_refusal`'s. Use it to grey out a per-annotation Flatten command. |

### 1.14 Form refusal preflights (5) — see §6.4 for whether they are load-bearing

| I want to… | Call | Returns |
|---|---|---|
| Ask whether filling would be refused | `fill_refusal(&self) -> Option<EditError>` | ⚠️ **Strict subset** of what a fill enforces. |
| Ask whether field/widget deletion would be refused | `deletion_refusal(&self) -> Option<EditError>` | |
| Ask whether a rename would be refused | `rename_refusal(&self) -> Option<EditError>` | |

`edit.rs`: *"**there are documents where filling is offered and
deletion is refused.** They are not rare — a certified fillable form is the
ordinary case."* Gating a Delete control on `fill_refusal` ships a button that
always errors.

| Why a flatten would refuse, before attempting it | `flatten_refusal(&self) -> Option<EditError>` | `None` when a flatten would proceed. |
| Where a page's widgets are | `widget_rects(&self, page_index: usize) -> Vec<(ObjId, [f64; 4])>` | Annotation id and `/Rect`. A **query**, not an edit — useful for hit-testing and for reporting orphans (see `insert_pages`). |

### 1.15 Annotations (26) — detail in part 3

| I want to… | Call | Returns |
|---|---|---|
| Author a geometric markup | `add_markup(&mut self, page_index, spec: &MarkupSpec) -> Result<ObjId, EditError>` | New annotation id. Exactly `add_markup_with(.., &MarkupOptions::default())`. |
| Author a geometric markup **with options** | `add_markup_with(&mut self, page_index, spec: &MarkupSpec, options: &MarkupOptions) -> Result<ObjId, EditError>` | `Pass 81.1` + `Pass 150.0`. `MarkupOptions` now carries `opacity: Option<f64>` (§12.5.2 Table 164 `/CA`) **and `note: Option<MarkupNote>`** (`/Contents` + `/T` + `/M`). **`highlighter: bool`** (`Pass 695.0`) paints a `/Square`, `/Circle`, `/Ink`, `/Polygon` or cloud as a highlighter: `/BM /Multiply` on the annotation and a `/GS0 gs` (Multiply) in its `/AP`, as `/Highlight` carries; other subtypes ignore it (`annot_author::takes_highlighter(&MarkupSpec) -> bool`). It is the same field on `annot_author::AppearanceOptions`. Regenerating verbs (resize, reshape, restyle, ink edit) keep it, reading `annot_author::is_highlighter(&Dict) -> bool` (`/BM` is `/Multiply`). The shell chooses the wash itself: CLI `annotate --highlighter` authors a borderless fill (a stroke for ink) defaulting to yellow. **One verb, one undo entry** — see the two notes below. |
| Draw a geometric markup **as page content** | `add_markup_as_content(&mut self, page_index, spec: &MarkupSpec, options: &MarkupOptions) -> Result<MarkupContentOutcome, EditError>` | `Pass 356.0` (G043). The same bytes `add_markup_with` would put in `/AP` `/N`, appended to `/Contents` (§7.8.2) through `paste_objects` — so **one undo entry**, `q`…`Q`-wrapped, resources (Highlight's Multiply `/ExtGState`) bound under fresh names, and the **strict** certification gate (it modifies page content), not the annotation one. No annotation is created; the result is ordinary vector objects that `move_objects`/`transform_objects`/`delete_objects` take. `MarkupContentOutcome { objects: Range<usize>, paste: PasteOutcome }` (`#[non_exhaustive]`): `objects` is the index range in `page_objects` after the call (the page's LAST objects; select it to hand the shape on). `opacity` becomes a bound `/ExtGState` with `/CA` and `/ca` (§8.4.5 Table 57); `dash` draws as on the annotation; `note` is **not written** and is disclosed in `paste.disclosures`. Refuses bad opacity/geometry before writing anything. Text-bearing kinds have no `MarkupSpec` form, so this takes geometric shapes only. |
| Author a text-bearing annotation | `add_text_annotation(&mut self, page_index, spec: &TextAnnotSpec) -> Result<ObjId, EditError>` | FreeText / Text+`/Popup` / Stamp. Exactly `add_text_annotation_with(.., &MarkupOptions::default())`. |
| Author a text-bearing annotation **at an opacity** | `add_text_annotation_with(&mut self, page_index, spec: &TextAnnotSpec, options: &MarkupOptions) -> Result<ObjId, EditError>` | `Pass 81.1`. The twin of the above, shipped in the same Pass because Table 164 is the **markup-annotation** entry list and a sticky note is a markup annotation. `/CA` goes on the parent, never on its `/Popup`. |
| Author a **sound** annotation — an icon that plays a clip | `add_sound_annotation(&mut self, page_index, spec: &SoundSpec, options: &MarkupOptions) -> Result<ObjId, EditError>` | `Pass 261.2`, §12.5.6.16 + §13.3. Returns the `/Sound` annotation id; ONE undo entry. `SoundSpec::new(rect, sound: SoundData)` (speaker, mid-blue), then set `icon: SoundIcon` (`Speaker` default, `Mic`, `Other(bytes)`) and `color`. The samples are written as an indirect Flate stream `/Type /Sound` with `/R /C /B /E` always present (defaults included) and never `/CO`/`/CP`. `SoundData` comes only from `pdfcer_3d_annot::sound::SoundData::from_wav(bytes, &WavImportOptions) -> Result<WavImport, WavError>`; `WavImport.conversions: Vec<SoundConversion>` lists what changed (`FloatToSigned16`, `Resampled`, `Downmixed`) and a shell MUST show it. `WavImportOptions { rate_policy: SoundRatePolicy::{KeepNative (default), SpecRate}, downmix: bool }` — the §13.3 portable-rate `shall` contradicts its own paragraph, so it is a setting. Deprecated in PDF 2.0 (a GUI should say so when offering it). `AnnotKind::Sound` (new variant). Guards as `add_file_attachment_annotation`. |
| Author a **screen** annotation — a region that plays an embedded video or audio clip | `add_screen_annotation(&mut self, page_index, spec: &ScreenSpec, options: &MarkupOptions) -> Result<ObjId, EditError>` | `Pass 261.3`, §12.5.6.18 + §12.6.4.13 + §13.2. Returns the `/Screen` id; ONE undo entry covering the whole chain: screen (always `/P` and a pdfcer `/AP` — frame + play triangle), rendition action (`/OP 0`, `/AN` = the screen) as `/A` or `/AA /PO`, indirect media rendition `/S /MR`, media clip data `/S /MCD` with `/CT` and `/P << /TF >>`, `/Type /Filespec` + `/EF`, embedded file stream. `ScreenSpec::new(rect, file_name, content_type, bytes)`, then set `title` (`/T` — a title, not an author: `options.note`'s author is NOT written), `color`, `trigger: ScreenTrigger::{Click (default), PageOpen}`, `temp_access: MediaTempAccess::{Never, Access (default), Always}`. `Access` departs from the standard's `TEMPNEVER` default (some players refuse to play without a temp file) — a shell MUST disclose it, and should say playback depends on the reader (no codec is required). The MIME type is the caller's; the CLI infers it from the extension and says so. The file is not in `/EmbeddedFiles`. `AnnotKind::Screen` (new variant). Guards as `add_file_attachment_annotation`. |
| Author a **3D** annotation — an embedded U3D or PRC model | `add_3d_annotation(&mut self, page_index, spec: &ThreeDSpec, options: &MarkupOptions) -> Result<ThreeDEmbedOutcome, EditError>` | `Pass 419.1`, §13.6.2 Table 298 + §13.6.3 Table 300. ONE undo entry: the `/3D` annotation (`/3DD` → a direct reference to its own Flate 3D stream `/Type /3D /Subtype /U3D|/PRC`, `/3DA << /A XA|PO|PV >>`), its `/AP /N` poster, and the poster image XObject when one is supplied. No `/VA`/`/3DV`: the reader opens on the model's default view. `pdfcer_threed::ThreeDSpec::new(rect, bytes)` sniffs the format (`U3D\0` / `PRC`); `with_format(rect, format, bytes)` states it and accepts unsigned bytes; both refuse empty data, STEP (not legal in a `/3D` stream) and a stated/sniffed mismatch — `EditError::ThreeD(ThreeDEmbedError::{Empty, Unrecognised, NotEmbeddable, Mismatch})`, re-checked by the verb. Then set `poster: Option<ImportedImage>` (contain-fitted, EXIF orientation honoured), `render_poster: bool` (default `true`), `activation: ThreeDActivation::{Click (default), PageOpen, PageVisible}`. **Poster when `poster` is `None`** (`Pass 440.0`, decision 180): a PRC model that meshes is rendered from pdfcer's default view (`pdfcer_3d::DEFAULT_VIEW_DIRECTION` = from above the front-right corner, z up, 30° perspective, tree colours and textures, white background, 2 px/pt capped at 2048 px) — needs `pdfcer-core`'s `3d` feature (default on; a `default-features = false` consumer must enable it); otherwise the placeholder frame and wireframe cube in `color`, with `/C` written. `ThreeDEmbedOutcome::poster: ThreeDPoster::{Supplied, Rendered(RenderedPoster), Placeholder(PlaceholderReason)}` says which; `PlaceholderReason::{Requested, NotDecoded { format }, NoDecoder, Undecodable { why }}` (Display) says why. **★ Disclose a `Rendered` poster as inferred**: it is pdfcer's view, not the file's — `RenderedPoster` carries `width`, `height`, `meshes`, `triangles`, `wires` (wire tessellations, drawn as lines in their colours), `markups_skipped`, `compressed_rebuilt`, `compressed_best_fit` (of those, rebuilt by a best-fit search — disclose it as `AssembledModel::best_fit`), `compressed_skipped`, `uncoloured_meshes`, `textured_meshes`, `texture_notes: Vec<(String, usize)>` (each reason a texture drew otherwise than stored, as `AssembledModel::texture_notes`), `alpha_unset_meshes` (meshes drawn opaque because a zero material alpha under a style with no transparency was read as unset, `StyleAlpha::ZeroUnset`; disclose it), `unplaced`. **★ Disclose:** the header version is never raised — `ThreeDEmbedOutcome::below_required_version()` is `true` when the document predates the format (U3D 1.6, PRC 2.0), and a reader may then show only the poster. pdfcer shows the poster only; it has no 3D viewer. `resize_annotation` redraws a pdfcer-drawn poster at the new size (any factors); `move_annotation` and copy/paste work as for any annotation. `AnnotKind::ThreeD` (new variant). CLI: `pdfcer 3d-embed IN --model FILE --page N --rect x0,y0,x1,y1 [--format auto|u3d|prc] [--poster IMAGE | --placeholder-poster] [--activate click|page-open|page-visible] [--lighting auto|artwork|cad|…] [--apply -o OUT]`; with `auto` (default) a model converted from glTF gets a `Default` view at the poster's camera lit `/CAD`, since it carries no lights and draws black under `/Artwork`. |
| Replace a **3D** annotation's poster | `set_3d_poster(&mut self, page_index, annot_id: ObjId, image: &ImportedImage) -> Result<ThreeDPosterOutcome, EditError>` | `Pass 440.0`, §13.6.2 Table 298 `/AP`. ONE undo entry (`CommandKind::SetThreeDPoster`): a new image XObject, a new appearance stream drawing it contain-fitted in `/Rect` exactly as `add_3d_annotation` fits a supplied poster, and the annotation with only `/AP /N` replaced (other `/AP` entries kept). The 3D stream, `/3DD`, `/3DA`, views and `/C` are untouched, so `extract_3d` returns the same bytes; the old appearance stream stays in the file, unreferenced by this annotation. Afterwards `list_3d_with_notes` reports `has_poster`. `ThreeDPosterOutcome { annot_id, appearance_id, poster_image_id }`. Refusals in order: `DocumentEncrypted`, the certification gate, `PageOutOfRange`, `ObjectCreationWouldExposeHiddenObjects`, `AnnotationNotFound` (not in the page's `/Annots`), `ThreeD(ThreeDEmbedError::NotA3dAnnotation { subtype })` (RichMedia included), `AnnotationLocked` (Table 165 bit 8), `AnnotationRectMissing`. CLI: `pdfcer 3d-poster IN --index N --image IMAGE [--apply -o OUT]` (`N` as `3d-list` numbers it). |
| Write a **3D** annotation's **named views** (`G168`) | `set_3d_views(&mut self, page_index, annot_id: ObjId, views: &[ThreeDSavedView], default: Option<usize>) -> Result<ThreeDViewsOutcome, EditError>` | §13.6.3 Table 300, Table 298, Table 304/305. ONE undo entry (`CommandKind::SetThreeDViews`) writing the 3D stream and the annotation, plus any indirect view a change lands in. A view from `saved_3d_views` keeps its dictionary: unchanged stays as it was (a reference stays a reference), changed has only the changed fields' keys replaced (a new camera also drops `/U3DPath`), so `/BG`, `/SA`, `/NA`, `/IN` and unknown keys survive; a view read from elsewhere is written whole and disclosed. The stream's `/VA` is REPLACED by one entry per view, in order (`/Type /3DView /XN name /MS /M /C2W /CO`, plus `/P << /Subtype /O /OS /OB >>` or `<< /Subtype /P /FOV /N /PS /W >>` — `/N` because Table 305 requires it, `/PS /W` because Acrobat will not activate a perspective view that omits it — and `/LS << /Type /3DLightingScheme /Subtype … >>` when the view has `lighting`, and `/RM << /Type /3DRenderMode /Subtype … >>` when it has `render_mode` (each entry at its Table 307 default, and a non-finite `/O` or `/CV`, left out; colours clamped to 0–1); no `/P` for a perspective view with no field of view, which a reader takes as 90°), and `/DV` and the annotation's `/3DV` both become the integer `default` (or are removed when `None`, so an older `/3DV` cannot outrank the new views). Empty `views` removes `/VA`, `/DV` and `/3DV`. The stream's data is untouched (`extract_3d` returns the same bytes). Build views with `ThreeDSavedView::new(name, c2w)` + `with_orbit_distance` / `with_perspective(fov_deg)` / `with_orthographic(scale, OrthoBinding)` / `with_lighting(ThreeDLighting)` / `with_render_mode(ThreeDRenderMode)` / `with_measurement(ThreeDMeasurement)` (written as `/MA`, ISO 32000-2 Table 315, one direct `/Type /3DMeasure` dictionary each, every `Some` key and never `/S`), or, behind feature `3d`, `ThreeDSavedView::from_camera(name, &pdfcer_3d::Camera, aspect)`. `ThreeDViewsOutcome { annot_id, stream_id, views_before, views_after, default, shared_stream, disclosures }` (`#[non_exhaustive]`); `disclosures` states the orthographic scale reading (any orthographic view), that measurements are a PDF 2.0 feature shown as written (any measurement; the header version is not raised), that a measurement's comment link was dropped (any `has_comment`), and a stream reached through a `/3DRef` (`shared_stream`: every annotation naming it gets the views). Refusals: `ThreeD(TooManyViews { count, max })` over `MAX_3D_VIEWS` (4096), `ThreeD(ViewNameEmpty { index })`, `ThreeD(ViewInvalid { index, why })` (non-finite or zero-axis matrix, negative orbit, scale ≤ 0, FOV outside 0–180, over `MAX_3D_MEASUREMENTS` measurements, a measurement missing a key its kind requires or holding a non-finite number: `why` names it), `ThreeD(DefaultViewOutOfRange { index, count })` — all before anything is looked up; then the `set_3d_poster` annotation refusals (a missing `/Rect` is allowed), then `ThreeD(NoThreeDStream)`. CLI: `pdfcer 3d-views IN --index N --view front --view top [--up x|y|z] [--ortho] [--default top] [--measure X,Y,Z:X,Y,Z --units mm] [--measure-perpendicular A:B:DIR --units mm] [--measure-angle V:A:B] [--measure-radius P1:P2:P3 --units mm] [--note X,Y,Z:TEXT] [--apply -o OUT]`, or `--clear`; each `--measure*` and `--note` is one measurement (`ThreeDMeasurement::linear`, `perpendicular`, `angular`, `radial`, `comment`) added to every view, in the plane facing its camera; `--units` is required by, and only allowed with, the kinds that have a length; points that draw nothing exit 9 naming the flag and its number; `3d-list` prints one `measure` line per stored measurement. |
| Change **one saved view's measurements** (`G274`) | `set_3d_view_measurements(&mut self, page_index, annot_id: ObjId, view_index, measurements: &[ThreeDMeasurement]) -> Result<ThreeDViewMeasuresOutcome, EditError>` | ISO 32000-2 §13.6.4 Table 315 `/MA`, §13.6.7.3. ONE undo entry (`CommandKind::SetThreeDViews`) writing ONE object, and never the annotation: the view when `/VA` refers to it and only once, else an indirect `/VA` array, else the 3D stream (its data unchanged). `view_index` indexes `saved_3d_views().views`, which skips a `/VA` entry that is not a dictionary. A measurement equal to one read from the view keeps its original entry, `/S` and unknown keys included, and is not re-validated; an entry pdfcer cannot read stays in position. Removing everything readable from a list with no unreadable entries removes `/MA`. A list the view already holds writes nothing and makes no undo entry (`written: None`). Outcome: `annot_id`, `stream_id`, `view_index`, `written: Option<ObjId>`, `measurements_before`, `measurements_after`, `unread_entries_kept`, `shared_stream`, `disclosures` (measurements are PDF 2.0, a new measurement's comment link not written, a removed one that had a link, unreadable entries kept, a shared stream). Refused: `ThreeDEmbedError::ViewIndexOutOfRange { index, count }`; `ViewInvalid` for more than 4096 or a new measurement missing a key its kind requires; otherwise as `set_3d_views`. CLI: `3d-view-measures`. |
| Write a placed model's **lit opening view** (`G247`) | `set_3d_opening_view(&mut self, page_index, annot_id: ObjId, spec: &ThreeDSpec, lighting: Option<ThreeDLighting>, converted: bool) -> Result<Option<ThreeDOpeningView>, EditError>` | §13.6.3 Table 300, §13.6.4.5 Table 309. The one place the opening view is decided, so every shell writes byte-identical `/VA`. Lighting: `lighting`, or with `None` (automatic) `Cad` when `converted` (a glTF model without lights; pass `false` for one with lights, which then light it) and otherwise **nothing is written** and `Ok(None)` returns (`threed::opening_lighting`). Camera: `threed::opening_view(&spec)` — the view named `OPENING_VIEW_NAME` ("Default") built by `ThreeDSavedView::from_camera` from `pdfcer_3d::default_view_camera(&model, aspect)`, the camera the rendered poster uses, with `aspect` = `spec.rect` width / height; with no camera (not PRC, does not mesh, no feature `3d`) the view has no `/C2W` and the reader places it. Written through `set_3d_views(page, annot, &[view], Some(0))`: one undo entry, replaces any views. `spec` must be the spec passed to `add_3d_annotation` (the model is not read back). `ThreeDOpeningView { lighting, automatic, framed, view, outcome: ThreeDViewsOutcome }` (`#[non_exhaustive]`); `disclosure()` is the rule-4 line (scheme + framing), shown with `outcome.disclosures`. Errors: as `set_3d_views`. CLI: `pdfcer 3d-embed … --lighting auto|cad|…` calls it and prints `note: <disclosure>`. |
| Author a **caret** — where text goes | `add_caret_annotation(&mut self, page_index, spec: &CaretSpec, options: &MarkupOptions) -> Result<ObjId, EditError>` | `Pass 261.1`, §12.5.6.11. Returns the `/Caret` id; ONE undo entry. `options.note` is the text to insert (`/Contents`) plus `/T`/`/M`; `opacity` and `layer` apply. `CaretSpec::new(rect)` (mid-blue), then set `color` and `symbol: CaretSymbol` (`None` default — `/Sy` omitted; `Paragraph` writes `/Sy /P` and draws ¶). `/RD` is never written. The artwork is pdfcer's own. Advisory: page content is untouched. `AnnotKind::Caret` (new variant). Guards as `add_file_attachment_annotation`. |
| Author an **image stamp** — a picture as a comment | `add_image_stamp(&mut self, page_index, rect: Rect, image: &ImportedImage, options: &MarkupOptions) -> Result<ObjId, EditError>` | `Pass 443.0` (G095), §12.5.6.12. ONE undo entry: an image XObject (same writer as `add_image`, so alpha becomes an `/SMask` and the stamp is transparent there), a form drawing it contain-fitted and centred in `rect` (EXIF orientation honoured), and a `/Stamp` with `/Rect = rect`, `/F` Print and **no `/Name`**. `options` supplies `/CA`, the note and the layer. Page content is untouched. `resize_annotation` re-fits the image in the new box. Refusals: the `MarkupOptions` ones, then `DocumentEncrypted`, the annotation certification gate, `PageOutOfRange`, `ObjectCreationWouldExposeHiddenObjects`. CLI: `pdfcer add-image-stamp IN --image FILE --page N --rect llx,lly,urx,ury [--opacity A] [--note T [--author A]] [--layer NAME \| --layer-id N] -o OUT`; the result line carries `stamp=`, `pixels=WxH` and `smask=0\|1`. |
| Author a **Replace Text** edit (caret + strikeout, grouped) | `add_replace_text(&mut self, page_index, caret: &CaretSpec, struck: &[Quad], options: &MarkupOptions) -> Result<ReplaceTextAdded, EditError>` | `Pass 261.1`. ONE undo entry, both appended to `/Annots` caret-first. The **caret is the group primary**: `/IT /Replace`, carries `options.note` (the replacement text). The **strikeout** (over `struck`, in `caret.color`) has `/IRT` → caret, `/RT /Group`, `/IT /StrikeOutTextEdit` and no note of its own. The standard is silent on this pairing; the shape is the empirical Acrobat convention, so Acrobat regroups it as one comment. `ReplaceTextAdded { caret_id, strike_out_id }` (`#[non_exhaustive]`, `Copy`). `EmptyGeometry` for empty `struck`, then the usual guards. `AnnotKind::ReplaceText` (new variant). |
| Place one page's artwork on a page | `place_page_artwork(&mut self, source: &DocumentView<'_>, source_page: usize, page_index: usize, rect: Rect) -> Result<PlacedArtwork, EditError>` | `Pass 293.0`. The artwork becomes a **form XObject** behind a `/Stamp` annotation's `/AP` `/N` — vector, selectable, and the target page's content stream is **never touched** (R47). One undo entry for the form, the annotation, the imported resource closure and the `/Annots` patch. Reports scaling (§12.5.5 stretches anisotropically — normative), what was left behind on the source page (annotations, **widgets — the dynamic-stamp number**), and how much the file grew. Refuses with `SourcePageOutOfRange` for the SOURCE's index, distinct from `PageOutOfRange`. |
| Place one page of another PDF as page content | `place_page_content(&mut self, source: &DocumentView<'_>, source_page: usize, page_index: usize, rect: Rect) -> Result<PlacedPageContent, EditError>` | `Pass 450.0`. The same form XObject as `place_page_artwork`, drawn by a new appended content stream `q cm /Fx Do Q` — no annotation. Renders as the stamp would; the form's own `/Resources` keep its names apart from the page's (`resources_renamed` is always 0). Same disclosures, with `content_id` instead of `annot_id`. One undo entry (`CommandKind::PlacePageContent`). Gates as `add_svg`; a zero-area `rect` is `ImageRectDegenerate`. CLI: `place-stamp --as-content`. |
| Preview which style RUNG a run would take | `preview_style_ladder(&self, page_index, find, pinned_span, want: impl Into<StyleTarget>, options: &FormatOptions) -> Result<StyleLadder, FormatError>`; with donors, `preview_style_ladder_with_donors(.., options, donors: &[FontEmbedPlan])` (`Pass 142.3`) — pass the SAME donors the commit will offer, or the preview cannot see rung 3 | `Pass 295.0`. Read-only, cheap enough for a hover: runs the SAME planner `format_text` runs, stages nothing. **Not `preview_style_resolution`**, which previews the R90 gate — that answers *"no real face on this page claims the style"* and is blind to rung 2 (the standard-14 sibling needs no font file and is not on the page), so a tooltip built on it predicted synthesis while the commit bound a real `Helvetica-Bold`. Pass the options the commit will use: under `StylePolicy::Refuse` this returns `SynthesisRefusedByPosture`, which is the honest preview of a commit that would refuse. |
| Read a placed stamp's label + size | `stamp_label_parameters(&self, annot_id: ObjId) -> Result<Option<StampLabelParameters>, EditError>` | `Pass 292.0`. `None` = not a stamp pdfcer can describe (Acrobat's custom stamps are artwork). **Read `size_source` before presenting the number**: `DeclaredInDa` / `RecoveredFromAppearance` / `DaUnreadable` are three different facts. Read-only twin for callers with no session: `annot::stamp_label_parameters_in`. |
| Author a text-bearing annotation **and hear what was decided** | `add_text_annotation_reporting(&mut self, page_index, spec: &TextAnnotSpec, options: &MarkupOptions) -> Result<TextAnnotOutcome, EditError>` | `Pass 291.0`. Identical work, guards and single undo entry; returns `TextAnnotOutcome { annot_id, rect, stamp_label_fit, applied_autosize, unencodable_chars }` instead of only the id. **The only route to a stamp's fit outcome** — `rect` is also the *post-fit* rectangle, which `GrowToText` widens. Added rather than substituted: widening the two verbs above would break every existing call site to serve callers that want the disclosure. See §12 of `03-capabilities.md` for `StampLabelFit`. |
| Author a `/Redact` mark (non-destructive) | `add_redaction(&mut self, page_index, spec: &RedactSpec) -> Result<ObjId, EditError>` | A **mark**. Nothing is removed yet. |
| Mark everything **outside** a rectangle (inverse redaction) | `mark_redaction_outside(&mut self, page_index, keep: Rect, appearance: &RedactAppearance) -> Result<ObjId, EditError>` | `Pass 694.1`. One `/Redact` whose `/QuadPoints` are the up-to-four strips around `keep` (`Quad::outside(keep, outer) -> Vec<Quad>`, also pub). `outer` is the MediaBox united with every content object's painted bounds plus 1 pt, **not** the CropBox, so content a crop hides cannot survive the apply. Anything crossing `keep`'s edge is caught by a strip. Removes nothing until `apply_redactions`. One page per call: a shell offering a range calls it per page with that page's own rectangle, never reusing one page's rectangle silently. Errors: `PageOutOfRange`, `RedactOutsideNothing { page_index }` (keep covers the whole extent), the content-read refusals, then `add_redaction`'s. CLI: `redact-mark IN --rect X0,Y0,X1,Y1 --outside`. |
| Un-mark a redaction | `delete_redaction_mark(&mut self, annot_id) -> Result<(), EditError>` | Refuses any non-`/Redact` annotation. ⚠️ **Also refuses with `FieldObjectIsInPageTree` since `Pass 191.1`** when `annot_id` is a page or page-tree node. `delete_annotation` guarded before *routing* here — but this is a public verb the GUI and the CLI call **directly**, and that route bypassed the guard entirely: **a guard installed on one route is not a guard on the verb**, so it now lives inside this one. ✅ **Its `/AP` `/N` is COLLATERAL and is FILTERED, not refused** — a malformed appearance must not make the mark permanently undeletable, so the call still returns `Ok` and simply does not free the wrong-kinded pointee. **Do not write an error path for that half.** §6.8. |
| **Apply** every `/Redact` mark (destructive, into the session) | `apply_redactions(&mut self) -> Result<RedactionReport, RedactError>` | **`Pass 250.1`, `pdfcer-gui` request 2026-09-04.** Removes the marked content INTO the session so Save commits it, instead of writing a file immediately. **FINALIZES** the document: it collapses the session onto a clean, fully-rewritten redacted base and **clears undo** (the operator ruled 2026-09-04 that a redaction cannot be undone; a shell MUST disclose that). ★ **No save mode is refused** — because the base is now clean, an incremental save appends to already-redacted bytes and cannot leak, so the refuse-guard the request's §4.1 asked for is unnecessary here (it assumed a redaction left in a dirty set over the ORIGINAL base). The undo-preserving *deferred* variant that WOULD need the guard shipped as `Pass 250.2` — see `apply_redactions_deferred` / `save_applying_redaction` below. Returns the removal `RedactionReport` (verify absence against the SAVED bytes); the session is left UNCHANGED on any error (no half-redaction). |
| Has a redaction been finalized? | `has_applied_redaction(&self) -> bool` | `Pass 250.1`. Disclosure signal, not a save gate. |
| **Stage** a redaction to apply AT SAVE, undo-preserving | `apply_redactions_deferred(&mut self) -> Result<RedactionReport, RedactError>` | **`Pass 250.2`.** The undo-preserving counterpart to `apply_redactions`. Does **not** touch the session — base, overlay and the **full undo/redo history** are left intact, so the operator keeps editing and undoing freely. Returns a **preview** report of what *would* be removed. While staged, `has_pending_redaction()` is true and **both ordinary save modes are refused** by name (`WriteError::RedactionPending`) — this is the §4.1 leak-guard the eager collapse did not need (the un-redacted content is still live). Save via `save_applying_redaction`, or clear with `cancel_pending_redaction`. On any error the flag is not set. |
| Is a deferred redaction staged? | `has_pending_redaction(&self) -> bool` | `Pass 250.2`. While true, ordinary saves return `WriteError::RedactionPending`. |
| Un-stage a deferred redaction | `cancel_pending_redaction(&mut self)` | `Pass 250.2`. Clears the flag; the session was never mutated by staging, so nothing else changes. Idempotent. |
| **Save** applying a staged redaction (the only save allowed while pending) | `save_applying_redaction(&self, &SaveOptions) -> Result<(Vec<u8>, RedactionReport), RedactError>` | `Pass 250.2`. Runs the removal over the session's CURRENT state and returns clean redacted full-rewrite bytes + report. Takes `&self` — **does not mutate the session**, so undo survives the save. The bytes are single-revision with content already gone (no leak in any later save); verify absence against these SAVED bytes. |
| **Choose how far a redaction may reach beyond the marked regions** | `set_residual_scope(&mut self, scope: redact::ResidualScope)` / `residual_scope(&self) -> redact::ResidualScope` | **`Pass 310.0`, operator report 2026-09-17: redacting one phrase removed matching text the operator never selected.** Applying a mark removes the content under its geometry — that is not configurable. What this governs is the **residual sweep** that runs afterwards over every object in the file. Three settings: `MarkedOnly` (the sweep reports and changes nothing), **`HiddenCarriers` — the default** (scrub `/Info`, XMP and dictionary string entries; leave drawable page content alone), and `WholeDocument` (blank matching text anywhere, including pages the operator did not mark). Set on the SESSION, so `apply_redactions`, `apply_redactions_deferred` and `save_applying_redaction` cannot disagree; survives the collapse `apply_redactions` performs. ★★ **A narrower scope changes what pdfcer EDITS, never what it TELLS YOU** — every declined match is counted in `RedactionReport::residual_matches_left`, recorded as `CarrierAction::FoundNotScrubbed`, and named by object id in a report note. ⚠️ **Ask `has_unscrubbed_matches()` for that, not `has_disclosed_residuals()`** — the latter means pdfcer *could not* act and drives the CLI's non-zero exit; found-and-deliberately-left is a different fact and must not fail a redaction. The two needle sets differ by design: invisible carriers match on tokens, drawable content only on whole redacted runs, because redacting `INVOICE 4412` must not make `INVOICE` an independent needle. **No persisted settings key yet** — the shell passes the operator's choice per session; the CLI spells it `--residual-scope`. |
| Delete any annotation | `delete_annotation(&mut self, annot_id) -> Result<AnnotationDeletion, EditError>` | **Routes** to the two specialised verbs above for `/Redact` and ce dimensions. ⚠️ **Refuses with `AnnotationObjectIsStructural` when the `/Annots` entry is the document catalog, the `/AcroForm`, a page-tree node or a page** (`Pass 190.1`) — **an entry in a structural array is not necessarily the kind of object that array is for**, and a page whose `/Annots` named the catalog produced a file with no page-tree root. Same shape as `delete_field`'s `FieldObjectIsInPageTree` above, in a second carrier; the guard is `refuse_if_in_page_tree` plus an identity check plus a `/Type` test (`/Type` is optional on an annotation, so its **absence** proves nothing and its **presence** naming something else is decisive). ★ The refusal lives in `annotation_deletion_guards`, which `annotation_deletion_preview` also calls, **so the dry run and the real run agree.** ⚠️ **Widened at `Pass 191.1`: the guard now runs over the whole removal SET, after the cascades rather than before them.** It had run on the *target* only, and this command deletes a set — the `/Popup` cascade joined it afterwards, un-guarded, and could take a page with it. A guard written over "the target plus whatever the cascades added" cannot be out-flanked by a cascade added later. §6.8. |
| **Move** any annotation | `move_annotation(&mut self, annot_id, dx, dy) -> Result<AnnotationMove, EditError>` | `Pass 149.0`. Translates `/Rect` **and every geometry key**. **Refuses** a widget and a ce dimension by name — see below. |
| **Move several annotations** as ONE undo entry | `move_annotations_each(&mut self, moves: &[(ObjId, f64, f64)]) -> Result<Vec<AnnotationBatchMove>, EditError>` | `Pass 584.0` (`G190`). All-or-nothing, input order. A ce dimension is re-placed by the drag rule (its label anchor moves by the delta and `place_dimension` gets the placement that point implies), so it stays on what it measures: `AnnotationBatchMove::Dimension { dimension, placement }`; every other annotation goes through `move_annotation`: `AnnotationBatchMove::Annotation(AnnotationMove)`. Refusals: `AnnotationLocked` for a locked annotation of either kind (Table 165 bit 8), any `move_annotation` / `place_dimension` refusal, `DimensionNotFound` for a degenerate ce dimension, `SelectionTooLargeForOneUndo`. `CommandKind::MoveAnnotation`. |
| **Delete several annotations** as ONE undo entry | `delete_annotations(&mut self, ids: &[ObjId]) -> Result<Vec<AnnotationDeletion>, EditError>` | `Pass 585.0` (`G191`). Every id is pre-flighted with `annotation_deletion_preview` before anything is deleted, so a refusal leaves the document untouched. An id a cascade already took (a pop-up whose parent went first, or an id named twice) is skipped: one `AnnotationDeletion` per annotation deleted **by name**, input order; a cascaded one is reported by the entry that took it. Routes ce dimensions and redaction marks as `delete_annotation` does. `CommandKind::DeleteAnnotation`. |
| **Resize several annotations** as ONE undo entry, keeping what applied | `resize_annotations(&mut self, targets: &[(ObjId, ResizeOptions)], anchor: (f64, f64), sx, sy) -> Result<AnnotationBatchOutcome<AnnotationResize>, EditError>` | `Pass 598.0` (`G202`). **Partial, not all-or-nothing:** each member runs `resize_annotation` with its own options; a refusal (`ResizeFixedSizeMarker`, a foreign appearance a non-uniform scale would distort, a lock) leaves that annotation unchanged and the others applied. `AnnotationBatchOutcome { results: Vec<(ObjId, Result<R, EditError>)> }`, input order, a repeated id kept once; `applied()` counts, `refused()` lists `(id, &EditError)`. The applied commands fold into one `CommandKind::ResizeAnnotation` entry; none applied pushes nothing. The only top-level `Err` is `SelectionTooLargeForOneUndo` (more than `MAX_UNDO_DEPTH` distinct ids), before anything runs. |
| **Rotate several annotations** as ONE undo entry, keeping what applied | `rotate_annotations(&mut self, ids: &[ObjId], pivot: (f64, f64), degrees: f64) -> Result<AnnotationBatchOutcome<AnnotationRotate>, EditError>` | `Pass 598.0` (`G202`). As `resize_annotations`, with `rotate_annotation` per member; `CommandKind::RotateAnnotation`. |
| **Preview** which members of a several-annotation resize/rotate would refuse | `resize_annotations_preview(...)` / `rotate_annotations_preview(...)` — same arguments and return as the verbs above | `Pass 598.0` (`G202`). Runs the batch and rolls it back: document, undo and redo stacks are left exactly as they were (evicted history restored). Takes `&mut self`; costs one full run, so call it once when a drag starts, not per frame. |
| Which ce dimension an annotation draws | `dimension_for_annotation(&self, annot: ObjId) -> Option<DimensionId>` | `G190`. `None` for every other annotation. Use it to route a selection without reading the whole ce-dimension model. |
| **Resize** any annotation | `resize_annotation(&mut self, annot_id, anchor: (f64, f64), sx, sy, opts: &ResizeOptions) -> Result<AnnotationResize, EditError>` | `Pass 151.0`. Scales `/Rect` **and every geometry key** about `anchor`. `/RD` scales by default; `/BS /W` does not — both are flags. **Re-authors the `/AP` only where pdfcer drew it**, refusing rather than distorting a foreign one. Same two refusals as `move_annotation`. |
| **Rotate** any annotation | `rotate_annotation(&mut self, annot_id, anchor: (f64, f64), degrees: f64) -> Result<AnnotationRotate, EditError>` | `Pass 155.0`. Turns geometry keys AND composes the rotation into the appearance's own `/Matrix` (§12.5.5 step a), so a FOREIGN appearance rotates correctly and nothing is redrawn. No options type — a rotation is an isometry, so no stroke can distort. `/Rect` grows to the upright box that bounds the result, which §12.5.2 requires. **★ The angle is applied AS GIVEN and the result is never snapped** — see below. **★★ `Pass 155.1` (2026-09-07): the verb is now COMPOSABLE — it was not, and the artwork grew on every turn after the first. `AnnotationRotate` gains `rect_derived_from`. See the box below.** |
| **Set** an annotation's rotation ABSOLUTELY | `set_annotation_rotation(&mut self, annot_id, anchor: (f64, f64), degrees: f64) -> Result<AnnotationRotate, EditError>` | **`Pass 155.2`, `pdfcer-gui` request 2026-09-07.** `degrees` is measured anticlockwise **from the annotation's authored orientation** — the same zero `Annotation::appearance_rotation_degrees` reports against, because both go through `annot::rotation_degrees`. Reads the current angle out of the file and applies the difference, so it is **idempotent**: setting 45 twice moves nothing the second time. This is what a typed properties field needs; `rotate_annotation` stays the drag-grip delta. Returns that verb's outcome unchanged, so `AnnotationRotate::degrees` is **the delta applied, not the absolute target**. ⚠️ **Refuses `AnnotationRotationUnreadable`** when the current angle cannot be read (no appearance stream — §12.5.2 requires `/Rect` upright, so there is nowhere to record one — or a `/Matrix` carrying a shear or a mirror, which is not an angle). It refuses rather than assuming zero: an operator typing 45 on an object already at 30 would silently get 75. **`rotate_annotation` still works on both**, because a delta needs no starting angle. |
| Preview an annotation deletion | `annotation_deletion_preview(&self, annot_id) -> Result<AnnotationDeletion, EditError>` | Pure `&self` query. |
| **Reorder** a page's annotations — the tab order | `reorder_annotations(&mut self, page_index: usize, new_order: &[ObjId]) -> Result<AnnotsReorder, EditError>` | `Pass 237.0`. Permutes the page's `/Annots` array, **moving references and nothing else** — no annotation dictionary is read or written, so every widget keeps its id, its field, its `/Parent` chain and its `/AA`. ONE undo entry. `new_order` is the page's indirect entries **by id**, each once; refuses `AnnotsNotAPermutation` (naming missing / unknown / repeated ids), `AnnotsDuplicateReference`, `TrapNetMustStayLast`, `AnnotStatesMismatch`. Honours the three `shall`s a permutation can break (TrapNet-last, `/AnnotStates`, `/GoToE` `/A`). **Reads `/Tabs`, never writes it** — see below. |
| **State** a page's tab order — write or remove `/Tabs` | `set_page_tabs(&mut self, page_index: usize, tabs: PageTabs) -> Result<PageTabs, EditError>` | The explicit act `reorder_annotations` never performs. `PageTabs::Absent` removes the entry; returns the value the page had before. ONE undo entry (`CommandKind::SetPageTabs`); writing the value already there records **nothing**. Only the page's own dictionary changes (`/Tabs` is not inheritable, §7.7.3.3). Refuses `TabsNeedPdf20` (`A`/`W` below PDF 2.0 — header or catalog `/Version`, whichever is later), `TabsBreakPdfUa` (the file's XMP declares `pdfuaid:part`: part 1 permits only `S`, part 2 `A`/`W`/`S`, an unreadable part is held to `S`; removal offends only on a page with annotations), `TabsValueUndefined` (`PageTabs::Other`), plus `CertificationForbidsChange`, `PageOutOfRange`, `NotADictionary`. A shell offering `/W` should disclose its contested tail (`TAB-A1`). CLI: `set-page-tabs`. |
| **Ask what order a reader tabs a page in** | `page_tab_sequence(&self, page_index: usize) -> Result<TabSequence, EditError>` | **`Pass 307.0`, `pdfcer-gui` request `G019`.** Pure `&self` query — nothing written, nothing staged, no command recorded. Answers all six `/Tabs` states: `/A` and `/W` are read off the array, `/R` and `/C` are **computed from `/Rect` geometry** with `/Rotate` applied and `/ViewerPreferences` `/Direction` honoured, `Absent` and an unknown name fall back to array order **as a disclosed convention**, and `/S` returns an **empty** sequence rather than a guess. `TabSequence::notes` is the rule-4 disclosure, ready to print verbatim. Refuses `PageOutOfRange`, `AnnotsNotAnArray`. **See the box below — the `derived` bool cannot say everything `basis` can.** |
| Choose whether a rich-text field's `/DS` or `/DA` fills unset run style | `set_rich_style_precedence(&mut self, precedence: richtext::RichStylePrecedence)` / `rich_style_precedence(&self) -> RichStylePrecedence` | Spec ambiguity RT-A6: §12.7.3.4 lets both `/DS` and `/DA` set font, size and colour and does not rank them. `RichStylePrecedence` (`#[non_exhaustive]`): `RichStyleFirst` (default; `/DS` wins) or `DefaultAppearanceFirst` (`/DA` wins; a `/DA` size of 0 counts as unset). Read by `fill_rich_text_field` and `regenerate_appearances`; the view-time synthesizer takes it via `WidgetAppearances::with_rich_style_precedence`. Settings key `rich_style_precedence` (`rich_style_first` / `default_appearance_first`); the shell reads the store and hands it over. CLI: `fill-field` and `regenerate-appearances` `--rich-style-precedence`. |
| Choose which reading of `/Tabs /W`'s contested tail to apply | `set_widget_tab_tail(&mut self, tail: WidgetTabTail)` / `widget_tab_tail(&self) -> WidgetTabTail` | `Pass 307.0`. Spec ambiguity `TAB-A1`: ISO 32000-2 Table 31 says the non-widget tail follows in `/Annots` order, §12.5.1 says row order, and the contradiction is unreported in the errata. Default `WidgetTabTail::ArrayOrder` (Table 31's). **Setting it never suppresses the disclosure** — a `/W` page's notes name the contradiction and the reading applied either way. Settings key `widget_tab_tail`; the shell reads the store and hands it over, as with `quad_point_order`. |
| Set the row/column grouping tolerance | `set_tab_row_tolerance(&mut self, points: f64)` / `tab_row_tolerance(&self) -> f64` | `Pass 307.0`. In points; clamped to `MIN_TAB_ROW_TOLERANCE`..=`MAX_TAB_ROW_TOLERANCE` (0..=72), and a non-finite value is **ignored** rather than stored — a `NaN` here would make no two annotations ever share a row. Default `DEFAULT_TAB_ROW_TOLERANCE` = **1.0**. Adjustable because §12.5.1 states no tolerance at all: the number is pdfcer's, so an operator whose forms disagree with it needs somewhere to say so. Settings key `tab_row_tolerance`. |

**The 3D verbs take a handle (decision 234, `Pass 805.0` step j).** The five
3D-model rows above — `add_3d_annotation`, `set_3d_poster`, `set_3d_views`,
`set_3d_view_measurements`, `set_3d_opening_view` — are called on
`annotations_mut().three_d()` on the session, which returns `ThreeDMut<'_>` (exclusive borrow; no
feature gate). Every 3D verb mutates, so there is no read handle; the `_mut`
name leaves `three_d()` free for one and collides with no existing
`EditSession` method. Names, arguments, returns and errors are unchanged.

> #### ★★ `Pass 155.1` — the rectangle is derived from the ARTWORK, and which rule was used is REPORTED
>
> **The defect this replaced, because a caller may still be holding the old
> claim.** Until 2026-09-07 the new `/Rect` was the upright bound of the four
> rotated corners of the **old `/Rect`**, and this document's own row said
> *"`/Rect` grows to the upright box that bounds the result"* without saying
> what "the result" was bounded from. That is right once and wrong every time
> after: turn 2 bounds an already-enlarged rectangle while the appearance's
> `/Matrix` has only reached 2θ, so §12.5.5 step (c) — which *"scales and
> translates"* **A** to fit the transformed `/BBox` onto `/Rect` exactly —
> **scales the artwork up** to fill the surplus.
>
> **The operator reported it himself**: *"the rotate bug in the review objects
> where the object gets larger with each enactment of the tool."*
> `pdfcer-gui` measured it in rendered pixels: on a 140 × 60 pt `/Square`, one
> 60° turn drew 243 × 302 device px (exactly right) while **four 15° turns
> drew 469 × 430** — 1.93× wider, 1.42× taller.
>
> **The rule now**, and it is a function of the artwork's current orientation,
> never of the previous rectangle. Three sources, tried in order, each named in
> `AnnotationRotate::rect_derived_from` (`RectDerivation`):
>
> | Variant | When | Composes? |
> |---|---|---|
> | `Artwork` | there is a usable appearance stream | **yes** — the rectangle is the `/BBox` through the composed `/Matrix`, bounded upright, times whatever anisotropic scale the previous placement was applying (so a producer's deliberately-stretched appearance keeps its stretch, and that factor is invariant) |
> | `Geometry` | no appearance, but `/L` `/Vertices` `/QuadPoints` `/CL` `/InkList` turned | **yes** — the bound of the rotated points plus the old border allowance, re-applied as a single scalar (four per-side insets do not survive a non-quarter turn, the same reason `/RD` is left alone) |
> | `PreviousRect` | neither | **NO** — a `/Square` or `/Circle` with no `/AP`, whose artwork *is* the rectangle. There is nowhere to record an orientation, so it genuinely grows on every turn. **Reported so a shell can stop**; give the annotation an appearance first if it needs a rotate grip. |
>
> **What a shell should do with it:** a rotate grip that ignores
> `rect_derived_from` re-introduces the operator's bug one level up, on the
> third of annotations that reach the `PreviousRect` rule.
>
> The acceptance criterion, as the requester supplied it: *N* rotations
> totalling θ and one rotation of θ produce the same drawn size.

> #### ★ `rotate_annotation` never snaps, and a caller comparing floats must expect that
>
> The angle is applied exactly as given. pdfcer does **not** round a
> near-integer result back to the integer, and does not snap to a grid.
>
> The consequence, measured (`Pass 164.0`): rotating `[20 20 90 90]` by
> **360°** about `(100, 100)` returns
> `[19.999999999999975, 20.000000000000007, 90, 90.00000000000003]` — the
> `sin`/`cos` of 2π in `f64`. The residual is ~**2.5e-14 pt**, roughly 1e-16 of
> a millimetre: no renderer, viewer or measurement can resolve it.
>
> **Why it is not rounded away.** A snap threshold is a number nobody chose on
> evidence, and it would silently move geometry an operator *did* intend to
> place off-grid. A full turn is also a legitimate edit request rather than a
> no-op to be optimised away — `rotate_annotation(id, anchor, 360.0)` writes,
> and reports that it wrote.
>
> **What a shell must do:** compare post-rotation `/Rect` values with a
> tolerance, never with `==`. A UI that decides "did this move?" by exact
> float equality will answer *yes* to a 360° turn and may loop.


| Ask whether annotation deletion is refused document-wide | `annotation_deletion_refusal(&self) -> Option<EditError>` | ⚠️ Takes no `annot_id`, so it cannot see the three per-annotation refusals. |

| Restyle an existing markup annotation | `set_markup_style(&mut self, annot_id: ObjId, style: &MarkupStyle) -> Result<MarkupStyleChange, EditError>` | Rebuilds the baked `/AP`. **`Pass 258.0`:** `MarkupStyle` is no longer `Copy`; `endings` is now `Option<StyleEdit<..>>` so `/LE` can be REMOVED and not merely set to `[/None /None]`; a new `dash: Option<StyleEdit<BorderDash>>` sets or clears a dashed border. **`Pass 264.3`:** `border_effect: Option<StyleEdit<f64>>` makes the border cloudy (`/BE /S /C /I i`, §12.5.4 Table 167, `i` in `0..=2`, else `BorderEffectIntensityOutOfRange`) or straight again (`Clear` removes `/BE`, and a cloudy square's `/RD`); `None` keeps it. `Square` and `Polygon` only (`MarkupStyleSupport::takes_border_effect`); a polygon made cloudy stays `/Polygon`. The cloud's bulge widens `/Rect` on a square too, so `rect_before != rect_after` there. A cloudy square's `/Rect` is now read back minus its `/RD` -- before, every restyle grew it by one bulge -- and its `/RD` is no longer reported in `dropped`. Refuses `StylePropertyNotApplicable` for a property the subtype has not -- ask `MarkupStyleSupport::for_subtype` first. **`Pass 539.0` (G153):** `interior` now applies to a `/Line` -- its `/IC` (§12.5.6.7 Table 175) fills the closed arrowheads, and `takes_interior` is `true` for `Line`. **BREAKING:** `MarkupSpec::Line` gains `interior: Option<Color>`. A `ClosedArrow` with no `/IC` is now stroked hollow, no longer filled with `/C`; pass `interior` for a solid head. A file's `/IC` on a line now survives a restyle; it used to be dropped. **`Pass 540.0`:** a NaN or infinite `opacity` is refused with `MarkupOpacityOutOfRange`; it used to be written as `/CA NaN`. **`Pass 646.19` (G235):** `endings` and `interior` now apply to a `/PolyLine` (1.7 Table 178: `/LE` for the first and last vertex, `/IC` fills closed heads); `takes_endings` and `takes_interior` are `true` for `PolyLine`, still `false` for `Ink`. The heads are baked along the first and last non-degenerate segments, and `reshape_annotation` re-bakes them. **BREAKING:** `MarkupSpec::PolyLine` gains `endings: (LineEnding, LineEnding)` and `interior: Option<Color>`; `(None, None)` with no interior bakes exactly as before (no `/LE`, no heads). A dashed `/Line` now dashes its shaft in the `/AP` (it was solid; only `/BS` carried the dash); heads on both subtypes stay solid. CLI: `annotate --line-endings START,END` (each `none`/`open`/`closed`; line and polyline only; defaults `open,open` and `none,none`), `set-markup-style --line-endings START,END|none`. **`Pass 781.2.d`:** `LineEnding` carries all ten ISO 32000-2 Table 179 styles (`Square`, `Circle`, `Diamond`, `OpenArrow`, `ClosedArrow`, `None`, `Butt`, `ROpenArrow`, `RClosedArrow`, `Slash`; `LineEnding::ALL`, `name`, `from_name`) and every one is baked on a `/Line`, `/PolyLine` and FreeText callout; `/IC` fills the five closed shapes (never on a callout). A file's ending outside the old three is no longer read as `None`, so a restyle keeps and draws it. **BREAKING:** an exhaustive `match` on `LineEnding` needs the seven new arms. `/Rect` grows for a reversed arrow, whose barbs reach past the end. CLI `--line-endings` takes any of the ten names in any case, plus `open`/`closed`. |
| **Re-span a text markup** | `respan_text_markup(&mut self, annot_id: ObjId, quads: &[Quad], modified: Option<&str>) -> Result<TextMarkupRespan, EditError>` | edit/markup_respan.rs | `Pass 546.0` (G152). Replaces a Highlight / Underline / StrikeOut / Squiggly's `/QuadPoints` with `quads` (unrotated page space, y-up, one per covered line, written in the session's `quad_point_order`) and re-bakes `/Rect` and `/AP` from one bake; colour, `/CA`, `/Contents`, replies and the object id are kept. **From a character span:** compute that span's quads exactly as you do for `add_markup` and pass them. `modified` stamps `/M` verbatim. One undo entry, `CommandKind::RespanTextMarkup`. `TextMarkupRespan { annot_id, subtype, quads_before, quads_after, rect_before, rect_after, appearance, dropped, mod_date_written }` (`#[non_exhaustive]`); a foreign appearance is named in `dropped`. Errors: `TextMarkupVerbOnOther` (new) on any other subtype, `EmptyGeometry` for no quads, `AnnotationVertexNotPlaceable` for a non-finite corner, `AnnotationLocked` (bit 8; LockedContents does not refuse), plus `reshape_annotation`'s document gates. CLI: `respan-markup --page --index (--quads Q | --rect R) [--modified D]`. |
| **Snap targets of a page's markups** | `markup_snap_geometry(&self, page_index: usize, hidden_layers: &BTreeSet<ObjId>) -> Result<Vec<SnapGeometry>, EditError>` | edit/markup_snap.rs | Request G281. Reads only, no undo entry. The snap targets of the page's Square, Circle, Line, PolyLine, Polygon, Ink and FreeText markups as the session holds them, for `vector::snap_candidates_with_markups`. ce dimensions are left out, as are popups, anything Hidden or NoView, anything on a layer in `hidden_layers`, and an annotation written directly in `/Annots`. Build once per page and again after any edit to its annotations. `PageOutOfRange`. Full contract: `01-reading-and-model.md`, Snapping. |
| **Snap targets of every object on a page** | `page_snap_geometry(&self, page_index: usize, model: Option<&PageObjects>, hidden_layers: &BTreeSet<ObjId>) -> Result<Vec<SnapGeometry>, EditError>` | edit/markup_snap.rs | Request G324. Reads only, no undo entry. `markup_snap_geometry`'s targets plus every other annotation (widgets as `FormField`, highlight quads as `TextMarkup`, stamps/links/notes as `Annotation`), the page's ce dimensions (`CeDimension`), and with `model` its images and text. Each geometry names its `SnapSource`. Hidden layers, Hidden/NoView annotations and hidden ce-dimension groups are left out. `PageOutOfRange`. Full contract: `01-reading-and-model.md`, Snapping. |
| **Add a link** | `add_link(&mut self, page_index: usize, rect: Rect, target: &LinkTarget, border: Option<&LinkBorder>) -> Result<ObjId, EditError>` | edit/link.rs | `Pass 547.0` (G161). Creates a `/Link` (§12.5.6.5) over `rect` with `/F` Print. `LinkTarget` (`#[non_exhaustive]`): `Page { page_index, view: DestView }` → `/Dest` array; `Named(Vec<u8>)` → `/Dest` written in the name's OWN namespace (a string for a `/Names` tree entry, a name object for a legacy catalog `/Dests` entry; an undefined name is refused); `Uri(String)` → `/A << /S /URI >>`, 7-bit ASCII only (ISO 32000-1 §12.6.4.7; percent-encode first). `border: None` writes `/Border [0 0 0]` (the spec default is a visible 1-pt border); `Some(LinkBorder::new(width, color).with_dash(d))` writes `/BS`, `/C` and a baked stroked `/AP`, because pdfcer-render paints only from `/AP`. One undo entry, `CommandKind::AddAnnotation { kind: AnnotKind::Link }`. Errors: `EmptyGeometry` (degenerate rect), `LinkUriInvalid { reason }` (new), `LinkBorderWidthInvalid { given }` (new; width must be finite and > 0), `NamedDestinationNotFound`, `PageOutOfRange`, plus the annotation document gates. CLI: `add-link --page P --rect R (--to-page N [--top Y] \| --dest-name NAME \| --uri URL) [--border-width W --border-color RRGGBB --dash 3,2]`. |
| **Re-target a link** | `set_link_target(&mut self, annot_id: ObjId, target: &LinkTarget) -> Result<LinkTargetChange, EditError>` | edit/link.rs | `Pass 547.0` (G161). Removes `/Dest` AND `/A` (they are mutually exclusive) and writes the new target as `add_link` does; rect, border and object id are kept. `LinkTargetChange { annot_id, replaced_action: Option<String> }` (`#[non_exhaustive]`) names the old action's `/S` (e.g. `"JavaScript"`) — **disclose it**, the operator may be removing a script. One undo entry, `CommandKind::SetLinkTarget`. Errors: `LinkVerbOnOther { id, subtype }` (new) on a non-Link, `AnnotationLocked` (bit 8), plus `add_link`'s target errors. CLI: `set-link-target --page --index (target flags)`. |
| **Set or remove a link border** | `set_link_border(&mut self, annot_id: ObjId, border: Option<&LinkBorder>) -> Result<LinkBorderChange, EditError>` | edit/link.rs | `Pass 547.0` (G161). Removes `/Border`, `/BS`, `/C` and `/AP`, then writes the border as `add_link` does (`None` = invisible). The target is kept. `LinkBorderChange { annot_id, appearance_replaced: bool }` (`#[non_exhaustive]`): true when an existing `/AP` was discarded. One undo entry, `CommandKind::SetLinkBorder`. Errors: `LinkVerbOnOther`, `AnnotationLocked`, `LinkBorderWidthInvalid`, `EmptyGeometry` (a visible border on a link with no usable `/Rect`). CLI: `set-link-border --page --index (--none \| --border-width W [--border-color C] [--dash D])`. |
| **Read a link's target and border** | `link(&self, annot_id: ObjId) -> Result<LinkReading, EditError>` | edit/link.rs | `Pass 571.0` (G178). Seeds a link form with exactly what `set_link_target`/`set_link_border` take, so an unchanged Apply writes nothing new. `LinkReading { annot_id, target: Option<LinkTarget>, action: Option<String>, border: Option<LinkBorder>, border_color: ColorEntry }` (`#[non_exhaustive]`). `target`: a `/Dest` name or string stays `Named` (NOT resolved, unlike `page_link_destinations`), an explicit `/Dest` or `/GoTo /D` is `Page`, `/URI` is `Uri`; `None` when there is no destination, an explicit one names no page here, or the action is another type, whose `/S` is then `action` (`"?"` if unreadable). `/Dest` wins over `/A`. `border`: `/BS /W`, else `/Border[2]`, else 1 (Tables 164, 168; `/Border` ignored under `/BS`); `None` for width 0 or an empty `/C`; `/BS /S /D` with `/D` (default `[3]`) or `/Border[3]` is the dash, any other style reads solid; black when `/C` names no colour, which `border_color` (`Absent`/`Malformed`) states. Errors: `AnnotationNotFound`, `LinkVerbOnOther`, `NotADictionary`. |
| **Reshape a markup annotation — one vertex** | `reshape_annotation(&mut self, annot_id: ObjId, edit: VertexEdit, modified: Option<&str>) -> Result<AnnotationReshape, EditError>` | edit.rs | **`Pass 255.0`, `pdfcer-gui` request 2026-09-05.** Move / insert / remove one vertex of a `/Polygon` (plain or cloudy), `/PolyLine`, or (move only) `/Line`; rebuilds `/Vertices` (or `/L`), `/Rect` AND the `/AP` stream from ONE bake — the same one `add_markup` used, so a reshaped cloud scallops identically to a redrawn one. `modified` stamps `/M` verbatim; `None` leaves it (pdfcer reads no clock). See the box below for the matrix. |
| Preview a reshape (pure) | `reshape_annotation_preview(&self, annot_id: ObjId, edit: VertexEdit) -> Result<ReshapeForecast, EditError>` | edit.rs | `Pass 255.0`. Same guards, same refusals, same recomputed `/Rect`, nothing written. Grey a handle with this. |
| Drag one vertex | `move_annotation_vertex(&mut self, annot_id: ObjId, index: usize, dx: f64, dy: f64) -> Result<AnnotationReshape, EditError>` | edit.rs | `Pass 255.0`. `reshape_annotation(id, VertexEdit::Move{..}, None)`. |
| Insert a vertex AFTER `after` | `insert_annotation_vertex(&mut self, annot_id: ObjId, after: usize, at: Point) -> Result<AnnotationReshape, EditError>` | edit.rs | `Pass 255.0`. New vertex lands at index `after + 1`. Polygon/PolyLine only. |
| Remove a vertex | `remove_annotation_vertex(&mut self, annot_id: ObjId, index: usize) -> Result<AnnotationReshape, EditError>` | edit.rs | `Pass 255.0`. Floor **3** (Polygon) / **2** (PolyLine) — `ReshapeWouldBreachVertexFloor` below it, never a silent clamp. |

**The link verbs take a handle (decision 234, `Pass 805.0` step k).**
`link` is called on `links()` (`Links<'_>`, `Copy`, shared borrow);
`add_link`, `set_link_target`, `set_link_border` and
`add_named_destination` (§1.21) on `links_mut()` (`LinksMut<'_>`,
exclusive borrow). No feature gate.

> #### ★ `reshape_annotation` — the per-subtype matrix, and the two things a shell will otherwise get wrong
>
> | `/Subtype` | move | insert | remove | floor | read it from |
> |---|---|---|---|---|---|
> | `/Polygon` (incl. cloud `/BE`) | ✓ | ✓ | ✓ | 3 | `Annotation::vertices` |
> | `/PolyLine` | ✓ | ✓ | ✓ | 2 | `Annotation::vertices` |
> | `/Line` (incl. arrows) | ✓ index 0/1 | refused | refused | — | `Annotation::line` |
> | `/Ink` | refused *here* | refused *here* | refused *here* | 2 per stroke | `Annotation::ink_list` — **editable via `reshape_ink`, see below** |
> | `/Square`, `/Circle`, text markup | refused | refused | refused | — | — (`/Rect` / `/QuadPoints`) |
>
> Every "refused" is **`EditError::GeometryNotReshapable { edit, reason, .. }`** with a
> one-sentence `reason` you may show verbatim — never a silent no-op. **Ink's refusal is
> an ADDRESSING one since `Pass 278.0`** — the capability ships under `reshape_ink`, and
> the reason string names it. (It used to read *"Acrobat has never offered per-point ink
> editing at any version, so whole-annotation move/resize is the model"*; true, and
> superseded — parity is the floor, not the ceiling.) Polygon/PolyLine
> **insert and remove exceed current Acrobat DC** (drag-existing-point only since Acrobat
> XI) deliberately.
>
> **1. Two lock flags, two gates.** `/F` **Locked** (bit 8, value 128) refuses — it covers
> "position and size". `/F` **LockedContents** (bit 10, value **512**, not 1024) does NOT
> refuse — it guards the note text. Do not grey a handle on `locked_contents()`.
>
> **2. A cloudy Polygon's `/Rect` is the bulged outline.** There is no `/RD` on a Polygon
> in either ISO edition, so `rect_after` encloses the scallops, not the vertex hull. Draw
> anchors at `Annotation::vertices` (the pre-bulge polygon), not on the rectangle.
>
> **Also disclosed, not done:** if the annotation carries `/Measure`, its stated
> measurement is NOT recomputed — `AnnotationReshape::measure_not_recomputed` is `true`
> and the number may read stale. A ce dimension (rule 15) is refused here
> (`AnnotationIsCeDimension`); its own `move_dimension_vertex` re-measures.
>
> Undo kind: `CommandKind::ReshapeAnnotation { edit }`. CLI: `pdfcer annotation-vertex`.
>
> #### ★★ `/Ink` IS editable since `Pass 278.0` — by `(stroke, point)`, under its own verbs
>
> The row above still says "refused", and it stays true **of that verb**: the refusal is
> now about **addressing**, not about capability. `/InkList` (§12.5.6.13, Table 182) is a
> list **of** stroke point lists, so a point in it needs two indices and `VertexEdit`
> carries one. `reshape_annotation`'s refusal names the verbs below.
>
> ```rust
> session.move_ink_point(annot, stroke, point, dx, dy)?;      // drag one anchor
> session.insert_ink_point(annot, stroke, after, at)?;        // last index EXTENDS
> session.remove_ink_point(annot, stroke, point)?;            // floor: 2 per stroke
> session.replace_ink_stroke(annot, stroke, points)?;         // redraw one stroke
> session.move_ink_stroke(annot, stroke, dx, dy)?;            // nudge one stroke
> session.remove_ink_stroke(annot, stroke)?;                  // drop one stroke
> session.reshape_ink(annot, &InkEdit::…, modified)?;         // all six, plus /M
> session.reshape_ink_preview(annot, &InkEdit::…)?;           // same guards, no write
> ```
>
> | verb | what it does |
> |---|---|
> | `reshape_ink(&mut self, annot_id, edit: &InkEdit, modified: Option<&str>) -> Result<InkReshape, EditError>` | all six edits, and the only one that stamps `/M` |
> | `reshape_ink_preview(&self, annot_id, edit: &InkEdit) -> Result<InkForecast, EditError>` | every guard, nothing staged — the same code up to the write |
> | `move_ink_point(&mut self, annot_id, stroke, point, dx, dy)` | drag one anchor |
> | `insert_ink_point(&mut self, annot_id, stroke, after, at: Point)` | the last index EXTENDS the stroke |
> | `remove_ink_point(&mut self, annot_id, stroke, point)` | floor: two points per stroke |
> | `replace_ink_stroke(&mut self, annot_id, stroke, points: Vec<(f64, f64)>)` | the operator redrew, or the shell simplified, one stroke |
> | `move_ink_stroke(&mut self, annot_id, stroke, dx, dy)` | nudge ONE stroke (`move_annotation` moves them all) |
> | `remove_ink_stroke(&mut self, annot_id, stroke)` | drop one stroke |
>
> **Why the previous refusal is gone.** It was argued from Acrobat — *"Acrobat has never
> offered per-point ink editing at any version"* — which is still true and is not the
> answer. Parity with Acrobat is this project's **floor**, not its ceiling, and the
> operator asked for it by name: every other markup he can draw he can nudge, and the one
> he draws fastest and least precisely was the one he could not.
>
> **Why stroke-level verbs exist beside point-level ones.** A freehand stroke that arrived
> from another producer may carry hundreds of points, and per-point anchors on a 400-point
> stroke are unusable as a UI whatever the engine offers. `replace_ink_stroke` /
> `move_ink_stroke` let a shell offer "reshape this stroke" without pretending 400 anchors
> are a control. Anchor density and decimation are the shell's business.
>
> **★ pdfcer draws an `/InkList` as a POLYLINE.** §12.5.6.13 leaves the join
> "implementation-dependent" — *"straight lines or curves"* — and pdfcer takes the
> straight-line reading, so **a point drag moves exactly the two segments either side of
> it** and a polyline preview is exact rather than approximate. A pinned test
> (`a_point_move_changes_exactly_two_segments`) keeps it that way, because splining the
> strokes later would silently make every shell's preview wrong.
>
> **The one disclosure a shell must not drop:** `InkForecast::appearance_was_pdfces`. The
> geometry moves, so carrying the old appearance is impossible; on a stroke pdfcer did not
> draw, re-baking **replaces that producer's artwork with pdfcer's polyline rendering** and
> visibly straightens a smoothed curve. The **preview** answers this, so the warning can be
> shown before the first drag rather than after it.
>
> Refusals, each its own variant so a caller knows which list to audit:
> `InkStrokeIndexOutOfRange` / `InkPointIndexOutOfRange` (two index spaces, two questions),
> `InkStrokeWouldBreachPointFloor` (one point is not a path — the message names
> `RemoveStroke`), `InkWouldBeEmpty` (an `/Ink` with nothing drawable is not a shape —
> `delete_annotation` removes the annotation, its comment and its reply thread),
> `InkVerbOnNonInk`, plus `AnnotationVertexNotPlaceable` and the `Locked` gate.
> `InkWouldBeEmpty` counts what would **remain and be drawable**, not `strokes.len() > 1`:
> a file carrying one path beside a one-point stroke passes the naive test and leaves an
> annotation that draws nothing.
>
> `/Rect` is **derived, never preserved** — a point dragged outside the old box would
> otherwise be clipped by §12.5.5's placement.
>
> Undo kind: `CommandKind::ReshapeInk { edit, stroke }` — it names the stroke, because an
> undo label that said "reshape" without saying which stroke would describe a different
> gesture from the one the operator made. CLI: `pdfcer ink-edit --op …`.

> #### ★★ `run_repertoire` — ask the alphabet BEFORE the first keystroke (`Pass 280.0`)
>
> ```rust
> let rep = session.run_repertoire(page_index, find, pinned_span)?;  // -> RunRepertoire
> if !rep.is_editable() { /* decline to open: rep.reason says why */ }
> if rep.accepts(c) { /* the key is live */ }
> ```
>
> **The guarantee, and it is the whole point:** a character in
> `RunRepertoire::accepted` is one `edit_text` **will not refuse for that run**.
> That holds by construction, not by assertion — acceptance is decided by
> calling the accepting code (`encode_char` / `encode_str`) plus the same
> subset-floor test the edit path applies, in the same order, with the same
> `prefer` seed. A second description of those rules would drift, which is
> `R221` and is exactly what `Pass 279.0` spent a Pass repairing one level up.
>
> **Do not call `preview_font_resources_for` per keystroke instead.** It answers
> a different question (*which FACE could hold this text*) and answers it by
> building a fresh walk over **every operation in the page's content stream**,
> re-locating the run and scanning every font resource. Ask it once when the
> caret lands; ask `run_repertoire` once per run and keep the set.
>
> | field | what it is for |
> |---|---|
> | `accepted: BTreeSet<char>` | materialised, so it can be printed, diffed and used to grey a keyboard |
> | `via_fallback: BTreeSet<char>` | the part of `accepted` only `EditOptions::fallback` sets (`run_repertoire_with`); "accepted with fallback" for the shell's disclosure. Empty without the option |
> | `ambiguous: BTreeMap<char, Vec<u32>>` | **`Pass 506.0`**, G128: the characters the run's own font draws with more than one code, each with its codes ascending — `CompositeEncoding::ambiguous_chars` of that font. Not in `accepted` (typing one would make pdfcer pick a code) unless a sibling, fallback or same-program route accepts it. Lets a shell say "drawn two ways" instead of "missing". Empty for a simple font and an injective map. CLI: ` ambiguous=N`, and ` ambiguous_chars=U+0041:1/2,...` with `--list` |
> | `accepts(ch) -> bool` | the predicate form |
> | `is_editable() -> bool` | `false` ⇒ decline to open the editor at all |
> | `reason: Option<String>` | why an empty answer is empty — a missing `/ToUnicode`, an un-invertible map, or "every character is produced by more than one code" |
> | `embedded_subset: bool` | whether the answer is narrowed by the **file** (`R-INV-1`) rather than by the face — the difference between *"this font cannot"* and *"this file cannot, yet"*, and only the second has `format_text` + `set_font` as a remedy |
> | `base_font`, `resource` | the name to show beside a greyed key, and the resource `set_font` would replace |
> | `text` | the run the query RESOLVED — an empty `find` with a `pinned_span` means the whole operator, so a caller reads back which run was answered rather than assuming (same field, same reason, as `FontPreflight::text`) |
> | `candidates_tested` | how many characters were **asked about**; `candidates_tested - accepted.len()` is how many the accepting code refused |
>
> **It is strict.** The repertoire comes from the run's own resource, so an
> embedded subset is narrowed to the codes this page already carries — not
> widened to what the face could draw. Computing it from a `/BaseFont` name
> instead is the mistake `Pass 279.0` fixed one level up, and the consuming
> shell asked for strictness by name.
>
> **A run with no usable encoding is an empty answer, not an `Err`** — an editor
> should decline to open rather than open and refuse every key. A run that
> cannot be **located** is still an `Err`, because that is a different fact.
>
> ★ **Measured, not assumed: acceptance is per character.** A word of accepted
> characters is accepted, in any order — `R-INV-5`'s tie-break seed grows as a
> word is encoded, and it changes *which code* a character gets, never
> *whether* it is accepted. `crates/pdfcer-core/tests/run_repertoire.rs` drives
> **every character of the repertoire** rather than a sample, in both
> directions.
>
> ★ **An honest limit, found by a sabotage that survived:** on the simple-font
> path the `encode_char` call is not currently *discriminating* — every
> candidate comes from the font's own inverse map, and for such a character
> that function can only refuse under `R-INV-8` (a scalar above the BMP, which
> no glyph name in this corpus produces). The load-bearing filter there is the
> subset floor. The call stays because it yields the code the floor needs and
> because it is the single source of truth if the rules widen. The composite
> branch's floor **is** discriminating and is measured
> (`cidfonttype2-subset-floor.pdf`: three addressed, two carried).
>
> CLI: `pdfcer run-repertoire --find TEXT [--pin-span START:LEN] [--list]`,
> printing **code points** rather than raw characters — a set containing a
> space, a comma or a quote cannot be printed unambiguously otherwise.
| **Write a note onto an existing annotation** | `set_markup_note(&mut self, annot_id: ObjId, note: &MarkupNote) -> Result<MarkupNoteChange, EditError>` | `Pass 154.0`. `/Contents`, and `/T`/`/M` only if the note carries them — a partial note does **not** clear the author. Reports the text it REPLACED. **`Pass 258.1`:** on a `/FreeText` it now also RE-BAKES `/AP` from the new words, in the same command (one undo entry) — that subtype's `/Contents` *is* what its appearance paints, so the edit used to leave the page showing the old text. `MarkupNoteChange::appearance_rebaked` says whether it moved; `false` on a sticky/stamp (their notes are not painted) and on a `/FreeText` whose appearance pdfcer did not author, which is left alone rather than replaced. |
| **Preview a text box being retyped** | `free_text_note_preview(&self, annot_id: ObjId, new_text: &str) -> Result<Option<FreeTextPreview>, EditError>` | Request G282, `edit/free_text_preview.rs`. Reads only, no undo entry. What `set_markup_note` would paint on a `/FreeText` if its note became `new_text`: the box's own font, size, colour, alignment, border, fill and wrapping (wrapping is measured, as the re-bake measures it). `Ok(None)` when the commit would leave the page as it is: not a `/FreeText`, an unreadable style, or an appearance pdfcer did not draw. Rich text (`/RC`, `/DS`) previews as plain text, which is what the commit writes. Contract: `03-capabilities.md`, "Live preview of a text box". |
| **Open or close an annotation's pop-up window** | `set_annotation_open(&mut self, annot_id: ObjId, open: bool) -> Result<AnnotationOpenChange, EditError>` | `Pass 253.3`. Writes `/Open` on the annotation **and its `/Popup` companion**, one undo entry — Table 170 gives geometric markup no `/Open` of its own, so a square's window state lives only on the companion and writing one of the two would leave them disagreeing. Does **not** create a `/Popup`: an annotation without one has no window, and choosing its `/Rect` would be authoring. That case is a reported no-op (`annotation_written`/`popup_written` both `false`, no undo entry), NOT a refusal, so a shell may pass a mixed selection without filtering by subtype. Read half: `Annotation::open`, an `Option<bool>` because absent and explicitly-`false` are different facts. |
| **Set an annotation's `/F` display flags** | `set_annotation_flags(&mut self, annot_id: ObjId, flags: AnnotFlags) -> Result<AnnotationFlagsChange, EditError>` | edit.rs | **`Pass 262.0`, 2026-09-08.** The WRITE half of `AnnotFlags`, which had **eight read accessors and no writer** — an operator could see a markup was hidden and not un-hide it, could see it would not print and not make it print, and **could not LOCK anything**, so pdfcer's own Locked gate was unreachable from pdfcer. Takes the **whole word**, not per-bit setters: Table 165's bits interact (`NoView` + `Print` = *prints but is not on screen*, a combination reached deliberately), so a per-bit API lets a caller build a state by a sequence of individually-sensible writes whose result is not. Read `Annotation::flags`, modify, write back. ⚠️ **Refuses a `/Widget` by name** — a widget's `/F` is `edit_widget`'s `Visibility`, a four-combination type that cannot express a contradictory pair, and two writers of one key with different vocabularies is how a field reaches a state its own editor cannot describe. ★ **A Locked annotation CAN still have its flags changed, including clearing Locked** — a lock undoable only outside the API that set it would be a one-way door; Table 165 protects content from casual edits, it does not seal a file. |
| Field properties: justification, default value, no-export | `FieldEdit::{quadding, default_value, no_export}` | edit.rs | **`Pass 265.0`, 2026-09-08** — three properties the read model exposed with **no writer anywhere in the crate**. `/Q` (Table 233, 0 left / 1 centred / 2 right) and `/DV` (Table 228) are `Option<Option<T>>`: absent, set, or **removed**. Table 233 defaults `/Q` to left, so `Some(Some(0))` and `Some(None)` render identically and are different facts about the file — a round trip must preserve which it met. ★★ **`/DV` matters more than it looks:** `reset_form` reads it and removes `/V` where there is none, so with no writer **a reset could only restore defaults another application had authored** — a pdfcer-built form reset every field to empty whatever its author intended. `/DV`'s TYPE follows `/V`: a NAME for a `/Btn`, a text string elsewhere. **`FieldEdit::with_default_selections(items)`** (choice only) writes `/DV` as a selection: each item matched against `/Opt` by export then label and stored as the export value, an ARRAY on a MultiSelect field, a string otherwise; the later of it and `with_default_value` wins; an empty list removes `/DV`. Refused before writing: several items on a single-select (`ChoiceRequiresMultiSelect`), an unmatched item unless editable combo (`ChoiceValueNotInOptions`), a non-choice field (`FieldPropertyTypeMismatch`). CLI: `edit-field --default-selection OPTION` (repeatable). **Inheritance (`Pass 336.0`):** `/DV` and `/Ff` inherit (§12.7.3.1). Where an ancestor sets one, removing the kid's own key would expose the ancestor's value. So a cleared `/DV` is written as the empty value (`/Off` for a button, `()` otherwise), and `default_value` reads back as that. A cleared `/Ff` is written as `0`. `NO_EXPORT` (Table 226 bit 3) was **defined and referenced nowhere else in the workspace**. ⚠️ A `/Q` outside `0..=2` is **refused** (`EditError::QuaddingInvalid`) and validated before anything is written — clamping `7` to `2` would silently right-align a field the caller meant otherwise. CLI: `edit-field --quadding/--clear-quadding/--default-value/--clear-default-value/--no-export`. |
| Field text: **font, size and colour** (`/DA`) | `FieldEdit::appearance: Option<FieldAppearance>` | edit.rs | **`Pass 268.0`, 2026-09-08** — the last and largest of the four readable-and-unwritable field properties. `Field::default_appearance` was readable since the forms layer shipped and **nothing wrote it**; the value pdfcer wrote at creation was **hard-coded `/Helv 0 Tf 0 g`**, so every field pdfcer authored was black Helvetica auto-sized with no way to say otherwise. ★★ **`/DA` names a font by a RESOURCE KEY that must resolve in `/AcroForm` `/DR` `/Font`, and a key that does not resolve DOES NOT FAIL LOUDLY** — the reader substitutes and the field looks normal. So the API splits by what pdfcer can promise: `FieldFont::Standard(Std14)` — pdfcer **authors** the resource under Acrobat's own short key (`Helv`, `TiRo`, `Cour`, `ZaDb`…), reusing an existing one, so it cannot fail for want of a resource; and `FieldFont::Resource(key)` — pdfcer only **checks**, refusing `EditError::FieldFontNotInResources` **and listing what is available**. `size` of `0.0` is Table 224's **auto-size** and is written as zero, never rounded. ⚠️ **Setting it REGENERATES the appearance** — writing `/DA` alone would leave the field claiming one face and drawing another. ⚠️ **Limit:** a `Resource` face is one pdfcer cannot measure, so auto-size metrics fall back to Helvetica while the name written is the caller's. Colour is the VALUE's glyphs; the box's fill and border are `WidgetEdit::{background, border_color}`. CLI: `edit-field --font/--font-resource/--font-size/--font-color`. |
| Field: the four advisory flags and the export name | `FieldEdit::{file_select, no_spell_check, no_scroll, commit_on_sel_change, mapping_name}` | edit.rs | **`Pass 269.0`, 2026-09-08** — the residue. `Ff` bits 21 **FileSelect** (the value is a FILE PATH to submit — a submit hazard, disclosed by the existing scan; setting it changes what the field *is*, not what a submit does), 23 **DoNotSpellCheck**, 24 **DoNotScroll** (overflow is CLIPPED, not scrolled), 27 **CommitOnSelChange** (a `/Ch` commits on selection, not on blur). ★ **Three of the four had ZERO references outside `forms.rs`** — defined, documented and touched by nothing; `DO_NOT_SPELL_CHECK`'s own doc said *"nothing in pdfcer consumes this flag yet"*. `/TM` (Table 226) is the **mapping name an EXPORT keys on**, `Option<Option<String>>` so `Some(None)` removes it and the export reverts to the field's own name — not the same as an empty string, which would export as a blank key. ★ `/TM` is the one with consequences nobody sees by looking: it changes the exported payload and nothing on the page. CLI: `edit-field --file-select/--no-spell-check/--no-scroll/--commit-on-sel-change/--mapping-name/--clear-mapping-name`. **With these, every field property the 2026-09-08 form audit listed as readable-and-unwritable is writable**, except `/AA` and `/CO`, which are structural rather than properties. |
| **Restyle a text-bearing annotation** | `set_text_annot_style(&mut self, annot_id: ObjId, style: &TextAnnotStyle) -> Result<TextAnnotStyleChange, EditError>` | `Pass 253.2`. A sticky note's `/Name` icon and/or `/C` colour, keeping object identity. **`set_markup_style` cannot reach these subtypes** — it reads through `spec_from_dict`, which has no `/Text` arm — so before this the only route was delete-and-replace, losing `/M`, the object id and any reply. Regenerates `/AP` (R43). `icon` on anything but `/Text` is `StylePropertyNotApplicable`. Cannot CLEAR the colour: `TextAnnotSpec`'s variants all carry a REQUIRED `Color`, so "no colour" is not expressible and faking a fallback was refused. **★ `Pass 253.5` (`5d5fafb`, 2026-09-07) fixed two defects here, and one changes what you must read off the report.** (1) On a `/FreeText` the wrap is **measured**, not taken from `text_spec_from_dict` — that reader reports `multiline: false` ALWAYS (§12.5.6.6 gives the subtype no such key) and baking it back un-wrapped the box. Both re-bakers now call one helper. (2) `TextAnnotStyleChange::appearance_was_foreign: bool` is NEW — `true` means neither layout reproduced the `/AP` bytes, i.e. the appearance was somebody else's and this verb has just replaced it with pdfcer's plainer one. **Show it.** `false` for every non-`/FreeText` subtype. **`Pass 538.0` (G148):** on a `/FreeText` the verb now **refuses** a box it cannot redraw faithfully, leaving it unchanged — `FreeTextAppearanceForeign` (no pdfcer layout reproduces the `/AP`) or `FreeTextIsRichText` (`/RC`, Table 174). `TextAnnotStyle::redraw_as_plain: bool` (default `false`) opts in: a foreign box is redrawn **wrapped** within its `/Rect` and `appearance_was_foreign` is `true`; `/RC` and `/DS` are removed and listed in `TextAnnotStyleChange::rich_text_dropped: Vec<String>`. `font_size` now applies to a `/FreeText` (the `/DA` `Tf` and the re-bake); it was ignored. Stamps are unchanged. CLI: `set-text-annot-style --redraw-as-plain` (exit 9 without it), output `rich_text_dropped=N`. (3) An icon `/Name` outside the seven now survives a colour change — `StickyIcon::Other(Vec<u8>)`, `from_name_lossless` for readers. **BREAKING at the same commit:** `StickyIcon` is no longer `Copy`; `name()` is `fn name(&self) -> &[u8]`, not `const fn name(self) -> &'static [u8]`. **`Pass 540.0` (G150):** a Locked annotation (Table 165 bit 8) is now refused with `AnnotationLocked`; it was restyled. **`Pass 544.0` (G149) — a text box's frame and text.** New `TextAnnotStyle` fields, all `None` = leave alone: `opacity: Option<StyleEdit<f64>>` (`/CA`, every subtype; outside `0..=1` or NaN is `MarkupOpacityOutOfRange`); and, `/FreeText` only, `fill: Option<StyleEdit<Color>>` (background painted under the text), `border_width: Option<f64>` (`/BS /W`; `0.0` removes the border; a width on a borderless box draws one in `color`, else black; negative clamps to 0), `dash: Option<StyleEdit<BorderDash>>` (`/BS /D`), `text_color: Option<TextColor>` and `font: Option<Std14>` (the `/DA`). On a sticky note or stamp each of those five is `StylePropertyNotApplicable` naming it ("text-box fill", "border width", "border dash", "text colour", "text face" — no article since `Pass 545.0`, which also dropped it from "sticky-note icon" and "label font size"; the message reads "has no {property}"). `TextAnnotStyleChange` gains `opacity_written`, `frame_written`, `text_style_written: bool`. A re-bake now **keeps** an existing fill and dash (it dropped `/BS /D` before). **No standard key holds a FreeText fill** (Table 174 / 2.0 Table 177): the `/AP` is the only carrier; pdfcer also writes `/IC` so a re-bake can recover it, and readers ignore it. **BREAKING:** `TextAnnotSpec::FreeText` gains `frame: FreeTextFrame { fill: Option<Color>, dash: Option<BorderDash> }` (`#[non_exhaustive]`, `Default`) — add `frame: Default::default()` at every construction site; `text_spec_from_dict` fills it. `MarkupOptions::dash` on `add_text_annotation_*` now dashes a `/FreeText` border unless `frame.dash` is set; it was silently ignored. CLI: `set-text-annot-style --opacity 0-1|none --fill RRGGBB|none --border-width PT --dash ON,OFF|solid --text-color RRGGBB --font FACE`, output gains `opacity_written= frame_written= text_style_written=`; `annotate --type freetext --background RRGGBB` (refused on other types), and `--dash` now reaches a freetext. **`Pass 545.0` (G151) — a stamp's words.** `TextAnnotStyle::label: Option<StyleEdit<String>>`, `/Stamp` only (else `StylePropertyNotApplicable`, "stamp label"): `Set` replaces the face's words, keeping the recovered size, `/C`, `/Contents` (the comment) and the object id; `Clear` returns to the `/Name`'s default words; a blank `Set` is the new `StampLabelEmpty` (a blank face cannot be read back, so the next re-bake would call it foreign). `stamp_fit` now applies with `label` as well as `font_size`; a longer label under the default `GrowToText` widens the box, reported in `stamp_label_fit` / `rect_after`. `TextAnnotStyleChange::label_written: bool`. CLI: `set-text-annot-style --label TEXT | --reset-label`, output `label_written=`. **`Pass 781.2.c` — a `/FreeText` redraw keeps its keys and draws its callout.** The restyle writes back only what `style` names (`markup_rebake_keys`): a width goes where the source holds it (`/BS`, else `/Border`'s third element), `/BS` is added only to a box with neither and is reported in `TextAnnotStyleChange::border_style_added: bool`; `/IT`, `/CL`, `/LE` and `/RD` keep the source's values. The builder now draws a callout (ISO 32000-2 §12.5.6.6): `FreeTextFrame::callout: Option<FreeTextCallout>` (new `#[non_exhaustive]` struct `{ start, knee: Option<_>, end, ending: LineEnding, text_inset: [f64; 4] }`, `FreeTextCallout::new`), read by `text_spec_from_dict` when `/IT /FreeTextCallout` has a 4- or 6-number `/CL`; the line and its `/LE` ending (Table 179) are stroked in the border colour (else black) at the border width (else 1), and the box and text sit in the `/RD` inner rectangle. `TextAnnotStyleChange::keys_not_drawn: Vec<String>` names keys kept but not depicted: `LE` (an ending outside `None`/`OpenArrow`/`ClosedArrow`), `CL` (not 4 or 6 numbers), `BE` (cloudy; drawn straight). CLI output gains `border_style_added= keys_not_drawn=` plus a stderr line for each. **`Pass 781.2.d`:** every Table 179 ending is drawn, so `LE` is reported only for a name outside the table. |
| **Change a stamp's words** | `set_stamp_label(&mut self, annot_id: ObjId, label: &str) -> Result<TextAnnotStyleChange, EditError>` | `Pass 545.0` (G151). Shorthand for `set_text_annot_style` with only `label: Some(StyleEdit::Set(..))`; same report, one undo entry (`CommandKind::SetTextAnnotStyle`). Read `stamp_label_fit` for a box that grew and `appearance_was_foreign` for custom artwork pdfcer's rendering replaced. Errors: `StampLabelEmpty`, `StylePropertyNotApplicable` on a non-stamp, and everything `set_text_annot_style` returns. CLI: `set-text-annot-style --label`. |
| **Fade any annotation** | `set_annot_opacity(&mut self, annot_id: ObjId, opacity: StyleEdit<f64>) -> Result<AnnotOpacityChange, EditError>` | `Pass 540.0` (G150). Sets or removes `/CA` (ISO 32000-2 §12.5.2 Table 166 gives it to every annotation) on ANY subtype -- stamps, sticky notes, file attachments, sounds, screens, links -- which `set_markup_style` cannot reach. A reader does not apply `/CA` over an appearance stream (ISO 32000-1 Table 170), so the same command redraws an existing `/AP /N` stream at the new value: the look becomes an isolated transparency group (§11.6.6) painted under an `ExtGState` `/CA`+`/ca`, and is unwrapped again at 1.0 or `Clear`. `AnnotOpacityChange::appearance: OpacityAppearance` says what happened: `NoAppearance` (no `/AP`; a reader applies `/CA` itself), `Drawn`, or `NotDrawn(OpacityNotDrawn::{AppearanceStates, OwnTransparency})` -- `/AP /N` is a state dictionary, or the look already fades itself through its own `ExtGState`, and it is left as it is (both enums `#[non_exhaustive]`). ⚠️ **Breaking for struct literals:** `AnnotOpacityChange` gained the `appearance` field. A finite value outside `0..=1` is clamped (`AnnotOpacityChange::clamped`); NaN/infinity is `MarkupOpacityOutOfRange`. `previous`/`current` are `None` when the key is absent (default 1.0). An unchanged value commits nothing. Refuses Locked (`AnnotationLocked`), encryption without Annotate, and the certification gate. Refuses a ce dimension (`AnnotationIsCeDimension`): its opacity is `StyleOverrides::opacity`, and a `/CA` written here would be dropped at its next regeneration. CLI: `set-annot-opacity --opacity A` / `--clear`, output `previous= current= clamped= appearance=none|drawn|states|own-transparency`, with a stderr note when the appearance was not redrawn. |
| **Recolour a marker icon** | `set_marker_style(&mut self, annot_id: ObjId, style: &MarkerStyle) -> Result<MarkerStyleChange, EditError>` | `Pass 540.0` (G150). Writes `/C` and re-bakes `/AP /N` for the four icon-style subtypes in `MARKER_SUBTYPES`: `/Caret` (§12.5.6.11, keeps `/Sy`), `/FileAttachment` (§12.5.6.15, keeps `/Name` and `/FS`), `/Sound` (§12.5.6.16, keeps `/Name` and the sound), `/Screen` (§12.5.6.18). Any other subtype is `StylePropertyNotApplicable { property: "marker colour" }`. Same refuse-or-redraw contract as `set_text_annot_style` (Pass 538.0): an `/AP` pdfcer's drawing of the current colour and icon does not reproduce byte-for-byte is `MarkerAppearanceForeign` and left unchanged, unless `MarkerStyle::redraw_as_plain`; then `MarkerStyleChange::appearance_was_foreign` is `true` -- show it. A marker with no `/AP` gains one. One undo entry; `appearance` reports in-place / copy-on-write / created. `/Screen` annotations pdfcer authors now carry `/C`. CLI: `set-marker-color --color RRGGBB [--redraw-as-plain]`, exit 9 on a foreign icon. |
| **Read a marker's icon colour** | `marker_color(&self, annot_id: ObjId) -> Result<MarkerColor, EditError>` | `Pass 569.0` (G176). For the four `MARKER_SUBTYPES`. `MarkerColor { color, entry }` (`#[non_exhaustive]`): `color` is what pdfcer draws the icon in, the `/C` colour or else the subtype's authoring default, by the same rule `set_marker_style`'s redraw uses; `entry` is how `/C` read, an `annot_author::ColorEntry`: `Absent`, `Empty` (zero-length, "no colour"), `Device(Color)` (1/3/4 numbers, ISO 32000-2 §8.6.3) or `Malformed` (not an array, a non-number element, another length). Show `Malformed` rather than a guessed colour. Draw a swatch with `Color::to_device_rgb()`. The free fn `annot_author::color_entry(graph, dict, key) -> ColorEntry` is the same reader for any `/C` or `/IC`. Errors: `AnnotationNotFound`, `NotADictionary`, `StylePropertyNotApplicable { property: "marker colour" }` outside the four subtypes. |
| **Reply to a comment** | `add_reply(&mut self, parent_id: ObjId, note: &MarkupNote) -> Result<ReplyAdded, EditError>` | `Pass 253.0`. A `/Text` carrying `/IRT parent` + `/RT /R`, the note keys and its own `/Popup`, on the parent's page at the parent's `/Rect`, in the parent's colour, arriving closed. `/RT /Group` is deliberately NOT authorable (§12.5.6.2's "shall be ignored" group-attribute rule is a different feature). Reports `parent_had_popup`/`reply_has_popup` — asked for by name, because a pop-up is structural and a shell that draws them should not meet a second window on a screenshot. |
| **Set a review status** | `add_review_state(&mut self, target_id: ObjId, state: ReviewState, author: &str, modified: Option<&str>) -> Result<ReviewStateAdded, EditError>` | `Pass 253.1`, §12.5.6.3. ★ The status is a **separate** `/Text` annotation referring back by `/IRT` — the target is untouched, and the standard says so with a `shall`. ★★ A second status **by the same author chains onto their previous one**, not onto the target; `attached_to`/`chain_depth` report it, because a star renders identically to a chain and nothing else would ever catch the wrong shape. `/State` and `/StateModel` are **text strings, not names**; the model is derived from the state so the one non-conforming pairing cannot be expressed. **No resolver** for which status is current — the standard says nothing about ordering, `/M` is optional and empirically ties, so shipping none is spec-correct rather than a scope cut. |
| **Import a text file as pages** | `place_text(&mut self, text: &str, template: &text_edit::PageTemplate, position: pageops::InsertPosition) -> Result<text_edit::PlaceTextReport, text_edit::PlaceTextError>` | `Pass 252.0`. Paginates a `&str` into as many pages as it needs and places it, as **ONE undo entry** (`insert_pages` + N boxed `add_text`, folded by `coalesce_last`; `coalesced: false` and a real `undo_entries` if an import exceeds the undo depth). `text_edit::blank_document` is the primitive that made it possible — **nothing in the crate could CREATE a page before, only copy one**. Refuses by name rather than dropping: unmappable characters (naming every one with counts; `Unmappable::Drop` is an explicit opt-in that reports each lost code point), empty input, a column too short for one line. U+000C is a hard page break, matching `extract-text`'s own separator so the round trip keeps its pagination. `PlaceTextReport` carries 23 fields including `box_overflow_lines`, a self-check that must be 0. |
| **Remove a note** | `clear_markup_note(&mut self, annot_id: ObjId) -> Result<MarkupNoteChange, EditError>` | — | `Pass 154.0`. Removes `/Contents`, `/T`, `/M`. A distinct act from an empty note; the shape stays. |
| Set the `/QuadPoints` corner order | `set_quad_point_order(&mut self, order: QuadPointOrder)` | ⚠️ **Session state, not a per-call argument.** Governs what is AUTHORED from now on; does **not** sweep the document. ~~*"decision 062 fixes markup authoring at one entry point, so an `add_markup_with` would be a second"*~~ — **corrected 2026-08-27**: `add_markup_with` now exists and is **not** a second entry point (see §1.15.1). The ruling stands on its own ground: quad order is a **document-wide convention**, so a per-call argument would let two annotations in one file disagree about what UL/UR/LL/LR means, which is the divergence `Pass 62.x` exists to prevent. |
| Read it back | `quad_point_order(&self) -> QuadPointOrder` | Defaults to `ReadingOrder` — what Acrobat, PDFBox and pdf.js emit and expect. |

#### ★★ `MarkupNote` — note text on markup, and pdfcer does NOT read a clock (`Pass 150.0`)

Geometric markup could be authored with a shape and a colour and **no words**.
`MarkupOptions::note` closes that:

```rust
let opts = MarkupOptions {
    note: Some(MarkupNote::new("Check this dimension")
                   .by("Ken")
                   .at("D:20260828073200Z")),
    ..Default::default()
};
session.add_markup_with(0, &spec, &opts)?;
```

Writes `/Contents`, `/T` and `/M` (§12.5.2 Table 164; §12.5.6.4 Table 170 for
`/T`). **The three travel together** because a comment panel lists them
together — an annotation with text and no author renders in every reviewer UI
as a note from nobody, and pdfcer's own `list-annotations` prints `author=none`
beside it.

**An author with no text is allowed.** *"Attribute this shape to me, I have
nothing to say about it"* is a real request. An **empty** `text` is written,
not omitted: a deliberate blank is distinct from never having had a note.

##### ★ `/M` is YOUR string. pdfcer will not invent one.

`MarkupNote::at()` takes a **PDF date string** (§7.9.4) and writes it verbatim.
pdfcer never reads a wall clock here, for two reasons:

- **Determinism.** Byte-identical output for identical input is an acceptance
  criterion across this project. A wall-clock `/M` makes every authored
  annotation unreproducible and every byte-comparison test unwritable. The
  `/PieceInfo` sidecar already took this position with a fixed date constant.
- **Rule 4.** A timestamp pdfcer chose is a value pdfcer *inferred* and wrote
  silently into the operator's document. You know what "now" is; pass it. Same
  shape as `R61`'s shell-owns-font-discovery.

A malformed date is **refused by name** (`EditError::MarkupDateMalformed
{ value, why }`), not written — the read side hands `/M` straight back as an
opaque string, so a garbage date there looks authoritative and nothing
downstream would report it. The check is a **shape** test, not a calendar one:
every trailing component is optional, so `D:2026` is conforming, and
`D:20260231` (February 31st) is accepted because §7.9.4 has no clause against
it and rejecting it would be pdfcer inventing conformance.

##### Two API changes you will feel

1. **`MarkupOptions` lost `Copy`.** It carried a `String` now. Both author
   routes take `&MarkupOptions`, so in practice this bites only code doing
   `let a = opts; let b = opts;` on an owned value.
2. **`MarkupOptions` gained a field**, which is a breaking change for struct
   literals — its own doc chose constructability over `#[non_exhaustive]`, and
   this is the price it named. Use `..Default::default()`.

**`MarkupNote` itself IS `#[non_exhaustive]`** — build it with
`new()`/`by()`/`at()`. That is the opposite choice on purpose: a field added
to it later breaks nobody.

CLI: `pdfcer annotate … --note TEXT --note-author NAME --note-date D:…`.
Any one of the three is enough; `--note-author` alone writes a `/T`.


#### ★★ `move_annotation` — the half that is invisible, and why a widget is refused (`Pass 149.0`)

Markup, links, redaction marks, stamps and notes could be **created and
deleted but not moved**. This is that verb.

**A move has two halves and only one of them is visible.**

1. **`/Rect`** moves the *painted* result, for free. §12.5.5 recomputes the
   placement matrix from the appearance `BBox` and the new `/Rect`, so a pure
   translation makes that matrix a pure translation: the artwork travels 1:1,
   nothing is stretched, and **the appearance stream is not rewritten** — so an
   `/AP` pdfcer did not author survives intact. A move is not a restyle.
2. **The geometry keys** — `/L`, `/Vertices`, `/InkList`, `/QuadPoints`, `/CL`
   — hold *absolute page coordinates*, and they are what **any other tool**
   regenerates an appearance from.

★ Move only (1) and the annotation renders in the new place here and is
reconstructed in the **old** one by the next viewer that rebuilds it. That
failure is invisible in pdfcer, invisible in a screenshot, and shows up in
somebody else's product. `AnnotationMove::geometry_keys_moved` names which keys
were found — and **empty is a correct answer**, not a failure: a `/Text` note,
a `/Stamp` or a `/Link` has no geometry key, because its `/Rect` *is* its
geometry.

**Two things are deliberately not moved, and both are reported** rather than
left for you to notice:

- **`/RD`** — rect *differences* are four inset **distances**, not coordinates.
  Translating them would deform the annotation while claiming to move it.
  `rect_differences_untouched`.
- **`/Popup`** — a separate annotation with its own placement, which §12.5.6.14
  leaves to the reader. `popup_left_behind` gives you its object number so you
  can issue a second move if you want it to follow.

**Refusals, and why they are refusals rather than delegation.** A **widget**
(`move_widget`) and a **ce dimension** (`move_dimension`) already have move
verbs that do strictly *more* — a ce dimension **re-measures**, a widget belongs
to a field and reports the siblings it left behind. Quietly doing less under
this name would hand you a second way to move the same thing that silently
produces a worse result. Both come back as
`EditError::AnnotationMoveWrongVerb { subtype, use_instead, why }`, naming the
verb to call.

#### ★★ `resize_annotation` — where a transform stops resembling a translation (`Pass 151.0`)

The other half of the pair above, and **not** its mirror image. Read the
`move_annotation` note first; this one is written against it.

```rust
use pdfcer_vector::annot_review::{ResizeOptions, ResizedAppearance};

// Anchor = the point that does NOT move — typically the corner opposite the
// grip being dragged. The SHELL computes it and the factors; the crate has no
// grips and must not learn about any.
let out = session.resize_annotation(
    annot_id,
    (100.0, 100.0),
    2.0,
    2.0,
    &ResizeOptions::new().with_scale_stroke_width(true),
)?;
assert_eq!(out.appearance, ResizedAppearance::Rebuilt);
```

**Why anchor + factors and not a target `/Rect`.** One form, not both. It is
the form `transform_objects` already takes, so the two transform verbs cannot
disagree about what a caller supplies — and a negative factor is a **mirror**,
a gesture no grip-name vocabulary would have had a word for.

##### The two toggles, and the discriminator that makes their opposite defaults consistent

| flag | default | scales |
|---|---|---|
| `scale_stroke_width` | **off** | `/BS` `/W` |
| `keep_rect_differences` | off (so `/RD` **does** scale) | `/RD` |

They point opposite ways and that looks like an inconsistency. It is not. The
test is: **is the property a length in the space being transformed?** An inset
is. A line weight is a *drafting convention* — on a CAD drawing it means
something to whoever reads the print. The same test explains why
`move_annotation` scales neither: a translation changes no length at all.

★ **Why these are options rather than answers.** `pdfcer-gui` answered pdfcer's
own design question with *"stroke width does not scale"* and backed it with
three sound arguments — the drafting-standard one, the ill-defined-under-
non-uniform-scale one, and *Acrobat and Illustrator both agree*. The operator
narrowed the conclusion (2026-08-28): *"default should be what it said, but
there should be an option that they do scale with resize. A drawing program has options
for this and I want the same."*

⇒ **Convergence among reference implementations argues for a DEFAULT, not
against an OPTION.** Illustrator ships *Scale Strokes & Effects* **off** —
which means Illustrator *has* the toggle. So does a drawing program, on the selector
tool's control bar. drawing-program parity is a stated scope target, so matching the
toggle set is parity work.

##### ★★★ The appearance, which is the whole reason this verb is not `move_annotation` with different arithmetic

§12.5.5 maps the appearance `BBox`×`Matrix` onto `/Rect`. Under a translation
that matrix is a pure translation and carrying the `/AP` untouched is exactly
right — free, and it preserves a foreign producer's artwork.

**Under a scale the same mechanism works against you.** The matrix becomes a
scale applied *after* stroking, so the drawn stroke scales **whatever `/BS`
`/W` says**, and under a non-uniform scale it is **anisotropic** — which no
scalar stroke width can express, because PDF has one `w` operand and not one
per axis. A drawing program hit the identical thing in SVG (Launchpad #1335376, closed
**Invalid** — declared correct spec behaviour) and ships the distorted stroke
silently (ux#339).

pdfcer's answer, in three branches, reported as `AnnotationResize::appearance`:

| condition | outcome | why |
|---|---|---|
| pdfcer **drew** this `/AP` | `Rebuilt` | Re-authored from the scaled geometry. Both toggle states exact. |
| foreign `/AP`, **uniform** scale, `scale_stroke_width` **on** | `CarriedUniform` | The matrix scales the stroke by exactly the requested factor. Carrying it **is** the requested result — no flag needed. |
| foreign `/AP`, anything else | **refused** | `ResizeAppearanceNotRebuildable { subtype, uniform, why }`, unless `allow_appearance_distortion` → `CarriedUniform` / `CarriedDistorted`. |

##### A fixed-size marker is refused BEFORE any of that, and there is no override

A `/Text` sticky note, **or any annotation whose `/F` sets `NoZoom`**, is
refused up front with `EditError::ResizeFixedSizeMarker { subtype, why }`.

§12.5.6.4 — a `/Text` annotation "shall behave as if the `NoZoom` and
`NoRotate` flags were set"; §12.5.3 — `NoZoom` means "do not scale the
annotation's appearance to match the magnification of the page", positioned
from the **upper-left corner** of `/Rect`. A conforming reader therefore reads
`/Rect` as an **anchor**, not as a size, and a scale factor has nothing to act
on. `move_annotation` is the verb that changes where such an annotation sits.

★ **This refusal replaced a true policy stated in a false sentence.** A sticky
used to reach the provenance test above and be refused with *"pdfcer did not
draw it"* — about a marker pdfcer had drawn seconds earlier through a different
builder. The consuming shell had shipped **eight resize grips** on stickies for
the life of the feature, because the refusal read as a fact about the *file*
rather than about the *kind*.

`allow_appearance_distortion` deliberately does **not** unlock it: that option
means *"I accept a distorted appearance"*, and a conforming reader does not
distort this one — it ignores the new size. Note that `pdfcer-render` currently
**defers** the `NoZoom`/`NoRotate` placement adjustment (a documented Pass 6.0
deferral, reported as a render note), so pdfcer's own raster *does* scale such a
marker where Acrobat's would not. Two readers disagreeing about what the file
means is the argument for refusing to write it.

★ **"Did pdfcer draw this?" is not `spec_from_dict(..).is_ok()`.** That question
is *can pdfcer parse a spec out of this dictionary*, which succeeds for an
Acrobat-drawn `/Square` too — its `/Rect`, `/C`, `/IC` and `/BS` all read fine.
Answering it that way would have made pdfcer silently replace another producer's
artwork with its own rendering, and made the refusal above **unreachable**. The
implemented test is the one `set_markup_style` already ships: rebuild from the
**unmodified** spec and compare **bytes**. The order matters — computed against
the original dictionary, never the scaled one.

##### A mirror is an isometry

`sx = -1, sy = 1` is classified **uniform**, and must be: a reflection preserves
every length including the drawn stroke, so it does not distort a foreign
appearance and must not trip the refusal. Uniformity is therefore tested on
`|sx|` vs `|sy|`, not on `sx` vs `sy`. The first cut used the signed form and
read a mirror as a 2:1 distortion; a CLI test that mirrored about a negative
anchor is what found it, because no core case had paired a negative factor with
a foreign appearance.

##### `ResizeOptions` carries builders, and that is not decoration

`#[non_exhaustive]` means a consumer **cannot** write
`ResizeOptions { scale_stroke_width: true, ..Default::default() }` — the
struct-expression form is refused outside the defining crate, `..` and all. Use
`ResizeOptions::new().with_scale_stroke_width(true)` and its two siblings.

★ That constraint is **invisible from inside `pdfcer-core`**, where
`#[non_exhaustive]` is inert. It was found by an out-of-crate integration test
failing to compile — the flags would otherwise have been documented, tested,
and **unreachable by the shells they exist for**.

##### Refusals

`ResizeFactorInvalid { axis, value }` for a zero or non-finite factor — zero
collapses `/Rect` to a degenerate box, which §12.5.5 treats as a negative
result (`WF4`) and draws as **nothing**. *"My annotation vanished"* is a far
worse diagnostic than a named refusal. Plus the same
`AnnotationMoveWrongVerb` pair as `move_annotation`, for the same reason.

**CLI:** `pdfcer resize-annotation --sx --sy --anchor-x --anchor-y
[--scale-stroke-width] [--keep-rect-differences]
[--allow-appearance-distortion]`.

A zero delta is **accepted**, not refused: a shell that drags and returns to the
start should not have to special-case its own arithmetic.

CLI: `pdfcer move-annotation FILE --page N --index I --dx X --dy Y --output OUT`.

#### 1.15.1 ★ `add_markup_with` is not a second entry point, and decision 062 is intact

`Pass 81.1` added `add_markup_with` / `add_text_annotation_with`. **Decision
062 refused a second markup entry point by name**, so this needs saying
plainly rather than leaving a reader to reconcile the two.

**What 062 refused** was `add_markup_appearance` — a hatch letting a caller
hand the engine a **prebuilt annotation dictionary plus appearance stream**.
That would have bypassed four guards, three of which are document-safety
properties whose failure is *silent in the saved file*: an encrypted
document, a certified document that forbids annotation, and a document whose
`/Size` is hiding objects.

**What `add_markup_with` does** is take one more **validated scalar**
alongside the same `MarkupSpec`. There is **one body**: `add_markup`
delegates to `add_markup_with`, which validates and delegates to the private
`add_markup_inner`, which runs all four guards and calls the same
`annot_author::build_appearance` builder. Nothing is bypassed and nothing is
caller-supplied that the engine does not check — the Pass in fact adds a
*fifth* validation.

062's own words are the test: *"a guard that a second entry point can bypass
is not a guard, it is a convention."* This entry point bypasses no guard.

**Why it exists at all is an UNDO defect, not ergonomics.** `/CA` used to be
reachable only through `set_markup_style`, a **restyle** verb, so authoring a
40 %-opaque highlight meant *author opaque, then restyle* — **two undo
entries**. One Ctrl+Z left an **opaque highlight** on the page: a state the
operator never asked for and could not have created any other way.

**Why an options struct rather than a field on `MarkupSpec`.** The
requesting shell asked for `opacity: Option<f64>` on `MarkupSpec`.
`MarkupSpec` is an **enum of eight geometric variants**, so that is eight
copies of one field — and, worse, it puts a whole-annotation property
alongside `rect`, `border_width` and `endings`, which describe what the
appearance *draws*. `/CA` does not affect what the appearance draws:
§12.5.2 Table 164 makes it the alpha with which the **annotation is
composited onto the page**, and pdfcer's generated appearances deliberately
leave their own graphics-state alpha at 1.0 so the two cannot compound.
`MarkupOptions` is shaped to carry `/T`, `/Contents`, `/NM` and `/M` as they
land.

**Three behaviours a shell should not have to discover:**

| | |
|---|---|
| `None` | **omits `/CA` entirely.** Table 164's default is 1.0, so writing it would add a key that changes nothing and make a pdfcer-authored opaque annotation textually distinguishable from every other producer's. |
| `Some(1.0)` | **written.** Renders identically to `None` and is *not* the same bytes — a caller round-tripping an explicit 1.0 gets its key back, because collapsing it would be pdfcer deciding what the caller meant. |
| out of range / `NaN` | **refused by name** (`EditError::MarkupOpacityOutOfRange`), **nothing authored**, session untouched. This is the *opposite* of `MarkupStyle::opacity`, which **clamps** — deliberately. A restyle corrects a value on an annotation the operator can see, so clamping keeps it renderable and visibly changes it; an author call with alpha 4.0 is a caller bug, and clamping would put a fully opaque annotation on the page while returning `Ok`. |

**`MarkupOptions` is deliberately not `#[non_exhaustive]`**, for the same
reason `MarkupStyle` is not: it is an INPUT struct a consumer *constructs*,
and `#[non_exhaustive]` would make it unbuildable from outside `pdfcer-core`.
Adding a field is a breaking change; that is the honest price, paid here
rather than pushed onto every consumer as an unconstructable type.

> #### ★★ `reorder_annotations` — what the outcome is telling you, and the one thing it refuses to do for you (`Pass 237.0`)
>
> **Why ids, not indices.** `reorder_pages` takes indices because a page has
> no other stable name. An annotation has one, and the index a shell holds is
> almost never a raw `/Annots` index — `page_annotations` skips null and
> non-dictionary entries, so the two numberings diverge on exactly the
> malformed files where a wrong guess costs most. Pass the ids you already
> have; the verb checks them against the array rather than trusting them.
>
> **`AnnotsReorder`** (`#[non_exhaustive]`, all fields disclosures):
>
> | field | what it means for the operator |
> |---|---|
> | `entries` | length of `/Annots` after — equal to before; this verb never adds or drops one |
> | `moved` | how many references changed index. `0` ⇒ the order given was the order the page had; **no command was recorded**, `can_undo()` is unchanged |
> | `non_widgets_moved` | of `moved`, how many are not `/Widget`. `/Annots` order is also **paint order**, so a `/Link` or markup moved past another changes which draws on top where they overlap — a side effect of arranging a tab order that a list of fields cannot show. Zero is the common case |
> | `pinned` | entries that are **direct dictionaries** (Table 164 allows them; producers rarely write them). They have no id to be named by, stay at the index they had, and the references are laid into the remaining slots in your order. **Non-zero is the "the list did not fully take" signal — say so** |
> | `tabs: PageTabs` | the page's `/Tabs` entry **as found**: `Absent`, `Row`, `Column`, `Structure`, `ArrayOrder` (2.0 `/A`), `WidgetOrder` (2.0 `/W`), `Other(name)`. `PageTabs::array_order_governs()` → `ArrayOrderGoverns::{Nothing, Widgets, Everything}` — `Everything` only for `/A`; `Widgets` for `/W`, because ISO 32000-2 **contradicts itself** about what follows the widgets under `/W` (Table 31: array order; §12.5.1: row order — spec corpus `TAB-A1`, no erratum) and a `bool` cannot carry that |
> | `array_copied` | the page shared an indirect `/Annots` array with another page and pdfcer copied it first (X7 copy-on-write), so the other page keeps its order |
> | `trap_net_pinned` | the page has a `/TrapNet` annotation. **§12.5.6.21: it shall be the last `/Annots` entry**, so it is held in its slot and is not part of the permutation. A caller may list its id **last** (accepted, ignored) or omit it; anywhere else → `TrapNetMustStayLast` |
> | `annot_states_permuted` | the trap network carried `/AnnotStates` (Table 366 / 2.0 Table 403 — *"shall be listed in the same order as the annotations in the page's `Annots` array"*) and it was permuted alongside. **The one case in which this verb writes an annotation dictionary.** A present array of the wrong length → `AnnotStatesMismatch` |
> | `goto_e_targets_reindexed` | how many `/GoToE` **target dictionaries** anywhere in the document had an integer `/A` — *"the index (zero-based) of the annotation in the `Annots` array of the page specified by `P`"* (Table 202 / 2.0 Table 205) — aimed at this page, and were re-indexed to the annotation's new slot. Only the **first-level** target is a page of *this* document; nested `/T`s describe the embedded file and are left alone. A string `/A` (an `/NM`) is permutation-immune and untouched. Zero is overwhelmingly the common case |
>
> **★ The tab-order disclosure is load-bearing.** Under `/Tabs /R`, `/C` or
> `/S` a reader does not tab by array order at all — the array is still
> reordered (the caller asked for the array, and paint order changed as
> asked), but the order the operator arranged is **not** the order a reader
> will use, and a shell must say so rather than let the operator find out by
> tabbing. Under `Absent` the file *states* no order; readers generally fall
> back to `/Annots`, so the arranged order will usually be honoured, but the
> file does not say it will.
>
> **`/Tabs` is read and never written**, and the reasons are now sourced
> (spec corpus `iso32000__ref__annots_array_order.md` §8,
> `pdfua__ref__tab_order.md`): **(1)** `/A` is a **PDF 2.0** value (Table 31),
> so writing it into the 1.4–1.7 file almost every form is makes a
> version-inconsistent file, or forces a header bump as a side effect of a
> drag; **(2)** **PDF/UA-1 (ISO 14289-1 §7.18.3) requires `/Tabs /S`** on
> every annotated page — Matterhorn 28-009 fires on any other value — so
> writing `/A` turns a conforming document into a non-conforming one
> (PDF/UA-2 §8.9.3.3 widened this to `A`, `W` or `S`; **never write one
> `is_pdfua ⇒ S` predicate over both parts**); **(3)** nothing anywhere
> *requires* a writer to state a tab order — leaving `/Tabs` absent after a
> permutation is fully conforming; **(4)** the parity reference agrees:
> Acrobat's *manual* tab order is an `/Annots` permutation with **no
> `/Tabs` written**. Recording the order is a separate, explicit act with its
> own verb, `set_page_tabs`, which is where `/A`/`/W` can be offered
> to an operator who knows the cost. **Never rewrite `/S` → `/A` to make a
> drag stick** — that is the shape rule 4 was narrowed twice to forbid.
>
> **What a shell should say, per value:** `Absent` → *"this page states no
> tab order; most readers follow the array, so your order will usually be
> honoured, but the file does not say so"*; `/S` → *"tabs by structure; your
> order changed paint order, not tab order"* — and the sharper half, already
> disclosed at field creation: an **untagged** annotation under `/S` has **no
> defined tab position at all**, not "last"; `/R`/`/C` → *"computed from
> geometry; to change the tab order here, move the fields"*; `/A` → **affirm,
> do not warn**; `/W` → widgets stated, tail contested; `Other` → report the
> value verbatim, it is a producer defect.
>
> **Refusals, all before any mutation.** `CertificationForbidsChange`;
> `PageOutOfRange`; `AnnotsNotAnArray` (`/Annots` present but neither an
> array nor a reference to one); `AnnotsDuplicateReference` (the page lists
> one object twice — malformed, and de-duplicating it under a reorder's name
> would be a delete nobody asked for); `AnnotsNotAPermutation` with three
> lists — `missing` (on the page, not in your order), `unknown` (in your
> order, not on the page), `repeated` — so the shell can point at the row.
>
> **The CLI twin** is `pdfcer reorder-annotations --page N --order 2,0,1`,
> taking `list-annotations` indices and mapping them to ids on the way in.

> #### ★★ `page_tab_sequence` — the order itself, and why `basis` is the field to read (`Pass 307.0`, request `G019`)
>
> `reorder_annotations` above tells you **whether** array order governs
> tabbing. It cannot tell you what the order *is* when it does not, and for
> four of the six `/Tabs` states it does not. This verb answers that, and it
> lives here rather than in a shell for one reason: **row and column order
> are document semantics.** If a GUI sorts rectangles itself, `pdfcer` the
> CLI and that GUI can disagree about which field is second on the same
> page, and neither can be checked against the other.
>
> **`TabSequence`** (`#[non_exhaustive]`):
>
> | field | what it means for the operator |
> |---|---|
> | `order: Vec<ObjId>` | every annotation a reader **visits**, in visit order. Empty under `NotDerivedStructure` — and empty, unremarkably, for a page with no annotations; `basis` is what tells those apart |
> | `stated: PageTabs` | the page's **own** `/Tabs`, verbatim. `/Tabs` is **not inheritable** (§7.7.3.3 — only `/Resources`, `/MediaBox`, `/CropBox` and `/Rotate` are), so an ancestor's value states nothing about this page and is not consulted |
> | `basis: TabOrderBasis` | **the field to write an operator message from** — see below |
> | `derived: bool` | a convenience over `basis.is_computed()`. It is `false` both for an order **read from the file** and for one pdfcer **could not produce**, so it cannot carry a disclosure on its own |
> | `rotate: u16` | the display rotation applied before any geometry was compared, `0`/`90`/`180`/`270`. ⚠ `/Rotate` is *"a multiple of 90"*, **not** one of those four literals — `-90` and `450` conform and are normalised here |
> | `right_to_left: bool` | `/ViewerPreferences` `/Direction` `/R2L` (§12.2). §12.5.1 makes the direction within a row a `shall` determined by that entry, so this is conformance, not preference. **Content is never inspected** — a page of Hebrew with no `/Direction` reads left-to-right |
> | `pinned: usize` | `/Annots` entries that are direct dictionaries (Table 164 permits them). No identity to be named by, so they cannot be in `order`. **Non-zero means the sequence is incomplete, not merely shorter** |
> | `excluded: Vec<(ObjId, TabExclusion)>` | what a reader does **not** tab to, and why. Not a subset of `order` — `order.len() + excluded.len() + pinned` is the whole array |
> | `notes: Vec<String>` | operator-readable sentences, in the order the inferences were made. **Print them verbatim, off-canvas.** Empty under exactly one basis |
>
> **`TabOrderBasis`, and why a `bool` is not enough.** `StatedArrayOrder`
> (`/A` — the file says so, nothing inferred, **no notes and no warning**);
> `StatedWidgetOrder` (`/W` — widgets stated, tail contested by `TAB-A1`);
> `ComputedRowOrder` / `ComputedColumnOrder` (`/R`, `/C` — **pdfcer worked
> this out from geometry**); `ArrayOrderByConvention` (`/Tabs` absent or an
> unknown name — the array order used as a reader convention, which is
> pdfcer choosing, because `TAB-N1` measured that neither edition
> acknowledges a tab order exists at all in that case); `NotDerivedStructure`
> (`/S` — pdfcer has no structure-tree walker and **returns nothing rather
> than falling back**, because a fall back would be indistinguishable from
> an answer).
>
> **What the standard defines, and what is pdfcer's.** Defined and followed:
> the four bullets' intent, `/Direction` (whose **`Default value: L2R`** is
> printed in Table 150/147 — so left-to-right is the standard's default, not
> a pdfcer choice), and `/Rotate` (§12.5.1 evaluates in displayed
> orientation; §12.5.3 says `/Rect` describes *"the unscaled, unrotated user
> space"*, so the geometry is rotated before it is grouped). **Not defined
> anywhere, therefore pdfcer's and disclosed as such:** §12.5.1 names no
> corner, no grouping test, no tolerance and no tie-break. pdfcer sorts on
> the rectangle's leading corner as displayed — the upper-left in the
> ordinary case, which is both what Adobe's own description of the two modes
> anchors on and the only reference point ISO 32000 ever designates for an
> annotation's position (§12.5.3, **scoped to `NoZoom`/`NoRotate`**, so a
> precedent and not a rule) — groups on the **row's first member** rather
> than on each neighbour, and breaks ties on the other axis then on `/Annots`
> index.
>
> **Every annotation, and then four kinds that are not.** The sequence covers
> `/Link`s and markup as well as widgets, because §12.5.1 excludes no
> subtype and because filtering before ordering changes which annotations
> fall into which row. But `Hidden` (`/F` bit 2) and `NoView` (bit 6) are
> **excluded, and that is sourced**: §12.5.3 says such an annotation shall
> not *"allow it to interact with the user"*, and tabbing is interaction.
> `/TrapNet` and `/Popup` are excluded as **pdfcer's reading** — see
> `TabExclusion`, which distinguishes the two tiers so a shell can cite the
> first and hedge the second. ★ One carve-out: `NoView` **plus**
> `ToggleNoView` (bit 9) **stays**, because ISO 32000-2 defines that bit as
> inverting `NoView` for *annotation selection*, and tabbing to an
> annotation is what selects it.
>
> ★ **One step this verb cannot take for you.** The widgets of one radio
> group are several annotations and **one** tab stop — Acrobat moves between
> them with the arrow keys and past the group with Tab. That is a grouping of
> *fields*, not of annotations; collapse it with `forms::Field::widgets`
> after reading the sequence. A same-purpose run of check boxes, by contrast,
> is one tab stop **each**.
>
> **The CLI twin** is `pdfcer tab-order <in> [--pages …] [--row-tolerance …]`,
> which prints a `page-order` line per page, a `tab` line per visit, a
> `skipped` line per exclusion, and the notes **on stdout** — because under a
> computed basis the order is an inference, and a script that keeps stdout
> and discards stderr must still be told so.

### 1.16 Search-driven redaction marking (5)

**The call shape: a redaction handle (decision 234, `Pass 805.0` step h).**
Every redaction verb — marking, search-driven marking, inverse marking,
apply, staged apply, the redaction state and metadata removal — lives on
a handle. Redaction is the minimal-diff exception (§5); the move changes
no behaviour.

- `session.redaction()` returns `Redactions<'_>` (`Copy`, shared borrow)
  for the 5 read verbs: `save_applying_redaction`, `metadata_inventory`,
  `residual_scope`, `has_applied_redaction`, `has_pending_redaction`.
- `session.redaction_mut()` returns `RedactionsMut<'_>` (exclusive borrow)
  for the 17 others: `add_redaction`, `delete_redaction_mark`,
  `mark_redaction_outside`, `apply_redactions`,
  `apply_redactions_deferred`, `cancel_pending_redaction`,
  `set_residual_scope`, `remove_metadata`, and the nine search verbs
  `mark_redactions_by_search`, `mark_redactions_by_search_with`,
  `mark_redactions_by_search_styled`, `search_and_mark_redactions`,
  `search_and_mark_redactions_styled`, `mark_redactions_by_pattern`,
  `mark_redactions_by_pattern_styled`,
  `search_and_mark_redactions_by_pattern`,
  `search_and_mark_redactions_by_pattern_styled`.

The names `redaction`/`redaction_mut` collide with no existing
`EditSession` method. `delete_annotation` still routes a `/Redact` mark
to `delete_redaction_mark`. Names, arguments, returns and errors are
unchanged. Tables here and in §1.13 and §1.15
that write `<verb>(&self, …)`/`(&mut self, …)` for these verbs mean the
handle call.

| I want to… | Call | Returns |
|---|---|---|
| Mark every literal occurrence | `mark_redactions_by_search(&mut self, query, case_insensitive) -> Result<Vec<ObjId>, EditError>` | Created mark ids. **Matches LITERALLY.** |
| …with full options | `mark_redactions_by_search_with(&mut self, query, &TextSearchOptions) -> Result<Vec<ObjId>, EditError>` | |
| …**and hear what the scan could not read** | `search_and_mark_redactions(&mut self, query, &TextSearchOptions) -> Result<RedactionMarking, EditError>` | ✅★★ **Use this for any operator-facing redaction.** `created.is_empty()` cannot distinguish “the term is absent” from “this document's text was never recoverable as Unicode” — and on a redaction path those demand opposite reactions. Read `diagnostics.ladder_failures`, `.type3_fonts_without_to_unicode`, `.identity_fonts_without_to_unicode`. `Pass 127.1`. |
| …with an explicit mark appearance | `search_and_mark_redactions_styled(&mut self, query, &TextSearchOptions, &RedactAppearance)` | Same, plus the fill / overlay text / quadding the operator chose. |
| …**and hear what the scan could not read** (pattern) | `search_and_mark_redactions_by_pattern(&mut self, pattern, case_insensitive) -> Result<RedactionMarking, EditError>` | ✅★★ **Use this for any operator-facing PATTERN redaction.** The pattern route is the MORE exposed of the two, not the less: what an operator reaches for wildcards for is the structured confidential material — account numbers, part numbers, phone numbers, revision stamps. `Pass 296.3`. |
| …with an explicit mark appearance | `search_and_mark_redactions_by_pattern_styled(&mut self, pattern, case_insensitive, &RedactAppearance) -> Result<RedactionMarking, EditError>` | The verb the other three pattern entry points delegate to. `Pass 296.3`. |
| Mark by simple pattern | `mark_redactions_by_pattern(&mut self, pattern, case_insensitive) -> Result<Vec<ObjId>, EditError>` | `#` = ASCII digit, `?` = any char, everything else literal. `###-##-####` ⇒ SSN-shaped runs. |

| Mark by search, choosing the mark's appearance | `mark_redactions_by_search_styled(&mut self, query: &str, options: &TextSearchOptions, appearance: &annot_author::RedactAppearance) -> Result<Vec<ObjId>, EditError>` | Ids of the marks created. |
| Mark by regex, choosing the mark's appearance | `mark_redactions_by_pattern_styled(&mut self, pattern: &str, case_insensitive: bool, appearance: &annot_author::RedactAppearance) -> Result<Vec<ObjId>, EditError>` | |

### 1.17 Text search (2)

| I want to… | Call | Returns |
|---|---|---|
| Find text (legacy shape) | `find_text(&mut self, needle, case_insensitive) -> Vec<TextMatch>` | ⚠️ Hard-codes `with_wildcards(true)`. **Not what a Find bar wants.** |
| Find text with options | `find_text_with(&mut self, needle, &TextSearchOptions) -> Vec<TextMatch>` | ✅ Use this. `TextSearchOptions::wildcards` defaults to `false`. |
| Search text **and hear what it could not read** | `search_text(&mut self, needle, &TextSearchOptions) -> TextSearch` | ✅★ **Prefer this over `find_text_with` for any operator-facing search.** Returns `TextSearch { matches, diagnostics }` — the same hits, plus the extraction's `TextDiagnostics`. `matches.is_empty()` alone cannot tell *“the needle is absent”* from *“this document's text was never recoverable as Unicode”*; `diagnostics.type3_fonts_without_to_unicode`, `.identity_fonts_without_to_unicode` and `.ladder_failures` can. `Pass 127.0`. |

Both take `&mut self` despite changing nothing (they read `self.view()`).
`TextMatch` = `{ page_index, quad: Quad, text: String }` (`edit.rs`).

### 1.18 Attachments (8)

`attach_file`, `attach_file_with`, `detach_file` and their `_reporting` forms
are called on `attachments_mut()` (`AttachmentsMut<'_>`, exclusive borrow), as
are `cut_attachment` and `paste_attachment` (§1.30); `copy_attachment` and
`would_replace` are on `attachments()` (`Attachments<'_>`, `Copy`). `add_file_attachment_annotation`
is an annotation and stays on `annotations_mut()`. Decision 234,
`Pass 805.0` step k.

| I want to… | Call | Returns |
|---|---|---|
| Embed a file | `attach_file(&mut self, name, bytes, description: Option<&str>) -> Result<ObjId, EditError>` | §7.11.4.1 route 2 (`/EmbeddedFiles` name tree). ONE undo entry. The stream's `/Subtype` is `media_type_for_name(name)` (see below). |
| Embed a file, dated | `attach_file_with(&mut self, name, bytes, options: &AttachFileOptions) -> Result<ObjId, EditError>` | `X122`. `AttachFileOptions` (`#[non_exhaustive]`, `Default`; `with_description`, `with_modified`) = `{ description, modified: Option<String> }`. `modified` is a PDF date written verbatim as `/Params /ModDate` **and** `/CreationDate`; `None` writes neither — pdfcer reads no clock. A malformed date refuses with `MarkupDateMalformed` before anything is written. |
| Embed a file, and hear what it replaced | `attach_file_reporting(&mut self, name, bytes, options: &AttachFileOptions) -> Result<AttachOutcome, EditError>` | `attach_file_with` with its facts. `AttachOutcome { spec_id, tree_key, replaced: Option<Attachment>, replaced_still_in_document: Option<StillInDocument> }` (`#[non_exhaustive]`). `tree_key` is what `detach_file` takes. A shell must disclose `replaced`. |
| Ask what an attach would replace | `would_replace(self, name: &str) -> Option<Attachment>`, or `pdfcer_attach::verbs::entry_replaced_by(listed: &[Attachment], name: &str) -> Option<&Attachment>` on a listing already held | The rule the attach applies, asked beforehand. See "What an attach replaces" below. |
| Allow or refuse an unencrypted attachment on a keyless open | `set_unencrypted_attachments(&mut self, policy: writer::UnencryptedAttachments)` | `Allow` (default) or `Refuse`. A session setting, not an undo entry. Only matters for a document opened without the password that encrypts its attachments (`01-reading-and-model.md` §3.5.1). Under `Allow` a new file is stored unencrypted and `SaveReport::keyless` names it, every save. Under `Refuse`, `attach_file`, `paste_attachment`, `add_file_attachment_annotation` and `add_screen_annotation` return `EditError::AttachmentKey(NewAttachment)` and stage nothing. `pdfcer_attach::verbs::refuse_new_attachment(&SessionCore) -> Result<(), AttachmentKeyRefusal>` is the gate they share, for any other verb that embeds a file. |
| Attach a file to a page, behind an icon | `add_file_attachment_annotation(&mut self, page_index, spec: &FileAttachmentSpec, options: &MarkupOptions) -> Result<ObjId, EditError>` | `Pass 261.0`, §12.5.6.15. Returns the `/FileAttachment` annotation's id. ONE undo entry (annotation, `/AP`, filespec, embedded stream, `/Annots`). **Not** added to `/EmbeddedFiles`: the file is private to the annotation, and `delete_annotation` removes it — `detach_file` does not reach it. `list_attachments` reports it as `AttachmentKind::PageAnnotation`. `options.note` is the description (`/Contents`, also written as the filespec's `/Desc`) and author (`/T`); `opacity` and `layer` apply as on every markup verb. `FileAttachmentSpec::new(rect, file_name, bytes)` then set `icon: AttachmentIcon` (`PushPin` default, `Paperclip`, `Graph`, `Tag`, `Other(Vec<u8>)`; `name`/`from_name`/`from_name_lossless` as on `StickyIcon`) and `color`. Every icon is pdfcer's own drawing. `CommandKind::AddAnnotation { kind: AnnotKind::FileAttachment }` (new variant). Guards: `MarkupOpacityOutOfRange`, `LayerNotFound`, `DocumentEncrypted`, certification, `PageOutOfRange`, `ObjectCreationWouldExposeHiddenObjects`. |
| Remove an attachment | `detach_file(&mut self, key: &[u8]) -> Result<(), EditError>` | By name-tree key. ⚠️ **Not a redaction verb** — see §5.4. ⚠️ **Refuses with `FieldObjectIsInPageTree` since `Pass 191.1`** when the name-tree value (the filespec) is a page or page-tree node — a filespec's declared type is a *dictionary*, so a type test cannot distinguish it from a page and the structural guard is the one that applies. ✅ **Its `/EF` `/F` and `/UF` are COLLATERAL and are FILTERED** (§7.11.4 Table 45 defines both as embedded-file **streams**): a malformed `/EF` must not make the attachment permanently undetachable, so the call returns `Ok` and leaves the wrong-kinded pointee alone. §6.8. A key that two entries share is refused with `AttachmentKeyRefusal::SharedTreeKey` (as `AttachmentKey`) and nothing is removed: §7.9.6 has no rule for which entry a repeated key names. The entry always goes; the file's data goes unless something else uses it ("What a detach frees" below). |
| Remove an attachment, and hear whether it is still in the document | `detach_file_reporting(&mut self, key: &[u8]) -> Result<DetachOutcome, EditError>` | `detach_file` with its facts. `DetachOutcome { still_in_document: Option<StillInDocument> }`; `StillInDocument { pages: Vec<usize>, listed_as: Vec<String>, elsewhere: bool }` (all `#[non_exhaustive]`): zero-based pages with a file attachment annotation on it, shown names of the entries still listing it, or a use that is neither. A shell must disclose it: the operator asked for the file to go. |

#### What a detach frees

`detach_file`, `cut_attachment` and the replacing half of an attach always
remove the name-tree entry. The file specification, the streams under its
`/EF` and the related files under its `/RF` (ISO 32000-1 §7.11.3 Table 44,
§7.11.4.2) are each freed only when nothing the document still reaches from
its trailer refers to that object. So a file an attachment annotation opens
(§12.5.6.15), one a page is associated with, one filed under a second key, and
a stream two file specifications share all keep working. An object the
document reaches but pdfcer could not read counts as a use, because it may
refer to the file. All of it is one undo entry.

The catalog's `/AF` array (ISO 32000-2 §14.13.3) associates a file with the
document as a whole, as the attachment list does. It stops listing the file
with the entry, even when the file stays on a page, and never keeps a file by
itself; an `/AF` left empty is removed. It goes on listing a file another entry
of the attachment list names. The `/AF` of a page, an annotation or any other
holder is never edited; an array object the catalog shares with one is copied
for the catalog.

Removing hidden information (`remove_metadata`) is the exception: it takes the
file specification and the embedded file whatever else uses them.

#### What an attach replaces

An attachment is replaced when its **shown** name (`Attachment::name`) is
exactly the new file's name, whatever its name-tree key. When several show it
one is replaced, the one whose key is also that name or else the first listed,
and the others stay. The new file takes over the replaced file's key. An
attachment that shows another name is never replaced, even when its key is the
new file's name: the new file is then filed under `name (2)`, or the next free
number, and its `/F` and `/UF` keep the name. File attachment annotations are
never replaced. `paste_attachment` follows the same rule.

`AttachmentTreeUnsupported` (`edit.rs`) is a refused name-tree shape;
`AttachmentNotFound` (`edit.rs`) is an unknown key.

`media_type_for_name(name: &str) -> Option<&'static str>` (`edit`) is the one
table both embedding routes use for the stream's `/Subtype` (Table 45), by
extension, case-insensitive: pdf, txt, csv, htm/html, xml, json, zip, png,
jpg/jpeg, gif, tif/tiff, svg, rtf, eml, doc/docx, xls/xlsx, ppt/pptx. Any
other extension writes no `/Subtype`. `list_attachments` reads it back as
`Attachment::mime`. On `add_file_attachment_annotation`, the note's `/M`
(`MarkupNote::at`) is also the file's `/ModDate` and `/CreationDate`.
`add_screen_annotation` keeps its own `content_type`.

### 1.19 Outline / bookmarks (1)

Every bookmark verb here and in §1.29 is called on `outline_mut()`
(`OutlineItemsMut<'_>`, exclusive borrow), except `copy_outline_item`, which
is on `outline()` (`OutlineItems<'_>`, `Copy`). The types are not named
`Outline` because the read model already uses that name. Decision 234,
`Pass 805.0` step k.

> #### ★ Added 2026-08-19 — `Pass 103.0`
>
> Requested by `pdfcer-gui`, which needed to carry a source document's
> bookmarks across `insert_pages` and found that pdfcer **could read outlines
> and not write them**: `read_outline`, `parse_outline` and the walk have
> existed since the reader passes with zero authoring verbs opposite them.

| I want to… | Call | Returns |
|---|---|---|
| Add a bookmark | `add_outline_item(&mut self, parent: Option<ObjId>, title: &str, destination: Option<Destination>) -> Result<ObjId, EditError>` | The new item's id. Creates `/Outlines` if absent. ONE undo entry. |
| **Rotate a ce dimension** | `rotate_dimension(&mut self, dimension: DimensionId, pivot: (f64, f64), degrees: f64) -> Result<DimensionRotate, EditError>` | `Pass 159.0`. The measured value is UNCHANGED by construction — a rotation is an isometry. **Scaling is deliberately not offered**: it has no honest reading, and `set_group_scale` is the operation actually wanted. A `Linear` axis constraint is relaxed to `Aligned` and reported. |
| **Rename a bookmark** | `set_outline_title(&mut self, item_id: ObjId, title: &str) -> Result<(), EditError>` | `Pass 156.0`. The commonest bookmark edit, and the one with no structural risk. Encoded through the same text-string path as every other title. |
| **Delete a bookmark and its subtree** | `delete_outline_item(&mut self, item_id: ObjId) -> Result<usize, EditError>` | `Pass 156.0`. Relinks the sibling chain (`/First`, `/Last`, `/Next`, `/Prev`) and fixes `/Count` on every OPEN ancestor and the root. Returns how many objects went. Refuses the outline ROOT by name — that is a different act. ⚠️ **Also refuses with `FieldObjectIsInPageTree` since `Pass 191.1`**, over the **whole `/First`/`/Next` subtree** rather than the named entry — the walk is what adds the ids the operator never named, and `/First`/`/Next` can be pointed at a page. §6.8. |
| **Move a bookmark — reorder or re-parent** | `move_outline_item(&mut self, item_id: ObjId, to: OutlinePlacement) -> Result<OutlineMove, EditError>` | `Pass 161.0`. The subtree travels with it. Unlinks from one sibling chain and splices into another, netting `/Count` up **both** branches. ONE undo entry. See below. |
| **Expand or collapse a bookmark** | `set_outline_open(&mut self, item_id: ObjId, open: bool) -> Result<bool, EditError>` | `Pass 161.0`. Flips `/Count`'s sign and propagates the **magnitude** to the ancestors that can now see (or no longer see) the subtree. `false` = nothing to do (a leaf, or already in that state) — not an error. |

`parent: None` means top level; otherwise the id of an existing item, which
you get from `read_outline`. The item is appended **last** among its
siblings. `/Prev`, `/Next`, `/First` and `/Last` are maintained for you.

#### ★★ `/Count` is two different quantities, and you will read it wrong once

This is the one thing to carry away from this section, and it is the reason
the verb exists rather than the shell assembling the dictionaries itself.

| | root `/Outlines` | an item |
|---|---|---|
| `/Count` counts | visible items at **every** level, **including** top-level | visible **descendants**, **excluding** itself |
| absent means | no open items | the item is a **leaf** |

On an item the **sign is the open/closed flag** — §12.3.3 defines no `/Open`
key, so the sign is the only carrier. Negative means collapsed, and the
magnitude is the count it *would* have if expanded.

pdfcer propagates all of this. What the shell must know is that **the total
does not always go up**: an item added under a collapsed ancestor is not
visible, so the root count is unchanged. That is correct, and a UI that
reported "1 bookmark added" by diffing the root count would report zero.

#### What is refused, and why by name

| Case | Error |
|---|---|
| `parent` is not an outline item | `OutlineItemNotFound { id }` |
| `Destination::Named` / `Remote` | `UnsupportedDestination { kind: "named" \| "remote" }` |
| `DestView::Unknown` / `Absent` | `UnsupportedDestination { kind: "unknown-fit" \| "no-fit-style" }` |
| destination page past the end | `PageOutOfRange { index, count }` |

Only an **explicit** page destination is authored today. The rest are refused
rather than dropped because a bookmark with no destination still appears in
the panel and still looks clickable — the failure would reach the operator as
*"this bookmark does nothing"*, which reads as a viewer bug.

`DestView::Unknown` is the one that looks writable and is not: the reader
keeps an extension's fit **name** but discards its parameters, so re-emitting
it would produce `[page /FitSomething]` with the arguments silently gone.

A bad `parent` is refused rather than re-parented to the root, because a
stale handle and a deliberate top-level bookmark are indistinguishable once
the item has landed — and `parent: None` already says "top level".
`parent` validity is decided by **walking `/Parent` to the outline root**,
not by inspecting keys: every *page* also has `/Parent`, so a key-presence
check accepts a page and splices the bookmark into the page tree, where no
viewer looks for it. That save succeeds and the bookmark does not exist.

CLI: `pdfcer add-bookmark --title … [--page N] [--top Y] [--under n]`,
where `--under` takes the `n=` number `list-outline` prints. **The indices
shift after every add** — they are positions in the current tree, not stable
handles — so a batch of adds must re-list between them.

#### ★ Added 2026-08-29 — `Pass 161.0`: moving one

```rust
pub enum OutlinePlacement {
    FirstChild { parent: Option<ObjId> },   // None = the outline root
    LastChild  { parent: Option<ObjId> },
    Before     { sibling: ObjId },
    After      { sibling: ObjId },
}

pub struct OutlineMove {
    pub moved: bool,            // false = already there; nothing written
    pub from_parent: ObjId,
    pub to_parent: ObjId,
    pub reparented: bool,       // crossed parents rather than reordering
    pub visible_items: usize,   // the item + its VISIBLE descendants
}
```

**Anchors are object ids, not indices.** An outline's siblings are a
doubly-linked list, not an array — there is no stored index, so an index
parameter would have to be counted by walking the chain and would go stale the
moment any sibling changes. A shell that reads a panel, lets the operator drag
a row, and calls with the index it read has a race with its own undo stack.

**Reordering and re-parenting are one verb.** `Before`/`After` against a
current sibling reorders; the same variants against a sibling elsewhere, or
`FirstChild`/`LastChild` with a different parent, re-parent. There is
deliberately no separate promote/demote verb — those are this enum with a
different anchor.

| Guarantee | Detail |
|---|---|
| The subtree travels | Matches `delete_outline_item` and Acrobat's own model. A chapter takes its sections. |
| The destination is untouched | `/Dest` and `/A` are never read or written. A move changes where a bookmark **sits**, not where it **goes**. |
| The item's own expansion state survives | A collapsed branch arrives collapsed. |
| `/Count` is netted, not applied twice | Ancestors common to both branches get **one** write with the net, or none when it is zero. |
| A no-op costs nothing | No objects, no undo entry. `moved: false`. |

**`visible_items` is not the subtree size.** A collapsed bookmark reports
**1** however large it is — that is what it contributes to an ancestor's
`/Count`. A shell saying *"moved 1 bookmark (7 nested)"* must take the number
from here rather than recompute it, or it has a second implementation of the
sign convention.

##### The one place pdfcer chose its own answer

Moving a bookmark into a parent that is **already collapsed** leaves it
hidden. Whether a tool should then expand that parent could not be sourced
from Acrobat either way — the Acrobat reference records it as a GAP — and both
answers are defensible: revealing respects *"I just put it there"*, preserving
respects *"I collapsed that on purpose"*.

**Both ship, split by verb.** `move_outline_item` preserves;
`set_outline_open` is the other half. Call both for reveal-on-drop and get
**two** undo entries, which is the honest count — an operator who did not want
the expansion can undo it without undoing the move.

A destination parent that was a **leaf** is a different case and is left
**open**, matching `add_outline_item` and Acrobat (sourced): a node gaining
its first child gains a positive `/Count`. The alternative drops the bookmark
somewhere invisible the instant the operator put it there.

##### What is refused

| Case | Error |
|---|---|
| the item, or an anchor, is the outline ROOT | `OutlineRootIsNotAnItem { id }` |
| the item, parent or anchor is not reachable from the outline root | `OutlineItemNotFound { id }` |
| the destination is inside the item's own subtree | `OutlineMoveIntoOwnSubtree { item, target }` |

The cycle refusal is not a clamp. Splicing an item under its own descendant
produces a file that still parses and whose `/Parent` chain loops — pdfcer's
walkers survive only because §10 makes them depth-guarded; a viewer without
that guard hangs. Moving to the target's parent instead would put the
bookmark somewhere nobody asked for, and detaching the subtree first would
silently delete navigation the operator was reorganising.

CLI: `pdfcer move-bookmark --n N (--before N|--after N|--under N|--to-top-level) [--first]`
and `pdfcer set-bookmark-open --n N [--collapse]`. Both index by
`list-outline`'s `n=`, and the cycle refusal is re-phrased into those numbers
rather than passing the core's object ids through.

### 1.20 Form-field adoption (1)

> #### ★ Added 2026-08-19 — `Pass 103.1`
>
> Requested by `pdfcer-gui`: *"`add_text_field` and friends **author a new**
> **widget**; we need to register an **existing** widget into `/AcroForm`."*
> The orphans `insert_pages` reports had correct geometry, correct
> appearance and correct values — everything except an owner.

| I want to… | Call | Returns |
|---|---|---|
| Adopt a widget | `adopt_widget(&mut self, widget: ObjId, name: Option<&str>) -> Result<AdoptOutcome, EditError>` | `AdoptOutcome { field_id, name, field_type, renamed, acroform_created }`. Creates `/AcroForm` if absent. ONE undo entry. |

**It writes no geometry, appearance or value** — only the `/AcroForm`
registration, plus `/T` when you rename. That is the point; the widget is
already correct.

`field_id` is **the same id as the widget**. Not an oversight: a merged
field-widget is one dictionary serving as both, so there is no separate
field object.

#### ★★ Two orphans that look identical and are not

Measured against a real AcroForm (`examples/orphan_probe.rs`, pdfbox corpus,
12 fields over 13 widgets) inserted with no `/AcroForm` to carry. Of the 13
orphaned widgets:

| shape | count | what it carries | outcome |
|---|---|---|---|
| **merged field-widget** | 11 | its own `/FT`, `/T`, `/V`, `/DA` | adopts **losslessly** |
| **bare kid** (radio group) | 2 | no field keys at all; only `/Parent`, which the copy drops for a field it does not carry | **cannot** be adopted |

`InsertOutcome::orphaned_widgets_unrecoverable` counts the second row — new
in this Pass, and additive, so it does not break the struct you already
wired. **Warn on it before the operator starts adopting the others**, because
*"11 controls need re-registering"* is a chore and *"2 controls have lost
their identity and the only copy is in the file you inserted from"* is a
decision, and the undifferentiated total states only the chore.

A bare kid is refused with `WidgetHasNoFieldIdentity` unless you supply a
`name`. Guessing would pick a name the source never used — and for a radio
group it would turn one mutually-exclusive field into several independent
ones, a form that looks right and behaves wrong.

The predicate is **`/T`, not `/FT`**. §12.7.3.1 makes `/FT` *inheritable*, so
a widget can resolve a type through an ancestor and still have no name; once
adopted at the top level there is no ancestor left. A field with no name
cannot be filled, exported or referred to, so surviving `/FT` is decoration
on something unaddressable, not partial recovery.

#### What is refused

| Case | Error |
|---|---|
| no `/T` and no `name` | `WidgetHasNoFieldIdentity { id }` |
| not a `/Subtype /Widget` in this document | `NotAWidget { id }` |
| already reachable from `/AcroForm` `/Fields` | `WidgetAlreadyOwned { id }` |
| resulting name already exists | `FieldNameTaken { name }` |
| empty `name` | `FieldNameEmpty` |

**The collision refusal is the non-obvious one.** §12.7.3.1 makes the fully
qualified name the field's *identity*, so two top-level fields called
`Address` are **one field with two widgets** — typing in either fills both.
No viewer reports it; the operator finds it by typing. `pageops::assemble`
meets the same problem on merge and auto-renames (`form_fields_renamed`);
here the caller renames, because a shell adopting one widget at a time can
ask, and `Address_2` is a name nobody chose.

`field_type: None` means no `/FT` at all — legal, but once top-level there is
nothing to inherit from, so no viewer knows how to render or fill it. Worth
surfacing.

`renamed` and `acroform_created` **cannot be recovered by re-reading the**
**document**: a renamed widget looks like one that always had that name, and
a fresh `/AcroForm` looks like an old one. This struct is the only
disclosure.

CLI: `pdfcer adopt-widget --page N --index I [--name X]`, addressed by the
`page=`/`index=` pair `list-annotations` prints — an unregistered widget has
no name for `list-fields` to show. Note that **`pdfcer insert-pages` does
not produce orphans**: it calls `pageops::assemble`, which merges `/AcroForm`
(and reports `fields_renamed=` / `fields_dropped=`). Only
`EditSession::insert_pages` orphans.
#### ★★ `merge_document` — the merge that keeps the undo log (`Pass 106.0`)

| I want to… | Call |
|---|---|
| Merge a whole document in | `merge_document(&mut self, source: &DocumentView, position: InsertPosition) -> Result<MergeOutcome, EditError>` |

`MergeOutcome { pages_merged, fields_merged, fields_renamed, acroform_created }`.
ONE undo entry, `CommandKind::MergeDocument`.

**Why it exists.** `pdfcer-gui` drew Merge and wired it to
`command-unimplemented`, because the only merge pdfcer offered
(`pageops::insert`) **returns a whole new document's bytes** — wiring that
into an open editor discards the undo log. They shipped an inert button and
said so rather than silently eat the operator's history. That was right, and
this is the answer.

★ **It surfaced only when `FEATURES.md`'s `gui` column was re-based onto
their build and the Merge row went DOWN.** A capability marked present
against a crate nobody used had been hiding a real API-shape gap here.

#### ★ Why a WHOLE-document merge is strictly easier than a page subset

The observation the verb is built on, and it is not obvious.

`insert_pages` carries only fields whose widgets all arrived: a field's
`/Kids` may reach widgets on pages that are **not** being inserted, and
carrying it would either fracture the field or drag in widgets nobody asked
for. That residue is `InsertOutcome::fields_split` and `orphaned_widgets`.

**Merging every page makes that case impossible.** No field can straddle a
boundary when there is no boundary. Same copy path, differing only in taking
every page.

#### The ordering that makes it work

Pages first, **then** the field tree, through the **same mapping table**. A
field's `/Kids` then resolve to the widgets the pages already brought across.
Importing fields first — or with a second mapping — silently **doubles every
widget**, and the result renders correctly, which is how it would survive
review. There is a test asserting object *identity* between the page's
`/Annots` and the fields' `/Kids` for exactly this reason.

Each merged widget then gets `/Parent` written back to its field. `/Parent`
is dropped on the way in (see `import_dict`), and §12.7.3.2 resolves `/FT`,
`/Ff`, `/V` and `/DA` by walking **up** — a viewer hit-testing a click lands
on the *widget*. Without `/Parent` the control draws, accepts a click and
belongs to nothing.

⚠ **`parse_acroform` cannot see this.** It walks downward (`/Fields` →
`/Kids`) and never reads `/Parent`, so a merge with the back-links missing
passes every assertion routed through it. Verified against raw bytes instead.

#### Collisions are RENAMED, not merged — and that differs from `adopt_widget`

§12.7.3.1 makes the fully qualified name the field's identity, so two
top-level `Address` fields are **one** field with two widgets and filling
either fills both. On a merge that is almost never meant: two documents that
each have an `Address` have two different addresses. So an arrival is renamed
(`Address` → `Address_2`) and counted in `fields_renamed`.

`adopt_widget` **refuses** the same collision. The difference is the caller's
knowledge: adopting one widget is a decision an operator is making now and
can be asked about; merging a hundred-field document is not, and refusing the
whole merge over one name is worse than a suffix.

`/NeedAppearances` is carried as a **logical OR**, never overwritten — it
means *"the appearances here may be stale"*, so if either document says so,
the result must. `/DR` merges key-by-key with the **target winning**, because
a target entry is already referenced by fields that were here first.
#### `merge_document` also carries navigation (`Pass 106.1`)

`MergeOutcome` gained three more fields: `named_destinations_carried`,
`named_destinations_renamed`, `outline_items_carried`.

★ **Destinations are carried BEFORE outlines, and the order is the feature.**
A source bookmark may point at a named destination whose key collided and had
to be suffixed here; only the rename map from the destination carry can
rewrite that bookmark onto the new key. Run it the other way and the bookmark
keeps a key nothing defines — which renders as a bookmark that does nothing,
the exact failure `add_outline_item` refuses a forward reference to avoid.

**Outlines arrive as top-level siblings**, appended after this document's own.
pdfcer does **not** invent a "merged document" heading to nest them under:
that heading would be a bookmark pdfcer authored, appearing in the operator's
panel beside bookmarks the documents' authors wrote.

`named_destinations_renamed` is worth surfacing for a reason beyond the
`fields_renamed` one: pdfcer rewrites the **carried** bookmarks onto the new
keys, but **cannot rewrite a link it did not copy**. A `/GoToR` in a third
file naming the old key now resolves to *this* document's destination rather
than the source's.

**Page labels are carried** (`page_label_ranges`, the range count of the
tree written; `0` when neither document had one and none was written). Every
page keeps the label it displayed in its own document: the source's ranges
are offset to where its pages landed, a document without a tree counts as
decimal from 1, and when the merge lands inside one of this document's ranges
the pages after the block resume at the number they showed (a continuation
range with `/St` set). The written tree is one flat `/Nums` root in the
catalog. This is not what `insert_pages` does, and the difference is decision
072's own reason: a subset of pages has no source range computed against it;
a whole document does. Acrobat relabels inserted pages with the preceding
label; pdfcer does not.

**Layers are carried** (§8.11.4; `layers_merged`, `layer_configs_dropped`).
Every source optional content group is registered in `/OCProperties /OCGs`,
through the page mapping so a group the pages reference is not copied twice.
A target with no `/OCProperties` takes the source's whole (`layer_configs_dropped`
is then 0). Otherwise the source's `/D` is folded into the target's: each
source layer keeps its initial state (added to `/OFF`; to `/ON` under a
non-conforming `BaseState /OFF`), and its `/Order`, `/RBGroups`, `/Locked`
and `/AS` entries are appended; the target's `/BaseState`, `/Intent` and
`/ListMode` stand. The source's `/Configs` are dropped and counted — they name
only the source's layers. A same-named layer arrives as its own layer, never
folded into the target's; `merge_layers` joins them if wanted. An absent
source `/Order` appends nothing (Table 101: unlisted groups are not presented).
CLI: `layers=` and `layer_configs_dropped=` on the `merge-document` line.
#### ★ `adopt_preview` — ask before pressing (`Pass 103.4`)

| I want to… | Call |
|---|---|
| Ask what adoption would do | `adopt_preview(&self, widget: ObjId, name: Option<&str>) -> Result<AdoptOutcome, EditError>` |

Same signature as `adopt_widget` with `&self`. Writes nothing, decides
nothing, and **shares the verb's entire body** (`adopt_plan`) rather than
re-implementing its guards — so "the preview said it would work and the call
refused" is not a state this code can reach.

Requested by `pdfcer-gui` because the two widget shapes are **indistinguishable
from the outside**: one adopts losslessly and *recovers the field exactly*,
the other refuses and can only be turned into a **new, empty, typeless field
that is not the control that was lost**. Without this, a UI finds out by
pressing — a control whose applicability is only knowable after you use it.

Two of `AdoptOutcome`'s fields are inputs to the decision rather than
confirmations of it:

| field | why it belongs before the press |
|---|---|
| `name` | it is **in the file, not on screen**. *"Register as `Address`"* is a decision; *"Register"* is a guess |
| `field_type: None` | registration will **succeed and the field still will not be fillable** — `/FT` is inheritable and a top-level field has no ancestor left. Saying so afterwards tells an operator their successful action did not do what they wanted |

**It subsumes a refusal predicate.** A narrower
`adopt_refusal(..) -> Option<EditError>` was requested, matching
`fill_refusal` and `rename_refusal`. It was not shipped: `adopt_preview(w,
n).err()` *is* that predicate with more information in it, and two entry
points for one question is a cost paid forever. The substitution is tested,
not assumed.

CLI: `pdfcer adopt-widget --dry-run` (mutually exclusive with `--output`,
which becomes optional).

#### `source_outline_dropped` — the fourth insert disclosure

`InsertOutcome` gained one more additive `bool`: the source has a document
outline and none of it arrived. Pure symmetry with
`source_page_labels_dropped`, requested for the same reason — the shell's
insert sentence named bookmarks and page labels **unconditionally**, and on a
CAD drawing with neither that is a paragraph about two things that never
existed, which is how an operator learns to stop reading it.

`/Outlines` is a catalog entry, unreachable from any page, so the page copy
never sees it. `insert_pages_with_options` with `InsertedOutline::Append` or
`UnderParent` carries the bookmarks aimed at the inserted pages; then the flag
is false unless none arrived.
#### Page labels on insert

`insert_pages` uses `pageops::InsertedPageLabels::Source`;
`insert_pages_with(source, source_pages, position, labels)` takes the policy
explicitly. Either way the target's `/PageLabels` tree is rewritten in the
same command (one undo reverts it), so **every target page keeps the label it
showed**: its ranges are re-keyed past the inserted block, and the range that
covered the insertion point resumes after it at the number the next target
page showed.

| policy | inserted pages show |
|---|---|
| `Source` (default) | the label each showed in its source (an unlabelled source counts as decimal from 1) |
| `ContinueRange` | the numbering of the range covering the page before them, which runs on through them; the source's labels are dropped |

`InsertOutcome` fields:

| field | means |
|---|---|
| `page_label_ranges` | ranges in the tree written; `0` when none was (neither file has a tree, or `ContinueRange` with an unlabelled target) |
| `source_page_labels_dropped` | `ContinueRange` only: the source had a tree and its labels did not come across |
| `page_labels_stale` | always `false`; kept so existing readers compile — drop any disclosure built on it |

`pageops::insert_with` is the same for the new-file route (CLI
`insert-pages --labels source|continue`); its `AssembleReport` carries
`page_label_ranges` and `page_labels_dropped` with the same meanings.

**ce dimensions travel with their pages** (requests G279, G286). Every
route keeps a copied ce dimension an editable ce dimension: `extract` and
`split` carry the source's sidecar for the ce dimensions whose annotation
was copied; `merge` and `insert_with` (several sources) combine every
source's sidecar into one; `insert_pages`, `insert_pages_with` and
`merge_document` add the source's records and groups to the open
document's, staged in the same undo step as the pages.

**How groups combine.** A source group whose name, scale, number format,
drafting standard and style all equal a group already present joins it
(`*_groups_matched`), and its copied layer is retired so the result has
one layer per group. A group whose name is free is brought with its
settings and layer (`*_groups_carried`). A destination with no ce
dimension groups adopts the source's default group, settings included,
and that also counts in `*_groups_carried` (`G298`). A group whose name is taken by a
group with different settings is brought under the first free
`name (2)`, `name (3)`, ... (`*_groups_renamed`, also counted in
carried): the name was chosen by pdfcer, so a non-zero count is a
disclosure the shell owes. Each record is re-pointed at its group's layer
(`/OC`) and its annotation and appearance ids are remapped.

| Field | On | Meaning |
|---|---|---|
| `ce_dimensions_carried` | `AssembleReport`, `InsertOutcome`, `MergeOutcome` | records written; these are in `dimension_model()` |
| `ce_dimensions_left` | `AssembleReport` | records not written: their page was not copied, or the sidecar could not be read |
| `ce_dimensions_as_lines` | `AssembleReport` (`Vec<usize>`, one per source), `InsertOutcome`, `MergeOutcome` (`usize`) | ce dimensions whose annotation was copied without its record |
| `ce_dimension_groups_carried` / `_matched` / `_renamed` | all three | as above |
| `ce_dimension_sidecar_newer` | all three | a sidecar is a newer schema than this build reads |

`ce_dimensions_as_lines` is zero except in two cases. (1) A sidecar is a
newer schema than this build reads: on a file route that source's ce
dimensions arrive as lines and the other sources still carry; on an
edit-session route a newer sidecar on either side (the source, or the
open document) leaves every copied ce dimension a line, because the open
document's sidecar cannot be rewritten. (2) `AssembleOptions::
with_dimension_sidecar(false)`, which leaves every sidecar behind. An
annotation that arrives as a line keeps its appearance, is not in
`dimension_model()`, and does not follow a group; a non-zero count is a
disclosure the shell owes.

The CLI prints `ce_dims_carried=`, `ce_dims_as_lines=`,
`ce_dim_groups_carried=`, `ce_dim_groups_matched=` and
`ce_dim_groups_renamed=` on the report line (`ce_dims_left=` too on the
file routes), and a sentence on stderr for groups brought or joined,
groups renamed, and ce dimensions that arrived as lines.

Every assembled file (extract, split, merge, insert to a new file) drops
the structure tree (`struct_tree_dropped`), so a link, bookmark or GoTo
that named a structure element names that element's page instead,
operands kept, and a GoTo `/SD` becomes its `/D` (ISO 32000-2 §12.3.2.3).
`structure_links_to_pages` counts them, `structure_links_to_first_page`
the ones whose element named no page and took the source's first. One
whose page was not copied is dropped and counted in `dangling_references`.

The session verbs `insert_pages`, `insert_pages_with` and `merge_document`
follow the same rules, reported on `InsertOutcome` / `MergeOutcome`:

| field | means |
|---|---|
| `source_tags_dropped` | the source had `/StructTreeRoot`; its pages arrive untagged, `/StructParents` and `/StructParent` dropped so they cannot name an element of this document's tree |
| `structure_links_to_pages` | links whose structure-element target was re-pointed at that element's page |
| `structure_links_to_first_page` | of those, the ones whose element marks no page; they go to the source's first page |
| `links_to_pages_left_behind` | `InsertOutcome` only: references to source pages that were not inserted. The link keeps its rectangle and loses its destination; the page is not copied |

CLI: `tags_dropped=`, `struct_links=` and `struct_links_first_page=` on the
`merge-document` line, plus a stderr line for each when non-zero.

**Preseparated sets on insert** (ISO 32000-2 §14.11.4). A copied page's
`/SeparationInfo` is never followed into its sibling plates: `/Pages` is
rebuilt to name the copies of the plates inserted in the same call, as
`pageops::assemble` (and so `extract`, `copy_pages`) does. A page named
twice gets, on its repeat, a set naming only that copy. A set the source
shares through one indirect dictionary stays one shared object. A split
set follows `InsertOptions::separations`: `Repair` (default) as above,
`Discard` drops `/SeparationInfo`, `Refuse` fails with
`EditError::SeparationSplit` and changes nothing. `merge_document` copies
every page and uses `Repair`. Reported on `InsertOutcome::separations:
SeparationImpact` (empty when nothing split); `InsertOutcome` is `Clone`,
no longer `Copy`. `SeparationImpact::sets_split` counts each source set
once, however many of its plates were rewritten (`pages_changed`), on
delete, assemble and insert alike. CLI: `page-paste` prints the stderr
separation line and `sep_sets_split=`, `sep_pages_changed=`,
`sep_malformed=`.

**Extract and split** keep labels too: `pageops::extract_with_labels(&view,
pages, separations, pageops::ExtractedPageLabels) -> Result<(Vec<u8>,
AssembleReport), PageOpError>` and `pageops::split_with_labels(.., labels)`.
`Keep` (default, so `extract`, `extract_with`, `split` and `split_with`
keep them): each page shows the label it showed in the source, in the
order given. `Drop`: no tree; `page_labels_dropped` is set when the source
had one. A source without a tree gives none either way. CLI:
`extract-pages --labels keep|drop`, `split --labels keep|drop`. A page
clip (`copy_pages`) is built by `extract`, so it now carries the page's
label, and a paste under `InsertedPageLabels::Source` shows it.

Acrobat does neither: it overwrites every inserted page with a static copy of
the label on the page before the insertion point, and leaves the target's
later ranges on the wrong pages
(`Acrobat_Features/core_ops__page_labels_and_bates_interaction.md`). Decision
072 records the divergence. Labels are computed per page, so carrying them
onto a subset cannot describe pages that are not in the file.
### 1.21 Named destinations (1)

Called on `links_mut()` (see the link rows of §1.15).

> #### ★ Added 2026-08-19 — `Pass 103.3`
>
> Requested by `pdfcer-gui` so a carried bookmark that points at a named
> destination resolves. `add_outline_item` shipped one Pass earlier refusing
> `Destination::Named` **by name**, which was the honest interim — CAD and
> Word exports use named destinations often enough that any real outline
> carry hits it.

| I want to… | Call | Returns |
|---|---|---|
| Define a named destination | `add_named_destination(&mut self, name: &[u8], destination: Destination) -> Result<(), EditError>` | Creates the `/Names` `/Dests` tree if absent. ONE undo entry. |

`add_outline_item` now **accepts** `Destination::Named`, so the pair is:
define the name, then point a bookmark at it.

#### ★★ Keys are BYTES, and the verb takes `&[u8]` for a reason

§7.9.6 imposes **no** character encoding on name-tree keys — *"any encoding
of the keys may be used as long as it is self-consistent."* Real keys are
UTF-16BE-with-BOM, PDFDocEncoded, a legacy platform encoding, or opaque. A
`&str` API would force a lossy round trip and destroy the ability to match a
key byte-for-byte against one already in a file.

ASCII callers pass `b"chapter1"` or `s.as_bytes()`. A caller **carrying a key
read out of another document** — which is the whole point of `Pass 103.3` —
passes it through untouched.

`pdfcer add-named-dest --name` takes text and hands over its UTF-8. That
narrowing belongs in the shell, not the engine: a key typed at a prompt is
text by construction; a key copied between documents is not.

#### The bookmark keeps the NAME — it is not resolved and baked

The single most important property, and the one a test cannot see through
the reader. `read_outline` **resolves** a defined name and reports
`Destination::Page`; `Destination::Named` in reader output means the key
resolved to *nothing*. So a writer that baked `[page /Fit]` in at author time
and a correct writer produce **identical reader output**.

Baking defeats exactly what §12.3.2.3 exists for: the indirection is what
lets links survive a page reorder. A baked bookmark is correct today and
silently wrong after the next one.

#### Which namespace, and why the collision check spans both

§12.3.2.3 defines two: the PDF 1.1 catalog `/Dests` **dictionary** (name-object
keys) and the PDF 1.2 `/Names` → `/Dests` **name tree** (string keys). The
type of the `/Dest` value *is* the namespace selector — the only discriminator
the standard gives.

pdfcer **reads both** and **writes only the tree**. The two have no defined
precedence, so a key present in both is an anomaly pdfcer's own reader already
reports (`cross_namespace_resolutions`); writing to the legacy dictionary
would be manufacturing it. The collision check therefore spans **both**
namespaces even though only one is ever written.

#### What is refused

| Case | Error |
|---|---|
| key already defined, either namespace | `NamedDestinationTaken { name }` |
| bookmark names an undefined key | `NamedDestinationNotFound { name }` |
| empty key | `FieldNameEmpty` |
| existing `/Dests` tree has `/Kids` | `NameTreeUnsupported` |
| non-explicit destination | `UnsupportedDestination { kind }` |

`NamedDestinationTaken` is checked by **membership, not reachability.**
`resolve_destination` folds undefined / dangling / remote all into `None` —
correct for its callers — so a writer reusing it would silently overwrite a
**defined but dangling** key, re-aiming every existing link that names it at
a page nobody chose. `DestinationResolver::lookup` exists as the separate
membership query, added in this Pass.

`NameTreeUnsupported` is a multi-node tree. pdfcer reads those; it will not
rebuild one. Inserting correctly means splitting a leaf and repairing every
ancestor's `/Limits`, and getting it wrong yields a tree whose binary descent
**silently misses keys that are present** — a failure that looks like a
missing destination rather than a damaged tree.

#### The tree pdfcer writes

A **single root node with `Names` only** — legal per Table 36, and the shape
every reader handles. **No `/Limits`**: Table 36 scopes that key to
intermediate and leaf nodes, and a root carrying one is among the malformed
shapes the spec digest's `NT-A1` records.

Keys are re-sorted on every insert using `[u8]`'s own `Ord`, which **is**
§7.9.6's rule (unsigned byte comparison, shorter prefix first) — so the sort
needs no comparator and cannot drift from the standard.

CLI: `pdfcer add-named-dest --name X --page N [--top Y]`, then
`add-bookmark --dest-name X` (mutually exclusive with `--page`).
### 1.22 ce dimensions (22) — detail in part 3

The ce dimension verbs are on `dimensions(&self)` (`Dimensions<'_>`, queries)
and `dimensions_mut(&mut self)` (`DimensionsMut<'_>`, edits); `03-capabilities.md` §1.3.

> #### ★ Group membership, renaming and deletion — added 2026-08-19
>
> Requested by `pdfcer-gui` for the *Manage dimension groups* window and the
> Format tab's **Group** control, both of which had no verb behind them: a
> group could be created and never renamed or deleted, and a placed ce
> dimension took its `GroupId` at creation with no way to change it.
>
> | I want to… | Call | Returns |
> |---|---|---|
> | Rename a group | `rename_dimension_group(&mut self, group: GroupId, name: &str) -> Result<(), EditError>` | Metadata only — **no appearance is regenerated**, because the name is not drawn. Names are **not** required to be unique; `GroupId` is the identity. |
> | Delete an empty group | `delete_dimension_group(&mut self, group: GroupId) -> Result<(), EditError>` | Refuses a populated group with `DimensionGroupNotEmpty { members }`. |
> | Delete, answering the members question | `delete_dimension_group_with(&mut self, group: GroupId, policy: GroupDeletion) -> Result<usize, EditError>` | Count of members reassigned. ONE undo entry. ⚠️ **Refuses the DEFAULT group with `DimensionGroupIsDefault`, whatever the policy** (`Pass 176.0`) — see below. ⚠️ **On `GroupDeletion::Reassign` only, can also return `CarrierIsNotAStream` (`Pass 191.1`)** — reassignment re-measures each member through the shared regenerate path, which overwrites the attacker-supplied sidecar `/Ap` wholesale. `Refuse` never regenerates and cannot raise it. §6.8. |
> | **Move a dimension to another group** | `set_dimension_group(&mut self, dimension: DimensionId, group: GroupId) -> Result<(), EditError>` | ★ **RE-MEASURES it** — see below. ⚠️ **Can therefore also return `CarrierIsNotAStream` (`Pass 191.1`)**: the re-measure overwrites the attacker-supplied sidecar `/Ap` wholesale. §6.8. |
>
> ### ★★ Every ce-dimension group verb now refuses an id that does not exist
>
> Until `Pass 178.0`–`178.2` **four of them did not**, and each failed
> differently:
>
> | verb | what it did | fixed in |
> |---|---|---|
> | `delete_dimension_group_with(0, …)` | deleted the default group → **the whole measurement model vanished on the next open**, silently | `176.0` |
> | `toggle_dimension_layer(0, false)` | returned `Ok(true)`, committed, wrote a revision, changed nothing | `178.0` |
> | `toggle_dimension_layer(99, …)` | returned `Ok(true)` for a group that does not exist | `178.0` |
> | `add_dimension(page, 99, …)` | **authored into the DEFAULT group** and returned success | `178.1` |
> | `set_group_scale(99, …)` | returned `Ok` and changed nothing | `178.2` |
>
> **The shape, which is now standing rule `R235`:** a pure-model helper that
> enforces a rule by returning a *result value* — `()`, `bool`, or a
> freshly-minted id — has no channel to refuse, so the rule is invisible at the
> verb that ships through it. The session verb owes the `Err`.
>
> **For a shell this means one thing:** a group id cached across a reload now
> produces an error where it used to appear to work. That error is correct and
> the previous silence was not. The sweep that found these drove **every**
> ce-dimension, widget, annotation and page-op verb with an out-of-range
> identifier; everything outside the ce-dimension group family already refused.
>
> ★★ **The default group also cannot be HIDDEN** (`DimensionGroupNotHideable`,
> `Pass 178.0`), and `toggle_dimension_layer` **now refuses an unknown group**
> like every sibling group verb already did. Until that Pass it answered
> `Ok(true)` for both — an un-hideable default group and an id resolving to
> nothing — committed a command and wrote an incremental revision, so a shell
> got a success, a larger file and no change. A visibility switch that flips
> back on with no explanation reads as a broken switch. Grey the toggle out for
> the default group; the refusal is the backstop.
>
> ★★ **The DEFAULT group cannot be deleted, and a shell should not offer to.**
> `DimensionGroupIsDefault { id }` (`Pass 176.0`) refuses it before anything is
> touched, under **every** `GroupDeletion` policy including `Reassign`.
>
> This is worth a paragraph rather than a row because the failure it prevents
> is invisible and total. The sidecar pdfcer *wrote* for a default-group
> deletion was well formed — the group removed, the survivors kept, the
> members re-parented — and the **reader** rejected it: the sidecar decoder
> requires group `0` as a coherence check and yields `None` without it, which
> the session turns into a **fresh, empty model**. Every group, every
> calibrated scale and every ce dimension disappeared on the next open, and
> disappeared silently, because the `/Line` annotations keep rendering
> perfectly off their baked `/AP`. Nothing looked wrong until the next save
> wrote the empty model over the good sidecar.
>
> A grey-out on the default group in a group list is the right shell
> behaviour; the refusal is the backstop, not the UI.
>
### Free-angle widgets (`G160`)

`/MK /R` holds only multiples of 90 (Table 189), so `turn_widget` puts a free
angle in the appearance stream `/Matrix`, composed on the quarter turn, and
sets `/Rect` to the §12.5.5 bound of the turned `/BBox`. The angle is read
back from the normal appearance's `/Matrix` (a pure rotation not a multiple
of 90 away from `/MK /R`), so there is no private key; `WidgetTurn { name,
index, was, now, rect_before, rect_after, changed, disclosures }`
(`#[non_exhaustive]`). Later redraws (fill, restyle, caption, a button's
colours) draw at the widget's logical size (the `/BBox`, not the grown
`/Rect`) and keep the angle. `disclosures`, always non-empty when `now != 0`:
a viewer that regenerates from `/MK` keeps only the quarter turn; an
appearance fitted by a non-uniform scale will stand upright on a later pdfcer
redraw; an appearance stream shared with another widget was copied so that
widget stays put. Refusals: `WidgetTurnIsQuarterTurn { degrees }` (a non-zero
multiple of 90: use `rotate_widget`), `ResizeFactorInvalid { axis: "degrees" }`
(not finite), `WidgetRectMissing`, `WidgetTurnNeedsAppearance { name, index }`
(no `/AP /N` stream with a `/BBox`), `WidgetTurnSharedAppearance { name,
index }` (a shared stream in an encrypted file). A turned widget refuses
`rotate_widget` and an `edit_widget` resize with `WidgetTurned { name, index,
degrees, operation }` until it is turned back to 0; a pure move is allowed.
`changed: false` (already at that angle) writes nothing and pushes no undo
entry. Undo kind `CommandKind::TurnWidget`. CLI: `pdfcer turn-widget IN
--name N [--index I] --degrees D -o OUT`; stdout `turn-widget IN name= index=
was= now= rect=LLX,LLY,URX,URY mode= -> OUT; changed= objects= appended=
out_bytes= undo_verified= undo_identical=`; disclosures on stderr.
`edit-widget --opacity 0-1 | --clear-opacity` sets `/CA`.

### ★★ `rotate_widget` — three things a shell will otherwise get wrong

**1. It is COUNTERCLOCKWISE, and the page's `/Rotate` is CLOCKWISE.**
ISO 32000-1 §12.5.6.19 Table 189 (= 2.0 Table 192) and §7.7.3.3 Table 30 are
word-for-word parallel — *"the number of degrees by which … shall be rotated …
The value shall be a multiple of 90. Default value: 0"* — and **the direction
word is the only difference between them.** The standard flags the clash
exactly once, on the transition dictionary's `/Di` row, nowhere near either.
`/MK /R` agrees with PDF's own positive-angle convention (§8.3.4) and with
pdfcer's internal angle, so **no sign flip belongs anywhere in this path**.

**2. `was: None` means the file is SILENT, and it is not `Some(0)`.**
Table 189 defaults `/R` to `0`, so a silent file renders upright — but writing
`0` into a widget whose `/MK` never carried the key changes the saved bytes for
no visible change. A control seeded from `Some(0)` writes that invention on the
operator's first press. Same distinction, same reasoning, as
`forms::Widget::border`. `forms::Widget::rotation` is the read side, added in
the same Pass so this is not a write-without-read.

**3. `appearance_regenerated: false` is the case to build UI for.**
pdfcer redraws text and choice appearances because it authored them; it will not
redraw a push button's caption artwork, a signature, or a form built elsewhere.
In that case `/MK /R` is written and **the pixels do not move** — and PDF
Association erratum #56 (`ISO approved`; TWG 2021-07-08 *"OK to ignore MK for
Widget"*) adds `MK` to §12.5.2's ignore-list, so **a conforming PDF 2.0 reader
shows that widget upright however `/R` reads.** `WidgetRotation::appearance_stale`
carries the sentence; show it, do not paraphrase it. A processor that
regenerates appearances will still honour the rotation.

Rotation is a **widget** property, not a field one — `/MK` lives on the
annotation, so a field with widgets on several pages can have each rotated
differently. `siblings_untouched` reports how many were left alone.

### ★★ `/MK` `/BG` and `/BC` are BAKED, and a colour-only edit now redraws (`Pass 308.0`, request `G020`)

**The defect, because a shell may still be holding the old behaviour.**
`Widget::background` read `/MK` `/BG`, `WidgetEdit::with_background` wrote it,
the CLI shipped `--background` — and **no appearance builder took a colour**,
while `edit_widget`'s `needs_regen` omitted both. A colour-only edit returned
`appearance_regenerated: false` and changed the dictionary and nothing a person
could see.

That follows from **R43**, and R43 is not negotiable: *pdfcer paints the baked
`/AP` and never reconstructs an appearance from `/MK` at display time*. `/MK` is
the appearance **characteristics** dictionary — a record of what artwork should
look like, for a producer regenerating it, not instructions a reader follows. A
widget whose `/BG` says blue and whose `/AP` draws grey renders **grey**, here
and everywhere. So the colour has to go into the stream.

**What changed:**

- `annot_author::WidgetChrome { background, border_color }` — both
  `Option<MkColor>` — is taken by all four appearance builders.
- `WidgetChrome::border: Option<BorderSpec>`, set with
  `WidgetChrome::with_border(spec)`, is the `/BS` the builders **draw**
  (§12.5.4 Table 166): the stroke width, a `[3] 0 d` dash for `Dashed`, the
  bottom edge only for `Underline`, and a light/shadow band one border-width
  deep for `Beveled` (white over 50% grey) and `Inset` (50% over 75%).
  Width `0` draws no frame. A radio ring honours width and dash only.
  `None` draws the one-point solid frame, byte-identical to before.
  Creation, `edit_widget` (the edit's border, else the widget's own) and
  every fill/property redraw pass it; a GUI calling a builder directly
  should pass `.with_border(widget.border)` too.
- `WidgetChrome::border_dash: Option<BorderDash>`, set with
  `WidgetChrome::with_border_dash(dash)`, is the widget's `/BS /D` array
  (default `[3]`); the builders draw it for `Dashed`. Every engine redraw
  reads it from the widget. `WidgetChrome` is `Clone`, no longer `Copy`.
  **Creation writes it** (G116): a field created with a `Dashed` border and a
  `border_dash` records `/BS /D [on off ...]`, so the pattern survives every
  later redraw; with any other style the dash is not written.
- `WidgetEdit::border_dash: Option<StyleEdit<BorderDash>>`, builder
  `with_border_dash(Option<BorderDash>)` — `Some(d)` writes `/BS /D`, `None`
  removes it (the border then draws Table 166's default `[3]`); the field left
  `None` keeps the widget's own. Either way the appearance is redrawn. The
  pattern is written whatever the style, and drawn once the border is
  `Dashed`. Undoable. CLI: `edit-widget --border-dash 6,2|default`.
- **Read side** (G126): `forms::Widget::border_dash: Option<BorderDash>` is the
  array the file states — `/BS /D`, else `/Border`'s fourth element. A
  `Dashed` widget with no `/D` reads `None` (it draws `[3]`, but reporting
  `[3]` would write `/D [3]` on a control's next press), so the read value
  passes straight back to `with_border_dash` and round-trips.
- `edit_widget` with `border: Some(..)` **patches** `/BS` — only `/S` and `/W`
  change, so an existing `/D` survives. A `/BS` with `/D` and no `/S` reads
  as `Dashed` (a common producer shape).
- `needs_regen` now includes `edit.background.is_some() || edit.border_color.is_some()`.
  ⚠ **The two halves are inseparable**: the flag without the builders would
  repaint in the hard-coded default and *discard* the operator's colour, which
  is worse than the defect.
- `WidgetEditOutcome::appearance: AppearanceOutcome` — three states in one value.

**The defaults are the load-bearing part, and they pull in opposite directions:**

| builder | absent `/BG` draws | absent `/BC` draws |
|---|---|---|
| check box | **nothing** | a black 1 pt border |
| radio button | **nothing** | a black 1 pt ring |
| push button | **the plate grey** — this one is not "nothing" | a black 1 pt keyline |
| text / choice | **nothing, and no frame either** | nothing |

A text field that gained a white rectangle from an absent `/BG` would repaint
every text field in every document pdfcer touches; a push button that lost its
plate from the same absent key would erase every button pdfcer ever drew. Both
are avoided by the builder's own default rather than by a caller remembering.

**`None` and `Some(MkColor::None)` are different, and both are reachable.**
`None` = the widget states no such colour, so the default above stands.
`Some(MkColor::None)` = Table 189's **empty array**, *"no colour"* — a push
button with that value gets **no plate**, which an absent key cannot express.
For `/BC` the two behave alike and deliberately so: a border's *width* lives in
`/BS` `/W`, and letting an empty `/BC` mean "omit the stroke" would give two
unrelated keys one meaning.

**CMYK is painted, never converted** — a four-component `/BG` becomes a `k` / `K`
operator (§8.6.4.4). pdfcer owns no rendering intent for a widget's chrome, and a
silent conversion would be the substitution `Widget::border` refuses elsewhere.
So a shell that cannot show a CMYK swatch should show the numbers, not a guess.

**`/BC` is read as the control's INK, not only its outline.** A check box's tick
and a radio button's dot take the border colour. `/MK` has no third colour
meaning *the mark*, and a mark in the background colour is invisible against the
box it sits in. **This is pdfcer's reading, not a clause.**

**`AppearanceOutcome`** — prefer it to combining the two older fields, which are
kept and unchanged:

| variant | meaning | owes a message? |
|---|---|---|
| `NotNeeded` | nothing about the edit could change what is drawn (a pure move, a flag) | **no** |
| `Regenerated` | the stream was rebuilt and reflects the edit | no |
| `RecordedNotPainted(String)` | the edit changed something the artwork depends on and pdfcer could not redraw it — a signed signature field, artwork another producer drew, a field type pdfcer cannot author | **yes** — print the string |

`appearance_regenerated: false` + `appearance_stale: None` used to mean *two*
things: nothing needed doing, and something did and pdfcer could not. That
second reading was the reality for every colour change for as long as
`with_background` existed. `needs_disclosure()` is the one-call question.

⚠ **One compatibility consequence, stated rather than discovered.** Push-button
creation used to write `/MK` `/BG` and `/BC` as **DeviceRGB triples** while the
artwork painted **DeviceGray** — the same colour, a different operator, and
harmless for as long as nothing read one to produce the other. It now writes one
component each. **A push button created by an earlier build still carries the
triples**, so its artwork no longer matches what pdfcer would draw for those
values, the ownership test reads it as foreign, and `edit_widget` reports
`RecordedNotPainted` instead of redrawing. That is a disclosure, not damage —
and re-setting either colour rebuilds the button.

### ★ Colour at CREATION, on all five `New*` specs (`Pass 308.1`, same request)

`NewTextField`, `NewCheckBox`, `NewRadioButton`, `NewChoiceField` and
`NewPushButton` each carry a `chrome: WidgetChrome` and take
`.with_background(MkColor)` / `.with_border_color(MkColor)`. *"Choose the
colour before placing the field"* is now one command and one undo entry; the
create-then-edit route still works and is no longer the only one.

**One value reaches both the dictionary and the artwork.** The spec's chrome is
handed to the appearance builder AND written into `/MK`, so a created widget
cannot describe a colour its `/AP` does not paint — which is the failure
`Pass 308.0` found in the push button.

**★ A key that used to be a lie is gone.** `add_text_field` and
`add_choice_field` wrote `/MK` `/BC [0 0 0]` while handing the builder nothing:
the dictionary claimed a black frame the `/AP` never drew. Inert until
`Pass 308.0` made `edit_widget` regenerate FROM `/MK` — at which point the
first **resize** of a created text field would have materialised a frame
nobody asked for. Stating no colour now writes no key, so:

* a created text or choice field reports `background: None, border_color: None`
  where it used to report `Some(Rgb(0,0,0))` for the border, and carries no
  `/MK` at all when nothing else needs one;
* its appearance is byte-identical to every earlier build's — *"a text field
  draws no box by default"* is unchanged, and an operator who wants a frame now
  asks for one;
* a check box and a radio button are unchanged in both halves (they always
  stroked black and wrote no `/BC`), and a push button still gets its plate.

**CLI:** `--background` and `--border-color` on all five `add-*` verbs, spelled
exactly as `edit-widget`'s, and each verb's output line now carries
`background=` and `border_color=` in `list-fields --widgets` spelling.

### `/DA` at creation: `NewTextField` / `NewChoiceField::with_appearance` (`Pass 629.0`)

Both specs carry `pub appearance: Option<FieldAppearance>`, set with
`.with_appearance(FieldAppearance)` — the same value `FieldEdit::with_appearance`
takes. `None` is the creation default (`/Helv 0 Tf 0 g`), byte-identical to
before. One command, one undo entry, one baked `/AP`.

- **Same resolution as `edit_field`.** `FieldFont::Standard` adds its `/DR /Font`
  resource under the short key (`Cour`, `TiBo`…) in the command's single
  `/AcroForm` write, including when the field hangs off an existing parent;
  `FieldFont::Resource(key)` not in `/DR /Font` is refused
  `EditError::FieldFontNotInResources` and nothing is created.
- **Same drawing as `edit_field`.** The `/AP` is built by the regenerator's
  builder and its fonts bound to `/DR`, so create-with-appearance and
  create-then-`edit_field` produce identical `/DA` and `/AP` bytes (pinned).
- **Refused on a merge:** a name that is already a field adds a widget to it,
  and widgets draw in their field's `/DA`. `EditError::FieldAppearanceOnMerge
  { name }`; restyle the existing field with `edit_field` instead.

CLI: `add-text-field` / `add-choice-field --font NAME | --font-resource KEY
--font-size PT [--font-color G|R,G,B|C,M,Y,K]`, the options `edit-field` takes.
`--font-size`/`--font-color` without a font is refused on all three verbs.

### ★ Removing an `/MK` colour — `MkColorEdit`, and why the setters changed shape (`Pass 308.3`, request `G021`)

`WidgetEdit::background` and `::border_color` are now
`Option<MkColorEdit>`, where `MkColorEdit` is `Set(MkColor) | Remove`.
`with_background(MkColor)` and `with_border_color(MkColor)` are **unchanged at
every call site** — they wrap in `Set` — and two verbs are added:
`without_background()` and `without_border_color()`.

**The key has three reachable states and only two had a spelling.** The read
model always distinguished all three — `Widget::background` is `None` for an
absent key and `Some(MkColor::None)` for the empty array — but the setters
wrapped in one `Option` whose `None` already meant *this edit does not mention
the key*. So `Some(MkColor::None)` was the empty array and **absent had no
spelling at all**: every transition back into it was unreachable, and the state
a widget starts in was a one-way door out of.

**On a push button that is a different rendering, not a different byte.** No
`/BG` means the plate grey; `/BG []` means no plate. An operator who chose *no
background* and changed their mind could not get the plate back, because "the
plate" is what *absent* means. For `/BC` it is currently only a byte — absent
and empty both stroke black in `WidgetChrome::stroke` — and it stops being only
a byte the moment any default there is not black.

**R33 is the other half.** An operator undoing a colour *as an edit* rather
than as an undo-stack pop — a later session, a different document — was leaving
an `/MK` entry in a dictionary that had none. A removal that empties `/MK`
removes the dictionary with it, so the widget is restored rather than left
holding an empty dict.

**A removal regenerates the appearance** (it is in `needs_regen` as before) and
the builder falls back to its own default, which is exactly how the plate comes
back. `/MK`'s other entries are preserved — a check box's `/CA` tick style
survives a `without_background()`.

**CLI:** `edit-widget --background unset` / `--border-color unset`. `none` and
`unset` are deliberately two words: `none` writes Table 189's empty array and
leaves the key present, `unset` takes the key away. The creation verbs have no
`unset`, because there is nothing yet to remove.

### Foreign button artwork and unsigned signature fields (`Pass 439.0`, requests `G089`/`G090`)

- **Unsigned signature widget** (field has no `/V`): a border or colour edit
  through `edit_widget` redraws `/AP /N` as pdfcer's empty box — the
  text-field chrome, no text. `/BS /W 0` plus `/MK /BC` removed gives no
  stroke; the outcome is `Regenerated`. A resize redraws too, so it never
  meets `ResizeAppearanceNotRebuildable`.
- **Signed signature widget**: unchanged — the bytes are kept and the outcome
  is `RecordedNotPainted`, naming the signer's appearance.
- **Foreign artwork policy** (`Pass 465.0`, request `G108`): field
  `WidgetEdit::foreign_appearance: ForeignAppearance`, builder
  `with_foreign_appearance(ForeignAppearance)`, `#[non_exhaustive]` enum
  `Keep` | `ReplaceOnIconEdit` (**default**) | `Replace`. `Keep` never
  replaces foreign artwork (`RecordedNotPainted`). `ReplaceOnIconEdit`
  replaces a foreign push button only when the edit sets `with_button_icon`,
  `without_button_icon` or `with_caption_position` (viewers paint `/AP`, not
  `/MK /I`); every other edit keeps foreign artwork. `Replace` is the opt-in
  below for any redraw.
- **Foreign check box / radio**: `ForeignAppearance::Replace` lets pdfcer
  replace artwork it did not draw. It applies only when `/AP /N` names exactly one
  on state (or, with none, a non-`Off` `/AS`); pdfcer writes new `Off` and
  on-state streams under that same name and replaces the whole `/AP`, so
  `/D` (down) and `/R` (rollover) are dropped. Reported as
  `WidgetEditOutcome::foreign_appearance_replaced = true` with
  `appearance: Regenerated`. Artwork pdfcer drew is an ordinary rebuild
  (`foreign_appearance_replaced = false`). Several on states are not
  replaced; the outcome stays `RecordedNotPainted`, and its string says the
  opt-in did not cover this button.
- **Foreign push button** (`Pass 443.0`): `Replace`, or an icon edit under
  the default, replaces its `/AP`
  with pdfcer's caption/icon layout, drawing the `/MK /I` icon already
  stored (another producer's icon form is kept and drawn, not rewritten).
- Under `Keep`, or a non-icon edit under the default, foreign artwork is
  kept and the outcome is `RecordedNotPainted`.

### Push-button icons (`Pass 443.0`, request `G097`, decision 185)

ISO 32000-1 Table 189 (`/MK /I`, `/TP`, `/IF`).

- `WidgetEdit::with_button_icon(&ImportedImage)` sets field
  `button_icon: Some(ButtonIconEdit::Set(Box<ImportedImage>))`: the image becomes an
  image XObject inside a form at **one point per pixel**, written as
  `/MK /I`. `/IF` is written as `<< /SW /A /S /P /A [0.5 0.5] >>` (scale always,
  proportionally, centred) when absent; an existing `/IF` is kept.
- `without_button_icon()` sets `ButtonIconEdit::Clear`: removes `/I` and
  `/TP`; `/IF`, `/RI` and `/IX` stay. The caption is drawn alone.
- `with_caption_position(CaptionPosition)` sets `caption_position`:
  `/TP` 0–6 = `CaptionOnly`, `IconOnly`, `CaptionBelow`, `CaptionAbove`,
  `CaptionRight`, `CaptionLeft`, `Overlaid`.
- **Default position** when an icon is set with no position: the stored
  `/TP` if it already shows an icon, else `IconOnly` with no caption, else
  `CaptionBelow`.
- A `/TP` that shows an icon with no `/I` draws the caption alone.
- An edit that sets no icon patches `/MK` and keeps another producer's `/I`.
- Every icon or position edit regenerates `/AP /N` (one undo entry,
  `Regenerated`); the icon is scaled into the box inside the border per `/IF`.
  On a push button another producer drew this replaces its whole `/AP`
  (`foreign_appearance_replaced = true`, `/D` and `/R` dropped) unless
  `foreign_appearance` is `Keep`.
- On a field that is not a push button: `EditError::NotAPushButton { name }`,
  nothing changes.
- Readable: `forms::Widget::icon: Option<ObjId>` and
  `caption_position: Option<CaptionPosition>` (`03-capabilities.md`).
- `annot_author::{CaptionPosition, IconFit, IconScaleWhen, IconScaling}`
  are the vocabulary types (`IconFit` = `/IF`).

**CLI:** `edit-widget --button-icon FILE | --clear-button-icon`,
`--caption-position caption-only|icon-only|below|above|right|left|overlaid`.

**CLI:** `edit-widget --foreign-appearance keep|on-icon-edit|replace`
(default `on-icon-edit`). The result line carries
`foreign_replaced=0|1` after `regenerated=`, and a replacement prints a
disclosure line on stderr.

### ★ `/Q` now REDRAWS, and clearing it means INHERIT (`Pass 308.4`, request `G022`)

`FieldEdit::quadding` had been settable since `43192792` and was **excluded
from the regeneration gate** the whole time. Justification is painted into the
appearance stream — `vartext::align_x` places each line by its AFM width — and
pdfcer paints the baked `/AP` rather than re-deriving alignment at view time.
So a `/Q` edit wrote a number and moved no pixels, and
`FieldEditOutcome::appearance_regenerated` came back `false` with no variant
available to say *recorded, not painted*.

`edit_field` now rebuilds on a `/Q` change. Two things a consumer should know:

**The redraw uses the `/Q` being written, not the snapshot's.**
`regen_field_appearance` reads `field.quadding` off a snapshot taken before the
command staged its writes, so gating alone would have re-baked the OLD
justification and reported `appearance_regenerated: true` while doing it. The
snapshot is repaired in place, exactly as `/Rect` (`Pass 187.0`) and `/DA`
already are — **the third instance of that pattern**, and the second found by a
reader rather than by a test.

**⚠ `clearing_quadding()` means *inherit*, not *left*.** `/Q` is inheritable
(§12.7.3.2), resolved own → ancestors → `/AcroForm` → `0`. A field under a
parent carrying `/Q 1` goes back to **centred** when its own key is removed.
`EditSession::inherited_quadding` resolves it, and the read model
(`forms::Field::quadding`) resolves the same chain, `/AcroForm` `/Q` included. If
your UI labels the clear action, *"inherit"* is the honest word; *"left"* is
only correct when nothing above the field states one.

**Own or inherited: `forms::Field::own_quadding: Option<Quadding>`** (request
`G137`). `Some` exactly when the field's own `/Q` decided `quadding`; `None`
when it came from an ancestor, the `/AcroForm` or the default. An integer `/Q`
counts even out of range (it reads as left, Table 222); a non-integer `/Q` is
ignored and inheritance applies, so do not test the dictionary for a `Q` key
yourself. Show *Inherited (centred)* for `None` and *Centred* for
`Some(Center)`; `with_quadding` and `clearing_quadding` move between them.

**Citation corrected.** `/Q` is **§12.7.3.3 Table 222** (PDF 2.0 Table 228), not
§12.7.4.3 Table 233 — that is the signature-field `/Lock` dictionary. The wrong
number was in the operator-facing refusal text, so anyone chasing
`EditError::QuaddingInvalid` into the standard landed in the wrong clause.
`vartext.rs` had it right all along; `edit.rs` and the CLI help did not.

**CLI:** `edit-field --quadding 0|1|2` and `--clear-quadding`, both reporting
`regenerated=1`.

### ★ A `/Btn` rotation is BAKED now, and the staleness sentence named the wrong set (`Pass 308.5`, request `G023`)

`rotate_widget` wrote `/MK` `/R` for every field kind and regenerated. The text
path bakes the turn; the **button** path never read it.
`regen_button_appearance` took the staged rect, the staged caption and the
staged colours, and `build_button_states` had no angle parameter at all. So a
check box, radio or push button **pdfcer had drawn** was recognised, redrawn
from unchanged inputs, rewritten byte-identical, and reported success:
`appearance_regenerated: true` ⇒ `appearance_stale: None` ⇒ the shell said
*"Turned to 90°"* and nothing turned. Reported by an operator as *"the rotate
buttons don't work for check boxes."*

⇒ **A redraw that reads three of four staged inputs reports the same success as
one that reads all four.** The boolean answers *"did I rewrite the stream"*,
which was true; nothing could ask *"did the rewrite differ"*.

`build_button_states` now takes the quarter turn, authors into an `h × w`
`/BBox` for 90/270 and emits `quarter_turn_matrix` — the same construction
`regen_field_appearance` uses, for the same §12.5.5 reason (step (b) maps the
bounded box onto `/Rect` anisotropically, so an unswapped box would render the
control turned **and** stretched). `annot_author`'s identity-matrix invariant is
untouched: the builders still receive a plain box, and the turn is applied in
the one function that defines what pdfcer draws for a button.

**The ownership test reads the STORED angle, the redraw the STAGED one** — the
precedence `Pass 308.0` established for the colours. Comparing against the
angle being staged would declare pdfcer's own artwork foreign on every
rotation, failing closed and silently.

**⚠ Where the turn actually lives, because it is not where it looks.** The
content stream is never drawn turned; it is drawn upright into a box and
`/Matrix` turns the XObject. So the stream bytes change only when the authored
box changes size — i.e. at 90°/270° **and** `w ≠ h`. At 180° every button is
byte-identical and the whole turn is the `/Matrix`. Style symmetry does not
enter into it: a `Check` box that is square is byte-identical at 90°, and a
`Circle` box that is oblong is not.

**A widget rotated by an EARLIER build now reads as foreign**, because its
artwork was authored unswapped while `/MK` `/R` said 90. `rotate_widget`
discloses rather than redrawing it — a disclosure, not damage, and the same
consequence `Pass 308.0` carried for push-button colours. Rotating it again
from a build that bakes puts it right.

**The staleness sentence enumerated the wrong set, in both directions.** It
opened *"the stream is a push button's caption artwork, a signature, or a form
built elsewhere"* — naming a push button pdfcer drew, which takes the
regenerated path and never sees the sentence, while telling a foreign **check
box** it was one. `pdfcer-gui` built a capability inventory from it and
recorded the wrong answer for check boxes and radios. It now names the
**property** that decides — whether the artwork is pdfcer's own — rather than a
list of kinds, because the list is what went stale and the property cannot.

### ★ Authoring a field's `/AA` scripts — three verbs (`Pass 308.6`, request `G024`)

```rust
set_field_format(&mut self, fqn: &str, helper: Option<FormatHelper>)   -> Result<FieldScriptChange, EditError>
set_field_validation(&mut self, fqn: &str, helper: Option<AdvisoryHelper>) -> Result<FieldScriptChange, EditError>
set_field_calculation(&mut self, fqn: &str, helper: Option<CalcHelper>)    -> Result<FieldScriptChange, EditError>
```

`form_script` had a **parser** for a closed set of Acrobat helper calls and no
**emitter**, so `/AA` was a one-way door: a paste could carry one, a delete
could strip one, nothing could author one. `form_script::emit` is the inverse,
over the same whitelist, and these three verbs put it on a field.

**There is no `&str`-taking route into `/AA`, and that is the property.** The
input is a typed helper from the whitelist `classify` recognises, so arbitrary
JavaScript stays unrepresentable — an operator cannot ask pdfcer for a script
pdfcer cannot also read back and describe.

**Three things are written that nobody asks for by name**, each because a
conforming producer owes it:

1. **A format writes its keystroke twin** into `/AA` `/K`, carrying the same
   arguments. Acrobat's Format tab emits two scripts; a file with one and not
   the other is not one Acrobat authored. `keystroke_paired` says so, and
   clearing the format takes the twin with it.
2. **A calculation writes its `/CO` entry** and clearing prunes it.
   `CalcOrderChange` reports position, count, and whether the array was created
   or removed. Appended at the end and disclosed — Acrobat's own `/CO` ordering
   is documented as *"silently reorders on edit, re-check before
   distributing"*, so there is no rule to match and a deterministic append is a
   divergence upward.
3. **An emptied `/AA` is removed**, not left as an empty dictionary.

**`replaced` is the disclosure that matters.** It classifies what was there
before, so a shell can ask before displacing a `Custom` script nobody can
describe. pdfcer does not refuse — the operator may mean it — but it never
happens silently.

**The kind gate is pdfcer authoring a rule, not restating one.** ISO 32000-1
gives every field type an `/AA` and says nothing about which helper may sit on
which kind; the constraint is Acrobat's, sourced to
`Acrobat_Features/forms__format_validate_calculate_tab_availability.md`. **Text
fields and COMBO choice fields carry all three; a LIST BOX carries none** —
worth reading twice, because it is a `/Ch` exactly as a combo box is.
`EditError::FieldScriptWrongFieldType` names the kind and the tab. Two
capabilities Acrobat exposes under other names are refused knowingly: a
signature field's *Signed* script and a barcode's *Value* script are different
verbs wearing the same dictionary keys, and pdfcer models neither.

**Two helpers refuse to be written**, both in `form_script::emit::NotEmittable`:
`ScriptClass::Custom` holds no parameters, and `AdvisoryHelper::Keystroke`
keeps only the helper's NAME — the classifier matches the family by name shape
and never reads the arguments, so re-emitting one would drop the filter while
reporting success. ⇒ *A type that captures a value for DISCLOSURE is not
automatically a type that can reconstruct it.*

**⚠ A read-side hole the emitter found.** The keystroke family matcher tested
`ends_with("_Keystroke")` and so missed `AFDate_KeystrokeEx`, the twin of
`AFDate_FormatEx` — a real Acrobat-authored explicit-date field lost its `/K`
disclosure, and pdfcer's own generated twin was one its reader would not take
back. Widened. ⇒ *An inverse is a test of the original*: nothing had exercised
that name because the read side only met the names real files happened to
carry, and the fixtures were written from the same list.

**A format never touches `/V`.** `AFNumber_Format` makes `1234.56` read as
`$1,234.56` and the stored value is still `1234.56`; a shell showing a
formatted value owes the operator the stored one beside it whenever they
differ.

**CLI:** `pdfcer set-field-script --format-number/-percent/-date/-date-string/-time/-special`,
`--validate-range MIN..MAX`, `--calculate OP:fields`, `--clear --trigger`.
Exactly one per run, refused rather than prioritised. The operation code is
matched case-sensitively, as Acrobat writes it.

### ⚡ `page_objects` — what it is worth, and what it does NOT fix

Measured on a 5.6 MB / 129,758-object CAD drawing, release build
(`crates/pdfcer-core/tests/edit_latency.rs`, runnable in this repo):

| | before | after |
|---|---:|---:|
| `decompose_page` | 484 ms | — |
| `move_objects` (one object) | **385 ms** | **0 ms** |
| decompose again after the edit | 510 ms | 510 ms (before G140; see 1) |

**Route your decomposition through `EditSession::page_objects` and the verb
stops re-parsing.** It is the same model `vector::decompose_page` returns for
`session.view()`; the difference is that the verbs consult the same entry.

**1. After an edit, the rebuild resumes at the first changed stream (G140).**
`page_objects` keeps a resume point at each `/Contents` boundary. When every
object written since the last build is one of the page's own content streams
(no deletion, no trailer change, under 256 writes, same page, resources and
stream list), streams before the first changed one are reused — tokens,
objects and form leaves — and only the rest is decoded, tokenized and walked.
The result equals `decompose_page` on `session.view()`. Anything else — an edit
inside a form, an annotation, a page-tree change — rebuilds in full.

Measured, release, a 150,000-subpath stream plus a small own stream, one
object moved in the own stream (`move_objects` writes only that stream, G141):

| caller | post-edit `page_objects` |
|---|---:|
| before | ~165 ms |
| drops its previous `Arc<PageObjects>` before calling | 0.03–0.12 ms |
| still holds the previous `Arc` | 20–40 ms (the reused prefix is copied) |

**Drop the previous model before asking for the next one.** The memo's
buffers are reused in place only when nothing else shares them.

The verb still cannot hand back the post-edit model: it decomposes the
**pre-edit** content, plans against it, and commits.

**2. `&mut self` is deliberate.** An interior-mutability cache reachable
through `&self` would make `EditSession` no longer `Sync`.

### ★★★ A page index means the page as THIS SESSION has it — `Pass 186.0`

**Read this before computing a page index for any verb.** It changed on
2026-08-31 and it changed a rule a shell may have been relying on without
knowing it existed.

**What it is now, and it is the only rule:** every `EditSession` method that
takes a `page_index` resolves it against `EditSession::pages()` — the page
tree **as this session has edited it**. If your shell shows the operator three
pages, index 2 is the third of those three, on both sides of the boundary.
There is no second answer.

**What it was until that date, and why it did not look like a defect.**
`EditSession` had two page-tree readers. The authoring verbs used the
overlay-aware one; the eight content-editing entry points — `edit_text`,
`format_text`, `preview_style_resolution`, `preview_font_resources`,
`reflow_block`, `page_objects`, and the shared bodies behind `move_objects` /
`transform_objects` / `delete_objects` / `move_subpath` / `move_node` /
`move_nodes` / `move_handle` / `paste_objects` — read the **base document**,
meaning the file as it was on disk. On a session that had not been
structurally edited the two agree exactly, which is why every test in this
repo passed under both.

**Two consequences, and the second is the dangerous one.**

1. **Content added this session was not editable.** `add_image`,
   `paste_objects`, `flatten_fields` and `add_text` all append a **new**
   content stream and (for the first and last) a **new** resource, none of
   which exist in the base. The base-derived page's `/Contents` did not name
   the new stream and a base-only resolver could not classify the resulting
   `Do` — and `vector/decompose.rs` emits **no object** for a `Do` it cannot
   classify. So the object was visible on the canvas and absent from the
   model: your decomposition had N+1 objects, `page_objects` had N, and
   dragging the new one answered `ObjectOutOfRange`. Reported by the operator
   as *"When I add a new image to a pdf I can't edit it unless I save the
   document first."*

2. **★ After any structural page edit the verbs addressed a different
   sheet, and returned `Ok`.** `delete_pages`, `insert_pages`,
   `reorder_pages` and the merge verbs commit into the overlay, so the base
   still held the original page order and count. Delete page one, and what
   your shell calls index 0 was planned and committed against the sheet that
   used to be index 0 — a different sheet — with no refusal and no disclosure.
   `delete_objects` there destroys real content. This is driven end to end in
   `crates/pdfcer-core/tests/session_overlay_skew.rs`:
   `page_objects(3)` on a three-page document used to return the text of page
   four.

**One verb WAS deliberately narrower than the rest — until `Pass 257.0`.**
`reflow_block`'s planner (`plan_reflow_from_doc`) used to re-derive the page
from the base document by index and therefore refused by name once the page
set had changed (*"…reflow is planned against the base document's pages, so
save and reopen before reflowing"*). Since `Pass 257.0` it takes the session's
`DocumentView` — the same graph every other verb reads — so an overlay page
index names the sheet the operator sees and the refusal is gone
(`session_overlay_skew.rs::reflow_follows_the_overlay_page_set_after_a_structural_edit`).

**What was never affected**, so you do not need to re-verify it: annotations
are addressed by `ObjId` and read through the overlay-aware `value()` /
`locate_annotation()` / `graph()`. Markup, pasted markup, text markup,
FreeText, ce dimensions, form-field authoring, pasted fields, adopted
widgets, redaction marks, file attachments and bookmarks were all editable
the instant they were authored, and still are.

**The residual this paragraph used to name is FIXED (`Pass 257.0`).** `edit_text`,
`format_text`, `preview_font_resources`/`_for`, `preview_style_resolution` and
`reflow_block` used to pass `&self.base` to the text planners as the object
resolver, so a `/Font` resource **created this session** (by `add_text`, or by
`format_text`'s own `created_font` path) was named by the overlay page's
`/Resources` and could not be resolved through it — a clean refusal (pinned:
*"unresolvable in the target stream's resources"*; by text: `NoMatch`, which was
untrue of the page), reported by `pdfcer-gui` 2026-09-05. Every planner in
`text_edit` now takes `&DocumentView<'_>` and the session passes `self.view()`;
the type system makes the old mistake a compile error (there is no
`&Document` → `&DocumentView` coercion). The shell's three measurements are
`tests/session_graph_resolution.rs`.

### ⚡ `page_content_generation` — the agreement check, and what it does NOT promise

Your shell keeps its own object model of the page; it must, because that is
what the operator clicks. Every geometry verb here is addressed by an **index
into a decomposition**. If the two models differ by one object, a drag lands
on the wrong object and returns `Ok` — the index is in range on both sides and
neither process can notice.

`page_content_generation(&mut self, page_index) -> u64` is the cheap continuous
check. Comparing object *counts* means decomposing twice; comparing this means
comparing two integers. Bump your own edit epoch, re-read this, assert they
moved together.

> ⚠️ **BREAKING, and it is the fix you asked for** (`Pass 197.0`). It took
> `&self` and now takes `&mut self`, because it must run the (memoised)
> decomposition to know which form XObjects the page descends into. Which forms
> a page reaches is an **output** of that walk, so there is no way to fold them
> into the number without having walked. Your call sites already hold `&mut`
> for `page_objects`.
>
> ★ **What it was getting wrong, which you measured and reported.** An edit
> **inside a form XObject** left this number unchanged, so a cache keyed on it
> served a stale model after every in-form edit — and `PageObjects` addresses
> content by **index**, which is the silent-corruption shape. Your diagnosis was
> exact: the descended-form set was kept *beside* the internal memo's key, and
> this accessor published the key alone. `Pass 188.0` repaired the memo and left
> the accessor behind, so the crate's own staleness test was **strictly
> stronger** than the one it handed you. **A fix applied to one route is not a
> fix to the other**, and the second route was the one with a consumer on it.
>
> Pinned by `an_edit_inside_a_form_moves_the_page_generation`, which was
> sabotage-verified: reverting the fix reproduces your reported numbers exactly
> (identical `u64` either side of `move_node_in_form`) while the
> nothing-changed control stays green.
>
> ✅ **The annotation win is unchanged** — annotation-only edits still hold the
> number still, because annotations are addressed by `ObjId` and never by index,
> so they cannot skew a decomposition. That was worth preserving and it was
> checked, not assumed.

Three things it is **not**, each of which will bite a caller who assumes
otherwise:

- **Not a content digest.** Two different pages can collide, as any 64-bit
  hash can. It answers *"has this page's model changed since I last looked"*,
  not *"are these two pages the same"*.
- **Not stable across sessions or across a save.** A staged span is an offset
  into this session's staging buffer. Reopen the document and the same visual
  page yields a different number. Only ever compare values from one
  `EditSession`.
- **Not minimal.** Re-staging byte-identical content moves the number. False
  *changed* is the safe direction — it costs a redundant re-decomposition,
  where a false *unchanged* costs an edit to the wrong object.

It says nothing about annotations, which are addressed by `ObjId` and cannot
skew this way.

### ⚡⚡ `EditSession` is `Send` AND `Sync` — the 500 ms can leave the UI thread

This is not a change; it has always been true and is stated here because a
consuming shell assumed the opposite and built around it. Both halves of an
edit can run on a worker thread today:

- the **verb** needs `&mut EditSession` — move the session to the worker, or
  hold it in `Arc<Mutex<_>>` and lock there;
- the **rebuild** needs only `&EditSession`, which `Sync` permits directly.

Nothing in the session assumes it is never observed mid-command; a command is
constructed, then committed, under one `&mut`.

> ★★ **`set_dimension_group` is not a field assignment, and a shell must not
> treat it as one.** A ce dimension's label is derived from its GROUP's scale,
> precision, unit and standard (the decision 011 §2.3 cascade). Re-parenting
> therefore changes what the dimension **reads**, and the verb regenerates the
> baked `/AP`, `/Rect`, `/Contents`, `/Measure` and `/L` through the one shared
> path. Undo restores the label as well as the group id.
>
> ★ **`GroupDeletion` has no `DeleteMembers`, deliberately.** Deleting a
> dimension also removes its annotation from the page's `/Annots` array, and
> doing that here would mean a second implementation of `delete_dimension`'s
> removal — while calling it in a loop would produce one undo entry per
> member, so undoing a group deletion would take forty presses and could stop
> halfway with the group already gone. `Reassign` covers the case an operator
> reaches for; the rest is a follow-on that factors `delete_dimension`'s core
> into a helper.
>
> **A ce dimension without a group cannot be measured or drawn** — it has no
> scale, format or unit — which is why the members question has no quiet
> default and the deletion refuses rather than orphaning them.

| I want to… | Call | Returns |
|---|---|---|
| Read the sidecar model | `dimension_model(&self) -> DimensionModel` | Overlay-aware; a fresh model if none stored. Read from `/PieceInfo /pdfcer`, else from `/PieceInfo /PCft_Measure` (another writer, same `/Private` layout; Pass 799.0). From the second key, a linear record's points follow its annotation's `/L` and a perimeter's follow `/Vertices` when they disagree by more than 0.01 pt (that writer does not refresh them on a move); missing or unreadable `/L`/`/Vertices` keeps the stored values. Also from the second key (Pass 800.0), a never-set group takes its members' own rectilinear `/Measure` (§12.9; first `/X` element's `/U` and `/C`) as its scale: one shared scale calibrates the group in place; several split it into one calibrated group per scale, named `<group> (1 pt = <C> <unit>)`; a member with no readable `/Measure` stays in the never-set group (raw points). A set scale (`/one`, calibrated) is never overridden. `/NextGroup` in `/Private` keeps a deleted group's id from being reused after a reload; it is written only when above the highest live id + 1. Group `/Name` and `/Unit` are read as PDF text strings (§7.9.2.2), and `/Name` is written as one. Writes go to `/pdfcer` only; the other key is left as found. Page assembly carries a `/PCft_Measure` sidecar the same way, reconciled. An angle-form annotation (`/PolyLine` + `/PCMeasureKind /Angle`; `pdfcer_dimension::annot_form`) that no record names gets an `Angular` record in the default group (`DEFAULT_GROUP_ID`, created as `Default`/mm if absent), with or without a sidecar: apex = vertex 2, arms toward vertices 1 and 3, radius to vertex 4 (else half the shorter arm, at least 20); fewer than three pairs, a zero arm or a non-finite coordinate reads none. From the second key, an angular record follows its annotation's first three vertices. pdfcer writes angles in this form (no `/IT`, `/L` or `/Measure`); a circular's `/L` is its measured span (centre to rim, or rim to rim through the centre for a diameter) along the leader angle (Pass 806.0). A `/Line` + `/IT /LineDimension` whose `/Subj` is `Radius` or `Diameter` (any case) and that no record names gets a `Circular` record the same way (`annot_form::circular_form_kind`): the refined fit of `/PCMeasurePoints` (3 to 2048 finite pairs) when present, else from `/L` (radius: centred at `L[0]`, radius `|L|`; diameter: the midpoint, half the length; residual 0); leader along `/L`; an odd, oversized, non-numeric or collinear picks array, a non-finite `/L` or a zero radius reads none. pdfcer writes `/Subj (Radius)`/`(Diameter)` on its circulars, captions a diameter `Ø ` (WinAnsi 0xD8), and writes no `/PCMeasurePoints` (`/L` already recovers the circle exactly). The circle fit refuses a near-singular solve relative to its own terms and any circle whose centre ± radius leaves ±1e9 (Pass 807.0). |
| Author a ce dimension | `add_dimension(&mut self, page_index, group: GroupId, kind: DimensionKind) -> Result<(ObjId, DimensionId), EditError>` | Annotation id + model id. ONE undo entry. ⚠️ **Refuses an unknown `group` since `Pass 178.1`** — it used to author into the DEFAULT group silently and return success, and the group carries the scale, so the ce dimension was measured at a scale nobody chose. |
| Create a group | `add_dimension_group(&mut self, name, unit: Unit) -> Result<GroupId, EditError>` | Scale-never-set, visible, OCG allocated lazily. Format = `unit.default_format()`: decimals for every unit (`Inch` is 2 places, `49.21 in`) except `FeetInches`, which is eighths **reduced to lowest terms** (`1/2"`, never `4/8"`). An inch group reads a fraction only when asked: `add_dimension_group_with_format(name, NumberFormat::fractional(16, true))`. |
| Create a group with a chosen number format | `add_dimension_group_with_format(&mut self, name, format: NumberFormat) -> Result<GroupId, EditError>` | Request G278. The same group, with `format` as given: `NumberFormat::fractional(denominator, reduce)` is the inch fraction and `NumberFormat::feet_inches(denominator, reduce)` the feet-inches one; `reduce = false` keeps every reading on one denominator (`8/16"`), `true` prints lowest terms (`1/2"`). `NumberFormat::inch_fraction(d)` is `fractional(d, false)`. The unit is `format`'s. One undo entry. |
| Create a group with its scale | `add_dimension_group_with_scale(&mut self, name, scale: ScaleState, format: NumberFormat) -> Result<GroupId, EditError>` | Request G285. `add_dimension_group_with_format` with the scale set in the same command, so a new group at a chosen scale is ONE undo entry (`CommandKind::AddDimension`). The group is empty, so nothing is regenerated. The drafting standard and style start at their defaults; use `add_dimension_group_like` to carry them. |
| Create a group like another | `add_dimension_group_like(&mut self, name, template: GroupId) -> Result<GroupId, EditError>` | Request G285. A new, empty, visible group named `name` with `template`'s scale, number format (decimal marker included), drafting standard and `GroupStyle` copied. Its ce dimensions, layer and visibility are not copied. One undo entry. `EditError::DimensionGroupNotFound` for an unknown template. CLI: `pdfcer group-add --name B --like 0`. |
| Change a group's unit, keeping what it measures | `set_group_unit(&mut self, group, unit: Unit) -> Result<usize, EditError>` | **Count of members regenerated.** Converts the calibration with `ScaleState::in_unit`; format = `unit.default_format()` with the group's decimal marker, and for `Inch` / `FeetInches` the group's fraction denominator and reduce choice are kept when it already read in fractions. Refuses an unknown `group`. CLI `group-set-unit`. |
| Set a group's scale + number format | `set_group_scale(&mut self, group, scale: ScaleState, format: NumberFormat) -> Result<usize, EditError>` | **Count of members regenerated.** ⚠️ **Refuses an unknown `group` since `Pass 178.2`** — it used to return `Ok` and change nothing. ⚠️ **Can also return `CarrierIsNotAStream` (`Pass 191.1`)** — it regenerates through the shared path that overwrites each member's attacker-supplied sidecar `/Ap` wholesale. §6.8. |
| Toggle a group's layer | `toggle_dimension_layer(&mut self, group, visible) -> Result<bool, EditError>` | Resulting visibility. The default group is un-hideable. |
| **The page's vector objects, memoised** | `page_objects(&mut self, page_index) -> Result<Arc<PageObjects>, EditError>` | ⚡ **Use this instead of `vector::decompose_page`** (`Pass 181.0`). The editing verbs share the same cache, so a shell that decomposes to get object indices does not pay for the identical parse again inside `move_objects` — measured **385 ms → 0 ms** on a 130k-object CAD page. `&mut self` because populating a cache is a mutation; see below. |
| **Has this page's model changed?** | `page_content_generation(&mut self, page_index) -> Result<u64, EditError>` | ⚡ A cheap `u64` that moves whenever the page's drawable content does — the FNV-1a digest of the key `page_objects` memoises on (page id + every `/Contents` entry with its staged span + the effective `/Resources`) **plus the descended-form set**. Compare two of these instead of decomposing twice. **Session-local and not a content digest** — see the box below. ⚠️ **`&self` → `&mut self` at `Pass 197.0`**: it must run the memoised walk, because which forms a page reaches is an *output* of that walk. Before that it published the key alone and an edit INSIDE a form left it unchanged. `Pass 186.0`, amended `Pass 197.0`. |
| Hit-test ce dimensions on a page | `dimension_rects(&self, page_index) -> Vec<(DimensionId, [f64;4])>` | `[llx, lly, urx, ury]` page space. |
| List groups present on a page | `dimension_groups_on_page(&self, page_index) -> Vec<GroupId>` | Model order. |
| **Drag** a ce dimension | `place_dimension(&mut self, dimension, offset: f64, text_along: f64) -> Result<(), EditError>` | ✅ **This, not `move_dimension`, is what dragging does.** Value-preserving by construction. Per kind: linear = standoff + slide; angular = arc radius + degrees along the arc from its midpoint, positive anticlockwise (`Pass 385.0`, G064: the value is drawn there, just outside the arc, and `label_anchor` returns the arc point); perimeter = page +y/+x from the centroid; **circular** (`Pass 370.0`) = text distance past the rim (negative inside, clamped at the centre / far rim) + leader angle in degrees CCW from page +x, stored in `DimensionKind::Circular { leader_angle, text_distance }` (`None` = the legacy half-radius spot; `circular_text_distance()` returns the effective, clamped value). `placement_from_point` inverts it for a live drag, for every kind including angular (`(distance from the apex, degrees in [-180, 180))`; on the apex `text_along` is kept). |
| **Set one end's extension-line gap** on a linear ce dimension | `set_dimension_extension_gap(&mut self, dimension, end: DimensionEnd, gap: Option<f64>) -> Result<(), EditError>` | `Pass 369.0`, request `G050`. `Some(g)` sets the distance (pt) from the measured point to where that end's extension line STARTS; `None` returns the end to the standard's gap. Stored on `DimensionKind::Linear::extension_gap: [Option<f64>; 2]`, so placement, vertex moves, rotate, translate and `dimension_preview` all carry it; the sidecar writes `/GapA` / `/GapB` only when set (no version bump). Refuses a non-linear kind (`NoExtensionLines`) and a gap that is non-finite, negative, or ≥ `DimensionKind::extension_reach(end, style)` — the point-to-dimension-line distance minus the overshoot — as `ExtensionGapOutOfRange { id, gap, reach }`: any gap it accepts is drawn. `DimensionKind::extension_segments(style)` returns both drawn segments for a panel. One undo entry. |
| **Live-preview** a ce dimension drag | `dimension_preview(&self, id: DimensionId, moved: &DimensionKind) -> Result<DimensionPreview, EditError>` | **`Pass 368.0`**, pdfcer-gui request G049. Bakes `moved` through the commit's own path (the ce dimension's resolved style cascade and text override, `author_dimension_with_label`); stages nothing, no undo entry, `&self`. `DimensionPreview { appearance: AuthoredDimension }`: `appearance.ap_content` is page-space (`/BBox` = `/Rect`, identity matrix). `appearance.label_quad: [Point; 4]` is the value text's box (descender to cap line, in the text's own frame, so rotated for an ISO-aligned label), and `label_rect()` gives its upright bounds; hit-test a press there to set `text_along` only, and elsewhere to set `offset`. `moved` is not validated; the committing verb applies its own refusals. Paint: `pdfcer_render::edit_preview::paint_dimension_preview(&view, &preview, &RenderOptions, page_to_device: Transform, &mut Pixmap) -> Diagnostics`. It runs the same interpreter as the committed `/AP`, and its pixels are tested equal to the committed page render. Pass a transparent pixmap to composite it over the page. A drag that SHORTENS the ce dimension adds no ink over the committed one, so re-render the region under it with `RenderOptions::with_omit_annotations([record.annot])` first (§7.2 of `03-capabilities.md`, G052). `Errors`: `DimensionNotFound`, `DimensionGroupNotFound`. No CLI (interactive only). |
| **Paint a ce dimension or typing preview at deep zoom** | `pdfcer_render::edit_preview::{paint_dimension_preview64, preview_outlines_at_origin}` | Request G361. The `f64` forms of `paint_dimension_preview` and `preview_outlines`, holding 0.1 px at 20,000 px per point; signatures and use in `01-reading-and-model.md` §2.1a. |
| **Read a ce dimension's value** | `dimension_display(&self, id: DimensionId) -> Option<MeasurementDisplay>` | Request G277. The label's own number: the measured length in the page's units times the page's `/UserUnit` (ISO 32000-1 §14.11.2 Table 30; squared for an area, not applied to an angle), then the group's scale and format. `None` for an unknown id. **Use this, not `dimension_model().display(id)`**, which has no page and reads 1/72 inch units. |
| **Preview a ce dimension before it exists, on a page** | `new_dimension_preview_on(&self, page_index, group: GroupId, kind: &DimensionKind) -> Result<DimensionPreview, EditError>` | Request G277. `new_dimension_preview` with the page's `/UserUnit` applied, so the placing preview is byte-identical to what `add_dimension(page_index, group, kind)` writes on a page whose `/UserUnit` is not 1. Refuses a page index out of range. |
| **Preview a ce dimension before it exists** (the placing preview) | `new_dimension_preview(&self, group: GroupId, kind: &DimensionKind) -> Result<DimensionPreview, EditError>` | **`Pass 384.0`**, pdfcer-gui request G063. Bakes `kind` with `group`'s style, derived exactly as `add_dimension` derives it (a new ce dimension has no per-dimension overrides or text override), through `author_dimension`; stages nothing, no undo entry, `&self`. `appearance.ap_content` is byte-identical to the `/AP` the placing `add_dimension(page, group, kind)` writes (tested, in a group whose scale, format and standard all differ from the factory defaults), so paint it with `paint_dimension_preview` as for a drag and drop the shell's own segment/label drawing. The page does not enter the appearance. `Errors`: `DimensionGroupNotFound` for an unknown `group` (as `add_dimension` refuses it). No CLI (interactive only). |
| Toggle radius ↔ diameter | `set_dimension_display(&mut self, dimension, show_diameter: bool) -> Result<(), EditError>` | ⚠️ **Commits even when nothing changes** (opposite of `set_info_field`). |
| **Show or hide a radius/diameter ce dimension's circle** | `set_circular_circle_shown(&mut self, dimension, shown: bool) -> Result<(), EditError>` | `Pass 766.0`, G329. Sets `DimensionKind::Circular::show_circle` and re-bakes; ⚠️ **1 entry even on a no-op**, like `set_dimension_display`. Refuses any other kind (`NotACircularDimension`) before mutating. The circle's own stroke is the `circle: PartStroke` style field (03's ce-dimension block). CLI: `dimension-circle --circle shown|hidden`. |
| **Set, replace or clear a ce dimension's centre mark** | `set_centre_mark(&mut self, dimension, mark: Option<CentreMarkSpec>) -> Result<CentreMarkOutcome, EditError>` | `Pass 767.0`, G330. `Circular`: `Some` sets, `None` clears. `CentreMark`: `Some` replaces, `None` → `CentreMarkRequired { id }` (use `delete_dimension`). Other kinds → `NotACentreMarkHost { id }`; a non-finite angle → `CentreGeometryDegenerate`. All refusals before mutating. Regenerates the `/AP`, a standalone mark's `/InkList` and the sidecar; ⚠️ **1 entry even on a no-op**. `CentreMarkOutcome { label_moved }` (`#[non_exhaustive]`, `Default`): a `Circular` with no stored `text_distance` puts its label outside the rim while marked, so adding/removing a mark moves it — disclose *"label moved outside the rim to clear the centre mark"*. Undo restores the spec and the label together (the position is derived, not stored). CLI: `dimension-centre-mark --dimension N [--extension-lines] [--angle DEG] \| --clear`. |
| Preflight: which centre mark a ce dimension carries | `centre_mark_host(&self, dimension) -> Option<CentreMarkHost>` | `Pass 767.0`. `CentreMarkHost::Circular { mark: Option<CentreMarkSpec> }` or `::Standalone { mark }` (`#[non_exhaustive]` enum); `None` for an unknown id or a kind with no centre. `.mark()`, `.can_clear()` (true only for `Circular`). Draw the Properties section from this rather than by pressing. |
| **Attach a ce dimension's point to centre geometry, or detach it** | `set_dimension_anchor(&mut self, dimension, point: usize, anchor: Option<Anchor>) -> Result<AnchorOutcome, EditError>` | `Pass 770.0`, G332. `Anchor { target: DimensionId, role: AnchorRole }`; `point` indexes `DimensionKind::anchor_point_count()` (2 linear, 1 angular apex, every perimeter vertex, 0 for centre lines, centre marks and circulars, which therefore cannot be dependents). Roles: `MarkCentre` (a centre mark's or a `Circular`'s centre), `LineEnd(A/B)` / `LineMidpoint` / `LineAxis` (a centre line; `LineAxis` is the foot of the perpendicular from the other end on the INFINITE line), `Rim(Centre/Min/Max)` (a circle; Min/Max the rim point nearest/farthest from the other end, measured along the constraint axis when the ce dimension is constrained). Solved at once; ONE undo entry, `/AP` regenerated. Refusals, before anything changes: `AnchorPointOutOfRange`, `DimensionNotFound` (unknown ce dimension or target), `AnchorRoleNotOnTarget` (the target is not centre geometry of that role), `AnchorConditionNeedsLinear` (`LineAxis`, `Rim(Min/Max)` on a non-linear), `AnchorAcrossPages`, `AnchorCycle` (only self-targeting reaches it today: targets carry no anchors). An anchor that is stored but cannot be solved (`AnchorState::Unsolvable(Unsolvable)`: other end on the centre, axis parallel to the constraint, zero-length line) leaves the point where it was — disclose the reason. `AnchorOutcome { before_label, after_label, state }` (`#[non_exhaustive]`). Following: `move_dimension`, `rotate_dimension`, `move_dimension_vertex` (and insert/remove) on a TARGET re-solve every dependent in the SAME undo entry; on a DEPENDENT they re-solve its own anchors; dragging an anchored vertex DETACHES that anchor. `delete_dimension` on a target detaches its dependents (points stay; undo restores the anchors). Not re-solved: page transforms; copy/paste drops anchors. CLI: `dimension-anchor --dimension N --point P --target T --role ROLE \| --clear`. |
| Place a ce dimension already anchored | `add_dimension_anchored(&mut self, page_index, group, kind: DimensionKind, anchors: &[(usize, Anchor)]) -> Result<(ObjId, DimensionId), EditError>` | `Pass 770.0`. `add_dimension` plus anchors, solved before the first draw, ONE undo entry; the same refusals as above, with nothing placed. CLI: `dimension-add --anchor POINT:TARGET:ROLE` (repeatable). |
| Read a ce dimension's anchors | `dimension_anchors(&self, dimension) -> Vec<(usize, Anchor, AnchorState)>` | Read-only, solved against the current model; empty for an unknown id. CLI: `dimension-list` prints `    anchor point= target= role= state=solved\|unsolvable reason="…"`. |
| Which ce dimensions follow a target | `anchor_dependents(&self, target) -> Vec<DimensionId>` | Read-only, model order. Preflight for *"moving this re-measures N ce dimensions"* and *"deleting this detaches N"*. |
| What the last command re-solved or detached | `last_anchor_resolutions(&self) -> &[Resolved]` | ⚠️ **Cleared by the next commit, undo and redo** — read it straight after the verb (also set by `set_centre_mark` and an anchored `paste_objects`, whose `detached` entries are pasted ce dimensions that lost their target). `Resolved { id, before_label, after_label, detached }` (`#[non_exhaustive]`). ★ Disclose each off-canvas: a value changed on a ce dimension the operator did not name. CLI: `  followed dimension=N before= after=` / `  detached dimension=N value=`. |
| **Switch a closed perimeter ↔ its enclosed AREA** | `set_dimension_area(&mut self, dimension, area: bool) -> Result<(), EditError>` | `Pass 447.0`, G098. Sets `DimensionKind::Perimeter::area`; the vertices are untouched, the label and `/Measure` are re-baked. An area reads in the group's unit squared (`12.96 m²`), the scale applied squared; `/A` carries factor 1 because ISO 32000-1 §12.9 Table 262 applies it to `/X`'s units squared. Refuses a kind with no vertices (`DimensionHasNoVertices`), an open path (`AreaNeedsClosedOutline`) and fewer than three vertices (`AreaNeedsThreeVertices { vertices }`), all before mutating. ⚠️ **1 entry even on a no-op**, like `set_dimension_display`. `add_dimension` with `area: true` applies the same two outline refusals. A document holding an area writes sidecar version 5. |
| Set a group's drafting standard | `set_group_standard(&mut self, group, standard: DimStandard) -> Result<usize, EditError>` | Count of members regenerated. |
| Set a group's style defaults | `set_group_style(&mut self, group, style: GroupStyle) -> Result<usize, EditError>` | ⚠️ **Count REGENERATED, not count MOVED.** See §8, trap T-00. `dash`/`opacity` (`Pass 541.0`, G159): see 03's cascade note; an opacity outside `0..=1` or NaN is `MarkupOpacityOutOfRange`, refused before anything is written; a `line_type_scale` that is not finite and positive is `LineTypeScaleOutOfRange` (`Pass 769.0`). `color` (`GroupStyle`, `StyleOverrides`, `StyleDefaults`) is an `annot_author::Color` (`Pass 617.5`, G221): Gray, RGB or CMYK, drawn as `g`/`rg`/`k` in that space with a 1-, 3- or 4-number `/C` and sidecar `/Color`; an RGB with equal components still draws as `g`, and a `vector::Rgb` passes as `rgb.into()`. For a swatch, `Color::to_device_rgb() -> [f64; 3]` (0..1) is what pdfcer renders it as (CMYK through `color::cmyk_to_srgb`; `Pass 617.7`, G223), so a shell never repeats the match. CLI: `group-style --dash 3,1.5 --opacity 0.4`, `--clear dash`; `--color` on both verbs takes `r,g,b`, `#rrggbb` or `MODEL:comps` (`gray:0.5`, `cmyk:0,1,1,0`), and `dimension-list --style` prints the colour back in that form. |
| Set one ce dimension's overrides | `set_dimension_style(&mut self, dimension, style: StyleOverrides) -> Result<usize, EditError>` | ⚠️ Count of **properties overridden afterwards** — a different unit from the sibling above, same type. Same `dash`/`opacity`/`line_type_scale` fields and `MarkupOpacityOutOfRange` / `LineTypeScaleOutOfRange` refusals; `--dash solid` overrides a dashed group. |
| **Override / restore one ce dimension's TEXT** | `set_dimension_label(&mut self, dimension, label: Option<&str>) -> Result<DimensionLabelChange, EditError>` | ✅ **`Some` overrides, `None` restores the measurement exactly** — the measured value is SHADOWED, never replaced, and survives in the sidecar. `<DIM>` in the text is substituted with the measured caption at bake time, so `"2X <DIM> TYP"` keeps tracking the geometry. ⚠️ **0 undo entries on a no-op** (a third granularity exception — see §3.4). Refuses empty, >128 chars, or any character the caption cannot draw: it prints `WinAnsiEncoding` plus **drafting symbols drawn as vector paths** (`Pass 798.0`: ⌀ □ ⌴ ⌵ ↧ ℄, the 14 GD&T characteristics, the circled modifiers Ⓜ Ⓛ Ⓟ Ⓕ Ⓣ Ⓤ; spherical diameter is `S⌀`). A palette offers exactly `dimension::caption_symbols::symbols()` (each a `CaptionSymbol { ch, name }`) and tests a typed character with `caption_symbols::can_draw(char)`. `DimensionLabelChange::undrawable` and `AuthoredDimension::undrawable` count characters printed as `?` — always 0 for an admitted override; disclose it when not. **A line break (LF, or CRLF) starts a new caption line** (`Pass 797.0`) and is not refused; it counts towards the 128. Lines stack at 1.2x the label size, each centred on the widest; ISO grows the block upward from the line, ANSI (and any caption centred on its anchor) keeps the block centred. `label_quad`, `/Rect`, the ANSI line break and the BASIC box cover every line. `/Contents` carries the breaks; a portable `/Measure` reader never read the caption. The GUI turns its override box multi-line; it never fakes a break with separate annotations. ⚠️★ **Can now also return `CarrierIsNotAStream` (`Pass 191.1`)** — this verb re-bakes the appearance through the shared regenerate path, which **overwrites the sidecar's `/Ap` object wholesale**, and the sidecar is attacker-writable. **A sidecar naming the page-tree root turned this label edit into page-tree destruction.** Refused rather than filtered: skipping would leave the operator seeing a label change that did not happen. Unreachable on a well-formed document — present it as a corrupt-file diagnostic. §6.8. |
| Delete a ce dimension | `delete_dimension(&mut self, dimension) -> Result<(), EditError>` | `/Annots` ref + dict + `/AP` + sidecar record. Group survives. ⚠️ **Both sidecar ids are now guarded (`Pass 191.1`), and the two halves answer differently.** The `/PieceInfo` sidecar is attacker-writable — `check_dimension_sidecar` compares a **version integer and nothing else** — so `/Annot` and `/Ap` are ids a hostile file chose. `/Annot` is the **TARGET** ⇒ **refused** with `FieldObjectIsInPageTree`; `/Ap` is **COLLATERAL** ⇒ ✅ **FILTERED, still `Ok`** (a poisoned sidecar must not make the ce dimension permanently undeletable). Guarded inside this verb because `delete_annotation` guards before *routing* here while the GUI and the CLI call it **directly**. §6.8. |
| **Translate** a ce dimension | `move_dimension(&mut self, dimension, dx, dy) -> Result<(), EditError>` | ⚠️ Translates the **measured points** — takes the ce dimension off the feature it was measuring. |

| **Move one vertex** of a ce dimension | `move_dimension_vertex(&mut self, dimension, index: usize, dx, dy) -> Result<VertexOutcome, EditError>` | ⚠️ **The ONLY ce-dimension verb that deliberately RE-MEASURES.** Works on a perimeter at any index, and at 0 (`a`)/1 (`b`) on a linear ce dimension and (`Pass 768.0`, G335) a centre line; a centre line's `VertexOutcome` labels are empty (it measures nothing). Cannot refuse for a shape reason, so a drag preview may always be drawn — except a centre line whose ends would coincide (`CentreGeometryDegenerate`). Insert/remove on a linear ce dimension or a centre line → `DimensionVertexCountFixed { count: 2 }`, and `vertex_edit_preview` says so first. A standalone centre mark has no vertices (`DimensionHasNoVertices`); edit it with `set_centre_mark`. CLI: `dimension-vertex`. |
| Insert a vertex into a perimeter | `insert_dimension_vertex(&mut self, dimension, after: usize, at: Point) -> Result<VertexOutcome, EditError>` | `after == len-1` splits the **closing** segment of a closed shape, or extends an open path. Refused on a linear ce dimension (structurally two points). |
| Remove a vertex from a perimeter | `remove_dimension_vertex(&mut self, dimension, index: usize) -> Result<VertexOutcome, EditError>` | Refuses below **2** vertices (open) or **3** (closed) — pdfcer policy, not a spec rule. |
| Preflight a vertex edit | `vertex_edit_preview(&self, dimension, edit: VertexEdit) -> Result<VertexOutcome, EditError>` | ✅ **Load-bearing** — shares one body with the three verbs above. `.err()` **is** the refusal predicate; there is deliberately no second one. |

### 1.23 Fonts (6)

| I want to… | Call | Returns |
|---|---|---|
| Preview an unembed | `unembed_preview(&self, &UnembedRequest) -> UnembedPlan` | Pure. `bytes_reclaimable` is **vacuous under incremental save**. |
| Ask whether unembedding is refused | `unembed_refusal(&self) -> Option<EditError>` | ✅ **Load-bearing** — the verb calls it. |
| Remove embedded font programs | `unembed_fonts(&mut self, &UnembedRequest) -> Result<UnembedPlan, EditError>` | ONE undo entry however many fonts. ⚠️ **Bytes are reclaimed by a FULL REWRITE, not by this call.** ✅ **`/FontDescriptor` `/CIDSet` is now FILTERED, not refused (`Pass 191.1`)** — §9.7.4.2 Table 117 defines it as a **stream**, and a descriptor pointing it at a page could take the page with the font program. Its `/FontFile*` sibling was always guarded; `/CIDSet` was never routed through the same test. **This adds no error case** — the call still returns `Ok` and `UnembedPlan`'s counts simply omit the object pdfcer declined to free. §6.8. |
| Preview an embed | `embed_preview(&self, &EmbedRequest) -> EmbedPlan` | Pure. |
| Ask whether embedding is refused | `embed_refusal(&self) -> Option<EditError>` | ✅ Load-bearing. |
| Add missing font programs | `embed_fonts(&mut self, &EmbedRequest) -> Result<EmbedPlan, EditError>` | ONE undo entry. **The file gets bigger, and the save mode does not change that.** |

### 1.24 Images (1 session verb + 3 pure previews on `NewImage`)

| I want to… | Call | Returns |
|---|---|---|
| Place a raster image | `import_mut().add_image(spec: &NewImage<'_>) -> Result<ImageAuthorOutcome, EditError>` | `{ image_id, soft_mask_id, content_id, resource_name, placed_rect, disclosures }`. Image XObject + optional `/SMask` + `q…cm…Do…Q` overlay stream + page patches, ONE undo entry. Additive — originals stay byte-verbatim. |
| Replace a placed image's pixels | `replace_image(&mut self, page_index: usize, object_index: usize, image: &ImportedImage, fit: ImageFit) -> Result<ImageReplaceOutcome, EditError>` | `Pass 548.0` (G156). `object_index` indexes `page_objects`. The image's `Do`, or its whole inline `BI … EI` (§8.9.7), is replaced in the content stream by a `Do` of a new image XObject, so the CTM in force (position, size, rotation, clip, opacity, layer) and the stacking order are kept. The image fills the unit square under that CTM (§8.9.4): `ImageFit::Stretch` fills it exactly; `ImageFit::Contain` keeps the new picture's aspect, measured against the old image's extent on the page (the lengths of the CTM's two unit-square edges), and centres it under an extra `q … cm … Q`. EXIF orientation is applied as `add_image` applies it. Only this placement changes: other placements of the old XObject keep drawing it, and its bytes remain in an incremental save. `ImageReplaceOutcome { image_id, soft_mask_id, resource_name, replaced: Option<ObjId> (None = was inline), disclosures: ImageAuthorDisclosures }` (`#[non_exhaustive]`); `disclosures.letterboxed` means the new picture does not fill the old area. One undo entry, `CommandKind::ReplaceImage`. Errors: `ReplaceImageOnOther { index, kind }` (new; `kind` is `"path"`, `"text"` or `"form"`), `ImageRectDegenerate`, `VectorEditError::ObjectOutOfRange`, `PageOutOfRange`, `VectorEditNoContents`, `DocumentEncrypted`, `CertificationForbidsChange`, `ObjectCreationWouldExposeHiddenObjects`. CLI: `pdfcer replace-image IN --page N --object I --image FILE [--stretch] [--compression … --quality Q] -o OUT`; output `image_obj= smask= name= replaced=N|inline fit= letterboxed= distorted= eff_dpi= low_res= compression_applied=`. |
| Find a page's scan image | `page_scan_image(&mut self, page_index: usize) -> Result<Option<usize>, EditError>` | `Pass 557.0` (G165). The `page_objects` index of the page's largest image by area on the page (`|det CTM|`); form XObjects are not counted. `None` when the page draws no image. Errors as `page_objects`. |
| Measure a scan's skew | `detect_image_skew(&mut self, page_index: usize, object_index: usize) -> Result<Option<deskew::SkewEstimate>, EditError>` | `Pass 557.0` (G165). Read-only. `SkewEstimate { angle_degrees, confidence }` (`#[non_exhaustive]`): positive = the content rises to the right (counter-clockwise as displayed), measured in the image's own sample grid, so an image placed rotated on the page is measured before that rotation. Projection-profile search over ±`deskew::MAX_SKEW_DEGREES` (15); precision about 1 px over the length of the text lines. `confidence` is 0..1 (1 − median score / best score); below about 0.2 the angle is a guess. `Ok(None)` when the image holds too little ink to measure. Errors as `deskew_image`, without the angle checks. The same measurement on raw 8-bit grey is `deskew::detect_skew(width, height, grey)`. |
| Find or measure a scan off the session | `deskew::page_scan_image(view: &DocumentView, page_index: usize) -> Result<Option<usize>, EditError>`; `deskew::detect_image_skew(view: &DocumentView, page_index: usize, object_index: usize) -> Result<Option<deskew::SkewEstimate>, EditError>` | `Pass 563.0` (G171). Free functions, read-only: measure on a worker thread from any view, then commit with `deskew_image`. Same angle and confidence as the session methods. Object indices are `decompose_page(view, page, Matrix::IDENTITY)`'s; on `EditSession::view()` they are `page_objects`' own, and edits in the session are seen. The edit refusals (`DocumentEncrypted`, `CertificationForbidsChange`, `ObjectCreationWouldExposeHiddenObjects`) are not applied; every other error is as the session method. |
| Straighten a scan | `deskew_image(&mut self, page_index: usize, object_index: usize, angle_degrees: f64) -> Result<ImageDeskew, EditError>` | `Pass 557.0` (G165). Rotates the samples `angle_degrees` clockwise as displayed about the image centre — pass the angle `detect_image_skew` measured. The result is a **new** image XObject, same size, colour space, `/Decode` and bit depth, encoded as `DeskewEncoding::SameFamily` (below), drawn by a `Do` that replaces this placement's own; the CTM is unchanged, so the image stays where it was. Bilinear resampling at 8+ bits; nearest neighbour for 1/2/4-bit and `/Indexed`. Uncovered corners take the image's border-mode value (the paper tint), not white. Other placements of the old XObject keep drawing it; when none do (the page's own `/Resources /XObject` is its only reference, each indirect link on the way is referenced once, and the page places no form), the old XObject is unbound and **deleted** in the same undo entry, so a save does not carry it. `ImageDeskew { image_id, resource_name, replaced, replaced_dropped, angle_degrees, old_stream_bytes, new_stream_bytes, notes }` (`#[non_exhaustive]`); `notes[0]` discloses the resample (rule 4), and a JPEG re-encode adds a note naming its quality (lossy). One undo entry, `CommandKind::DeskewImage`. Errors: `DeskewUnsupported { reason }` (new) for an inline image, `/SMask` or `/Mask` (would no longer line up), embedded or preblended alpha, undecodable samples, a non-finite angle, one beyond ±15°, or one below `MIN_DESKEW_DEGREES` (0.01); `ReplaceImageOnOther` for a path, text or form; `VectorEditError::ObjectOutOfRange`, `PageOutOfRange`, `VectorEditNoContents`, `DocumentEncrypted`, `CertificationForbidsChange`, `ObjectCreationWouldExposeHiddenObjects`, `ObjectNumbersExhausted`. CLI: `pdfcer deskew IN [--pages all] [--object I] [--angle DEG] [--min-angle 0.05] [--min-confidence 0.2] [--encoding same-family|flate|dct] [--quality 90] [-o OUT]`; without `-o` a dry run. Per page `page N object I: skew=±D confidence=C: corrected image_obj= replaced=[ (deleted)] stream_bytes=A->B` or `: skipped (…)`; a page's own scan that cannot be deskewed is skipped, a named `--object` is refused (exit 9). |
| Straighten a scan, choosing its encoding | `deskew_image_with(&mut self, page_index: usize, object_index: usize, angle_degrees: f64, encoding: DeskewEncoding) -> Result<ImageDeskew, EditError>` | X101. `deskew_image` is this with `SameFamily`. `DeskewEncoding` (`#[non_exhaustive]`, `Copy`, `Default`): `SameFamily` (default) — a `DCTDecode` source is re-encoded `DCTDecode` (baseline, optimised Huffman, chroma as the samples allow) at the IJG quality its quantisation tables imply, or 90 when they do not match a scaled standard table or `DCTDecode` is not its only filter; a 1-bit, 1-component `CCITTFaxDecode` or `JBIG2Decode` source becomes CCITT Group 4 (`/K -1`, whichever `/BlackIs1` polarity is smaller); anything else `Flate`. `Flate` — zlib level 9, PNG-predicted (`/DecodeParms /Predictor 15`) only when that is smaller than plain Flate, so never larger than it; lossless, bit depth kept. `Dct { quality }` — `DCTDecode` at `quality` clamped 1–100; an image JPEG cannot hold (not 8-bit, not 1 or 3 components, `/Indexed`, or an image mask) is written `Flate` with a note `… written FlateDecode, not DCTDecode: <why>`. Errors as `deskew_image`. CLI: `pdfcer deskew --encoding` / `--quality`. |
| Enlarge a placed picture | `upscale_image(&mut self, page_index: usize, object_index: usize, upscale: ocr::upscale::Upscale) -> Result<ImageUpscale, EditError>` | G198. The twin of `deskew_image`: the samples are resampled by `upscale`'s factor (above 1, at most 4) and kernel (`Bicubic`/`Lanczos`), every colour channel, into a **new** image XObject in the source's codec family (`DeskewEncoding::SameFamily`, as `deskew_image_with`) with the same colour space, `/Decode` and bit depth; `/Width` and `/Height` grow, the CTM is unchanged, so the picture keeps its place and size on the page. Each output sample is rounded and clamped to the sample range — at 1 bit a threshold at one half, so a bilevel scan stays bilevel; `/Indexed` images copy the nearest sample. Other placements of the old XObject keep drawing it; when none do it is deleted in the same undo entry, as `deskew_image`. `ImageUpscale { image_id, resource_name, replaced, replaced_dropped, old_size, new_size, old_stream_bytes, new_stream_bytes, notes }` (`#[non_exhaustive]`; sizes are `(width, height)` in samples); `notes[0]` discloses the interpolation (rule 4). One undo entry, `CommandKind::UpscaleImage` (new); fold a page run with `coalesce_last_same(n, CommandKind::UpscaleImage)`. Errors: `ImageUpscaleUnsupported { reason }` (new) for a factor of 1, a result over `ocr::upscale::MAX_OUTPUT_PIXELS` (2^27), and everything `deskew_image` refuses as `DeskewUnsupported` (inline, `/SMask` or `/Mask`, embedded alpha, undecodable); `ReplaceImageOnOther` for a path, text or form; otherwise as `deskew_image`. CLI: `pdfcer upscale-images IN [--pages all] [--object I] [--factor 2] [--filter bicubic|lanczos] [-o OUT | --in-place]`; without `-o` a dry run. Per page `page N object I: WxH -> W2xH2: enlarged image_obj= replaced= stream_bytes=A->B` or `: skipped (…)`; a page's own scan that cannot be enlarged is skipped, a named `--object` is refused (exit 9). |

#### ★ The pure preview trio on `NewImage` — call these, do not re-derive them

`&self`, no session, no side effects. The same relationship
`preview_group_scale` (§1.22) has to `set_group_scale`: **a front end drawing
a preview must show the number the edit will produce.**

| I want to preview… | Call | Returns |
|---|---|---|
| where the picture lands | `placed_rect(&self) -> Rect` | `rect` under `Stretch`; the largest centred same-aspect sub-rectangle under `Contain`. |
| the resolution it implies | `effective_dpi(&self) -> (f64, f64)` | Image pixels per **inch of page**, per axis. `0.0` on a degenerate axis — never `inf`. |
| whether that is soft | `below_screen_resolution(&self) -> bool` | `true` below 72 dpi on either axis. |

★★ **`add_image` computes `ImageAuthorDisclosures::effective_dpi` and
`below_screen_resolution` BY CALLING these**, and that — not the arithmetic —
is the property that matters. The `pdfcer-gui` session asked for the pair on
2026-08-19 and was explicit: *"If that is awkward for how the outcome is
assembled, I would rather have nothing than have two implementations."*

A preview a shell trusts and an outcome that disagrees with it is the defect
of §1.6 trap (b) — a pane reading `77.5°` while the `/AP` read `77.47 pt`,
from two independent derivations of one display value. Pinned by
`the_pure_dpi_preview_equals_what_the_outcome_reports`, which fails if the
two are ever separated again.

**Measure the PLACED rectangle, not the requested one.** Under `Contain`
they differ, and the resolution an operator gets is the one over the area the
picture actually covers. `effective_dpi` already does this; a shell
re-deriving from `spec.rect` would report a lower number than the truth.

**Not a refusal.** `below_screen_resolution` is a stated boundary with a
number beside it. A 12 dpi placement is a legitimate deliberate act; the
requester asked for the number *before* commit, not for something that stops
them.

#### Source formats and what they leave behind

`image_import::import` accepts **PNG, JPEG, BMP, TIFF, GIF and JPEG XL**
(`image_import::SUPPORTED_FORMATS`; `ImageFormat::Gif` is the new variant).
A GIF imports its **first frame** composited onto the logical screen, as
`/Indexed` 8-bit Flate; a Graphic Control Extension transparent index becomes
an `/SMask` clear at that index. A **JPEG XL** file (`ImageFormat::Jxl`,
`jxl` Cargo feature, on by default) imports frame 0 decoded to 8-bit
`/DeviceGray` or `/DeviceRGB` Flate, alpha to `/SMask`, with
`recompressed: SourceCodecNotReusable` (ISO 32000 has no JPEG XL filter, so
pdfcer never writes `/JXLDecode`) and `colour_profile_dropped` when the
image is not sRGB; built without the feature, `sniff` declines it as
`UnsupportedFormat { format: "JPEG XL" }`. Everything else refuses by name.

**The import budget is the caller's** (decision 227): `import_with(data,
&ImportOptions::new().with_limits(limits))`, where `ImportOptions.limits:
DecodeLimits` (default `DecodeLimits::default()`, as `import` uses). An image
whose decoded samples × 2 (samples plus the re-encoded stream) exceed
`limits.memory_budget`, or whose pixel count exceeds `limits.max_pixels` when
set, is refused `TooLarge` before anything is allocated. A shell derives the
limits as for rendering (`pdfcer_host::decode_limits`); `ImportedImage::from_rgba8`
keeps the default budget. The CLI's `add-image` and `replace-image` take
`--max-image-memory`.

**Pixels already in memory** (a 3D render, a clipboard bitmap) skip the file
encoding: `ImportedImage::from_rgba8(width: u32, height: u32, rgba: &[u8]) ->
Result<ImportedImage, ImageImportError>` takes straight 8-bit RGBA, top-left
first. It gives the same `/DeviceRGB` samples and soft mask as
`import` of a PNG of those pixels, with the same notes (`AlphaSplit`,
`alpha_to_soft_mask`, the soft-mask version). Alpha that is 255 everywhere
gives `soft_mask: None` and default notes. `format` is `ImageFormat::Pixels`
(`name()` "pixels"; `sniff` never returns it). Refusals: `Empty`, `TooLarge`
(the decode ceilings), `BufferSize { width, height, expected, actual }` when
`rgba.len() != width × height × 4`. The result feeds every image verb,
`set_3d_poster` included.

Each import note a shell must disclose (rule 4) is carried onto
`ImageAuthorDisclosures`, so read the outcome, not the `ImportedImage`:

| Field | Meaning |
|---|---|
| `gif_frames_ignored: u32` | Later frames of an animated GIF, counted (a lower bound) and not placed. |
| `tiff_pages_ignored: u32` | Later pages of a multi-page TIFF, not placed. |
| `tiff_associated_alpha_unpremultiplied: bool` | Premultiplied colour was divided back to straight colour. |
| `tiff_white_is_zero_inverted: bool` | WhiteIsZero samples were inverted to DeviceGray. |
| `tiff_extra_samples_dropped: u32` | Extra channels of undeclared meaning were discarded. |
| `tiff_palette_assumed_8bit: bool` | A ColorMap stored 8-bit values in 16-bit fields and was read as such. |
| `bmp_pixel_offset_repaired: Option<(u32, u32)>` | A BMP pixel offset inside the headers, or at their end ahead of a colour table or masks, was replaced by the computed one, `(declared, used)`. |

All seven count toward `ImageAuthorDisclosures::any()`.

### 1.24a SVG drawings (2 session verbs, feature `svg-import`)

`Pass 445.0`, decision 186. Import first with the free function
`svg_import::import(&[u8]) -> Result<ImportedSvg, SvgImportError>` (SVG or
SVGZ; usvg parses, nothing is fetched), then place. Ceilings, refused by name
before any work: `MAX_INPUT_BYTES` 32 MiB, `MAX_DECOMPRESSED_BYTES` 64 MiB
(gzip bomb), `MAX_ELEMENT_DEPTH` 256 counting `use`/clip/mask/pattern
references, `MAX_CONTENT_BYTES` 64 MiB. `ImportedSvg::size_px()` is the
viewport; `natural_size_pt()` is that at 96 px/in (×0.75).

| I want to… | Call | Returns |
|---|---|---|
| Draw an SVG as page content | `add_svg(&mut self, page_index: usize, rect: Rect, svg: &ImportedSvg) -> Result<PlacedSvg, EditError>` | Form XObject (`/BBox [0 0 w h]` in SVG px) of path, shading-pattern and tiling-pattern operators, plus any embedded rasters as image XObjects; a `q sx 0 0 sy llx lly cm /Name Do Q` stream appended to the page. ONE undo entry, `CommandKind::AddSvg`. Additive. |
| Draw an SVG as page content on a layer | `add_svg_on_layer(&mut self, page_index: usize, rect: Rect, svg: &ImportedSvg, layer: Option<ObjId>) -> Result<PlacedSvg, EditError>` | `Pass 509.0`. `add_svg` with the appended stream wrapped whole in `/OC /name BDC … EMC` (§8.11.3.2), by the same mechanism as `paste_objects_on_layer`. `None` is exactly `add_svg`, byte for byte. With a layer the add and the placement are ONE undo entry. Refusals: `LayerNotFound` before any write when the group is not in `/OCProperties /OCGs`; otherwise those of `add_svg`. CLI: `add-svg --layer NAME` / `--layer-id N` without `--stamp`. |
| Place an SVG as a stamp | `add_svg_stamp(&mut self, page_index: usize, rect: Rect, svg: &ImportedSvg, options: &MarkupOptions) -> Result<PlacedSvg, EditError>` | `/Stamp` annotation, `/AP /N` = the drawing's form, `/F 4` (Print), no `/Name`. ONE undo entry, `CommandKind::AddAnnotation { kind: Stamp }`. Annotation-level certification gate (`/P 2` permits it). `options` supplies `/CA`, the note's `/Contents` `/T` `/M` and the layer exactly as on `add_image_stamp`; `options.validate()` refuses first (`MarkupOpacityOutOfRange` etc.). |

`PlacedSvg` (`#[non_exhaustive]`): `form_id`, `content_id` (page route) or
`annot_id` (stamp route), `rect` (normalised), `scale_x`/`scale_y` (points
per SVG px), `distorted` (the two differ), `objects_written`, `notes`.

**Both verbs STRETCH the drawing to `rect`.** Fitting is the shell's job:
`pdfcer add-svg` defaults to contain (largest same-aspect rectangle,
centred), with `--stretch` and `--natural` (`natural_size_pt` at the
rectangle's lower-left).

★ **What the UI must disclose** is `PlacedSvg::notes` (`SvgImportNotes`):
`skipped` — filters, text (not converted to paths), external images (never
fetched), and others by `SvgFeature`; `approximated` — e.g. a luminance
mask, a gradient whose spread needed more than 64 periods (drawn as pad).
`notes.summary()` is the one-line form. A skipped filter leaves the element
drawn WITHOUT the filter, not omitted.

**Traps.**

1. Errors are those of `add_image` (`ImageRectDegenerate` for a zero, negative
   or NaN rectangle; `DocumentEncrypted`; certification;
   `ObjectCreationWouldExposeHiddenObjects`; `PageOutOfRange`;
   `ObjectNumbersExhausted`).
2. Without the `svg-import` feature neither `svg_import` nor these verbs
   exist; the CLI's `add-svg` then refuses by name (exit 9).

### 1.24b EMF pictures (2 session verbs)

`Pass 446.0`. Import first with the free function
`emf_import::import(&[u8]) -> Result<ImportedEmf, EmfImportError>` ([MS-EMF];
no dependency, no feature), then place. Ceilings, refused by name before any
work: `MAX_INPUT_BYTES` 64 MiB, `MAX_RECORDS` 1,000,000, `MAX_POINTS`
8,000,000 summed over poly records, `MAX_BITMAP_PIXELS` 64 Mi per bitmap,
`MAX_SAVE_DEPTH` 1024 nested `EMR_SAVEDC`, `MAX_CONTENT_BYTES` 128 MiB.
`ImportedEmf::natural_size_pt()` is the header's picture frame (0.01 mm,
inclusive) in points; `record_count()`, `image_count()`, `notes()`.

Refusals (`EmfImportError`): `NotEmf`, `Corrupt { detail }` (record framing),
`EmfPlusOnly` (an EMF+ header without the dual flag — nothing is placed),
`EmptyFrame`, and one variant per ceiling (`TooLarge`, `TooManyRecords`,
`TooManyPoints`, `BitmapTooLarge`, `SaveDepth`, `TooComplex`, each carrying
`limit`). A **dual** EMF+/EMF file imports
from its EMF records with `notes.emf_plus_ignored = true`.

| I want to… | Call | Returns |
|---|---|---|
| Draw an EMF as page content | `add_emf(&mut self, page_index: usize, rect: Rect, emf: &ImportedEmf) -> Result<PlacedEmf, EditError>` | Form XObject (`/BBox [0 0 w h]` in points) of path, text and image operators, Flate-compressed; bitmaps as image XObjects, text in inline standard-14 `/WinAnsiEncoding` fonts; a `q sx 0 0 sy llx lly cm /Name Do Q` stream appended to the page. ONE undo entry, `CommandKind::AddEmf`. Additive. |
| Draw an EMF as page content on a layer | `add_emf_on_layer(&mut self, page_index: usize, rect: Rect, emf: &ImportedEmf, layer: Option<ObjId>) -> Result<PlacedEmf, EditError>` | `Pass 509.0`. `add_emf` with the appended stream wrapped whole in `/OC /name BDC … EMC` (§8.11.3.2), by the same mechanism as `paste_objects_on_layer`. `None` is exactly `add_emf`, byte for byte. With a layer the add and the placement are ONE undo entry. Refusals: `LayerNotFound` before any write when the group is not in `/OCProperties /OCGs`; otherwise those of `add_emf`. CLI: `add-emf --layer NAME` / `--layer-id N` without `--stamp`. |
| Place an EMF as a stamp | `add_emf_stamp(&mut self, page_index: usize, rect: Rect, emf: &ImportedEmf, options: &MarkupOptions) -> Result<PlacedEmf, EditError>` | `/Stamp` annotation, `/AP /N` = the picture's form, `/F 4` (Print). ONE undo entry, `CommandKind::AddAnnotation { kind: Stamp }`. `options` supplies `/CA`, the note's `/Contents` `/T` `/M` and the layer exactly as on `add_image_stamp`; `options.validate()` refuses first (`MarkupOpacityOutOfRange` etc.). |

`PlacedEmf` (`#[non_exhaustive]`): `form_id`, `content_id` (page route) or
`annot_id` (stamp route), `rect` (normalised), `scale_x`/`scale_y` (`rect`
size over the natural size), `distorted` (the two differ), `objects_written`,
`notes`; `summary()` is one line.

**Both verbs STRETCH the picture to `rect`.** `pdfcer add-emf` defaults to
contain, with `--stretch` and `--natural`, exactly as `add-svg`.

What is drawn exactly: lines, polylines, polygons, poly-polygons, Béziers
(32- and 16-bit forms), rectangles, ellipses, rounded rectangles, path
brackets (fill, stroke, both, clip), cosmetic and geometric pens (width,
caps, joins, miter limit, `PS_USERSTYLE` dashes), solid brushes, stock
objects, `SAVEDC`/`RESTOREDC`, world transforms, every map mode with window
and viewport, polyfill mode, intersect/exclude/path/region clips, SRCCOPY
bitmaps (`STRETCHDIBITS`, `BITBLT`, `STRETCHBLT`, `ALPHABLEND` with
per-pixel alpha as a soft mask), and `EXTTEXTOUTW` as real text placed by its
`Dx` advances.

★ **What the UI must disclose** is `PlacedEmf::notes` (`EmfImportNotes`):
`skipped` — every record or feature not drawn, counted by name (`EMR_ARC`,
`EMR_GRADIENTFILL`, a blit with a ROP other than SRCCOPY, pattern brushes,
glyph-index text, `RGN_OR`/`RGN_XOR` clips…); `approximated` — drawn, but
not as GDI would (hatched pens and brushes drawn solid, `EMR_SETROP2` mix
modes drawn as copy, stock dash styles, `EMR_WIDENPATH`, text without `Dx`,
top/bottom text alignment, cell-height fonts, constant alpha drawn opaque); `fonts_substituted` — each EMF face and the standard-14 face
drawn instead; `characters_replaced` — characters outside WinAnsi;
`emf_plus_ignored`.

**Traps.**

1. Errors are those of `add_image` (`ImageRectDegenerate`,
   `DocumentEncrypted`, certification, `ObjectCreationWouldExposeHiddenObjects`,
   `PageOutOfRange`, `ObjectNumbersExhausted`).
2. Text is never embedded-font text: the EMF names a face it does not carry,
   so the substitute is always disclosed, never silent.

### 1.25 Outcome structs — field reference

Grep target for "what does this return actually contain".

| Struct | Public fields |
|---|---|
| `FieldAuthorOutcome` | `field_id: ObjId`, `merged: bool`, `disclosures: FieldAuthorDisclosures` |
| `DeleteOutcome` | `pages_removed`, `objects_freed`, `dangling: DanglingReport`, `separations: SeparationImpact`, `signature: SignatureImpact` |
| `ResetPreviewRow` | `field: String`, `current: String`, `target: String`, `would_remove: bool`, `would_change: bool`, `ineligible: Option<ResetIneligible>` |
| `ResetOutcome` | `fields_reset`, `values_defaulted`, `values_removed`, `widgets_updated`, `skipped_pushbuttons`, `skipped_signatures`, `skipped_read_only`, **`layout: LayoutDisclosure`** |
| `LayoutDisclosure` | `applied_autosize: Option<f64>`, `applied_autosize_bound`, `da_colour_unmodelled`, `unencodable_chars`, **`display: DisplayCounts`** — what a text/choice appearance redrawn **as a side effect** decided (rule 4). Carried as `layout` by `ResetOutcome`, `FieldEditOutcome`, `WidgetEditOutcome` and `WidgetRotation`; all default when nothing text-shaped was redrawn. **Show it** as `RegenOutcome`'s same fields. Those four outcomes no longer derive `Eq` (a float). |
| `FillOutcome` | `field_id`, `widgets_updated`, `applied_autosize: Option<f64>`, `unencodable_chars`, **`xfa_may_disagree: bool`**, **`xfa: XfaSync`** (not `Copy`), `top_index: Option<i64>`, **`password_value_withheld: bool`**, **`exceeds_max_len: Option<i64>`** |
| `RegenOutcome` | `regenerated`, `need_appearances_cleared`, `applied_autosize`, `unencodable_chars`, **`display: DisplayCounts`** |
| `pdfcer_forms::field_display::DisplayCounts` | `#[non_exhaustive]`, `Copy`. `formatted` (fields drawn with a recognised `AF*_Format` helper's output; `/V` is never changed), `unformatted` (fields whose format action is not reproduced, so `/V` is drawn as stored — **report it**), `list_indices_ignored` (list-box `/TI`/`/I` entries naming no option), `rich_text` (fields drawn from `/RV`), `rich_markup_ignored`, `rich_fonts_substituted`, `rich_unreadable` (an `/RV` that did not parse, drawn plain). CLI `regenerate-appearances` prints the non-zero ones. |
| `ImportOutcome` | `applied`, `skipped`, `password_values_withheld` |
| `WidgetMove` | `from: Rect`, `to: Rect`, `siblings_left_behind: usize` |
| `AnnotsReorder` | `entries`, `moved`, `non_widgets_moved`, `pinned`, `tabs: PageTabs`, `array_copied`, `trap_net_pinned`, `annot_states_permuted`, `goto_e_targets_reindexed` — `Pass 237.0`, §1.15 |
| `AnnotationDeletion` | `subtype: String`, `route: AnnotationDeletionRoute`, `popup_removed`, `parent_popup_cleared`, `replies_orphaned`, `group_members_promoted`, **`appearance_streams_removed`** |
| `FieldDeletion` | `widgets_removed`, `field_removed`, `selection_cleared`, `emptied_parents` |
| `TextMatch` | `page_index`, `quad: Quad`, `text: String` |
| `FieldGroupDeletion` | `group_name`, `terminals: Vec<String>`, `widgets_removed`, `nodes_removed`, `nodes: Vec<String>` |
| `FieldRename` | `from`, `to`, **`descendants_renamed: usize`** |
| `FlattenOutcome` | `fields_flattened`, `widgets_burned`, `pages_touched` |
| `ImageAuthorOutcome` | `image_id`, `soft_mask_id: Option<ObjId>`, `content_id`, `resource_name: Vec<u8>`, `placed_rect: Rect`, `disclosures` |
| `SaveReport` | `bytes_written`, `bytes_appended`, `objects_written`, `objects_verbatim`, `objects_reserialized`, `byte_identical`, `delinearized`, `promoted: Vec<ObjId>`, `objects_deleted`, `keyless: Option<KeylessSave>` (`locked_carried`, `locked_removed`, `unencrypted_attachments: Vec<ObjId>`) |

---

### 1.26 Form-field clipboard (4) — `Pass 167.0`, `Pass 587.0`

Copy a field, carry it out of the process, plant it somewhere else. Added
2026-08-29 for the two paste chords the operator ruled on: **`Ctrl+V`** = a
new independent field, **`Ctrl+Shift+V`** = another widget of the same field.

| I want to… | Call | Returns |
|---|---|---|
| Copy a field onto the clipboard | `copy_field(&self, fqn: &str) -> Result<FieldClip, EditError>` | `&self` — allocates nothing, stages nothing, commits nothing. |
| Plant a copied field | `paste_field(&mut self, clip: &FieldClip, page_index: usize, rect: Rect, policy: &FieldPastePolicy) -> Result<FieldPasteOutcome, EditError>` | **ONE undo entry**, however many objects arrive. |

Types live in **`pdfcer_forms::formclip`**, not `edit`: `FieldClip`,
`FieldClipWidget`, `FieldPastePolicy`, `PasteTooltip`, `FieldPasteOutcome`.

#### What a clip carries

The field and widget dictionaries **whole**, minus a short denylist of keys
that name the source document (clone-then-patch, decision 228): any key pdfcer
does not know — a producer's private key, a future standard key — travels.
Plus the **owned closure** of every object those reach (appearance streams,
JavaScript streams, action dictionaries), plus the **`/AcroForm /DR /Font`
entry the field's `/DA` names**.

★ **That last one is the point of the type.** §12.7.3.3 makes the `/DA`'s font
resolvable in `/DR /Font`. A field carrying `/TB 14 Tf 0 0 1 rg` into a
document with no `/TB` renders correctly *here* — its `/AP` has its own
resources — and re-renders wrong in every viewer that regenerates from `/DA`.
The clip carries the font; the paste installs it, and **renames it plus
rewrites the `/DA`** when the destination already uses that name for a
different font. A widget's own `/DA` can name a different font from its
field's; the clip carries **every** font any `/DA` on the field or its
widgets names (`carried_fonts()`), and both chords install each one a pasted
`/DA` uses. A fresh name never takes one the clip installs under its own
name; `FieldPasteOutcome::font_renames` maps each copied name to the one
installed.

**Inherited attributes are materialised.** A pasted field leaves its parent,
so whatever it inherited (§12.7.3.1 Table 220: `/FT /Ff /V /DV /DA /Q`,
`/MaxLen`, a button's `/Opt`; then the `/AcroForm` `/DA` and `/Q` defaults
for a text or choice field) is written onto the pasted field itself. A key
the field sets itself is never replaced. `FieldClip::inherited_keys()` names
them before the press; `FieldPasteOutcome::materialized_keys` names the ones
the paste wrote (a declined `/V` is not among them), and a disclosure says so.

**Never carried**, each for a stated reason: `/T` (identity — the policy
supplies it), `/Parent` and `/Kids` (the source's tree), `/P` (a page in
another document), `/NM` (§12.5.2 requires per-page uniqueness — a fresh one
is written). **Dropped and counted** in `FieldPasteOutcome::dropped_keys`:
`/StructParent` (an index into the *source's* parent tree), `/Popup` and
`/IRT` (source annotations); a disclosure names them.

**Actions bound to the source are left out and counted** (`X124`). An action
naming a source object by reference means nothing in another document, and
carrying it would carry what it names (a go-to-page button would bring the
whole page tree). Left out: a `GoTo` whose `/D` starts with a page reference
(§12.6.4.2), and every `Thread`, `GoTo3DView`, `Rendition`, `Movie`,
`RichMediaExecute`, `SetOCGState` and `GoToDp`. In a `/Next` chain or action
array the actions **before** the first such one travel; it and every action
after it do not. A `/AA` trigger left with nothing goes, and so does an
emptied `/AA`. A named destination, a `GoToR`, a `URI` and every script
travel unchanged; a `GoTo`'s PDF 2.0 `/SD` (a source structure element) is
dropped and its `/D` kept. `SubmitForm`/`ResetForm` `/Fields` and `Hide` `/T`
entries given **by reference** become the field's fully qualified name (a
text string, UTF-16BE outside PDFDocEncoding); an include list (or hide
target) left naming no field drops the action, because an empty include list
means every field (§12.7.5.2); an exclude list (`/Flags` bit 1) may end
empty. A `/Next` cycle is cut at its back edge (§12.6.2 runs an action
once). `FieldClip::dropped_actions()` counts before the press,
`FieldPasteOutcome::dropped_actions` after, and the paste discloses the count
by source field name.

#### `FieldClip` — what a paste UI may ask, before the press

| Accessor | Answers |
|---|---|
| `source_name() -> &str` | What it was called. **Seed a rename box with this; it is not the name the paste will use.** |
| `field_type() -> Option<FieldType>` | `None` ⇒ the source had no `/FT`; `paste_field` refuses with `FieldClipUntyped`. |
| `button_kind() -> Option<ButtonKind>` | Decisive: a check box and a radio group are both `/FT /Btn`. |
| `widget_count() -> usize` | **> 1 ⇒ the paste ignores your rectangle's SIZE** (see below). |
| `widgets() -> &[FieldClipWidget]` | Each with `rect()` and `has_appearance()`. |
| `carries_actions() -> bool` | ★ **Ask before the press.** A carried calculation and a dropped one are both invisible afterwards. |
| `carries_calculation() -> bool` | The subset that obliges `/AcroForm /CO` (§12.7.2 Table 218). |
| `carries_value() -> bool` | Whether `copy_value: true` would do anything. |
| `tooltip() -> Option<&[u8]>` | `PasteTooltip::Carry` is only meaningful when this is `Some`. |
| `carried_font() -> Option<&[u8]>` | The `/DR` resource name the field's own `/DA` names, when it travels. |
| `carried_fonts() -> Vec<&[u8]>` | Every `/DR` resource name travelling with it: the field's, then any other a widget's `/DA` names. |
| `inherited_keys() -> &[String]` | The Table 220 attributes the field inherited and the paste will write onto it, in walk order. |
| `bbox() -> Option<Rect>` | The union of the source widgets' rectangles — for a paste-preview outline. |
| `dropped_actions() -> usize` | Actions the copy left out because they named a source object (above), over the field and every widget. **Warn before the press**: a button that does less looks the same. |
| `object_count() -> usize` | Size of the owned closure. |
| `to_bytes() / from_bytes` | **Everything survives the round trip.** Magic `PDFCEFLD…`, format version 4; refuses any other version, older included. (`ObjectClip` is total too as of `Pass 169.0`; it was not when this row was written.) |

#### `FieldPastePolicy` — the two chords, and their refusals

```rust
FieldPastePolicy::NewField {
    name: String,            // FQN; a period creates grouping ancestors (§12.7.3.2)
    tooltip: PasteTooltip,   // Undecided | Carry | Text(String) | Declined
    copy_value: bool,        // default OFF — a value is CONTENT
    copy_actions: bool,      // default OFF — an action is BEHAVIOUR
}
FieldPastePolicy::AdditionalWidget { existing: String }
```

| policy | wants the name to be | refuses with |
|---|---|---|
| `NewField` | vacant | `EditError::FieldNameTaken` — **never auto-suffixed** |
| `AdditionalWidget` | an existing terminal of a matching type | `EditError::FieldNotFound`, or a `FieldAuthoring` type collision |

★ **Neither ever falls back to the other, and a shell must not paper over
that.** The operator pressed a different key on purpose. A `Ctrl+Shift+V` that
quietly became a `Ctrl+V` produces an independent field where a linked one was
asked for — a difference nothing on screen shows until somebody types in one
and the other does not follow.

★ **`AdditionalWidget` is the HIGH-FIDELITY route**, which is the
counter-intuitive part. It does not touch the field object at all: `/DA`,
`/Q`, `/V`, `/DV`, `/Ff` and `/AA` are the original's *exactly*, because
§12.7.3.2 makes it the same field. `NewField` is the lossy one.

#### `PasteTooltip` — R105, with a fourth answer

`Undecided` is **refused** (`EditError::TooltipDecisionRequired`), same as at
creation. `Carry` is the answer creation does not have: reuse the source's
`/TU`, which is legitimate because you are copying your own field — and it is
**disclosed**, because two fields announcing themselves identically to a
screen reader is invisible to a sighted operator.

#### Multi-widget fields

A radio group is one field with N widgets, each carrying its export value as
its `/AP /N` on-state name. The clip carries **all of them**, and the paste:

- **one widget** → your `rect` verbatim;
- **more than one** → the group is **translated** so widget 0's lower-left
  lands on `rect`'s lower-left; every widget keeps its own size and its offset
  from widget 0. **Your rect's size is ignored**, and that is disclosed.

`AdditionalWidget` places **one** widget even from a multi-widget clip, and
says so: adding all of them would give one field several views with duplicate
export values, i.e. radio buttons that select together.
A single radio widget whose state a member already exports takes a fresh one
(`radio_on_state` below); `EditError::RadioExportValueTaken` refuses it only in
a group with an `/Opt` array.

#### `FieldPasteOutcome`

`field_id: ObjId`, `widget_ids: Vec<ObjId>`, `merged: bool`,
`created: bool`, `disclosures: Vec<String>`, `radio_on_state: Option<String>`,
`materialized_keys: Vec<String>` (inherited keys written onto the field),
`dropped_keys: BTreeMap<String, u64>` (source-bound keys dropped, with counts),
`dropped_actions: usize` (actions left out as bound to the source: the clip's
total for `NewField`, the planted widget's for `AdditionalWidget`, `0` when
`copy_actions` is off),
`font_renames: BTreeMap<String, String>` (copied `/DR` font name → the name
it was installed under, for each name the destination bound to a different
font; every pasted `/DA` naming it was rewritten).

`radio_on_state` (`Pass 581.0`, `G187`) is set only for an `AdditionalWidget`
paste into a radio group: the new member's on-state. When the copied state was
already a member's, it is the fresh name pdfcer chose (`A` → `A1`) and the
copied `/AP` `/N`, `/D`, `/R` keys were renamed to it — so the pasted button no
longer turns on together with its source. A group with an `/Opt` array still
refuses with `RadioExportValueTaken` (the index is positional).

`created` is the one fact a shell needs to phrase its own confirmation
correctly — *"a new field"* and *"another copy of the same field"* are
different sentences.

★ **`disclosures` is `Vec<String>`, not a struct of booleans like
`FieldAuthorDisclosures`, and that is deliberate.** Creation's surprises are a
closed set because pdfcer chose every value. A paste's are not: what could be
dropped, renamed, translated or degraded depends on the document the clip came
from. **Surface all of them, off-canvas** (`CLAUDE.md` rule 4 as narrowed by
decision 059 — the pasted field renders exactly as a saved-and-reopened one
will, with nothing drawn on the page to mark it as pdfcer's guess). They cover:
a dropped value, dropped actions, a carried calculation and its `/CO` entry, a
renamed font resource, an ignored rectangle size, the `/Annots` tab-order
position (R104), a dropped structure-tree link on a tagged document, a reused
accessibility name, and a signature value that could not travel.

#### Refusals at the COPY

Both are conditions of the source, refused early so the operator learns before
spending a placement gesture:

- `EditError::FieldHasNoWidget` — a value-only terminal field (legal under
  Table 220) has nothing to place at a rectangle.
- `EditError::SignedFieldNotCopyable` — a signature's `/V` is a byte-range
  assertion about the document it was made in (§12.7.4.5). What *could*
  travel is the widget's baked *"signed by"* artwork, into a file nobody
  signed. **An UNSIGNED `/Sig` field copies normally**, which is the useful
  half — it is how a signature block reaches the next drawing.

#### CLI

`copy-field --name <FQN> -o <clip>`, `inspect-field-clip <clip>`, and
`paste-field --clip <clip> --page N --rect … (--as-new <NAME> | --as-widget-of
<NAME>)`. Disclosures go to **stderr**, the parseable summary to stdout.
`copy-field` prints `fonts=Helv,Cour` and `inherited=FT,Ff,…` (`-` when
none) and `actions_dropped=N`; `paste-field` prints `materialized=…`,
`dropped=StructParent:1,…`, `actions_dropped=N` and
`font_renames=Cour>Cour_1,…`; `paste-fields` prints the four as sums.

#### Several fields at once — `Pass 587.0` (`G193`)

| I want to… | Call | Returns |
|---|---|---|
| Copy a selection of fields | `copy_fields(&self, fqns: &[&str]) -> Result<FieldClipSet, EditError>` | `&self`. A name given twice is copied once; order is first appearance. |
| Paste the selection | `paste_fields(&mut self, set: &FieldClipSet, page_index: usize, origin: (f64, f64), policy: &FieldSetPastePolicy) -> Result<FieldSetPasteOutcome, EditError>` | **ONE undo entry**, all or nothing. |
| Paste each member at its own page and offset (`G340`) | `paste_fields_each(&mut self, set: &FieldClipSet, placements: &[(usize, (f64, f64))], policy: &FieldSetPastePolicy) -> Result<FieldSetPasteOutcome, EditError>` | Same as `paste_fields`: **ONE undo entry**, all or nothing, one shared closure. |

Types (all in `pdfcer_forms::formclip`, all `#[non_exhaustive]`):

- `FieldClipSet` — `len`, `is_empty`, `source_names() -> Vec<&str>`,
  `widget_count`, `object_count`, `bbox() -> Option<Rect>` (union of every
  widget rect), `to_bytes`, `from_bytes`. Magic `FIELD_CLIP_SET_MAGIC`
  (`PDFCEFST`), distinct from a single `FieldClip`'s: either reader refuses the
  other's payload with `ClipError::NotAClip`. The members share **one**
  object closure, so a font, appearance or script two fields use is carried,
  and pasted, once. Ceiling `MAX_CLIP_SET_FIELDS` (= `MAX_UNDO_DEPTH`, 256);
  more is `ClipError::ClipTooLarge`.
- `FieldSetPastePolicy::NewFields { names: Option<Vec<String>>, naming: FieldCopyNaming, tooltip: PasteTooltip, copy_value, copy_actions }`
  — one new field per member. **`names: Some`** (`G315`) gives each copy's
  fully-qualified name, one per member in copy order: a wrong count refuses
  `EditError::PasteNamesCount { fields, names }`, a name taken in the document
  or repeated in the list refuses `FieldNameTaken`; nothing is written and no
  rename is disclosed. **`names: None`**: the source name when free, else
  `naming.free_name(base, taken)`, checked against the document's terminals and
  grouping nodes and the batch itself; every rename is disclosed.
  `FieldCopyNaming` (`#[non_exhaustive]`, `Default`): `ContinueNumber`
  (default — continue a trailing number keeping its width, `Text1` → `Text2`,
  `Rev2000` → `Rev2001`, `Item09` → `Item10`, else append from 2, `Drawn By` →
  `Drawn By2`) or `Underscore` (`Text1` → `Text1_2`). `free_name` is `pub`, so a
  single-field paste can name its copy by the same rule. CLI: `--name NAME`
  repeated per field, `--underscore-names`.
  With `copy_actions`, a calculate script (`/AA /C /JS`) naming another member
  as a quoted literal (`"Qty"`, `'Qty'`) is re-pointed at that member's copy,
  disclosed. Other actions' scripts, and names outside the batch, are left
  alone. Each pasted calculation is appended to `/AcroForm /CO` as
  `paste_field` does, in clip order (disclosed).
- `FieldSetPastePolicy::AdditionalWidgets` — every copied widget becomes a
  widget of the field with its source name **here**. Radio members commit in
  order, so each claims an on-state neither the group nor the batch already
  uses (`FieldPasteOutcome::radio_on_state`).
- `FieldSetPasteOutcome { fields: Vec<FieldPasteOutcome>, names: Vec<String>, disclosures: Vec<String> }`
  — `fields` is one entry per paste step (per member for `NewFields`, per
  widget for `AdditionalWidgets`), each with its `disclosures` emptied into the
  set-level list; `names` is one per member, in clip order. Show every
  disclosure off-canvas; each sentence appears once.

**Placement.** Everything is translated by `origin − bbox().ll`, so the
selection's lower-left lands on `origin` and every field keeps its size and its
distance from the others. A `/DR` font several members' `/DA` name is installed
once, under one name.

**Per-member placement** (`paste_fields_each`). `placements[i]` is `(page_index,
(dx, dy))` for member `i` in copy order: that member's widgets are translated
by `(dx, dy)` from where they were copied and land on `page_index`. Under
`AdditionalWidgets` every widget of a member follows that member's placement.
The set's closure is still imported once, so a font or appearance two members
share is installed once however many pages they land on. A count other than
`set.len()` refuses `EditError::PastePlacementsCount { fields, placements }`; a
page out of range refuses `PageOutOfRange`; either way nothing is written.
`paste_fields` is `paste_fields_each` with one shared placement.

**Refusals.** `copy_fields`: anything `copy_field` refuses, for the first field
that fails, plus `Clip(ClipTooLarge)`. `paste_fields`: anything `paste_field`
refuses for the first refusing member — nothing is written and the undo stack
is unchanged — plus `SelectionTooLargeForOneUndo` past `MAX_UNDO_DEPTH` steps.
An empty set pastes nothing.

**CLI.** `copy-fields IN --name A --name B … -o SET` and `paste-fields IN --clip
SET (--page N --at X,Y | --place P:DX,DY …) (--as-new (--carry-tooltip | --no-tooltip)
[--copy-value] [--copy-actions] | --as-widgets) -o OUT [--mode]
[--verify-undo]`. `--place` is given once per field in copy order (1-based
page, then the offset from where it was copied) and conflicts with
`--page`/`--at`; stdout then reports `place=1:10,-10;2:0,0` in place of
`page=… at=…`. stdout ends with one `name="…"` token per field.

### 1.27 Cut (3) — `Pass 168.0`

`cut_objects` and `cut_selection` are on `objects_mut()`, `copy_selection` on `objects()` (§1.10).

**Cut = copy, then remove, as ONE undo entry.** Before this Pass exactly one
class of thing in pdfcer had all three of cut/copy/paste — page content
objects. Copy had three entry points and cut had one, the objects-only one.

| I want to… | Call | Returns |
|---|---|---|
| Cut annotations | `cut_annotations(&mut self, page_index: usize, annotation_indices: &[usize]) -> Result<ObjectClip, EditError>` | The clip. |
| Cut content **and** annotations together | `cut_selection(&mut self, page_index, object_indices: &[usize], annotation_indices: &[usize]) -> Result<ObjectClip, EditError>` | The clip. The body the above wraps. |
| Cut a form field | `cut_field(&mut self, fqn: &str) -> Result<FieldCut, EditError>` | `FieldCut { clip: FieldClip, deletion: FieldDeletion }`. |

`cut_objects` (`Pass 120.x`) is unchanged and still content-only.

#### ★ Cut refuses where copy does not, and a shell must not paper over it

A **copy** of an annotation pdfcer does not model costs nothing: the original
stays on the page, the clip carries an `Unsupported` marker so the count is
honest, and the paste declines it by name.

A **cut** of the same annotation is a deletion wearing a clipboard's clothes —
the operator's next gesture is a paste that refuses, and by then the only copy
is gone. So it is refused **before anything is removed**:
`EditError::CutWouldNotSurvive { subtype }`.

Today that means a `/Link`, a `/Popup`, a sticky note, a text box, a stamp, a
`/Redact` mark and a `/Widget` all refuse the cut. **Do not offer Cut as
enabled and let it fail** — ask the clip first: copy the selection, look for
an `Unsupported` entry, and grey the control with the subtype named.

`EditError::SignedFieldNotCopyable` plays the same role for `cut_field`, and
matters more there: a cut that carried nothing would have deleted a signature.

#### One gesture, one undo entry — including across delegated verbs

`R168` says a verb offered on an N-target selection acts on the whole
selection or refuses. `R179`/`R49` say one gesture is one undo entry. A
multi-annotation cut has to satisfy both while `delete_annotation` routes ce
dimensions and redaction marks to verbs that commit for themselves.

It does, by folding the commands afterwards. Two consequences a consumer can
observe:

- **`undo_depth()` grows by exactly 1** however many things were cut. One
  press of undo restores all of them.
- **A selection larger than `MAX_UNDO_DEPTH` (256) is refused by name** —
  `EditError::SelectionTooLargeForOneUndo { targets, limit }` — *before*
  anything is deleted. A cut that silently became forty undo entries is worse
  than a cut that did not happen, because the operator finds out by pressing
  undo and watching a third of their work come back.

`CommandKind::CutSelection` labels the folded entry, including the
single-target case, so an undo control says *"undo cut"* rather than *"undo
delete"*. That is a promise about the clipboard, not a wording preference.

#### Order of operations

1. Copy. A selection that cannot be carried is refused with nothing deleted.
2. Refuse an unsupported annotation.
3. Resolve every annotation index to an object id **up front** — removing one
   re-indexes every later entry in `/Annots`.
4. Pre-flight every deletion (`annotation_deletion_preview`), so a locked or
   trap-net annotation half way down the selection refuses the gesture rather
   than aborting it half-applied.
5. Delete, then fold.

A cascade may take a later target with it (a markup annotation's `/Popup`
goes with it, §12.5.6.14). That id is skipped, not an error.

#### Three fixes that shipped with it

- **`copy_annotations` no longer requires the page to have content.** It used
  to open with a decomposition and refuse `VectorEditNoContents`, so an
  annotation on a blank sheet — a stamp-only cover page, a page of review
  comments — could not be copied at all. The decomposition now runs only when
  content objects were actually asked for.
- **The paste refusal names the copied subtype's own reason.** Both paste
  sites carried one hardcoded sentence about **widgets** — `/AcroForm`
  registration, field names, calculation order — printed whatever had been
  copied. A `/Link` was answered with an explanation of form-field renaming.
  One function now, so the two sites cannot drift, and the widget case points
  at `copy_field`/`paste_field`.
- **Removing a field prunes `/AcroForm /CO`.** §12.7.2 Table 218 makes `/CO`
  an array of references to field dictionaries; leaving one behind named an
  object that was gone. `list-fields` on a document whose only field had just
  been deleted reported `fields=0 calc_order=1`. A document with no `/CO` is
  not given one.

#### CLI

`object-copy --cut OUTPUT.pdf` now removes the **annotations** too — it used
to delete content objects only and still print `cut=1`. And it **refuses
`--cut` together with `--annotations`**, because `ObjectClip::to_bytes` does
not serialise annotations: the file the CLI would write cannot put them back,
so that cut would destroy them.

`copy-field --cut OUTPUT.pdf` is the field equivalent, reporting on stderr
what leaving cost (a cleared selection value, pruned grouping nodes).

### 1.28 Pages on the clipboard (3) — `Pass 171.0`

| I want to… | Call | Returns |
|---|---|---|
| Copy whole pages | `copy_pages(&self, indices: &[usize]) -> Result<PageClip, EditError>` | `&self` — commits nothing. |
| Cut whole pages | `cut_pages(&mut self, indices: &[usize]) -> Result<PageClip, EditError>` | **ONE undo entry.** |
| Paste whole pages | `paste_pages(&mut self, clip: &PageClip, position: InsertPosition) -> Result<InsertOutcome, EditError>` | `insert_pages`' full outcome. |

`PageClip` lives in **`pdfcer_pageops`**: `bytes`, `pages`,
`fields_dropped`, plus `to_bytes()`, `from_bytes(Vec<u8>)`, `len()` (pages),
`byte_len()`, `is_empty()`.

#### ★ The clip IS a PDF

`PageClip::bytes` is a real, openable document holding exactly the copied
pages — not a private payload. A shell can hand it to something that is not
pdfcer.

That is the design, not a shortcut. A private page format would be a **second
implementation of object copying, reference remapping, resource-closure
walking and page-tree construction** — the most-exercised code in the crate,
rewritten to be less exercised. `pageops::assemble` already does all of it on
every `split`, `merge` and `extract-pages` anybody has run, and `insert_pages`
already consumes exactly this shape coming back in.

The cost, stated: a page clip is **larger** than a private format, because it
carries a catalog and a page tree.

#### What travels

Everything the pages reach — content, resources, fonts, images, annotations,
and the `/AcroForm` fields whose widgets are **entirely** on the copied pages.
A field straddling a copied and an uncopied page is dropped and counted in
`fields_dropped`.

**Document-level structures do not**: outline, named destinations, page
labels, `/OCProperties`.

#### ★★ Read `InsertOutcome`. Two fields are invisible in the result.

`paste_pages` is `insert_pages`, so it inherits that contract whole: fields
whose widgets are all on the pasted pages arrive fillable
(`fields_carried`, `fields_renamed`). The trap is a field split across pasted
and unpasted pages (`fields_split`): **its pasted widgets ARRIVE without
it.** They draw like fields and nothing can fill them.

- `orphaned_widgets` — how many.
- `orphaned_widgets_unrecoverable` — the subset `adopt_widget` cannot even
  register, because the widget carries no name or type of its own.
- `source_outline_dropped`, `source_page_labels_dropped`, `page_labels_stale`.

`cut_pages` refuses to remove the last page (`WouldRemoveEveryPage`): a
document with no pages is not a document, and the failure would not be an
error but a file that opens to nothing.

**CLI:** `page-copy --pages 1,3,5 --clip F [--cut OUT.pdf]`,
`page-paste --clip F --at start|end|before:N|after:N`.

---

### 1.29 Bookmarks on the clipboard (3) — `Pass 172.0`

On the outline handle (§1.19): `outline().copy_outline_item`, `outline_mut().cut_outline_item` / `paste_outline_item`.

| I want to… | Call | Returns |
|---|---|---|
| Copy a bookmark and its subtree | `copy_outline_item(&self, item_id: ObjId) -> Result<OutlineClip, EditError>` | `&self`. |
| Cut it | `cut_outline_item(&mut self, item_id: ObjId) -> Result<OutlineClip, EditError>` | **ONE undo entry.** |
| Paste a subtree | `paste_outline_item(&mut self, clip: &OutlineClip, placement: OutlinePlacement) -> Result<OutlinePasteOutcome, EditError>` | **ONE undo entry**, however many bookmarks. |

`OutlineClip` and `OutlineClipItem` live in **`pdfcer_annot::outline`**, with
`empty()`, `len()` (counting descendants), `is_empty()`, `deepest_page()`,
`to_bytes()`, `from_bytes()`. `to_bytes_with_loss()` and `from_bytes_with_loss()` also
return an `OutlineClipLoss { cut_at_depth, skipped_malformed }` (all zero =
nothing left out; `is_empty()`): `cut_at_depth` counts bookmarks at
`MAX_OUTLINE_DEPTH` written or read without their children, and
`skipped_malformed` counts non-dictionary entries skipped on read. The guards
are unchanged; the plain verbs drop the report. The CLI's `bookmark-copy`,
`bookmark-cut` and `bookmark-paste` print a stderr line when either is nonzero.

#### ★ Acrobat cannot do this between two files at all

Adobe's own documentation: bookmarks *"can't be copied directly … from one
file to another."* Acrobat offers cut/paste **within** a document and nothing
between two. This is an exceed, and the interesting question — what happens to
a destination naming a page the other document lacks — is one the parity
reference never had to answer.

#### What travels, and the one thing that decides the design

Title, destination **including the view** (fit style, zoom, scroll position),
open state, `/C` colour and `/F` style flags, recursively.

The destination travels because `Destination::Page` is already **document-
relative** — a 0-based index, not an object reference — so it means the same
thing in any document that HAS that page.

Carrying the view matters more than it looks: a bookmark to *"Detail B —
400%"* is copying the zoom as much as the page, and substituting `/Fit` would
be a loss that still *works* and simply goes somewhere else.

An outline item's dictionary is **all back-pointers** (`/Parent`, `/Prev`,
`/Next`, `/First`, `/Last`, and `/Count` derived from them), which is why this
is a model rather than a raw-dictionary carrier like `ClipAnnotation::Raw`.

#### ★★ A destination past the end is DROPPED, not clamped

`OutlinePasteOutcome { items_pasted, destinations_dropped }`.

Clamping to the last page would produce a bookmark that navigates confidently
to the wrong place. §12.3.3 permits an item with **no** destination (a pure
grouping entry), so a destination-less bookmark is a legal, honest shape and a
wrong destination is not.

**Say it before the press, not after**: `clip.deepest_page()` against the
destination's page count tells a shell exactly how many will not survive. A
dropped-destination bookmark still shows, still has its title, and does
nothing when clicked — nothing on screen distinguishes it.

**CLI:** `bookmark-copy --item N --clip F [--cut OUT.pdf]`,
`bookmark-paste --clip F [--under N]`. `list-outline` now prints `obj=N`,
which is the number `--item` takes — it printed only a sequence counter
before, which made the verb unreachable from the one command that lists
bookmarks.

### 1.30 Embedded files on the clipboard (5) — `Pass 173.0`

On the attachment handle (§1.18): `attachments().copy_attachment`, `attachments_mut().cut_attachment` / `paste_attachment`.

| I want to… | Call | Returns |
|---|---|---|
| Copy an embedded file | `copy_attachment(&self, key: &[u8]) -> Result<AttachmentClip, EditError>` | `&self`. `key` is the name-tree key (`AttachmentKind::DocumentLevel`'s `tree_key`), the one `detach_file` takes, not `Attachment::name_bytes`. `AttachmentNotFound` when no document-level entry has it; `AttachmentKeyRefusal::SharedTreeKey` when two do. |
| Cut one | `cut_attachment(&mut self, key: &[u8]) -> Result<AttachmentClip, EditError>` | **ONE undo entry.** Refuses as `copy_attachment` and `detach_file` do, removing nothing. |
| Paste one | `paste_attachment(&mut self, clip: &AttachmentClip) -> Result<ObjId, EditError>` | The new file-spec object. Replaces as `attach_file` does (§1.18). |
| Cut one, and hear whether it is still in the document | `cut_attachment_reporting(&mut self, key: &[u8]) -> Result<CutAttachmentOutcome, EditError>` | `CutAttachmentOutcome { clip, still_in_document: Option<StillInDocument> }` (`#[non_exhaustive]`), as `detach_file_reporting` (§1.18). |
| Paste one, and hear what it replaced | `paste_attachment_reporting(&mut self, clip: &AttachmentClip) -> Result<AttachOutcome, EditError>` | As `attach_file_reporting` (§1.18). |

`AttachmentClip` lives in **`pdfcer_attach`**: `name`, `bytes`,
`description`, plus `new(..)`, `len()`, `is_empty()`.

`key` is the name-tree key, `AttachmentKind::DocumentLevel`'s `tree_key`: the
**raw bytes**, not the displayed name or `Attachment::name_bytes`. §7.9.6 makes
a name-tree key a byte string, and it need not match the name the file shows.

#### There is no `to_bytes`, deliberately

**The clip's payload IS the file.** Write `bytes` out under `name` and you
have the attachment; hand the pair back to `paste_attachment` and it goes into
another document. A private envelope around a file that is already a file
would be a format nobody needs.

`AttachmentClip::new` exists so a shell can build one from a file the operator
dropped on the window — which is the honest way to implement *"attach this"*:
it is a paste.

#### ★★ Cut matters more here than anywhere else on the clipboard

For every other clip, a cut that carried nothing loses something the operator
can see and re-make — a shape, a comment, a field. **An embedded file is
usually the only copy of that data in the document.** A cut whose copy half failed would
destroy it outright, with nothing on any page to hint it was ever there.

The copy therefore runs first and a refusal detaches nothing, and that
ordering is asserted by a test rather than inferred from the code.

#### ⚠️ `name` is attacker-controlled text

It came out of a document that arrived from somewhere, and **nothing in
ISO 32000-1 constrains its content** — `..\..\Windows\System32\evil.exe`,
`report.pdf\0.exe` and `CON.txt` are all spellable. **Do not pass it to the
filesystem without sanitising it.** `paste_attachment` writing it back into
another PDF is safe precisely because it never touches a path.

**CLI:** copy and paste already existed as `extract-attachment` and
`attach-file`. What was missing was cut: `extract-attachment --cut OUT.pdf`
now extracts and detaches as one gesture, rather than two invocations an
operator has to get the order of right.

### 1.32 Verbs moved onto feature handles (`Pass 946.1`)

These four `EditSession` verbs moved to the feature handles that already
exist; names, arguments, returns and errors are unchanged. Tables elsewhere in this file that
write `<verb>(&self, …)`/`(&mut self, …)` for them mean the handle call.

| Old | New |
|---|---|
| `session.page_snap_geometry(..)` | `session.objects().page_snap_geometry(..)` |
| `session.hand_signatures(page)` | `session.objects_mut().hand_signatures(page)` |
| `session.page_content_generation(page)` | `session.objects_mut().page_content_generation(page)` |
| `session.bake_missing_appearances(c)` | `session.annotations_mut().bake_missing_appearances(c)` |

### 1.31 Digital signing (1) — `Pass 10.9`

**The call shape: a signing handle (decision 234, `Pass 805.0` step i).**
Every digital-signature verb lives on a handle. Signing depends on
byte-identical incremental save (§5); the move changes no behaviour.

- `session.signing()` returns `Signing<'_>` (`Copy`, shared borrow) for
  the 2 read verbs: `signature_impact_of_save`, `signature_census`
  (§1.6, §5.6).
- `session.signing_mut()` returns `SigningMut<'_>` (exclusive borrow;
  only with the `signing` feature) for the 4 others: `sign`,
  `sign_with_timestamp`, `add_document_timestamp`,
  `add_validation_material`.

The names `signing`/`signing_mut` collide with no existing `EditSession`
method. Names, arguments, returns and errors are unchanged. Tables here
and in §1.6 that write `<verb>(&self, …)`/`(&mut self, …)` for these
verbs mean the handle call. Fill & Sign marks (`hand_signatures`) and
the certification refusals of form filling are not signing verbs and
stay where they are.

| I want to… | Call | Returns |
|---|---|---|
| **Sign the document** (PAdES B-B / `adbe.pkcs7.detached`) | `sign(&mut self, signer: &dyn sign::Signer, request: &sign::apply::SignRequest, options: &SaveOptions) -> Result<(Vec<u8>, sign::apply::SignReport), sign::apply::SignApplyError>` | **`Pass 10.9`** (feature `signing`, default on). Stages a `/FT /Sig` field + Table 252 dictionary, serialises an **incremental update**, patches `/ByteRange` to EOF, digests, builds the CMS through the `Signer`, back-patches the hole, then **self-verifies with `signature_verify`** before returning. **`Pass 10.14`:** a visible signature's `/AP` carries the frame plus composed text (signer CN, `Date:`, `Reason:`/`Location:` when given) in Helvetica, shrink-to-fit between 10 pt and 4 pt; too small → `SignApplyError::AppearanceOverflow` before any object is staged; the lines are on `SignReport.appearance_lines` (empty when invisible). **`Pass 10.12`:** `SignRequest::certify: Option<MdpPermission>` (`NoChanges`=1 / `FormFillAndSign`=2 / `FormFillSignAnnotate`=3, §12.8.2.2 Table 254) makes it a CERTIFICATION signature — `/Reference [SigRef /DocMDP /TransformParams << /P n /V /1.2 >>]` on the signature dictionary and `/Perms << /DocMDP >>` on the catalog in the same update (no `DigestMethod`, deprecated in PDF 2.0); refused by name when the document is already certified (`AlreadyCertified`) or carries any signature (`CertificationNotFirst` — a certification is the FIRST signature, §12.8.2.2.1). `SignReport::certification` echoes the level; `SignatureVerdict::certification: Option<u8>` reads it back. **`Pass 10.13`:** a `field_name` that names an EXISTING empty merged `/FT /Sig` field is signed INTO — the field's `/Rect`/page place the appearance (`visible` refused alongside it: `RectRefusedForExistingField`), its `/Lock` (Table 233) is copied into a `/FieldMDP` reference (§12.8.2.4; `SignReport::field_lock`), and its `/SV` seed value (Table 234) is enforced in full by `apply::check_seed_value` — required constraints unmet → `SeedValueViolated`; `/Cert`, a required `/TimeStamp`/`/LegalAttestation`, `/AddRevInfo true`, unknown keys → `SeedValueUnevaluable`; recommended ones unmet → `SignReport::notes`. Already signed → `FieldAlreadySigned`; not `/FT /Sig` → `FieldNotSignature`; widgets under `/Kids` → `FieldHasKids`. `SignReport::field_reused` says which path ran. Only the field dictionary and the AcroForm holder (`/SigFlags`) are rewritten among pre-existing objects. |
| **Embed validation material — PAdES B-LT** | `add_validation_material(&mut self, material: &sign::ltv::ValidationMaterial) -> Result<sign::ltv::DssReport, EditError>` | **`Pass 10.18`** (feature `signing`). Writes caller-supplied certificates, CRLs and OCSP responses into the catalog's `/DSS` (ETSI EN 319 142-1 §5.4.2.2; ISO 32000-2 §12.8.4.3), one uncompressed stream per blob, so a verifier can check revocation offline later. `ValidationMaterial::new().with_cert(der).with_crl(der).with_ocsp(der)` (each repeatable); `.include_signature_certificates(bool)` (default `true`: every certificate in every signature's CMS also goes into `/Certs`); `.allow_under_no_changes_certification(bool)` (default `false`). Every blob is parsed before anything is written: one DER object, no trailing bytes, parses as its kind; an OCSP response must be `successful`. A bare `BasicOCSPResponse` is wrapped into an `OCSPResponse`. Existing `/DSS` entries are carried forward and new ones appended; a blob byte-identical to one already present, or earlier in the input, is skipped. No `/VRI` is written (§6.3 req. v); an existing one is kept. `/DSS` held by reference → that object is rewritten; inline → the catalog; absent → a new indirect `/DSS` plus the catalog. An indirect array is rewritten in place. `DssReport` (`#[non_exhaustive]`): `certs_added`, `crls_added`, `ocsps_added`, `signature_certificates_added`, `duplicates_skipped`, `ocsps_wrapped`, `carried_forward`, `is_empty()`. ONE undoable command (`CommandKind::AddValidationMaterial`); nothing new commits nothing. Save **incrementally** — the DocMDP carve-out (§5.4.2.3) permits this update under `/P 2` and `/P 3`. Errors: `ValidationMaterialUnreadable { kind: MaterialKind, index, reason }` (0-based index among that kind), `NoSignatureToValidate`, `DssUnderNoChangesCertification` (`/P 1` without the override — the spec exempts it, Acrobat is reported not to), `DocumentEncrypted`, `ObjectCreationWouldExposeHiddenObjects`, `ObjectNumbersExhausted`. Read the result back with `verify_all` (§12.5c of `01-reading-and-model.md`): `RevocationSource::Dss`. CLI: `add-ltv`. |
| **Sign with a trusted time-stamp** (PAdES B-T) | `sign_with_timestamp(&mut self, signer: &dyn sign::Signer, authority: &dyn sign::timestamp::TimestampAuthority, request: &sign::apply::SignRequest, options: &SaveOptions) -> Result<(Vec<u8>, sign::apply::SignReport), sign::apply::SignApplyError>` | **`Pass 10.11`** (feature `signing`). `sign`, plus an RFC 3161 signature time-stamp: after the CMS is built, `SignerInfo.signature` is hashed under the signature's own digest (SHA-256, or SHA-384 for P-384) and sent as a DER `TimeStampReq` (random 64-bit nonce, `certReq` TRUE) to `authority.time_stamp(request_der) -> Result<Vec<u8>, String>` — the one method a shell implements; the engine does no I/O. The `TimeStampResp` is checked before anything is embedded: status granted, `id-ct-TSTInfo` content, the imprint and nonce echoed, a TSA certificate with a critical `id-kp-timeStamping` EKU, and the TSA's signature valid. The token goes in as the unsigned attribute `id-aa-timeStampToken` (no signed byte changes) and shares `request.reserve` with the signature — raise it for a long TSA chain. Result: `SignReport::pades_level == "B-T"` and `SignReport::timestamp: Option<sign::timestamp::TimestampInfo>` (`gen_time`, `serial_hex`, `policy_oid`, `tsa_subject`, `digest_algorithm`, `token_bytes` — the authority's assertion, verbatim; show it). Any failure is `SignApplyError::Timestamp(sign::timestamp::TimestampError)` — `Transport` (the shell's `Err` string), `RandomUnavailable`, `Malformed`, `Rejected { status, detail }`, `ImprintMismatch`, `NonceMismatch`, `NoTsaCertificate`, `NotATimeStampingCertificate`, `TokenSignatureInvalid`, `EmbedFailed` — and **nothing is returned: a requested B-T is never downgraded to B-B.** CLI: `pdfcer sign --tsa-url URL` (build feature `download`; refused by name without it). **The shell-side transport** is `pdfcer_fetch::post_time_stamp_query(url, der)` — a 30 s bound on the whole exchange — or `post_time_stamp_query_with(url, der, &pdfcer_fetch::TimeStampOptions::default().with_timeout(d))`; a silent server returns `pdfcer_fetch::FetchError::TimedOut { url, after }` (distinct from `Transport`), so no caller-side thread-and-channel wrapper is needed. |
| **Add a document time-stamp — PAdES B-LTA** | `add_document_timestamp(&mut self, authority: &dyn sign::timestamp::TimestampAuthority, request: &sign::timestamp::DocTimestampRequest, options: &SaveOptions) -> Result<(Vec<u8>, sign::timestamp::DocTimestampReport), sign::apply::SignApplyError>` | **`Pass 10.19`** (feature `signing`). Appends, incrementally, an invisible signature field whose `/V` is a `/Type /DocTimeStamp` dictionary (ISO 32000-2 §12.8.5, Table 255): `/Filter /Adobe.PPKLite`, `/SubFilter /ETSI.RFC3161`, `/ByteRange` to end of file, `/Contents` = the RFC 3161 `TimeStampToken` whose `messageImprint` is the digest of those ranges. No `/M`, `/Name`, `/Reason`, `/Location`, `/Reference`, `/Changes` — there is no signer; the TSA's token is the signature. The TSA answer is checked exactly as for `sign_with_timestamp` (imprint, nonce, critical `id-kp-timeStamping`, TSA signature), then the result is re-parsed and verified by pdfcer's own verifier; anything but `Verified` with coverage to end of file is `SelfVerificationFailed`. `DocTimestampRequest` (`#[non_exhaustive]`, `Default`): `field_name: Option<String>` (`None` → first free `SignatureN`; a taken name → `FieldNameTaken`), `digest: DocTimestampDigest` (`Sha256` default, `Sha384`, `Sha512`), `reserve` (default 12 288). `DocTimestampReport` (`#[non_exhaustive]`): `field_name`, `signature_id`, `byte_range`, `reserved_bytes`, `timestamp: TimestampInfo` (show `gen_time` verbatim), `prior_signatures`, `dss_present`, `pades_level: Option<&str>`, `self_verified`, `notes: Vec<String>` (show every note). **`pades_level` is `Some("B-LTA")` only when a signature AND a `/DSS` were already present**, else `None` — and completeness of the DSS (ETSI EN 319 142-1 §5.4.3 req. x) is not checked; a note says so. For an archive stamp, run `add_validation_material` FIRST. Allowed under DocMDP at any `P` (§12.8.5: DTS and DSS are ignored when evaluating DocMDP). Other errors: `RedactionPending`, `Encrypted`, `RecoveredBase`, `PageOutOfRange` (no page to host the widget), `ReservationTooSmall`, `Timestamp(TimestampError)`. As with `sign`, the returned bytes are the document — re-open them. Read back with `verify_all`: the stamp verifies as `ETSI.RFC3161`, `signing_time` = the token's `genTime`. CLI: `pdfcer timestamp --tsa-url URL` (build feature `download`). |

> #### ★ `sign` returns the DOCUMENT; the session does not become it
>
> The bytes returned are the signed file. The session still holds the staged
> placeholder (zeros in `/Contents`, sentinel `/ByteRange`), so **re-open the
> returned bytes** (`Document::from_bytes`) before any further edit — a later
> edit must append *after* this signature, and only a session on the signed
> file knows where that is. A CLI writes and exits; a GUI reloads. The staged
> `CommandKind::AddSignatureField` in the old session is harmless to undo.
>
> **Key sources.** `sign::Signer` is the one trait every digital-ID source
> reduces to (hash in, signature out, plus the certificate chain).
> `pdfcer-core` ships `sign::pkcs12::Pkcs12Signer` (a `.pfx`/`.p12`; both
> RFC 7292 encryption eras; the MAC is the password check). A Windows-store
> or PKCS#11 signer is a **shell-side** impl (`Pass 10.10`) — the key never
> enters the engine. `sign::verify_raw_signature` lets a shell prove its
> custodian plumbing with pdfcer's own verifier before signing a document.
>
> **Creating a self-signed ID — `Pass 425.0`** (feature `signing`; not a
> session verb, no document involved).
> `sign::digital_id::create_self_signed_id(&DigitalIdSpec, password: &str) -> Result<DigitalId, IdError>`.
> `DigitalIdSpec::new(common_name, not_before_unix)` (`#[non_exhaustive]`;
> pdfcer reads no clock, the shell passes "now"), then set the pub fields:
> `org_unit`, `organization`, `email`, `country` (empty = omitted),
> `key: IdKeyAlgorithm` (`Rsa2048` default — Acrobat's own; `Rsa3072`;
> `EcdsaP256`), `usage: IdUsage` (`Signing` default = digitalSignature +
> nonRepudiation; `SigningAndEncryption` adds keyEncipherment, RSA only),
> `valid_years` (default 5, `1..=100`), `pbes2_iterations` (default
> `DEFAULT_PBES2_ITERATIONS` = 600 000, the Windows ceiling; `1..=600_000`).
> `DigitalId` (`#[non_exhaustive]`): `pfx` (write it to disk; it opens in
> `Pkcs12Signer::from_der` and in Windows/OpenSSL), `certificate` (DER, for
> a `.cer` export), `sha256_fingerprint: [u8; 32]` (**show it** — it is how
> anyone else decides to trust a self-signed ID), `valid_until`
> (`"YYYY-MM-DD HH:MM:SS UTC"`), `key_label`. The certificate carries a
> critical basicConstraints cA FALSE, a critical keyUsage, SKI/AKI, an
> rfc822Name SAN when `email` is set, and the extended key usages
> emailProtection + Adobe Authentic Documents; it is self-verified before
> the file is written. `IdError` (`#[non_exhaustive]`, every input checked
> before any key is generated): `EmptyCommonName`, `EmptyPassword`,
> `PasswordCharacter { character }` (outside the BMP — the PKCS#12 MAC
> cannot encode it), `BadCountry { value }`, `BadEmail { value }`,
> `FieldTooLong { field, len, max }` (64 bytes for CN/O/OU),
> `ValidityOutOfRange { years }`, `IterationsOutOfRange { value }`,
> `EncryptionNeedsRsa`, `RandomUnavailable(String)` (wasm32 with no
> entropy), `KeyOperation(String)`. RSA-2048 generation takes about a
> second in a release build — run it off the UI thread. CLI:
> `pdfcer create-digital-id`.
>
> **What is authored vs derived.** `SignRequest::signing_time` is REQUIRED
> and written to `/M` verbatim; pdfcer reads no clock. `name`/`reason`/
> `location`/`contact_info` are the operator's words. RSA signs only through
> blinded paths and **refuses on wasm32** (`SignError::RandomUnavailable`);
> ECDSA (RFC 6979) signs everywhere. The report's `pades_level` is `"B-T"`
> after `sign_with_timestamp`, else `"B-B"` — never a level the embedded
> material does not support. `add_document_timestamp` reports `B-LTA` or
> nothing (see its row).
>
> **Refusals (`SignApplyError`)**: `SigningTimeNotPdfDate`, `Encrypted` (the
> incremental writer cannot append to an encrypted base yet — broader than
> Acrobat's permission-bit gate, and says so), `RecoveredBase`,
> `RedactionPending`, `CertificationForbids { permission: 1 }`,
> `PageOutOfRange`, `ReservationTooSmall { needed, reserved }`
> (default reserve 12 288 bytes; never grown after layout), `SelfVerificationFailed`;
> since `Pass 10.14` `AppearanceOverflow`; since `Pass 10.12` `AlreadyCertified`,
> `CertificationNotFirst`; since `Pass 10.13` (an existing `field_name`)
> `FieldAlreadySigned`, `FieldNotSignature`, `FieldHasKids`,
> `RectRefusedForExistingField`, `SeedValueViolated`, `SeedValueUnevaluable`;
> since `Pass 10.11` `Timestamp(TimestampError)` (`sign_with_timestamp` only) —
> `FieldNameTaken` is now only the internal fallback (name listed, field
> unresolvable). An edit-layer failure is `Edit(Box<dyn Error + Send + Sync>)`;
> `downcast_ref::<pdfcer_core::edit::EditError>()` reaches the cause.
>
> A visible signature (`SignRequest::visible = Some((page, rect))`) gets a
> widget whose appearance is a thin frame plus composed text — signer CN,
> date, reason/location when given — in Helvetica, shrink-to-fit
> (`Pass 10.14`; `SignReport::appearance_lines`, `AppearanceOverflow` when
> the rectangle cannot hold the lines). The layout is
> `widget_draw::SignatureAppearanceBuilder` with `SignatureLabels::Described`;
> `SignRequest::appearance_image: Option<image_import::ImportedImage>`
> (`Pass 700.10`) adds an image XObject beside the text (left of a wide
> rect, top of a tall one, at most half) and `SignReport::appearance_image_drawn`
> says whether it was drawn. A reason or location that would not fit is an
> `AppearanceOverflow`, not a silent drop. CLI: `pdfcer sign`
> (`--appearance-image FILE`).

### 1.32 Layers (3) — `Pass 358.1`, `Pass 358.2`

| I want to… | Call | Returns |
|---|---|---|
| **Rename, show/hide, lock, set print/export or intent of a layer** | `set_layer_properties(&mut self, layer: ObjId, edit: &LayerEdit) -> Result<LayerEditOutcome, EditError>` | `layer` is an OCG registered in `/OCProperties /OCGs` (`layers::read_layers` lists them; `Layer::id`). `LayerEdit` is a `#[non_exhaustive]` builder (`LayerEdit::new().name(..).visible_by_default(..).locked(..).print(..).export(..).intent(..).view_state(..)`); only the fields set change. `name` → `/Name` as a PDF text string (§8.11.2 Table 98). `visible_by_default` → `/D /ON` or `/D /OFF` against `/D /BaseState` (Table 101): with base ON a hidden layer is listed in `/OFF`; with base OFF a shown one is listed in `/ON`, and on a change it is taken out of the other array. A layer in both arrays reads by the array opposite `/BaseState` (§8.11.4.5 b), and the edit uses the same rule, so asking for the state it reads as writes nothing. A viewer applies the layer's `/Usage /View /ViewState` over `/D` when a `/D /AS` entry with `/Event /View` and `View` in `/Category` lists it (§8.11.4.4 Tables 102–103, §8.11.4.5; ISO 32000-2 Table 100): under `LayerViewStatePolicy::Follow` (the default; `pdfcer_layers::layer_edit`) such a view state is also set `ON`/`OFF` to match, judged from the staged state after this edit's own `/AS` changes, with a shared `/Usage` or `/View` copied first; a view state no entry applies, an absent one or one that is neither `ON` nor `OFF` is left alone and none is created, and `/PrintState`, `/ExportState` and `/Zoom` are kept. `Keep` writes `/D` only. `LayerEditOutcome::view_differs` is `true` when a viewer at 100 % would still open the layer opposite to the requested visibility (a kept view state, an applied `/Zoom` range, `/D /Intent`); `false` when no visibility was asked. When the view state must change and `/Usage` or `/Usage /View` is a stream → `LayerDataNotEditable` (under `Keep` it is not written, so not refused). `locked` → `/D /Locked`. `print`/`export: LayerOutputState` — `WhenVisible` removes the `/PrintState` (`/ExportState`) key — and the `/Print` (`/Export`) and `/Usage` dictionaries only if that empties them — and takes the group out of the `/D /AS` entries for that event; `Always`/`Never` write `/PrintState` (`/ExportState`) `ON`/`OFF` (Table 102) **and** list the group in a `/D /AS` entry whose `/Event` is that event and whose `/Category` names it (Table 103 — a usage state applies only to groups listed there; an entry with the right `/Event` but another `/Category` is not used), creating `<< /Event /Print /OCGs [..] /Category [/Print] >>` when none exists; an emptied direct entry and an emptied `/AS` are dropped. `intent: LayerIntent` — `View` (the default; `/Intent` removed if it said only View), `Design`, `Both` (`[/View /Design]`). Indirect `/OCProperties`, `/D`, arrays and `/AS` entries are **edited in place**, at the end of a reference chain (up to 32 links; a longer, cyclic, null or dangling chain is an absent value, replaced in the slot holding it) — only objects whose value actually changes are written, so a rename dirties the group alone. A value reachable from more than one place (one array as both `/ON` and `/Locked`, one `/Usage` or `/Print` dictionary shared by two layers) is copied into the edited slot rather than changed in place. No edit writes a null-valued key, and an array already holding the group is not rewritten. Nothing changed → `changed: false` and no undo entry. One undo entry, `CommandKind::SetLayerProperties { layer }`. Refusals: `Encrypted`, certification, `EmptyLayerName`, `LayerNotFound { id }` (not registered, or not a dictionary). CLI: `pdfcer layer-edit` (`--layer NAME` or `--id N`, `--rename`, `--visible/--locked on\|off`, `--print/--export when-visible\|always\|never`, `--intent view\|design\|both`, `--view-state follow\|keep`; the line prints `view_differs=`, and a note goes to stderr when it is true). Acrobat has no New Layer and no content-to-layer move; those are `Pass 358.2`–`358.5`. |
| **Create a new, empty layer** | `add_layer(&mut self, name: &str, edit: &LayerEdit) -> Result<ObjId, EditError>` | `Pass 358.2`. A fresh `<< /Type /OCG /Name .. >>` appended to `/OCProperties /OCGs` and to the ROOT of `/D /Order` (last in the panel). No `/OCProperties` → one is created; a `/D` with no `/Order` gains `/Order [new]` (an absent `/Order` presents NO groups, Table 101, so other groups keep their presentation). `edit`'s other fields are applied to the new group in the same command; `edit.name` is ignored; visible by default unless `edit.visible_by_default(false)`. Indirect `/OCGs`/`/Order` arrays are appended in place, through reference chains as `set_layer_properties` follows them; an `/Order` that is absent, empty or not an array (directly or through a reference) becomes `/Order [new]`, and a referenced non-array is left untouched. One undo entry, `CommandKind::AddLayer { layer }`. Refusals: `EmptyLayerName`, `DocumentEncrypted`, certification. Returns the new id. CLI: `pdfcer layer-add --name N [--visible/--locked/--print/--export/--intent]`. Acrobat has no New Layer. |
| **Delete a layer, keeping or removing its content** | `delete_layer(&mut self, layer: ObjId, policy: LayerContentPolicy) -> Result<LayerDeleteOutcome, EditError>` | `Pass 358.2`. `LayerContentPolicy` is `#[non_exhaustive]`: `KeepUnlayered` (the default) or `RemoveContent`. Removes the OCG from `/OCGs` and, in `/D` and every `/Configs` entry, from `/ON` `/OFF` `/Locked`, `/Order` at any depth, `/RBGroups` (an inner array left empty is dropped) and `/AS` (an entry left with no groups is dropped). Every `/OC /name BDC … EMC` naming it (§8.11.3.2) in page content, form XObjects, tiling patterns and annotation `/AP` streams loses its `BDC` and matching `EMC` — the content between stays, and a nested section keeps its own layer; the `/Properties` names bound to it are removed; `/OC` naming it directly is removed from annotations and XObjects. A rewritten stream is stored unfiltered. The OCG object stays in the file, unreferenced. **`RemoveContent`** additionally stops the layer painting while keeping the graphics state it sets (§8.11.3.1): inside each section path paints (`f F f* B B* b b* S s`) become `n` (a clip still clips), `Tj`/`TJ` go, `'` becomes `T*` and `"` becomes `aw Tw ac Tc T*`, and `Do`, `sh` and inline images go; a `Do` of an XObject whose own `/OC` is the layer goes anywhere; annotations with `/OC` the layer are removed from `/Annots` with their `/Popup`. `LayerDeleteOutcome { changed, sections, streams, annotations, xobjects, paints, xobject_calls }` (`#[non_exhaustive]`, `Default`) is the disclosure; `annotations` counts removed annotations under `RemoveContent`. One undo entry, `CommandKind::DeleteLayer { layer }`. Refusals, all before any write: `LayerNotFound`; `LayerInMembership { layer, ocmd }` (an OCMD reachable from `/Properties`, annotation or XObject `/OC` names it in `/OCGs` or `/VE`); `LayerContentNotRewritable { stream, reason }` (undecodable, a section not closed in its own stream, or one stream drawn by pages binding the names differently); `DocumentEncrypted`; certification; under `RemoveContent` also `LayerHasWidget { layer, annot }` (delete the field instead) and `LayerContentNotRewritable` when a removed text run's advance places later visible text in the same `BT` (no `Td`/`TD`/`Tm`/`T*`/`'`/`"` between) or is drawn in a clipping `Tr` 4–7. CLI: `pdfcer layer-delete --content keep|remove`. |
| **Merge layers into one** | `merge_layers(&mut self, target: ObjId, merged: &[ObjId]) -> Result<LayerMergeOutcome, EditError>` | `Pass 358.6`. Rebinds references; **no content stream changes**. Every page, form XObject, tiling pattern and annotation `/AP` resource `/Properties` entry naming a merged layer is repointed at `target` (§8.11.3.2 — the marked-content name stays, only its binding moves); annotation and XObject `/OC` naming one becomes `target`; a membership dictionary's `/OCGs` and `/VE` (§8.11.2.2, at any nesting depth, indirect arrays followed) have merged refs replaced by `target`. The merged groups then leave `/OCProperties /OCGs` and, in `/D` and every `/Configs` entry, `/ON` `/OFF` `/Locked` `/Order` `/RBGroups` `/AS` exactly as `delete_layer` removes them; the OCG objects stay in the file, unreferenced. What the merged layers drew therefore shows, hides, locks, prints and exports as `target` does, and `LayerMergeOutcome::disclosures` says so (rule 4). `target` in `merged` is ignored; an empty remainder is `changed: false` with no undo entry. `LayerMergeOutcome { changed, layers, bindings, annotations, xobjects, memberships, disclosures }` (`#[non_exhaustive]`, `Default`). One undo entry, `CommandKind::MergeLayers { target }`. Refusals, before any write: `LayerNotFound` for `target` or any merged layer; `DocumentEncrypted`; certification. CLI: `pdfcer layer-merge --into NAME|--into-id N (--layer NAME | --id N)...`. |
| **Flatten every layer into the page** | `flatten_layers(&mut self, hidden: HiddenLayerPolicy) -> Result<LayerFlattenOutcome, EditError>` | `Pass 358.6`. Deletes every layer in `/OCProperties /OCGs` as `delete_layer` does: a layer ON in `/D` (§8.11.4.3) with `KeepUnlayered`; a layer OFF in `/D` per `HiddenLayerPolicy` (`#[non_exhaustive]`): `Refuse` (the **default**) → `EditError::HiddenLayersNeedPolicy { layers }` before any write; `Remove` → `RemoveContent` (destructive; content nested inside a hidden section goes with it whatever its own layer); `Show` → `KeepUnlayered`, now always shown. Visible layers first, then hidden, each in `/OCGs` order. Only `/D`'s on/off decides — print/export usage (§8.11.4.4) does not. Groups missing from `/OCGs` are left in place and counted. **Any `delete_layer` refusal part-way (e.g. `LayerInMembership`) undoes the layers already flattened and restores the redo stack** — nothing is written. One undo entry, `CommandKind::FlattenLayers` (if folding fails a disclosure says how many undo steps it takes). Nothing to flatten → `changed: false`, no entry. `LayerFlattenOutcome { changed, layers, hidden_layers, sections, annotations, xobjects, paints, unregistered, disclosures }` (`#[non_exhaustive]`, `Default`); `paints` counts painting operators and XObject calls removed. Disclosures (rule 4) name the kept, removed or now-shown layers; removal is **not redaction** — an incremental save keeps the previous revision, and the disclosure says so. **Preview:** call it, read the outcome, `undo()`. CLI: `pdfcer layer-flatten --hidden refuse|remove|show [--dry-run] -o OUT`. |
| **Arrange the layer panel: add, rename or remove a folder; move a layer or folder** | `add_layer_folder(&mut self, parent: &[usize], index: usize, label: &str)`, `rename_layer_folder(&mut self, at: &[usize], label: &str)`, `delete_layer_folder(&mut self, at: &[usize])`, `move_layer_node(&mut self, from: &[usize], parent: &[usize], index: usize)`, each `-> Result<LayerOrderOutcome, EditError>` | `Pass 358.3`. A folder is a nested `/D /Order` array whose FIRST element is its label (§8.11.4.3 Table 101); it groups entries in the panel only, has no visibility and hides nothing. A **position** is a path of child indices into `layers::Layers::order` (`&[]` is the top level); `pdfcer list-layers --tree` prints each entry's as `at=1.0.2` (`root` for the top level). `delete_layer_folder` lifts the folder's entries into its place. `move_layer_node` reads `parent`/`index` **after** the entry is taken out (`Vec::remove` then `insert`); moving a layer under another makes it a sublayer in the panel only — visibility still follows each group's own state. Only `/D /Order` is written (created if absent); indirect arrays are edited in place, a moved indirect array keeps its object, and an array left empty is pruned. Every result is **verified by re-reading** the staged `/Order` with the same reader the panel uses and comparing with the intended tree; a mismatch is refused before any write. ★ **A folder cannot be a layer's first sublayer**: Table 101 puts a layer's sublayers in the array after it, and a label-first array there reads as a folder BESIDE the layer (the rule pdfcer applies, DA-A3). Such a request is `LayerOrderInexpressible`, as is any placement that would make a neighbouring sublayer array attach to a different entry. `LayerOrderOutcome { changed, path, follows_layer }` (`#[non_exhaustive]`, `Default`): `path` is the entry's final position; `follows_layer` is true when a folder was written directly after a layer in the same `/Order` array, a placement Table 101 does not define: pdfcer reads it as the layer's sibling, another reader may show it as the layer's sublayer folder — the disclosure for DA-A3. Nothing changed → no undo entry. One undo entry, `CommandKind::EditLayerOrder`. Refusals: `EmptyLayerName` (now reads "a layer or folder name cannot be empty"); `LayerOrderPathNotFound { path }`; `NotALayerFolder { path }` (rename/delete of a layer or unlabelled grouping); `LayerOrderInexpressible`; `LayerOrderNotEditable { reason }` (an `/Order` too deep, cyclic or too large to rewrite); `NotADictionary` (no `/OCProperties`); `DocumentEncrypted`; certification. CLI: `pdfcer layer-folder-add --label L [--parent P] [--index N]`, `layer-folder-rename --at P --label L`, `layer-folder-delete --at P`, `layer-move --from P [--parent P] [--index N]`; `--index` defaults to the end; exit 9 on a refusal. |
| **Put an annotation on a layer, move it, or take it off** | `set_annotation_layer(&mut self, annot_id: ObjId, layer: Option<ObjId>) -> Result<AnnotationLayerChange, EditError>` | `Pass 358.4`. Writes the annotation's `/OC` (§12.5.2 Table 164) as a reference to `layer`, a group registered in `/OCProperties /OCGs`; `None` removes `/OC`. The annotation then shows, prints and exports as the layer does (§8.11.3.3). Form widgets are accepted. A markup annotation's `/Popup` gets the same `/OC`, so the pair cannot show and hide separately. An existing `/OC` naming a membership dictionary is REPLACED — `before` reports what was there, and a shell should say so. A membership dictionary written in place has no object number: `before` is `None` and `before_in_place: Option<Vec<ObjId>>` is `Some` with the groups its `/OCGs` and `/VE` name (`oc_value_groups`, file order; empty when it names none); undo restores the dictionary as written. `AnnotationLayerChange { changed, subtype, before, before_in_place, after, popup_written }` (`#[non_exhaustive]`, `Default`). Already there → `changed: false`, no undo entry. One undo entry, `CommandKind::SetAnnotationLayer { annot }`. Refusals: `LayerNotFound` (not registered — including an OCMD or an unregistered OCG), `AnnotationNotFound`, `NotADictionary`, `AnnotationLocked` (Table 165 bit 8), `DocumentEncrypted`, the annotation certification gate. CLI: `pdfcer set-annotation-layer --page P --index I (--layer NAME | --id N | --none)`; `list-annotations` appends `oc=<id>|none`, or `oc=in-place:<id>,<id>` (the groups named) for a membership dictionary written in place; `set-annotation-layer` prints the same spelling for `before`. |
| **Put page objects on a layer, move them, or take them off every layer** | `set_objects_layer(&mut self, page_index: usize, object_indices: &[usize], layer: Option<ObjId>) -> Result<ObjectsLayerChange, EditError>` | `Pass 358.4`. `object_indices` are paint-order indices into `page_objects(page_index)`, the numbering `delete_objects` takes. Each object's byte span is wrapped in `/OC /name BDC … EMC` (§8.11.3.2); `name` is the page's existing `/Properties` binding for `layer`, or a new `OC<n>` binding added to the page's resources (`binding_added`). An enclosing `/OC` section is closed just before the object and reopened byte-verbatim just after, so neighbours keep their layer; the split may leave an empty `/OC /x BDC EMC` pair, which is harmless. Every other byte stays verbatim. Already on exactly `layer` (and no other `/OC` section) → counted in `unchanged`; all unchanged → nothing written, no undo entry. `ObjectsLayerChange { moved, unchanged, property_name, binding_added, disclosures }` (`#[non_exhaustive]`, `Default`). One undo entry, `CommandKind::SetObjectsLayer { page_index }`, covering the content stream and the resource binding. Refusals, before any write: `LayerNotFound`; `LayerContentNotRewritable` when a selected image or form XObject carries its own `/OC` (§8.11.3.3 — a section can only intersect it); `VectorEdit` wrapping `ObjectOutOfRange`, `OverlappingObjectSpans`, `LayerSectionHoldsTaggedContent` (a structure tag lies inside the `/OC` section to split — splitting it would break logical structure), `LayerSectionCrossesNesting` (the section opened at another `q` depth or `BT` state — §14.6, ISO 32000-2 erratum #302) or `LayerSpanUnbalanced` (the object's own span leaves marked content, `q` or `BT` open); `PageOutOfRange`; `VectorEditNoContents`; `DocumentEncrypted`; certification. Edits the page's first content stream. Pure planner: `vector::plan_set_layer(&ContentStream, &[&VectorObject], Option<&Name>)`. CLI: `pdfcer set-object-layer --page P --objects 0,2 (--layer NAME | --id N | --none)`; `list-objects` rows carry `oc=<id>|none` (the innermost `/OC`). |
| **Add new content straight onto a layer** | `paste_objects_on_layer(&mut self, page_index, clip: &ObjectClip, at: Matrix, layer: Option<ObjId>) -> Result<PasteOutcome, EditError>`; the `layer: Option<ObjId>` field on `NewImage` (`NewImage::on_layer`), `MarkupOptions` and `AddTextRequest` (`AddTextRequest::on_layer`) | `Pass 358.5`. One mechanism for every add verb: `add_text`, `add_image`, `add_markup_with`, `add_markup_as_content`, `add_text_annotation_with`, `add_text_annotation_reporting`, `paste_objects_on_layer`, `add_svg_on_layer` and `add_emf_on_layer`. `None` is exactly the unlayered verb. With a layer, each content stream the add appended is wrapped whole in `/OC /name BDC … EMC` (§8.11.3.2) — no original byte changes; `name` is the page's existing `/Properties` binding for the group, or a new `OC<n>` binding. Each annotation the add created (and its `/Popup`) gets `/OC` (§12.5.2 Table 164). The add and the placement are **one undo entry**, labelled as the add. A layered image or form XObject inside a pasted clip keeps its own `/OC`, which the section intersects (§8.11.3.3). Refusals: `LayerNotFound` before any write when the group is not registered in `/OCProperties /OCGs`; otherwise those of the underlying add. If placement fails after the add, the add is undone. **`add_text` with a layer needs the session route**: the free function `text_edit::add_text` refuses such a request with `AddTextError::LayerNeedsSession`; `EditSession::add_text` wraps a layer refusal in `AddTextError::Layer(Box<EditError>)` (`RefusalKind::NotFound` for `LayerNotFound`, otherwise `Other`). CLI: `--layer NAME` or `--layer-id N` on `add-text`, `add-image`, `annotate`, `object-paste`, `add-svg` and `add-emf`. |
| **Mark new content as a hand signature for a signature field, and find it again** | `hand_signatures(&mut self, page_index) -> Result<Vec<hand_sig::HandSignatureMark>, EditError>`; the `hand_signature: Option<String>` field on `MarkupOptions`, `NewImage` (`NewImage::as_hand_signature`) and `AddTextRequest` (`AddTextRequest::with_hand_signature`); the free reader `hand_sig::hand_signatures(&DocumentView, &Page) -> Result<Vec<HandSignatureMark>, ContentError>` | `Pass 435.0` (G073). Ink, typed text or a placed image that a person signed with is ordinary page content; this lets a shell find it again and say which `/Sig` field it was made for. With a field name, each content stream `add_markup_as_content`, `add_text` or `add_image` appended is wrapped whole in `/pdfc_HandSig <</Field (name)>> BDC … EMC` — private marked content with an inline property list (ISO 32000-1 §14.6, §14.6.2; the tag uses the Annex E second-class `pdfc_` prefix, as pdfcer's OCR marker does). Viewers ignore it; no original byte changes. With a layer too, the layer's `/OC` section is outermost and the hand-signature sequence is inside it. The `WRAP_SAVE`/`WRAP_RESTORE` streams an append may add around the page's existing content are not the verb's output and are never marked. **The `/Sig` field, its widget, `/V` and every signature dictionary are untouched** — marking is not signing, and the field stays unsigned. The field name is not checked against `/AcroForm`: the shell names the field the operator chose. One undo entry, labelled as the add. `hand_signatures` reads the whole page content in paint order and reports one `HandSignatureMark { field: String, bounds: Rect, objects: Vec<usize> }` (`#[non_exhaustive]`) per marked sequence **that still paints something** — a sequence whose objects were all deleted (an empty `BDC … EMC` left behind) is not reported, so a deleted signature disappears from the list without the marker having to be cleaned up. `bounds` is the union of the page-space boxes of the objects inside the sequence (for an image placed with `fit`, where it paints, not the rectangle asked for). `objects` (G127) lists, ascending and never empty, the indices of the objects the sequence encloses — into `page_objects(page_index)` from the session verb, into `vector::decompose_page(view, page, Matrix::IDENTITY).objects` from the free reader; pass them to `transform_objects` or `delete_objects` to act on exactly the mark, and find again afterwards (a transform keeps the mark and maps its `bounds`). The same field may appear more than once. Refusals: `EditError::HandSignature(HandSignatureError::EmptyFieldName)` before any write; `HandSignatureError::NotPageContent` from `add_markup_with` and the other annotation routes (a hand signature is page content — use `add_markup_as_content`); for `add_text`, the session wraps these in `AddTextError::HandSignature(Box<EditError>)` and the free `text_edit::add_text` refuses any hand signature with `AddTextError::HandSignatureNeedsSession` (`RefusalKind::Other` for both); `PageOutOfRange` from `hand_signatures`. CLI: `--hand-signature FIELD` on `annotate --as-content`, `add-text` and `add-image`; `pdfcer list-hand-signatures FILE [--page N]` prints `page=N field="…" bounds=llx,lly,urx,ury objects=i,j,…` per mark, then `total=N`. |

**Layer data an edit cannot write over** (`Pass 1039.0`, X204). Every verb in this section that writes the catalog's optional content (`set_layer_properties`, `add_layer`, `delete_layer`, `merge_layers`, `flatten_layers` and the four folder verbs) refuses with `EditError::LayerDataNotEditable { entry, reason }` before anything is staged when an entry it writes is a **stream** where a dictionary belongs (`/OCProperties`, `/D`, a `/Configs` entry, an `/AS` application, a layer's `/Usage` or a usage category: the reader takes the layer data from the stream's dictionary, so writing a dictionary there would drop it), or is reached through a reference chain of 32 or more references (`MAX_RESOLVE_DEPTH`; the reader follows at most 31, so an edit can no longer replace a value that may sit at the end). `entry` is a key path such as `/OCProperties /D`; only the entries the edit writes are checked, so a rename of a layer whose `/D` is a stream still works. An entry that is missing, null, a reference to a missing object (§7.3.10) or a reference cycle still gets a new value. Chains of references to the `/Order`, `/ON`, `/OFF`, `/Locked` arrays and to a membership's `/OCGs` are now followed when deleting and merging, as the reader follows them. CLI: exit 9 with the message.

### 1.33 Bates numbering (2)

| I want to… | Call | Returns |
|---|---|---|
| **Stamp Bates numbers on pages** | `stamp_bates(&mut self, stamp: &bates::BatesStamp, first: u64) -> Result<bates::BatesOutcome, EditError>` | One label per selected page, numbered from `first` in document order (`stamp.pages` is sorted and de-duplicated; `None` = every page). Label = `BatesNumbering { prefix, digits, suffix }` → prefix + number zero-padded to `digits` (1..=`bates::MAX_DIGITS` = 15) + suffix. Drawn in non-embedded Helvetica (WinAnsi) at `font_size` (default 10 pt), `margin` (default 36 pt) from the edges, at one of six `BatesPosition`s (default `BottomRight`), upright on the page **as displayed** (`/Rotate` honoured). Each label is a new content stream marked `/Artifact <</Type /Pagination /Subtype /Bates>> BDC … EMC` (ISO 32000-2 §14.8.2.2.2, Table 363), so text extraction reports it as `ArtifactKind::Pagination` + `ArtifactSubtype::Other("Bates")`; a shared `q` stream is prepended and each label opens with `Q q`, so a transformation the page leaves in effect cannot move it. Existing content streams stay byte-verbatim; the font is added under a free `/Font` name in a page-level copy of the (possibly inherited) resources. `BatesOutcome { first, next, pages, first_label, last_label }` — `next` is the `first` for the following file of a batch. ONE undo entry, `CommandKind::StampBates`. Refuses before any write: encrypted or certified session, suppressed objects; `EditError::Bates(BatesError::Digits / Unencodable / Geometry / NoPages / Overflow { number, digits } / TooWide { page, label, width, room })` — overflow is checked for the LAST number up front; `TooWide` names the first page (1-based) whose label is wider than its room (displayed width after `/Rotate`, less `margin` for a left/right position, the whole width when centred), widths rounded to whole points; `PageOutOfRange` for a bad index. A page already labelled gets a second label; replacing a set is `remove_bates` then `stamp_bates` (two undo entries; fold with `coalesce_last`). **Not yet:** font/colour choice, date tokens, reading Acrobat's own Bates sets (its `/PieceInfo` mechanism). CLI: `bates-stamp` (`--replace`). Acrobat reference: `Acrobat_Features\bates__*.md` (six files: numbering scheme, batch processing, placement and appearance, underlying mechanism and PieceInfo, interaction with headers/footers and signatures, limitations). |
| **Remove pdfcer's Bates labels** | `remove_bates(&mut self, pages: Option<&[usize]>) -> Result<bates::BatesRemoval, EditError>` | Removes, from the selected pages (`None` = every page; sorted, de-duplicated), every label stream `stamp_bates` wrote — recognised by its exact bytes (after decoding any filter), so another producer's Bates numbers and look-alike text are never touched. One leading shared `q` stream goes with each label, keeping `q`/`Q` balanced across stacked stamps; every other `/Contents` entry stays, in order, by reference. The label's `/Font` entry is dropped from the page's direct `/Resources` when no kept stream names it (whole-token match, so `/Bates` ≠ `/Bates2`); `/Contents` is removed if nothing remains. Only page dicts are written; the orphaned streams stay in the earlier revision. `BatesRemoval { pages, labels }` (pages that lost a label; each label's text). ONE undo entry, `CommandKind::RemoveBates` — or none, with an empty result, when nothing was found. Refuses before any write: encrypted or certified session, `PageOutOfRange`. CLI: `bates-remove`, `bates-stamp --replace`. |
| **Stamp a header or footer line** | `stamp_running_text(&mut self, stamp: &running_text::RunningText) -> Result<running_text::RunningTextOutcome, EditError>` | One line per selected page (`stamp.pages`, 0-based, sorted and de-duplicated; `None` = every page). `RunningText::new(kind, text)` → `kind` `Header` (top) or `Footer` (bottom), `align` `Left`/`Center`/`Right` (default `Center`), `margin` 36 pt, `font_size` 10 pt. `{page}` (`running_text::PAGE_TOKEN`) becomes the 1-based page number and `{pages}` (`PAGES_TOKEN`) the page count; `RunningText::label(page, pages)` previews it. Drawn exactly as a `stamp_bates` label (same writer): non-embedded Helvetica (WinAnsi), upright on the page as displayed, page content byte-verbatim, marked `/Artifact <</Type /Pagination /Subtype /Header>>` (or `/Footer`; ISO 32000-1 §14.8.2.2 Table 330). `RunningTextOutcome { pages, first_label }`. ONE undo entry, `CommandKind::StampRunningText`. Refuses before any write: the `stamp_bates` session refusals; `EditError::RunningText(RunningTextError::Empty / Unencodable(char) / Geometry / NoPages / TooWide { page, line, width, room })` — `TooWide` measures every selected page's filled line against its room as `stamp_bates` does, naming the first that overflows; `PageOutOfRange`. **Not yet:** a removal verb, a watermark, date tokens, font/colour choice. CLI: `print --header/--footer` (stamped on the in-memory session for the printed copy only; never saved).
| **Add printer's marks** | `add_printer_marks(&mut self, marks: &printer_marks::PrinterMarks) -> Result<printer_marks::PrinterMarksOutcome, EditError>` | Grows each selected page (`marks.pages`, 0-based; `None` = every page) past its trim box and draws the marks in the new band (ISO 32000-1 §14.11.2). `PrinterMarks::all(label)` / `none(label)`, then the flags `trim` (corner crop marks), `bleed` (bleed marks, skipped where bleed = trim), `registration` (targets at each side's midpoint), `color_bars` (10 CMYK patches along the top), `page_info` (`"label   page n of N"`, Helvetica ≤ 7 pt, bottom band; `info_line(n, count)` previews it); sizes `offset` 6 pt (gap from the trim; widened to clear the bleed), `length` 18 pt, `line_width` 0.25 pt. Per page: `/MediaBox` = `/CropBox` = trim expanded by gap + length; `/TrimBox`, `/BleedBox`, `/ArtBox` written as they resolved (a missing trim box takes the crop box, listed in `PrinterMarksOutcome::trim_assumed`); a clip stream to the bleed box goes before the page's own content streams (byte-identical) and the marks stream after. Marks paint in `[/Separation /All /DeviceCMYK …]` so they land on every plate, inside `/Artifact <</Type /Page>>` (§14.8.2.2 Table 330). `PrinterMarksOutcome { pages, trim_assumed, grown_by }` (`grown_by` = widest band, pt). ONE undo entry, `CommandKind::AddPrinterMarks`. Refuses before any write: the `stamp_bates` session refusals; `EditError::PrinterMarks(PrinterMarksError::NoMarks / Geometry { what, value } / Unencodable(char) / NoPages)`; `PageOutOfRange`. **Not yet:** `/PrinterMark` annotations (§14.11.3), mark style choices, a removal verb. CLI: `print --marks trim,bleed,registration,color-bars,info|all` (printed copy only; never saved), and `print --separations` prints one grey plate per ink. |
| **Decorate a copy for print** | `decorate_for_print(&mut self, decoration: &PrintDecoration) -> Result<PrintDecorationReport, EditError>` | For a session printed and then dropped, never saved. `PrintDecoration` (`#[non_exhaustive]`, `Default`, `is_empty()`): `running_text: Vec<running_text::RunningText>` (stamped in order by `stamp_running_text`), then `marks: Option<printer_marks::PrinterMarks>` (`add_printer_marks`). `PrintDecorationReport { running_text: Vec<RunningTextOutcome> (same order), marks: Option<PrinterMarksOutcome> }`. All or nothing: a refused step undoes the steps before it, then returns that step's error. One undo entry per step. Colour (grayscale/black-only) is a raster step after rendering: `pdfcer_print::output_color::apply_output_color`. CLI: `print --header/--footer/--marks`. |
| **Clear a print copy's page content** (`X078`) | `clear_page_content(&mut self, keep_annotation: impl Fn(&[u8]) -> bool) -> Result<usize, EditError>` (on `page_ops_mut()`) | Removes every page's `/Contents` (an absent `/Contents` is an empty page, ISO 32000-1 §7.7.3.3 Table 30) and unlinks from `/Annots` every annotation whose `/Subtype` bytes `keep_annotation` rejects; returns the number unlinked. `/Resources` and the page boxes stay. For a "form fields only" print with decoration: on the print copy, clear with `\|s\| AnnotationScope::FormFieldsOnly.paints_class(AnnotationClass::of_subtype(s))` (pdfcer-render), then `decorate_for_print`, then render with `AnnotationScope::Document` -- `FormFieldsOnly` skips all page content, so rendering it directly would drop the decoration too. ONE undo entry, `CommandKind::ClearPageContent`; nothing recorded when no page changes. Refuses before any write with the `stamp_running_text` session refusals. CLI: `print --comments fields-only` with `--header/--footer/--marks`. |
| **Snapshot of an open session** (`Pass 756.0`, O458) | `snapshot(&self) -> EditSession` | The general form of the print fork below, for any reader that needs the document as edited on another thread (preflight, comparison, export, print). It shares the parsed base and copies the overlay, with no serialise or reparse, so it costs the edits made so far. It sees every unsaved edit made before the call and none made to `self` after it; nothing done to the snapshot reaches `self`. `self` is only borrowed: its undo/redo, checkpoints and caches are untouched. The snapshot starts with an empty history and its own checkpoint identity, and keeps `self`'s settings and redaction state. `fork_for_print` is a caller of this; rely on `snapshot` for non-print readers. |
| **Print copy of an open session** (`G243`) | `fork_for_print(&self) -> EditSession`; `decorated_for_print(&self, decoration: &PrintDecoration) -> Result<(EditSession, PrintDecorationReport), EditError>` | `fork_for_print` is `snapshot` for a printed copy: an independent session showing what `self` shows now, with no serialise or reparse: it shares the parsed base and copies the overlay, so it costs the edits made so far. `self` is only borrowed: its undo/redo, checkpoints and caches are untouched, and nothing done to the fork reaches it. The fork starts with an empty history and its own checkpoint identity, and keeps `self`'s settings and redaction state (a pending deferred redaction still refuses ordinary saves on the fork). `decorated_for_print` forks and runs `decorate_for_print` on the fork; on a refusal the fork is dropped. Render or print the fork, then drop it. |
| **Print-ready copy** (`G273`) | `to_print_ready_bytes(&self, free_text_c: FreeTextC) -> Result<PrintReadyCopy, PrintReadyError>`; `to_print_ready_bytes_with_layers(&self, free_text_c: FreeTextC, current_off: &BTreeSet<ObjId>) -> Result<PrintReadyCopy, PrintReadyError>` for an interactive viewer: `current_off` is the layers hidden on screen now, `Print` usage (ISO 32000-1 §8.11.4.5) applies over it, and the result is written as the copy's default state with `/AS` removed; report `layers_changed_for_print`. The plain call keeps the document's default layer state, as the clause requires of a batch print; report `layers_with_print_setting` | One finished PDF for a print service that takes a file and may not draw annotations itself. Takes the document as it stands, unsaved edits included; `self` is only borrowed and gains no undo entry. An annotation prints by ISO 32000-1 §12.5.3 Table 165: Hidden clear and Print set, whatever NoView says, unless Invisible applies to a non-standard type. Those burn over the page in `/Annots` order, every type included (3D poster, form field, media, locked, action-carrying), keeping `/OC` and NoRotate placement; an annotation's `/CA` is not applied over its appearance stream (ISO 32000-1 Table 170), and a look generated for an `/AP`-less one has the `/CA` drawn into it. Everything else interactive is absent: the copy has no `/Annots`, `/AcroForm` or `/Perms`, and is rebuilt without object streams or anything unreachable, so an embedded 3D model, an unprinted note and earlier revisions are not in the file. Numbering changes, so it is never an edit of the source. A markup annotation or field with no look gets the one pdfcer draws. `PrintReadyCopy { bytes, report }`, both `#[non_exhaustive]`. `PrintReadyReport`: `burned`, `printed_not_on_screen`, `redaction_marks` (a burned mark removes nothing), `not_printing`, `lost: Vec<PrintReadyLoss { page_index, subtype, reason }>` (set to print, nothing to paint; a Link or Widget with no look is not listed), `appearances_drawn`, `fields_generated`, `decrypted`, `signatures_dropped`, `layers_with_print_setting` (left to the print service), `dynamic_xfa` (the copy holds placeholder pages), `disclosures: Vec<String>` (the above as sentences; show them off-canvas). **Encrypted:** the copy is unencrypted, since a print service takes no password; hand it over and drop it. **Errors** (`PrintReadyError`): `PrintingForbidden` when a non-owner password lacks Table 22 bit 3; `LowQualityPrintingOnly` when it lacks bit 12 (rasterise the pages instead); `Edit(EditError)`, e.g. objects hidden by a certification; `Write(WriteError)`, including `RedactionPending` and `HybridFullRewrite` for an encrypted hybrid-reference file. CLI: `pdfcer print-ready`. |

### 1.34 Editable export, compiled back into the session (1) — `Pass 472.0`, `Pass 473.0`

| I want to… | Call | Returns |
|---|---|---|
| **Compile a hand-edited export back into the open session** | `import_editable(&mut self, edited: &Document) -> Result<editable::ImportReport, EditError>` | G113. `edited` is a reopened `editable::export(&session)` the operator changed in a text editor. Diffed against the session's **current** state (unsaved edits included), exactly as `editable::import` diffs two documents: changed objects are replaced, objects the export added are created under their exported numbers (later allocations start above them), objects it dropped are deleted. A stream's bytes are staged literally with `/Length` set to match; the export carried no `/Filter`. Nothing is written to disk — Save commits, incremental by default. No change → no undo entry; otherwise ONE, `CommandKind::ImportEditable`. `ImportReport { modified, added, removed, unchanged, streams_matched_after_decode, base }` (`#[non_exhaustive]`). The edit is applied whatever `base` says: a shell that wants the CLI's refusal compares `editable::recorded_base(&edited)` with `Some(editable::fingerprint(&session))` before calling. Refusals, before any write: `DocumentEncrypted` (ModifyContents forbidden) and the certification refusal. Use this rather than `editable::import(&Document, &Document)` on an open session: that returns a `DirtySet` relative to the session's **base**, and saving it drops the session's own unsaved edits. CLI: none (the CLI has no session); `pdfcer import-structure` is the file-to-file route. |

**The free functions beside it** (`pdfcer_model::editable`):

- `export<S: EditableSource + ?Sized>(src: &S) -> Result<Vec<u8>, EditableError>` — a `Document` or an `EditSession` (G113: the session's unsaved edits are in the export). Every export's header carries `%PdfcerExportBase sha256:<64 hex>`, the `fingerprint` of `src`. A comment line, not a key: ISO 32000-1 Annex E.1 forbids private trailer keys, and an `/Info` or catalog key would read as an edit.
- `fingerprint<S: EditableSource + ?Sized>(src: &S) -> Fingerprint` (`[u8; 32]`) — SHA-256 over **content**: every live object in id order, dictionary keys sorted, streams decoded, `/Filter` `/DecodeParms` `/Length` ignored, `/XRef` and `/ObjStm` streams and the trailer skipped. A no-op save, a re-compression, object-stream expansion or a reopen leaves it unchanged; any change to an object's value changes it. A session fingerprints the same as itself saved and reopened.
- `recorded_base(edited: &Document) -> Option<Fingerprint>` — the marker, looked for in the first 4096 bytes; `None` for an export older than G112 or one whose marker line was removed.
- `ImportReport::base: ExportBase` (`#[non_exhaustive]`, `Default` = `Unrecorded`): `Matches` (exported from exactly this state), `Differs` (from another state — compiling it reverts every change made since), `Unrecorded`. `editable::import` and `import_editable` report it and still build the change set; refusing is the caller's decision. `pdfcer import-structure` prints `base=matches|differs|unrecorded`, refuses `differs` with exit 9 unless `--allow-stale-base` is passed (then warns), and notes `unrecorded`.
- `EditableSource` — sealed; implemented for `Document` and `EditSession` only.

### 1.35 Optimize (3) — `Pass 616.1`, decision 191

| I want to… | Call | Returns |
|---|---|---|
| Plan a size reduction | `plan_optimize(&self, &optimize::OptimizeSettings) -> Result<optimize::OptimizePlan, optimize::OptimizeError>` | Every encoding performed in memory; changes nothing. Refuses `Encrypted` always and `Signed` unless `allow_signed`. |
| Commit the plan | `apply_optimize(&mut self, &optimize::OptimizePlan) -> Result<usize, optimize::OptimizeError>` | ONE undo entry, `CommandKind::Optimize { count }`; an empty plan commits nothing. `StalePlan { id }` if an object changed since planning. The plan's navigation clean-up (`plan.cleanup`) is applied in the same entry and counted; `CleanupFailed { id, reason }` rolls everything back. |
| Write it, only if smaller or it removes something | `save_optimized(&self, &optimize::OptimizePlan, &SaveOptions, &optimize::RebuildOptions) -> Result<(optimize::OptimizedFile, Option<optimize::RebuildReport>), WriteError>` | A full rewrite as `Smaller(bytes)`, `NotSmaller { bytes, original }` (not smaller, but the applied plan removes content, so it is written), or `KeptOriginal { original, rewritten }`; then, unless `RebuildOptions::is_none()`, a structure rebuild (unreferenced removal, duplicate merging, object streams, or linearization, which is written even when larger, as `NotSmaller`) whose report is the second value; `WriteError::NothingToLinearize` when linearizing a document with no page. ⚠️ Destroys every existing signature, like `to_full_bytes`; a rebuild also renumbers every object. |
| Fit a byte budget | `optimize_to_budget(&mut self, &optimize::OptimizeSettings, max_bytes: u64, &SaveOptions) -> Result<optimize::budget::BudgetFit, optimize::budget::BudgetError>` | Tries the settings as given (step 0), then, if the file is over `max_bytes`, bisects a ladder (steps 1 to `budget::LAST_STEP` = 11) that writes colour and grey images as JPEG at quality 80, 70 ... 30, then resamples them to 200, 150, 120, 96, 72 ppi; a lower quality or ppi already on `images` or the default stream action is kept, the operator's `rules` and `objects` win over the ladder, bilevel and indexed images are never touched. Each trial plans, applies, saves and reverts; at most six trials. The session is left holding the chosen step applied as ONE undoable command. `BudgetFit { plan, file, structure, step, attempts: Vec<BudgetAttempt { step, quality, ppi, bytes }>, met }`: `file` and `structure` are what `save_optimized` returned for that step, so write `file` directly; `met == false` means even step 11 missed and `file` is the closest. `BudgetError::{Optimize(OptimizeError), Write(WriteError)}`; the session is unchanged on error. |

**Detail: `03-capabilities.md`, part 15.**

### 1.36 Ink Manager (3) — `Pass 748.3`

| I want to… | Call | Returns |
|---|---|---|
| List the inks | `inks(&self) -> prepress::InkList` | `prepress::inks` over the session's current state; show a note beside the list when `complete` is false. |
| Print one spot as another | `alias_ink(&mut self, from: &str, to: &str) -> Result<prepress::InkEditReport, EditError>` | Renames `from` in every `Separation`/`DeviceN` space, `DeviceN` `/Colorants` and `/MixingHints` keys and `/SeparationInfo /DeviceColorant`. ONE undo entry (`CommandKind::AliasInk`); nothing committed when nothing changes. Names are spelled as `InkUse::name` is (`#XX` is one byte); a `/DeviceColorant` renamed counts in `spaces`; a reference naming `from` is replaced by the new name, never rewritten. A `DeviceN` naming both inks is refused in the report. `InkNameRefused { name, reason }` for an empty, `All`/`None`, over 127 decoded bytes, a zero byte, a `#` without two hex digits, process `from`, or `from == to`. `InkAliasRefused { reason }`, nothing changed, when the search was cut short (nesting past 24, 2^22 values, a `DeviceN` of more than 32 names) or a rename would change an object a refused `DeviceN` reaches. Resolves `Check::SpotNotAllowed` for `from`. CLI: `pdfcer alias-ink IN --from A --to B -o OUT [--mode] [--verify-undo]`. |
| Convert spots to CMYK | `spot_to_process(&mut self, &prepress::InkSelection) -> Result<prepress::InkEditReport, EditError>` | Evaluates each space's own tint transform where its alternate is `DeviceCMYK`; anything else is refused in the report (colour conversion is icccer's). ONE undo entry (`CommandKind::SpotToProcess`). CLI: `pdfcer spot-to-process IN [--ink NAME]... -o OUT [--mode] [--verify-undo]`. |

Both edits are document edits, unlike Acrobat's output-time Ink Manager.
Show every `refused`, `overprint_lost` and `disclosures` entry off-canvas.
Errors besides `InkNameRefused` and `InkAliasRefused`: `DocumentEncrypted` (no modify permission)
and the strict certification gate. **Detail: `03-capabilities.md`, part 18.**

### 1.37 Convert colours (1) — `Pass 748.4`

| I want to… | Call | Returns |
|---|---|---|
| Convert RGB, Lab, calibrated, grey and CMYK colours to one ICC profile | `convert_colours(&mut self, scope: &prepress::ConvertScope, conversion: &prepress::ColourConversion, converter: &dyn prepress::ColourConverter) -> Result<prepress::ConvertColoursReport, EditError>` | Content colours, images (re-encoded 8-bit Flate), `Indexed` lookups and axial/radial shadings in the selected source families become the destination's device colour. `ColourConversion::device_cmyk: Option<Vec<u8>>` (default `None`) also converts `DeviceCMYK`, read as that CMYK profile's values (`SourceFamily::DeviceCmyk`; a `/DefaultCMYK` is kept, `ICCBased` CMYK never converts), with a disclosure that the source is inferred. **The conversion is injected** (core cannot depend on render or icccer, decision 064); pass `pdfcer_render::convert_colours::IcccerConverter::new()`. ONE undo entry, `CommandKind::ConvertColours`; nothing to convert → `changed` empty, no entry. CLI: `pdfcer convert-colours IN [--profile ICC] [--from rgb,icc-rgb,lab,cal-rgb,grey] [--cmyk-source ICC] [--intent perceptual\|relative\|saturation\|absolute\|own] [--convert-black] [--no-bpc] [--embed-intent SUBTYPE] [--pages LIST] -o OUT [--mode] [--verify-undo]`. |

Errors: `ColourConversionRefused { reason }` (no source selected, the
destination is not a grey/RGB/CMYK device profile, `OutputIntent` asked for
and the document has none with a readable profile, the page tree cannot be
read), `PageOutOfRange { index, count }`, `DocumentEncrypted` and the strict
certification gate. All refusals write nothing. Show `by_source`,
`out_of_gamut`, every `images`, `unconverted`, `output_intent` and
`disclosures` entry off-canvas. **Detail: `03-capabilities.md`, part 22.**

### 1.38 Convert to PDF/X (1) — `Pass 748.6`

| I want to… | Call | Returns |
|---|---|---|
| Convert a document to one PDF/X level and claim it only if it validates | `convert_to_pdfx(&mut self, level: preflight::PdfxLevel, conversion: &prepress::PdfxConversion, flattener: &dyn transparency::TransparencyFlattener, converter: &dyn prepress::ColourConverter) -> Result<prepress::PdfxConversionReport, EditError>` | Runs `flatten_transparency` (X-1a/X-3 only), the optional `spot_to_process`, `convert_colours` to the intent's profile with it embedded as the `GTS_PDFX` output intent, and inferred trim boxes; writes the claim (Info + XMP); re-validates with `validate_pdfx`; keeps the claim only when the verdict is not `Fails` (with `require_conforms`, only `Conforms`). **Both engines are injected** (decision 064): pass `pdfcer_emf::RecordingFlattener::new()` and `pdfcer_render::convert_colours::IcccerConverter::new()`. ONE undo entry, `CommandKind::ConvertToPdfx`; a refused claim leaves the document unchanged and no entry, unless `keep_partial` (the steps, without the claim, as one entry). CLI: `pdfcer convert-pdfx IN --level x-1a\|x-1a:2001\|x-3\|x-3:2002\|x-4 --icc ICC [--condition NAME] [--title T] [--json] [--write-partial] [--require-conforms] -o OUT [--mode] [--verify-undo]`; exit 18 on a refused claim. |
| Convert a document to one PDF/A level (conformance B) and claim it only if it validates | `convert_to_pdfa(&mut self, level: preflight::PdfaLevel, conversion: &preflight::PdfaConversion) -> Result<preflight::PdfaConversionReport, EditError>` | With `PdfaConversion::remove_signatures` (default off; implies `allow_signed` and lifts the certification gate) first removes every signature: each signed field loses `/V` and keeps its appearance, the catalog `/Perms` (certification, usage rights) and AcroForm `/SigFlags` go, each disclosed (IA-X2); optionally `embed_fonts`; removes every action PDF/A forbids (widget `/A`, `/AA` on catalog/pages/widgets/fields, document JavaScript, forbidden action types and named actions; listed in `removed_actions`); writes the derived look as `/AP` for each markup annotation with none (`bake_missing_appearances`; disclosed as inferred, with any widened `/Rect`; IA-7); burns each annotation of a subtype the level forbids into its page (`flatten_annotations`), deleting one that cannot be burned, both disclosed (IA-1, IA-2); at 1b sets a translucent annotation's `/CA` to 1 (disclosed; IA-3); a look generated for an `/AP`-less annotation is opaque at 1b and carries the `/CA` at 2b/3b; sets every annotation's `/F` to print and show (a hidden one made visible is disclosed), keeps only `/N` in each `/AP` (rollover/down removed, disclosed), puts a button's stream `/N` under its `/AS` state and reduces any other annotation's state dictionary to the `/AS`-selected stream (written as a direct `/AP`, so a shared one is never edited; IA-4 to IA-6, IA-8 to IA-10); moves every file specification held inline (an annotation `/FS`, a name-tree value, an `/AF` entry) into its own object so the attachment steps reach it (a step line); at 2b/3b gives each attachment both `/F` and `/UF`, and at 3b a MIME `/Subtype` from the file extension (else `application/octet-stream`; disclosed as inferred), `/AFRelationship /Unspecified` (disclosed) and a catalog `/AF` entry (EO-3, EO-5 to EO-7); with `PdfaConversion::remove_attachments` (default off) removes the embedded files the level forbids (all at 1b with the `/EmbeddedFiles` tree; at 2b each that is not PDF/A-1/-2), each disclosed, keeping the file specifications; without it they are kept, disclosed, and the claim refused (EO-1, EO-2, EO-4); keeps or shares a `GTS_PDFA1` output intent or embeds `output_profile` (RGB `mntr`/`prtr`, ICC v2 at 1b, below v5 otherwise; an unusable one is disclosed, not embedded); when the AcroForm sets `/NeedAppearances`, generates every text/choice field appearance from its value and drops the flag (IA-11; disclosed as inferred), and without the flag generates those with no appearance; then moves each direct widget with no `/AP /N` out of its page's `/Annots` into its own object (a step line) and gives every widget still without `/AP /N` one: pdfcer's check box (on state from `/AS`, else `/V`, else `Yes`; `/AS` follows `/V`) or push button artwork (`/N` a one-state dictionary, IA-9), else an empty form XObject (signature boxes, empty fields, widgets with no field), each kind disclosed (IA-12, IA-7); for a static XFA form removes the AcroForm `/XFA` and any `/NeedsRendering`, keeping the AcroForm fields (IA-13, IA-14; disclosed), while a dynamic one is disclosed, not converted (run `materialize_xfa` first); at 2b/3b installs each of `PdfaConversion::default_profiles` (RGB, CMYK or grey by its header; class `prtr`/`mntr`/`scnr`/`spac`, below v5) as `/DefaultRGB`, `/DefaultCMYK` or `/DefaultGray` in every resource dictionary (pages, page-tree nodes, forms, patterns, Type 3 fonts; an existing entry kept) when a page paints that device family and the output intent does not cover it (CS-4 to CS-6; ISO 32000-2 §8.6.5.6), each disclosed; unused at 1b (disclosed); adds a trailer `/ID`; writes the claim (dated Info, unfiltered XMP with `pdfaid:part`/`conformance B` and every Info text entry mirrored). Validates **the bytes an incremental save would write** (`validate_pdfa`), so the file-structure rows are measured. Keeps the claim unless the verdict is `Fails` (with `require_conforms`, only `Conforms`); an `Unconfirmed` claim is disclosed. ONE undo entry, `CommandKind::ConvertToPdfa`; a refused claim leaves the document unchanged and no entry, unless `keep_partial`. Refuses a signed document with `EditError::SignedInputRefused { signatures }` unless `allow_signed` (then disclosed). Not converted, still reported: a forbidden annotation that is a direct object (disclosed), a missing appearance pdfcer cannot derive (a radio button with no on-state name: no `/AS`, and not a lone kid whose field `/V` names it; other subtypes; a callout with a malformed `/CL` gets its box alone, the line disclosed), transparency at 1b (unless `convert_to_pdfa_using` with a flattener), colour beyond the intent neither converted by `convert_to_pdfa_using` nor covered by a matching `default_profiles` entry (default spaces unused at 1b), forbidden attachments without `remove_attachments`, a dynamic XFA form. CLI flags `--remove-attachments`, `--default-icc` (repeatable). **Save incrementally or with `ProducerPolicy::Preserve`**: a full rewrite that sets `/Producer` breaks the `pdf:Producer` mirror (MD-26). CLI: `pdfcer to-pdfa` (saves with `ProducerArg::Preserve`). |
| Convert to PDF/A with the engines pdfcer-core lacks | `convert_to_pdfa_using(&mut self, level: preflight::PdfaLevel, conversion: &preflight::PdfaConversion, engines: preflight::PdfaEngines<'_>) -> Result<preflight::PdfaConversionReport, EditError>` | `convert_to_pdfa`, plus each engine `PdfaEngines` carries (`PdfaEngines::new().with_flattener(..).with_converter(..)`; a missing one skips its step and discloses what it would have fixed). **Flattener**: at `PdfaLevel::A1b` (ISO 19005-1 §6.4 forbids transparency; TG-1 to TG-6) first flattens every page's content with `PdfaConversion::flatten` (`flatten_transparency`; a `FlattenOptions`, default 300 ppi, keep text and strokes); reported in `PdfaConversionReport::flatten` and a step line; annotations using transparency are left and disclosed; not called at 2b/3b. **Converter**: after the output intent is settled, when a page paints `DeviceRGB` and the intent's profile is not RGB (CMYK or grey; PAI-CS-4), converts `DeviceRGB` only (ICC RGB, CalRGB and Lab untouched) to the intent's profile with `convert_colours` (`ColourDestination::OutputIntent`), unless at 2b/3b a `default_profiles` RGB entry will cover it; reported in `PdfaConversionReport::colours`, a step line, and one disclosure per unconverted object. `DeviceCMYK` beside a non-CMYK intent (and no CMYK default at 2b/3b) converts the same way when a CMYK `default_profiles` entry was supplied (read as that profile, `device_cmyk`, disclosed as inferred; at 1b too); with none it is disclosed and left. Same undo entry, errors and claim rule as `convert_to_pdfa`. pdfcer-core rasterises and converts nothing itself: the CLI passes `pdfcer_emf::RecordingFlattener` and `pdfcer_render::convert_colours::IcccerConverter`. CLI: `pdfcer to-pdfa`. |

**Why a verb and not a script over the five verbs:** the claim must never be
written for a file that does not conform, and only validating the
document *with the claim written* can say whether it does (several rows
read the claim itself). That needs a commit that can be taken back
unseen, which only the session can do; a caller composing the verbs would
leave a non-conforming claim in the undo history.

Errors: `ColourConversionRefused`, `PageOutOfRange` and the flatten refusals
of the verbs it runs (each reverts everything), `DocumentEncrypted` and
the strict certification gate. Show `steps`, every `disclosures` entry and,
on a refusal, `validation`'s findings off-canvas. **Detail:
`03-capabilities.md`, part 23.**

### 1.39 PDF/UA fixups (8) — `Pass 748.8`

Each fixup is its own verb with its own undo step; `fix_pdfua` runs them
in order as ONE undo step. **Detail and the disclosure contract:
`03-capabilities.md` §24.**

| I want to… | Call | Returns |
|---|---|---|
| Validate the session against PDF/UA | `validate_pdfua(&self, part: preflight::PdfuaPart) -> preflight::PdfuaReport` | `preflight::validate_pdfua` over the session's current state. The header row (PUI-V-6.1-1) is answered from the base file's bytes, which a session view does not carry. |
| Read the document language | `document_language(&self) -> Option<String>` | The catalog `/Lang`, decoded; `None` when absent. |
| Set the document language | `set_document_language(&mut self, tag: &str) -> Result<bool, EditError>` | Writes catalog `/Lang` (ISO 32000-1 §14.9.2.2; ISO 14289-1 §7.2). `false` and no undo entry when it already holds `tag`. ONE undo entry, `CommandKind::SetDocumentLanguage`. Refuses `LanguageTagMalformed` (not BCP 47 shaped: a primary subtag of 1–8 letters, then subtags of 1–8 letters or digits, joined by `-`; the same test as validation's PUI-V-7.2-29). |
| Show the title in the window bar | `set_display_doc_title(&mut self, title: Option<&str>) -> Result<DocTitleOutcome, EditError>` | Sets `/ViewerPreferences /DisplayDocTitle true` and ensures an XMP `dc:title` (ISO 14289-1 §7.1 ¶8, ¶10). Title source, in order: the packet's own (`DocTitleSource::Existing`), `title` (`Supplied`, also written to Info `/Title`), Info `/Title` (`CopiedFromInfo`). **Never invents one:** none of the three → `DocumentTitleMissing`. Creates a packet when the file has none (`packet_created`). ONE undo entry, `CommandKind::SetDisplayDocTitle`; `changed == false` writes nothing. Refuses `XmpPacketUnwritable { reason }` for a packet that cannot be read or rewritten. |
| Set tab order on annotated pages | `set_pdfua_tab_order(&mut self, part) -> Result<Vec<usize>, EditError>` | Every page with annotations whose `/Tabs` the part does not permit gets `/S` (UA-1 permits `S` only, §7.18.3; UA-2 `A`/`W`/`S`, ISO 14289-2 §8.9.3.3). Returns the pages changed (0-based). ONE undo entry, `CommandKind::SetPdfuaTabOrder`. |
| Mark untagged content as artifacts | `mark_untagged_as_artifacts(&mut self, pages: &[usize]) -> Result<ArtifactMarkReport, EditError>` | Wraps content that is neither tagged nor an artifact in `/Artifact BMC … EMC` (ISO 32000-1 §14.8.2.2.2) on tagged pages (empty `pages` = all). Only changed streams are rewritten; wraps never split `BT`/`ET`, `q`/`Q` or `BX`/`EX`. `ArtifactMarkReport { marked: Vec<(page, items)>, sequences, items, skipped: Vec<(page, reason)>, disclosures }`. **An inference** — disclose `disclosures`. ONE undo entry, `CommandKind::MarkUntaggedAsArtifacts`. Refuses `DocumentNotTagged` (no `/StructTreeRoot`), `PageOutOfRange`. |
| Write the conformance claim | `write_pdfua_identification(&mut self, part) -> Result<bool, EditError>` | Writes XMP `pdfuaid:part` (and `pdfuaid:rev 2024` for UA-2, ISO 14289-2 §5) **only when `validate_pdfua` finds no error outside the identification rows themselves**, and for UA-2 only on a PDF 2.0 file. Otherwise `PdfuaIdentificationWithheld { part, reasons }`, one reason per remaining failure. `false` when the claim is already there. ONE undo entry, `CommandKind::WritePdfuaIdentification`. |
| Run every fixup and re-validate | `fix_pdfua(&mut self, part, options: &FixPdfuaOptions) -> Result<FixPdfuaReport, EditError>` | Language → DisplayDocTitle → TabOrder → Artifacts → Identification. A fixup that refuses is reported, not raised. `FixPdfuaOptions::default().with_lang(..).with_title(..)` (`#[non_exhaustive]`). `FixPdfuaReport { results: Vec<PdfuaFixupResult { fixup: PdfuaFixup, outcome: PdfuaFixupOutcome, detail }>, disclosures, validation }`, `identified()`. Outcomes: `Applied`, `AlreadyDone`, `Refused`, `Skipped`. ONE undo entry, `CommandKind::FixPdfua`. CLI: `pdfcer fix-pdfua IN [--part 1\|2] [--lang TAG] [--title TEXT] [--json] -o OUT [--mode] [--verify-undo] [--in-place]`. |

Every verb also refuses `DocumentEncrypted` (no modify permission) and the
certification gate. Every outcome struct is `#[non_exhaustive]`.

### 1.40 Preflight fixups (2) — `Pass 748.9`

A preflight finding answered by an edit. Both verbs run as ONE undo step
(`CommandKind::ApplyFixup`), never raise, and return a
`preflight::FixupReport`. **Detail and the disclosure contract:
`03-capabilities.md` §26.**

| I want to… | Call | Returns |
|---|---|---|
| Run one fixup over a finding, a rule or the document | `apply_fixup(&mut self, fixup: &preflight::Fixup, scope: &preflight::FixupScope<'_>, tools: &preflight::FixupTools<'_>) -> preflight::FixupReport` | One `FixupStep`: outcome (`Applied`, `NothingToDo`, `Failed`, `Unavailable`), `count`, `changed`, `not_done`, `disclosures`. `FixupScope::Finding(&f)` reaches the finding's page (its image, for a downsample); `Rule { rule_id, findings }` the pages of that rule's violations (`rule_id` also matches `rule_id/…` sub-rules); `All` every page. A narrowed scope with no violation → `Unavailable`, nothing written. `undo_entries` is 1 when anything was written, 0 otherwise, and 0 when called inside an open undo group (the group owns the step). |
| Run every fixup a profile's failing rules name | `apply_profile_fixups(&mut self, profile: &preflight::Profile, report: &preflight::PreflightReport, tools: &preflight::FixupTools<'_>, suggest: bool) -> preflight::FixupReport` | One step per distinct fixup, in rule order, each scoped to its rule's violations; two rules naming the same fixup run it once with both `rule_ids`. A failing rule with no fixup gets an `Unavailable` step named `none`, or, with `suggest`, `Fixup::suggested(&rule.check)`. ONE undo step for the whole run. |

Every verb also refuses (as a `Failed` step, not an `Err`)
`DocumentEncrypted` (no modify permission) and the certification gate.
`FixupReport`, `FixupStep` and `FixupTools` are `#[non_exhaustive]`.

### 1.41 Revision, settings, layers and output handles (8 accessors) — `Pass 946.0`

Verbs on these four areas live on handles (decision 236). Names, arguments,
returns and errors are unchanged. Tables elsewhere in this document that write
`<verb>(&self, …)` for these verbs mean the handle call.

| Accessor | Borrow | Holds |
|---|---|---|
| `revision(&self)` | `&` | where the session stands against its base revision (shared borrow, `Copy`): `undo_kind`, `redo_kind`, `undo_kinds`, `redo_kinds`, `redo_depth`, `dirty_set`, `to_full_bytes_decomposing_containers`, `checkpoint`, `export_history`, `snapshot`, `info_bytes`, `info_text`, `page_slots` |
| `revision_mut(&mut self)` | `&mut` | moves it: rollback, history import, commit (exclusive borrow): `rollback`, `import_history`, `commit (crate-internal)` |
| `settings(&self)` | `&` | reads the authoring preferences (`Copy`): `quad_point_order`, `widget_tab_tail`, `rich_style_precedence`, `tab_row_tolerance` |
| `settings_mut(&mut self)` | `&mut` | sets them (not undoable): `set_quad_point_order`, `set_widget_tab_tail`, `set_rich_style_precedence`, `set_tab_row_tolerance` |
| `layers(&self)` | `&` | layer queries: `read`, `read_with`, `list` (`Copy`; additive) |
| `layers_mut(&mut self)` | `&mut` | layer edits, each one undo entry: `set_layer_properties`, `add_layer`, `delete_layer`, `flatten_layers`, `merge_layers`, `add_layer_folder`, `rename_layer_folder`, `delete_layer_folder`, `move_layer_node`, `set_objects_layer` |
| `output(&self)` | `&` | save-time transforms that leave the session unchanged (`set_encryption`): `set_encryption` |
| `output_mut(&mut self)` | `&mut` | encryption re-key and removal, PDF/UA language, tab order, title and identification: `set_permissions`, `remove_encryption`, `set_document_language`, `set_pdfua_tab_order`, `set_display_doc_title`, `write_pdfua_identification` |
| `history(&self)` | `&` | undo/redo and unsaved-state queries (`Copy`): `is_modified`, `can_undo`, `can_redo`, `undo_depth`, `changes_structure` |
| `history_mut(&mut self)` | `&mut` | undo, redo and command folding: `undo`, `redo`, `coalesce_last`, `coalesce_last_same` |

`set_objects_layer` is on `layers_mut()`; `PDF/A` and `PDF/X` conversions are on `output_mut().pdfa()` and `preflight_mut()` (§1.30a). `rc4_append` and the refusal readers are on `output()`, `set_rc4_append` on `output_mut()`. `set_encryption` takes `&self`, so it is on `output()`, not `output_mut()`.

### 1.30b History and sub-handles — moved in 0.203.0 (`Pass 961.0`)

Decision 237 brings `EditSession` to 49 inherent methods. Undo, redo and the
history queries move to `history()` (`History<'_>`, `Copy`) and `history_mut()`
(`HistoryMut<'_>`, exclusive borrow); six accessors become sub-handles of an
existing handle and return the same type as before, so migrating is a path
change only. Each sub-handle consumes its parent handle
(`let shapes = session.annotations_mut().shapes();` keeps the full borrow).

| Old (moved in 0.203.0) | New |
|---|---|
| `session.is_modified()` | `session.history().is_modified()` |
| `session.can_undo()` | `session.history().can_undo()` |
| `session.can_redo()` | `session.history().can_redo()` |
| `session.undo_depth()` | `session.history().undo_depth()` |
| `session.changes_structure()` | `session.history().changes_structure()` |
| `session.undo()` | `session.history_mut().undo()` |
| `session.redo()` | `session.history_mut().redo()` |
| `session.coalesce_last(..)` | `session.history_mut().coalesce_last(..)` |
| `session.coalesce_last_same(..)` | `session.history_mut().coalesce_last_same(..)` |
| `session.annotation_shapes()` | `session.annotations().shapes()` |
| `session.annotation_shapes_mut()` | `session.annotations_mut().shapes()` |
| `session.three_d_mut()` | `session.annotations_mut().three_d()` |
| `session.nodes_mut()` | `session.objects_mut().nodes()` |
| `session.pdfa_mut()` | `session.output_mut().pdfa()` |
| `session.optimize()` | `session.output().optimize()` |
| `session.optimize_mut()` | `session.output_mut().optimize()` |

### 1.30a Verbs moved to the optimize, deskew, import, preflight and PDF/A handles

These `EditSession` verbs moved to feature handles; names, arguments, returns
and errors are unchanged, except that `place_page_artwork` on the handle returns
the import crate's `StampedPage`. `PdfaMut`, `OptimizeView`, `OptimizeMut`,
`DeskewMut`, `ImportMut`, `Preflight` and `PreflightMut` are aliases of the
feature crates' generic handles over `EditSession`.
The accessors are `preflight(&self)`, `preflight_mut(&mut self)`,
`deskew_mut(&mut self)` and `import_mut(&mut self)`; the optimize and PDF/A
handles are sub-handles of `output()`/`output_mut()`.

| Old | New |
|---|---|
| `session.plan_optimize(..)` | `session.output().optimize().plan_optimize(..)` |
| `session.save_optimized(..)` | `session.output().optimize().save_optimized(..)` |
| `session.apply_optimize(..)` | `session.output_mut().optimize().apply_optimize(..)` |
| `session.optimize_to_budget(..)` | `session.output_mut().optimize().optimize_to_budget(..)` |
| `session.page_scan_image(..)` | `session.deskew_mut().page_scan_image(..)` |
| `session.detect_image_skew(..)` | `session.deskew_mut().detect_image_skew(..)` |
| `session.deskew_image(..)` | `session.deskew_mut().deskew_image(..)` |
| `session.deskew_image_with(..)` | `session.deskew_mut().deskew_image_with(..)` |
| `session.upscale_image(..)` | `session.deskew_mut().upscale_image(..)` |
| `session.replace_image(..)` | `session.deskew_mut().replace_image(..)` |
| `session.add_emf(..)` | `session.import_mut().add_emf(..)` |
| `session.add_emf_on_layer(..)` | `session.import_mut().add_emf_on_layer(..)` |
| `session.add_svg(..)` | `session.import_mut().add_svg(..)` |
| `session.add_svg_on_layer(..)` | `session.import_mut().add_svg_on_layer(..)` |
| `session.place_page_artwork(..)` | `session.import_mut().place_page_artwork(..)` |
| `session.place_page_content(..)` | `session.import_mut().place_page_content(..)` |
| `session.document_language(..)` | `session.preflight().document_language(..)` |
| `session.validate_pdfua(..)` | `session.preflight().validate_pdfua(..)` |
| `session.apply_fixup(..)` | `session.preflight_mut().apply_fixup(..)` |
| `session.apply_profile_fixups(..)` | `session.preflight_mut().apply_profile_fixups(..)` |
| `session.fix_pdfua(..)` | `session.preflight_mut().fix_pdfua(..)` |
| `session.mark_untagged_as_artifacts(..)` | `session.preflight_mut().mark_untagged_as_artifacts(..)` |
| `session.convert_to_pdfx(..)` | `session.preflight_mut().convert_to_pdfx(..)` |
| `session.convert_to_pdfa(..)` | `session.output_mut().pdfa().convert_to_pdfa(..)` |
| `session.convert_to_pdfa_using(..)` | `session.output_mut().pdfa().convert_to_pdfa_using(..)` |
| `session.xmp_sync(..)` | `session.settings().xmp_sync(..)` |
| `session.set_xmp_sync(..)` | `session.settings_mut().set_xmp_sync(..)` |
| `session.rc4_append(..)` | `session.output().rc4_append(..)` |
| `session.encryption_refusal(..)` | `session.output().encryption_refusal(..)` |
| `session.encryption_refusal_cause(..)` | `session.output().encryption_refusal_cause(..)` |
| `session.set_rc4_append(..)` | `session.output_mut().set_rc4_append(..)` |

### 1.43 Form refusals and previews, and page stamping on their handles — `Pass 946.2`

Twelve more verbs live on the feature handles (decision 236); names, arguments,
returns and errors are unchanged. Redaction, signing and attachment verbs were
already on `redaction()`/`redaction_mut()`, `signing()`/`signing_mut()` and
`attachments()`/`attachments_mut()`.

| Handle | Verbs |
|---|---|
| `forms()` | `reset_preview`, `adopt_preview`, `fill_refusal`, `flatten_refusal`, `deletion_refusal`, `rename_refusal` |
| `forms_mut()` | `purge_password_values`, `regenerate_appearances` |
| `page_ops_mut()` | `stamp_bates`, `remove_bates`, `stamp_running_text`, `add_printer_marks` |

### 1.44 Font embedding, DR font promotion and Replace Text on their handles — `Pass 953.0`

`fonts()` (queries) and `fonts_mut()` (edits) are the font handles, generic over
`pdfcer_fontsub::verbs::session::FontSubHost`; names, arguments, returns and
errors are unchanged.

| Handle | Verbs |
|---|---|
| `fonts()` | `unembed_preview`, `unembed_refusal`, `embed_preview`, `embed_refusal` |
| `fonts_mut()` | `unembed_fonts`, `embed_fonts` |
| `forms_mut()` | `promote_inline_dr_fonts` |
| `annotations_mut()` | `add_replace_text` |

### 1.45 OCR layers, `/Info` editing, prepress and print copies on their handles — `Pass 958.0`

Seventeen more verbs live on handles (decision 236); names, arguments, returns
and errors are unchanged. No accessor was added: the inherent-method budget
of 49 is already exceeded by the existing accessors, so the prepress verbs join
`output()`/`output_mut()` (what a save or a printed copy carries, beside PDF/X
and `set_display_doc_title`, which already writes `/Info /Title`). `OcrPageLayer`
moved to `pdfcer_ocr::layer` and is re-exported at `pdfcer_core::edit`.

| Handle | Verbs |
|---|---|
| `text()` | `find_ocr_layers` |
| `text_mut()` | `add_ocr_layer`, `remove_ocr_layer` |
| `revision()` | `info_entries` (beside `info_text`, `info_bytes`) |
| `output()` | `inks`, `fork_for_print`, `decorated_for_print`, `to_print_ready_bytes`, `to_print_ready_bytes_with_layers` |
| `output_mut()` | `set_info_field`, `set_info_entry`, `convert_colours`, `flatten_transparency`, `alias_ink`, `spot_to_process`, `decorate_for_print` |
| `preflight_mut()` | `fix_hairlines` (generic over `pdfcer_preflight::verbs::hairline_fix::HairlineFixHost`) |

## 2. Construction, and the session's three read views

```rust
use pdfcer_model::document::Document;
use pdfcer_core::edit::EditSession;

let doc = Document::from_bytes(bytes)?;          // part 1
let mut session = EditSession::new(doc);         // edit.rs — BY VALUE
```

`new` takes the `Document` by value on purpose (`edit.rs`): *"the
session **is** the open document from this point on, and a second handle to the
same `Document` would be a second, stale view of it."* Recover it with
`into_document` — which **discards** unsaved edits; it is not a commit.

`new` clones the trailer and caches `doc.next_object_number()`
(`edit.rs`). It cannot fail.

### 2.1 The canonical lifecycle, verbatim from the tests

```
bytes → Document::from_bytes(bytes)
      → EditSession::new(doc)                       // takes Document BY VALUE
      → <mutating verb>                             // each is one undo entry
      → session.to_incremental_bytes(&SaveOptions)  // -> (Vec<u8>, SaveReport)
        or session.to_full_bytes(&SaveOptions)
      → std::fs::write(path, &bytes)                // the SHELL writes the file
```

The doctest on `EditSession` itself, `edit.rs` — this is the Pass's
headline contract:

```rust
let bytes: Vec<u8> = include_bytes!("../../../fixtures/synthetic/hello.pdf").to_vec();
let mut session = EditSession::new(Document::from_bytes(bytes.clone())?);

session.set_page_rotation(0, 90)?;
assert!(session.history().is_modified());

session.history_mut().undo();
assert!(!session.history().is_modified());

let (out, report) = save_incremental(
    session.document(),
    &session.dirty_set(),
    &SaveOptions::identity(),
)?;
assert_eq!(out, bytes);
assert!(report.byte_identical);
```

The integration harness every test file re-declares
(`crates/pdfcer-core/tests/edit_undo.rs`):

```rust
fn session(bytes: &[u8]) -> EditSession {
    EditSession::new(Document::from_bytes(bytes.to_vec()).unwrap())
}
fn save(session: &EditSession) -> Vec<u8> {
    session.to_incremental_bytes(&SaveOptions::identity()).unwrap().0
}
```

Edit → save → reload → verify (`edit_undo.rs`):

```rust
let base = classic_pdf(true, true);
let mut s = session(&base);
s.set_page_rotation(1, 90).unwrap();
let out = save(&s);

let back = Document::from_bytes(out.clone()).unwrap();
assert_eq!(page_rotation(&back, 1), 90, "the edit must be in the file");
assert_only_the_named_objects_changed(&base, &out, &[ObjId::new(4, 0)]);
```

**Atomic write is the shell's job.** `pdfce-gui` writes to a temp file in the
destination directory and renames (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:5082-5112`);
nothing in `pdfcer-core` does this for you.

### 2.2 There is no round trip back to `Document` — and you do not need one

★ **`into_document` (`edit.rs`) has ZERO callers in the entire repository.**
`grep -rn "into_document" --include=*.rs crates/ tools/` returns exactly two
lines — the definition (`edit.rs`) and one doc cross-reference
(`edit.rs`). The only other mentions are prose in
`SESSION_LOG.md` / `ROADMAP.md` classifying it as
*"plumbing… not capabilities, nothing to reach"*. It returns `self.base` — it
**discards unsaved edits** and is not a commit path. Do not reach for it
expecting "finish editing and hand back the document."

`pdfce-gui` holds one `EditSession` for the life of the open document
(constructed at `pdfce@cce414e:crates/pdfce-gui/src/main.rs:4855`; owned by `OpenDoc`)
and never converts back. Three read views (§2.3) make conversion unnecessary.

The two idioms that genuinely produce a `Document` again:

**(a) The reopen loop** — save, then build a fresh session from the output.
This is the ordinary operator loop, and `edit_undo.rs` pins that
successive saves chain `/Prev` correctly into three revisions:

```rust
let mut s  = session(&base);  s.set_page_rotation(0, 90).unwrap();  let once  = save(&s);
let mut s2 = session(&once);  s2.set_page_rotation(1, 180).unwrap(); let twice = save(&s2);
assert!(twice.starts_with(&once));
assert_eq!(String::from_utf8_lossy(&twice).matches("%%EOF").count(), 3);
```

**(b) The "materialise" idiom** — `to_full_bytes` → `Document::from_bytes` →
further processing. Needed when a core API takes `&Document` but the operator's
edits are still in the overlay. The **only** occurrence in the repo is
redaction-apply (`pdfce@cce414e:crates/pdfce-gui/src/redact_apply.rs:279-296`): unsaved
`/Redact` marks are invisible to `redact::apply_redactions(&Document)`, so the
session is materialised first. Note it uses `to_full_bytes` — a materialise
step under incremental save would carry the prior revision forward into the
"redacted" output.

### 2.3 Which view to use where — a decision table

| The consumer needs | Use | Why |
|---|---|---|
| The file exactly as loaded (writer span lookups, "revert" comparisons) | `document()` | The base revision. |
| One object's current value | `value(id)` | Overlay, then base, `None` if deleted. |
| To walk the edited graph (page tree, forms, annotations) | `graph()` | `SessionGraph` implements `ObjectGraph`. |
| **To render, hit-test, or decompose vectors** | **`view()`** | Graph **+ stream bytes**, zero-allocation span resolution. Used by the renderer at `crates/pdfcer-render/tests/preview_equals_saved.rs`. |
| A single flat buffer for a once-per-operation `pageops` call | `authored_source()` | Returns `Cow`; owned ⇒ full memcpy. |

**T-01 — the defect that shipped for 13 Passes.** From `edit.rs`:
*"from Pass 3.1 to Pass 16.2 the GUI rasterized `EditSession::document` — the
BASE revision — so every edit the operator made was authored correctly and
displayed not at all."* Recorded in
`docs/decisions/018-edited-state-is-what-the-canvas-renders.md`. **A new shell
must pass `&session.view()` wherever a `&Document` looks like it would fit.**

`view()`'s return is read-only by contract (`edit.rs`): *"The returned
view must never reach the writer… Saving goes through `EditSession::dirty_set`,
which hands the writer the staging buffer under its own contract."*

---

## 3. The command / undo model, as a contract

### 3.1 What a command is

```rust
struct Command {                                          // edit.rs
    kind: CommandKind,                                    //
    objects: Vec<ObjectWrite>,                            //
    removals: Vec<Removal>,                               //
    trailer: Option<(Dict, Dict)>,                        //
}
struct ObjectWrite { id: ObjId, before: Option<Object>, after: Option<Object> }  //
struct Removal    { id: ObjId, was_deleted: bool, is_deleted: bool }             //
```

`Command` and `ObjectWrite` are **private**. The only thing a consumer sees is
`CommandKind` (`edit.rs`, `pub`, `Copy`, `#[non_exhaustive]`), returned by
`undo_kind` / `redo_kind` / `undo` / `redo`.

`before`/`after` are `Option<Object>` because *absent from the overlay* is a
real, distinct value: it means read through to the base, and for a created
object it means the object does not exist (`edit.rs`).

**There is no `begin_command` / `push_command` / two-phase transaction API.**
(`NOT FOUND — searched `begin_command`, `push_command` across `crates/`.) Each
verb assembles a whole `Command` value in a local `Vec<ObjectWrite>` off to the
side and hands it to one infallible call:

```rust
fn commit(&mut self, command: Command) { … }              // edit.rs, returns ()
```

`commit` applies every write, every removal, the trailer
swap, **clears the redo stack**, pushes onto `undo`
, and drops the oldest entry past `MAX_UNDO_DEPTH`.

**`commit` cannot fail. That is the structural reason a verb is atomic:** it
either never reaches `commit` (nothing changed) or completes it (everything
changed).

### 3.2 Undo granularity — what makes ONE entry

`CommandKind` has **135 variants** (`edit.rs`) and each one's doc comment
states its granularity explicitly. The rule, stated once: **one operator gesture is one entry**, and
every object the gesture must touch to leave a valid document goes in that entry.

Worked examples from the source:

- **Field creation** (`CommandKind::AddFormField`, `edit.rs`): field dict +
  widget + `/AP` + page `/Annots` + `/AcroForm /Fields`, together — *"a field
  registered but not annotated, or annotated but not registered, is a document
  no undo can repair."*
- **Page reorder** (`ReorderPages`, `edit.rs`): one entry however many pages
  moved. §11.3's snapshot fallback, on the same stack — **do not build a second
  undo system for bulk edits.**
- **Group-wide ce-dimension regeneration** (`SetGroupScale`, `SetGroupStandard`,
  `SetGroupStyle`): one entry however many members regenerated.
- **`unembed_fonts` / `embed_fonts`** (`edit.rs`): one entry
  however many fonts — *"a partial undo of it — three fonts restored, four not —
  is a document state the operator never asked for."*

### 3.3 Labelling the Undo control

`undo_kind()` returns `Option<CommandKind>`; `CommandKind` is `Copy` and
**deliberately carries no `String`**. Several variants carry a `usize` count so
a label can state a magnitude (`RotatePages{count, delta}`,
`RegenerateAppearances{count}`, `BakeAppearances{count}`, `FlattenFields{count}`,
`UnembedFonts{count}`, `SetGroupStyle{members}`, `SetDimensionStyle{overrides}`,
`ReflowBlock{lines_before, lines_after}`). `edit.rs`: *"If a label ever
needs the name, the right move is an interned id, not `String`."*

Distinctions the enum preserves on purpose, which a label must not flatten:

| These are different sentences | Kinds |
|---|---|
| "delete a drawing view" vs "delete one line of it" vs "delete one point" | `DeleteObject` / `DeleteSubpath` / `DeleteNode` |
| "delete this label" vs "delete all 237 labels" | `DeleteTextRun` / `DeleteObject` |
| "move a point" vs "change a curve's shape" | `MoveNode` / `MoveHandle` |
| "I changed my mind about redacting" vs "delete annotation" | `DeleteRedactionMark` / `DeleteAnnotation` |

### 3.4 The three granularity exceptions a GUI must special-case

| Verb | Granularity |
|---|---|
| `import_form_data` | **N entries** — one per field. Ctrl+Z after an FDF import undoes one field. |
| `set_info_field` | **0 entries on a no-op.** Setting a field to its existing value, or clearing an absent one, records nothing and leaves the redo stack alone. |
| `set_dimension_display` | **1 entry even on a no-op** — deliberately the inverse, so a toggle control's undo behaviour is not sometimes-present. |
| `set_dimension_area` | **1 entry even on a no-op**, for the same reason. |
| `set_dimension_label` | **0 entries on a no-op** — setting the override that already holds, or clearing one that is not there, records nothing. `DimensionLabelChange::changed` reports which happened, so a shell never has to guess. |

A shell that keeps its own dirty counter incremented per successful call will
drift from `undo_depth()` on the first and second of these.

### 3.5 History bounding, and why it is free

`MAX_UNDO_DEPTH = 256` (`pdfcer-session/src/apply.rs`). Dropping the oldest command is safe
**only** because the dirty set is a diff rather than a replay. `edit.rs`:
*"Under a replay design, dropping a command would corrupt what gets saved; here
it costs exactly what it appears to cost — the operator can no longer step back
past that point."*

### 3.6 Redo invalidation

`commit` clears `redo` unconditionally (`edit.rs`). Standard editor
behaviour; stated because a shell that caches "can redo" must re-query after
every mutation.

---

## 4. The dirty set — what a save is computed against

**This is the section that prevents the expensive bug.**

`ARCHITECTURE.md` §11.1, quoted in `edit.rs`:

> the "dirty set" … is computed as a **structural diff against the base
> revision at save time** — it is *not* the union of every object any command
> ever touched during the session. If a user edits an object and then undoes
> that specific edit before saving, that object must **not** appear in the
> incremental update.

`EditSession::dirty_set` (`edit.rs`) does exactly four things:

1. For every `(id, value)` in `state`: **skip** if `base.get(id).value == value`
   — net-zero against the base is *not dirty*. Else `dirty.replace(id, …)`.
   (`edit.rs`.)
2. For every id in `deleted`: emit a free entry **only if the base defined it**
   — an id the base never had cannot be deleted into it. (`edit.rs`.)
3. For every trailer key that differs from the base's: `patch_trailer`; for
   every base trailer key the session no longer has: `remove_trailer_key`, so
   both save paths drop it (a removed `/Info` would otherwise be re-emitted
   pointing at a freed object). (`edit.rs`.)
4. If `staging` is non-empty: hand it to the `DirtySet` (R45), so an authored
   appearance stream's span — which points past the base — resolves.
   (`edit.rs`.)

Three properties fall out (`edit.rs`), each of which would need defensive
code under a history-replay design:

- **Bounding undo is free** (§3.5).
- **Coalescing is free.** N edits to one object leave one `state` entry, so the
  update section carries it once, not N times.
- **A "modified?" indicator cannot lie.** `is_modified()` asks the writer's own
  question.

**What a GUI must therefore NOT do:** derive "unsaved changes", or the set of
objects to write, from the undo stack. `can_undo() == true` after an
edit-then-undo, while `is_modified() == false` and the save is byte-identical.
Both are correct; they answer different questions.

`DirtySet` itself lives at `crates/pdfcer-model/src/writer/mod.rs` (re-exported as `pdfcer_model::writer::DirtySet`) with all
fields private. Relevant public methods: `empty()`, `is_empty()`
(note: **staging is not consulted**), `len()`, `changes_content()`
(the §14.4 `/ID[1]` regeneration trigger), `trailer_patch()`,
`remove_trailer_key(key)`, `trailer_removals()`,
`staging()`, `combined_source()`.

Executably pinned (`ARCHITECTURE.md` §11.5): **edit → undo → save is
byte-identical across 2,897/2,897 corpus files (100%)**, plus fixture tests
including a 12-command history and undo → redo → save. The corpus gate lives in
`tools/roundtrip/src/main.rs` (`fn check_mutation`, *"Check 3: THE
contract"*); the fixture tests are
`crates/pdfcer-core/tests/edit_undo.rs` (single edit) (12-command
history) (undo → redo → save)
(`a_save_does_not_consume_the_undo_history`).

★ **A save does not consume the undo history** (`edit_undo.rs`). After
saving, `can_undo()` is still true and `is_modified()` is still false. A shell
that wires "Save" to "clear undo" is inventing a restriction the core does not
impose.

The same contract is exposed to operators as `pdfcer --verify-undo`
(`save_edited` in `crates/pdfcer-cli/src/edit_common.rs`): undo everything, save, byte-compare
against the source. A new shell can offer the same self-check cheaply.

---

## 5. The save path

### 5.1 The two methods

```rust
pub fn to_incremental_bytes(&self, options: &SaveOptions)
    -> Result<(Vec<u8>, SaveReport), WriteError>          // edit.rs
    // -> writer::save_incremental(&self.base, &self.dirty_set(), options)

pub fn to_full_bytes(&self, options: &SaveOptions)
    -> Result<(Vec<u8>, SaveReport), WriteError>          // edit.rs
    // -> writer::save_full(&self.base, &self.dirty_set(), options)
```

Both take `&self`. **Saving does not clear the undo stack, does not reset
`is_modified()`, and does not write to disk.** A shell that wants
"saved ⇒ unmodified" must track that itself, or re-open from the saved bytes.

The mode is expressed by **which method you call** — there is no mode parameter.
`SaveMode` (`crates/pdfcer-core/src/signature.rs`, variants `Incremental` /
`FullRewrite`) exists **only** for the signature-impact query.

★ **The two modes are given different `SaveOptions` in the shipped CLI, and the
asymmetry is deliberate.** `save_edited` in `crates/pdfcer-cli/src/edit_common.rs`:

```rust
let saved = match mode {
    SaveMode::Incremental => session.to_incremental_bytes(&eol(SaveOptions::identity())),
    SaveMode::Full        => session.to_full_bytes(&options),
};
```

Incremental gets `SaveOptions::identity()` — **no producer stamp** (R41's
no-fingerprint rule); full rewrite gets the options carrying `ProducerPolicy`.
An append that quietly wrote pdfcer's identity into a file the operator only
annotated would be a fingerprint they did not ask for. A new shell should keep
this split rather than pass one `SaveOptions` to both.

**Edited streams are re-compressed.** Edit verbs stage a stream's decoded
bytes, so its `/Filter` is dropped in the session. At save, every edited
stream whose base value was `/FlateDecode` (bare or a one-element array) and
whose new value has no `/Filter` or `/DecodeParms` is Flate-encoded again, in
both modes and the encrypted ones. A stream the session created, or one that
was never compressed, is written as authored. Knob:
`SaveOptions::with_edited_stream_compression(EditedStreamCompression)`
(`pdfcer_model::writer`, a closed set; settings key `edited_stream_compression`): `KeepSourceFilter` (default,
also under `identity()`) or `AsAuthored` (write the decoded bytes
unfiltered). Without it, deleting one object from a 5.7 MB CAD drawing saved
an 18 MB file.

### 5.2 What each mode guarantees

| | `to_incremental_bytes` (default) | `to_full_bytes` |
|---|---|---|
| Mechanism | §7.5.6 append; prior bytes untouched | one-revision rewrite |
| Untouched objects | byte-verbatim, not re-serialized | byte-verbatim where possible |
| Superseded objects | **remain in the file, in the prior revision** | dropped (with one exception, below) |
| Existing signatures | byte range preserved iff no structural change | **all destroyed** (§12.8.1) |
| Linearization | invalidated, **reported** via `SaveReport::delinearized`, never repaired | same |
| `/ID[1]` | regenerated iff `dirty.changes_content()` | same rule |
| Empty dirty set | **byte-identical to the input**; `SaveReport::byte_identical == true` | not byte-identical |
| Refused when | base was loaded via xref recovery (`WriteError::RecoveredBaseForbidsIncremental`, `writer/save.rs`) | hybrid-reference input (`WriteError::HybridFullRewrite`, `save.rs`) |

**Encrypted documents.** `to_full_bytes` refuses (`WriteError::EncryptedSaveUnsupported`).
`to_incremental_bytes` of an AES-128 (`/V 4`) or AES-256 (`/V 5`) document
appends under the document's own key: every new string and stream is
encrypted with a fresh IV (§7.6.2), `/Encrypt` and `/ID[0]` are carried
unchanged (§7.6.3), and the prior bytes stay the stored ciphertext. A
signature dictionary's `/Contents` is written in clear (§7.6.2; ETSI EN 319
142-1 §5.5), and read back without decryption. An RC4 document (`/V` 1–2, or
`/V 4` with `/CFM /V2`) is refused (`WriteError::Rc4AppendRefused`) unless it
opted in: `Document::set_rc4_append(Rc4Append)` / `EditSession::set_rc4_append`
(`writer::Rc4Append {Refuse (default), Preserve}`, `#[non_exhaustive]`;
`EditSession::rc4_append() -> Option<Rc4Append>`, `None` when unencrypted;
`DocumentEncryption::uses_rc4()`, `::rc4_append()`). Preserve appends under the
document's RC4 key, so existing signatures stay valid; the save reports
`SaveReport::rc4_keystream_reused: Option<usize>` (also on `SignReport` and
`DocTimestampReport`) — `Some(n)`: `n` edited file-level objects re-encrypted
under their previous number/generation, hence the same keystream; verbatim
re-emissions, object-stream members and created objects do not count; `None`
for every non-RC4 save. A shell must disclose `Some` (the CLI's
`--allow-rc4-append` prints it on stderr). pdfcer never chooses RC4 for new
encryption (decision 190). No OS entropy is
`WriteError::EntropyUnavailable`. To re-read the saved bytes without the
password, use `Document::reopen_appended(&self, bytes) -> Result<Document,
DocError>`, which decrypts under the same key and access.

#### 5.2a Which edits an encrypted document allows

Every `EditSession` verb that changes the document is gated by the password
that opened it, against `/P` (ISO 32000-2 Table 22):

| Opened with | Allowed |
|---|---|
| owner password | every edit |
| user / empty user password | edits whose bit `/P` grants: **Annotate** (bit 4 — annotation verbs), **FillForms or Annotate** (bit 9/4 — fills, button state, form-data import), **Assemble** (bit 11 — page insert/delete/rotate/reorder/labels, merge, outline items), **ModifyContents** (bit 4 — everything else, including signing and time-stamping) |
| any password, RC4 document | nothing, unless `set_rc4_append(Rc4Append::Preserve)` — then as above |

A refused verb returns its type's encryption variant
(`EditError::DocumentEncrypted`, `text_edit::EditError::Encrypted`,
`AddTextError::Encrypted`, `FormatError::Encrypted`, `SignApplyError::Encrypted`,
…) whose message is `edit::ENCRYPTED_EDIT_REFUSED`, before anything changes.
A shell answers *"may I"* with `DocumentEncryption::grants(PermissionBit) -> bool`
(owner ⇒ always `true`) and `DocumentEncryption::appendable() -> bool`
(`false` for RC4 unless opted in). The message names no shell control; a shell
words the remedy from the cause, `document::EncryptedRefusal`
(`#[non_exhaustive]`): `Rc4NotAllowed` (lift with `set_rc4_append(Preserve)`) or
`PermissionDenied` (lift only by reopening with the owner password) or
`KeyUnavailable` (opened without its password while strings or ordinary
streams are encrypted; lift by reopening with the password). An
attachments-only document opened without its password is held to `/P` and
saves incrementally (`01-reading-and-model.md` §3.5.1).

| Verb | Signature | Meaning |
|---|---|---|
| Ask before a verb | `DocumentEncryption::edit_refusal(&self, bits: &[PermissionBit]) -> Option<EncryptedRefusal>` / `EditSession::encryption_refusal(&self, bits) -> Option<_>` | Exactly the verbs' own test; `bits` is any-of (fills pass `[FillForms, Annotate]`). `PermissionDenied` wins when both causes apply. `None` = allowed (always `None` when unencrypted). |
| Explain after a refusal | `DocumentEncryption::refusal_cause(&self) -> EncryptedRefusal` / `EditSession::encryption_refusal_cause(&self) -> Option<_>` | For a shell that holds only the error. `Rc4NotAllowed` whenever RC4 is not allowed (allowing it is then necessary; a permission refusal may remain after); otherwise `PermissionDenied`. Not a permission test. `None` when unencrypted. |

Redaction still refuses every encrypted document: it
requires a full rewrite. pdfcer applying `/P` is its own choice — §7.6.3.1
says nothing in PDF encryption enforces it.

### 5.3 ★ Why an absence assertion over incrementally-saved bytes is vacuous

Incremental save **structurally preserves** superseded content — this is
required by §7.5.6, not a pdfcer shortcoming. The old bytes of every replaced
object stay in the file by construction (`edit.rs`).

Therefore:

> **A test, an audit, or a UI claim of the form "X is no longer in the file",
> checked against the output of `to_incremental_bytes`, proves nothing.** The
> prior revision still holds X. The assertion is not merely weak — it is
> *always* satisfiable by the wrong file and *never* falsifiable by the right
> one.

The same applies to size claims: `UnembedPlan::bytes_reclaimable` is a
full-rewrite figure. `edit.rs`: *"An incremental save (the default)
appends an update section, so the freed objects' bytes stay in the prior
revision and the file gets **larger**… Every shell that reports the byte figure
must report the mode that delivers it."*

### 5.4 When a consumer MUST choose full rewrite

Three families, `ARCHITECTURE.md` §5.2 / §5.9 / §5.10:

| Rule | Trigger | Enforced where |
|---|---|---|
| **R35** | Redaction *apply* | **Structurally.** `redact.rs` imports `save_full` only; `redact::apply_redactions` (`redact.rs`) has **no mode parameter** and calls `save_full` at `redact.rs`. The caller cannot ask for incremental. |
| **R67** | Base document was loaded via cross-reference recovery | **In the writer.** `writer/save.rs`: `if doc.loaded_via_recovery() { return Err(WriteError::RecoveredBaseForbidsIncremental) }` — checked *first*, even for an empty dirty set. |
| **R58** | Every *other* removal/scrub operation | ★ **NOT ENFORCED IN CODE.** |

★ **The R58 gap is the single most important thing in this section for a new
shell.** `force_full` / `forces_full` / `requires_full` / `RequiresFullRewrite`
as identifiers: **NOT FOUND anywhere in `crates/**/*.rs`**. `R58` appears in
exactly two comments (`writer/mod.rs`, `writer/save.rs`). Nothing in
`EditSession` or the writer refuses an incremental save after a delete.

So these verbs will happily save incrementally, leaving the removed content
recoverable, and **only the shell can prevent it**:

| Verb | What its own doc says |
|---|---|
| `delete_pages` / `delete_pages_with` | *"It is **not redaction**. Under the default incremental save the removed page's bytes remain in the file by construction… Front ends must say so."* (`edit.rs`) |
| `flatten_fields` | *"under the default **incremental** save the prior revision still holds them … the R35 sibling. This is the R48 destructive-disclosure the caller must surface."* (`edit.rs`) |
| `detach_file` | *"This frees the objects; it does not rewrite history… This is NOT a redaction verb and must not be described as one."* (`edit.rs`) |
| `delete_annotation` | *"**Deleting a comment is not redacting it** … A full rewrite drops the bytes; the default save mode does not."* (`edit.rs`) |
| `unembed_fonts` | *"Bytes are reclaimed by a FULL REWRITE, not by this call."* (`edit.rs`) |

**Reference behaviour in the shipped shells:** `pdfcer` exposes
`--full-rewrite` and, when it is absent after a flatten, prints to stderr
*"flatten saved incrementally — the pre-flatten field values remain recoverable
in the prior revision"* (`cmd_flatten` in `crates/pdfcer-cli/src/fields.rs`).
`pdfce-gui`'s save dialog **always** calls `to_incremental_bytes`
(`pdfce@cce414e:crates/pdfce-gui/src/main.rs:5095-5097`); its only full-rewrite path is
redaction-apply (`pdfce@cce414e:crates/pdfce-gui/src/redact_apply.rs:279-284`, module doc:
*"There is deliberately no `to_incremental_bytes` call anywhere in…"*).

A new shell may reasonably do better than that — a "remove permanently"
affordance that selects `to_full_bytes` — but it must **choose**, because
nothing below it will.

### 5.5 One thing a full rewrite still does not remove

`edit.rs`: a full rewrite *"does **not** by itself remove the
superseded value of a compressed object that an edit promoted out of its object
stream."* The object stream carries through verbatim in **both** modes;
`SaveReport::promoted` names the affected ids. Redaction handles this by
decomposing containers (`redact.rs`); nothing else does.

### 5.6 Signature impact — ask immediately before saving

```rust
let impact = session.signing().signature_impact_of_save(SaveMode::Incremental);  // edit.rs
```

| census | mode | structural change? | → |
|---|---|---|---|
| no signatures | either | — | `SignatureImpact::None` |
| any | `FullRewrite` | — | `Invalidated` |
| any | `Incremental` | no | `ByteRangePreserved` |
| any | `Incremental` | yes | `Invalidated` |

(`signature.rs`.) `changes_structure()` is computed from the page tree,
not from history, for the same reason `dirty_set` is (`edit.rs`) — and
it is the **only** caller of that method in the whole workspace.

⚠️ `edit.rs`: *"`SignatureImpact::ByteRangePreserved` must never be
rendered on its own as 'the signature is still valid'."* It means stage 1 (the
byte-range digest) still verifies, and *only* that.

Ask it **at save time, not at edit time** (`edit.rs`): the dirty set is
computed at save time, so "does this save change structure?" is not knowable
when the edit is made.

### 5.7 `SaveReport` — read it, do not synthesise it

`crates/pdfcer-model/src/writer/report.rs` (re-exported as `pdfcer_model::writer::SaveReport`), `#[non_exhaustive]`. Field notes
worth carrying:

- `byte_identical` — *"Only ever true for an empty-dirty-set `save_incremental`."*
- `bytes_appended` — `0` for an empty-dirty-set incremental; equals
  `bytes_written` for a full rewrite.
- `promoted: Vec<ObjId>` — objects lifted out of object streams, **named** not
  just counted (decision 007 W3). *"there is deliberately no separate counter
  field"* — use `promoted.len()`.
- `objects_deleted` — counted, deliberately **not** named.
- `keyless: Option<KeylessSave>` — `Some` when the document was saved without
  its password (`01-reading-and-model.md` §3.5.1): how many locked streams
  were carried untouched, how many were removed, and which new attachment
  streams were written unencrypted. A shell discloses all three.
- `delinearized` — set from `Linearization::save_invalidates_fast_web_view()`,
  which is true only for a **Live** linearization; a `Stale` one returns false
  because a previous save already spent the property
  (`linearization.rs`).

There is **no session-level save outcome type**. `SaveOutcome` exists but is
private to `pdfce-gui` (`pdfce@cce414e:crates/pdfce-gui/src/main.rs:1411`). `WriteReport`:
**NOT FOUND** anywhere in the workspace. A new shell will want its own.

### 5.5 Encryption authoring — three save transforms (`Pass 5.4`)

Encryption is a **whole-document save transform**, not an undoable command. Like
`to_full_bytes`, these methods produce bytes; they do not push to the undo
stack. Only **AES-256 `/R` 6** is written — no RC4, no `/R` 2–5, ever (W14/W17,
the requester's explicit ask).

```rust
use pdfcer_core::edit::{EncryptionSettings, EncryptError};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::writer::SaveOptions;

// Encrypt a PLAINTEXT document. `&self` — the base is not encrypted.
pub fn set_encryption(&self, settings: &EncryptionSettings, options: &SaveOptions)
    -> Result<(Vec<u8>, SaveReport), EncryptError>;       // edit.rs

// Re-key an ENCRYPTED document with a new /P (and optionally new passwords).
// `&mut self` — owner-only; it drops the old /Encrypt then re-encrypts.
pub fn set_permissions(&mut self, settings: &EncryptionSettings, options: &SaveOptions)
    -> Result<(Vec<u8>, SaveReport), EncryptError>;       // edit.rs

// Remove encryption. `&mut self` — owner-only; writes a plaintext full rewrite.
pub fn remove_encryption(&mut self, options: &SaveOptions)
    -> Result<(Vec<u8>, SaveReport), EncryptError>;       // edit.rs
```

`EncryptionSettings`:

```rust
pub struct EncryptionSettings {
    pub user_password: Vec<u8>,      // empty ⇒ permissions-only (no prompt)
    pub owner_password: Vec<u8>,
    pub permissions: Vec<PermissionBit>,   // GRANTED bits; W19 reserved bits added for you
    pub encrypt_metadata: bool,      // false ⇒ /Metadata left in clear (§7.6.2)
    pub a13: crypto::r6::A13Reading, // leave at default — the only interoperable reading
}
// EncryptionSettings::new(user, owner) grants ALL bits, encrypts metadata, default A13.
// EncryptionSettings::PERMISSIONS_DISCLOSURE — the notice a shell MUST surface.
// EncryptionSettings::SASLPREP_GAP          — disclose when has_non_ascii_password().
```

**Load owner-authenticated for the mutating verbs.** `set_permissions` and
`remove_encryption` require the session to have opened the document with the
OWNER password — check via `doc.encryption().unwrap().auth == AuthKind::Owner`
BEFORE offering the control. Both return `EncryptError::NotOwner { opened_as }`
(carrying the `AuthKind` that DID open it) if not, so a shell can tell the
operator which password is needed instead of failing opaquely.

`EncryptError` (non-exhaustive): `AlreadyEncrypted`, `NotEncrypted`,
`NotOwner { opened_as }`, `SignedDocument`, `Rng(_)`, `Write(_)`.

**Traps.**

- **T-25 `set_encryption` refuses a signed document by name.**
  `EncryptError::SignedDocument` — encrypting re-encrypts every byte a signature
  covered, breaking it by construction (ETSI EN 319 142-1 §5.5). Not silent, not
  "encrypt anyway" — refused. (Same posture as redaction, `ARCHITECTURE.md`
  §5.5.)
- **T-26 An encrypted output is NEVER a minimal diff.** These are always full
  rewrites that re-serialise every string and stream (decision 007 W8), and the
  output is a **classic xref table** with object streams promoted out — the same
  normalisation a recovered document gets, sanctioned for the same reason. Do not
  expect `to_incremental_bytes`-style byte preservation.
- **T-27 Permissions are a REQUEST, not a lock** — surface
  `EncryptionSettings::PERMISSIONS_DISCLOSURE`. The CLI prints it verbatim; a GUI
  must show it too (rule 4).
- **T-28 SASLprep (W20) is not applied** — passwords are UTF-8 + 127-byte
  truncation only. ASCII is exact; for non-ASCII, disclose
  `EncryptionSettings::SASLPREP_GAP` (guard on `has_non_ascii_password()`).
- **T-29 A still-encrypted session refuses content edits by name** — `add_text`,
  markup, etc. return their `Encrypted` refusal on a document whose trailer
  carries `/Encrypt`. Encrypt on a plaintext session, or `remove_encryption`
  first, then edit.

The write-side primitives live in `pdfcer-core::crypto::encrypt`
(`build_aes256_r6`, `assemble_permissions`) and `pdfcer-core::writer`
(`EncryptParams`, `save_full_encrypted`, `save_full_decrypted`); shells use the
three `EditSession` verbs above and should not touch those directly.

---

---

## 6. The guard / refusal model

### 6.1 The four guards

| Guard | Error variant | Check | Meaning |
|---|---|---|---|
| **Encryption** | `EditError::DocumentEncrypted` `edit.rs` | `encryption_gate::forbids(&doc, &[PermissionBit, …])` — refuses when the document is RC4, or when the opening password grants none of the listed bits (§5.2a) | The owner password grants everything; a user open is held to `/P`. |
| **Enforced certification** | `EditError::CertificationForbidsChange { permission: u8 }` `edit.rs` | three functions, §6.2 | The catalog carries `/Perms → /DocMDP` **and** at least one signature exists (`signature.rs`). |
| **Sidecar version** | `EditError::SidecarWrittenByNewerBuild { found, supported }` `edit.rs` | `check_dimension_sidecar` `edit.rs` | The ce-dimension `/PieceInfo` sidecar declares a version above `SIDECAR_VERSION` — **read the constant, do not quote a number here** (`grep 'pub const SIDECAR_VERSION' crates/pdfcer-dimension/src/sidecar.rs`). Note it is emitted **per document**: a file using no post-`3` feature is still written at `3`. No sidecar ⇒ `Ok`. |
| **`/Size` suppression** | `EditError::ObjectCreationWouldExposeHiddenObjects { count }` `edit.rs` | `self.base.suppressed_object_count() > 0` | §7.5.5: objects at or above `/Size` *"shall be ignored and defined to be missing"*. Creating an object raises `/Size` and would resurrect objects nobody touched. **Only creation is refused; editing an existing object is unaffected.** |

Plus the allocator's `EditError::ObjectNumbersExhausted` (`edit.rs`).

★ **These four are session-level preflights — they ask "may this document be
edited at all."** A **fifth, per-verb** family asks a different question: *"is
the object this key names actually the kind of object the key is for?"* It is
answered by two guards that behave in **opposite** ways (one refuses, one
silently filters and still returns `Ok`), it fires on eleven removal verbs, and
one of its variants is new at `Pass 191.1`. **§6.8.**

### 6.2 Certification is THREE gates, not one — and they disagree on purpose

```rust
fn check_certification(&self)                -> Result<SignatureCensus, EditError>  //  STRICT
fn check_certification_for_annotation(&self) -> Result<(), EditError>               // permits /P 3
fn check_certification_for_fill(&self)       -> Result<(), EditError>               // refuses only /P 1
```

- **Strict**: refuses whenever `forbids_structural_change()`. `/P` is
  carried into the message only.
- **Annotation-aware**: refuses only when `permission < 3`.
- **Fill-aware**: refuses only `permission == Some(1)`; separately
  refuses any `/FieldMDP` with `EditError::FieldLockedBySignature`.

Table 254's default `/P = 2` is applied via `unwrap_or(2)` ().
A DocMDP transform in a signature's `/Reference` alone is **detection only** —
the edit proceeds and the impact is reported. Only the catalog's `/Perms`
upgrades it to **prevention** (`edit.rs`).

**Which gate a verb takes:**

| Gate | Verbs |
|---|---|
| **Strict** `check_certification` | all 11 vector verbs (via `vector_surgery`); all 5 field-creation verbs (via `field_authoring_preflight`); `delete_field`, `delete_widget`, `move_widget` (via `deletion_preflight`); `delete_field_group`, `field_group_deletion_preview`; `rename_field`; `flatten_fields`; `delete_pages_with`; `reorder_pages`; `rotate_pages`; all 11 ce-dimension verbs; `unembed_refusal`; `embed_refusal`; `add_image`; `deletion_refusal`/`rename_refusal` (via `structural_form_refusal`) |
| **Annotation** | `add_markup`; `attach_file`; `add_file_attachment_annotation`; `add_caret_annotation`; `add_replace_text`; `add_sound_annotation`; `add_screen_annotation`; `detach_file`; `add_redaction`; `delete_redaction_mark`; `delete_annotation`+`annotation_deletion_preview` (via `annotation_deletion_guards`); `annotation_deletion_refusal`; the three `mark_redactions_*` (via `author_text_matches`); `add_text_annotation` |
| **Fill** | `fill_text_field`, `fill_xfa_field`, `fill_xfa_field_at`, `materialize_xfa`, `materialize_merged_xfa`, `fill_text_field_downgrading_rich_text`, `fill_rich_text_field`, `fill_rich_text_field_runs`, `reset_form`, `set_choice_value`, `regenerate_appearances` (via `fill_guards`); `set_button_state`; `fill_refusal` |
| **None** | `set_info_field` (deliberate — argued at `edit.rs` as an owed decision, not an oversight); `set_page_rotation`; `rotate_page_by`; `delete_pages` (encryption-ungated too) |

★ **The singular/plural page verbs diverge.** `rotate_pages` (plural)
takes the strict certification gate; `set_page_rotation` / `rotate_page_by`
(singular) take **no guard at all**. A shell that offers both must not assume
they refuse alike.

### 6.3 Refusals happen BEFORE any mutation — with one named exception

Project rule 4 in mechanical form: **a failed call leaves nothing half-written
and needs no rollback.** The structural reason is §3.1 — `commit` is infallible
and is the last thing a verb does.

Verified orderings (guard line < first mutation line < commit line):

Checked for `add_markup`, `add_image`, `add_dimension`, `flatten_fields`: in each, every guard precedes the first
mutation, which precedes `commit`.

★ **The one genuine counterexample — `add_radio_button` (`edit.rs`).** On
the merge-into-existing-group branch:

```
      self.commit(Command { kind: CommandKind::AddFormField, objects, … });
      if spec.selected {
          self.set_button_state(&spec.name, &spec.export_value)?;   // can Err AFTER the commit
```

`set_button_state` runs its own encryption guard and fill
certification gate, either of which can return `Err` **after** the
merge has been applied. The session is then left holding a committed
`AddFormField` command and an unselected radio member. It is deliberate —
`edit.rs`: *"it is reached below, after the merge is committed, so it
sees the group the merge actually produced rather than a prediction of it
(R92)."* The stranded state is one `Command`, so a single `undo()` reverses it,
but **`add_radio_button` is the one verb whose `Err` return does not imply
"nothing happened."** A shell must either call `undo()` on that error path or
re-query the field state.

### 6.4 The six `*_refusal()` preflights — three are NOT load-bearing

All six are `&self`, `#[must_use]`, and return `Option<EditError>`.

| Accessor | Body | Does the mutating verb re-check the same things? |
|---|---|---|
| `fill_refusal` | `check_certification_for_fill().err()` | ❌ **STRICT SUBSET.** The verbs call `fill_guards` = Encrypt + cert-for-fill + `/Size`. `fill_refusal` can say `None` on a document where the fill returns `DocumentEncrypted` or `ObjectCreationWouldExposeHiddenObjects`. `import_form_data` calls `fill_refusal()` and then **immediately re-adds the missing encryption check** — the codebase knows. |
| `deletion_refusal` | `structural_form_refusal()` = Encrypt + strict cert | ✅ Same checks, **independently open-coded** in `deletion_preflight`. Advisory but currently exact. |
| `rename_refusal` | `structural_form_refusal()` | ✅ Same, open-coded in `rename_field`. |
| `annotation_deletion_refusal` | Encrypt + annotation cert | ❌ **DOCUMENT-SCOPE ONLY.** Takes no `annot_id`, so it cannot run the three per-annotation refusals `annotation_deletion_guards` runs first: `AnnotationLocked`, `AnnotationIsTrapNet`, `AnnotationIsWidget`. |
| `unembed_refusal` | Encrypt + strict cert | ✅ **LOAD-BEARING** — `unembed_fonts` calls it. |
| `embed_refusal` | Encrypt + strict cert | ✅ **LOAD-BEARING** — `embed_fonts` calls it. |

**GUI consequence.** Use these to *grey out or explain* controls, never as the
sole gate. Two of the six under-report: a control enabled because
`fill_refusal()` returned `None` can still fail, and a per-annotation Delete
enabled because `annotation_deletion_refusal()` returned `None` can still fail
on a locked, TrapNet, or widget annotation. The correct pattern is
**preflight for the label, handle the `Err` for the truth.**

The deliberate duplication of `deletion_refusal` and `rename_refusal` is argued
at `edit.rs`: *"both delegate to `structural_form_refusal`, so if a
future spec nuance ever separates them, the split happens HERE, once."*

### 6.5 Preflight-then-commit — the four preview pairs, and their tested contract

Distinct from the six `*_refusal()` accessors: these return a **description of
what would happen**, not a reason it would not. All four are tested to agree
with the verb they preview.

| Preview | Verb | Test pinning agreement |
|---|---|---|
| `reset_preview(&self, only)` | `reset_form` | `edit.rs` — `preview.iter().filter(\|r\| r.would_change).count() == out.fields_reset` |
| `annotation_deletion_preview(&self, id)` | `delete_annotation` | `tests/annot_deletion.rs` — *"preview said yes but the delete said {e}"*; plus `previewing_changes_nothing` and `the_preview_refuses_exactly_what_the_deletion_refuses` |
| `unembed_preview(&self, req)` / `embed_preview` | `unembed_fonts` / `embed_fonts` | `edit/font_unembed_tests.rs`, `edit/font_embed_missing_tests.rs` |
| `field_group_deletion_preview(&mut self, fqn)` | `delete_field_group` | `tests/form_field_hierarchy.rs` — `done.terminals == preview.terminals` |

Two of these previews are **called internally by the verb**, so the external
call is purely for showing the operator, not for correctness:
`unembed_fonts` calls `unembed_refusal()` then `unembed_preview(request)`
(`edit.rs`); `delete_field_group` calls
`field_group_deletion_preview` (`edit.rs`).

`annotation_deletion_preview` is explicitly designed to be safe to call every
frame while the pointer rests on a row (`annot_deletion.rs`).

### 6.6 Orderings that are required — and three that look required but are not

**★ REQUIRED as of `Pass 178.1` — `add_dimension_group` before
`add_dimension` with a custom group.** This paragraph said the opposite, and
all three of its claims were wrong or became wrong:

> ~~"**NOT required.** An unknown `GroupId` joins the always-present default
> group … **UNVERIFIED — the unknown-`GroupId` fallback specifically is NOT
> TESTED**; no test passes a bogus `GroupId` to `add_dimension` (searched
> `DimensionGroupNotFound`, `GroupId(99`, across `crates/`)."~~

1. **The fallback is gone.** `add_dimension` now returns
   `EditError::DimensionGroupNotFound` for a group that does not exist. The
   silent join was `R235`'s third instance: the success line named a group the
   ce dimension did not go into, and the group carries the scale, so it was
   measured against a scale nobody chose.
2. **It IS tested** — `tests/dimension_group_management.rs`,
   `authoring_into_an_unknown_group_is_refused_rather_than_silently_redirected`,
   with the contrast case that a real non-default group still works and reads
   at *its* scale.
3. **★ The quoted search would still return nothing, and that is the lesson.**
   The test drives the **CLI** with the string `"99"`, so grepping `crates/`
   for `GroupId(99` finds it no better today than it did then. A search that
   returns nothing is evidence about the search, not about the codebase — and
   a *guard's absence has no syntax*, so no grep can find one.

Passing `DEFAULT_GROUP_ID` still needs no prior call; the default group always
exists. ~25 tests do exactly that and are unaffected.

**Required — a custom group must exist before `set_group_scale` /
`set_group_style` / `set_group_standard` / `rename_dimension_group` /
`toggle_dimension_layer` / `delete_dimension_group_with`**, all of which return
`EditError::DimensionGroupNotFound`. **Two of those became true only in
`Pass 178.0`/`178.2`** — `toggle_dimension_layer` and `set_group_scale` used to
return `Ok` and change nothing — so a shell that special-cased them can stop.
The canonical ordered fixture, `tests/dxf_scale.rs`: `new` →
`add_dimension_group` ×2 → `set_group_scale` → `add_dimension` ×2.

**Semantically ordered, not error-enforced:** calibrating a group's scale
*after* its members exist regenerates their labels
(`tests/dimension_roundtrip.rs`); calibrating *before* any member exists
labels nothing.

**NOT required — `find_text` before `mark_redactions_by_search`.** They are
siblings, not a sequence: the marking verb runs its own scan through the shared
`scan_text_matches` (`edit.rs`). They also **disagree on query
semantics** (trap T-05), so feeding one's results to the other is wrong, not
merely redundant. `pdfce-gui` keeps `find_matches` separate from the Find bar
(`pdfce@cce414e:crates/pdfce-gui/src/main.rs:9812`) and never feeds them in.

**Required — mark → materialise → apply, for redaction.**
`prepare_redaction_apply` refuses with `NothingToApply` when no mark exists
(`pdfce@cce414e:crates/pdfce-gui/src/redact_apply.rs:275-277`), and reads the census from
`session.graph()` (the edited view) rather than `session.document()` — the
unsaved-mark trap, `redact_apply.rs`.

**Works immediately — author then fill.** A field pdfcer just authored is
accepted by the ordinary fill path with no save/reopen
(`tests/form_field_authoring.rs`).

**Type-enforced — import then place, for images.** `image_import::import(&bytes)`
must produce an `ImportedImage` before `NewImage::new(page, rect, &img)` can
borrow it (`tests/image_placement.rs`).

### 6.7 The `EditError` taxonomy

`edit.rs`, `#[derive(Debug, Clone, thiserror::Error)]`, `#[non_exhaustive]`.
**227 variants**, counted at depth 1 inside `pub enum EditError`.
`RunningText(RunningTextError)` wraps `stamp_running_text`'s request errors.
`PrinterMarks(PrinterMarksError)` wraps `add_printer_marks`'s request errors.
`AttachmentKey(pdfcer_attach::verbs::AttachmentKeyRefusal)` wraps the attachment refusals of a document opened without its password (`01-reading-and-model.md` §3.5.1), and `SharedTreeKey`: copy, cut or detach by a name-tree key that two entries share (§1.18, §1.30).
(`DimensionModel(ModelError)`, from `add_dimension` and the group-creating verbs when every group or ce dimension id has been given out in the document — ids are never reused, so a record holding id `u32::MAX` refuses a new one and still takes every other edit — is the newest; `DimensionFormatOutOfRange { fraction }`, from `set_group_scale` / `set_dimension_style` when the number format is one the dimension record could not read back (decimal places over `MAX_PLACES` 12, or a denominator outside 1..=`MAX_DENOMINATOR` 4096; `FractionMode::is_storable` tests it); a group-wide re-bake with any member's annotation Locked (Table 165 bit 8) is refused as `AnnotationLocked` naming that annotation, before any write. `AnchorCycle { id, target }`, `AnchorPointOutOfRange { id, point, count }`, `AnchorRoleNotOnTarget { target }`, `AnchorConditionNeedsLinear { id }` and `AnchorAcrossPages { id, target }`, from `set_dimension_anchor` / `add_dimension_anchored`; `LineTypeScaleOutOfRange { value }`, from `set_group_style` / `set_dimension_style`; `CentreMarkRequired { id }` and `NotACentreMarkHost { id }`, from `set_centre_mark`; `LanguageTagMalformed { tag }`, `DocumentTitleMissing`, `DocumentNotTagged`, `XmpPacketUnwritable { reason }` and `PdfuaIdentificationWithheld { part, reasons }`, from the PDF/UA fixups (§1.38); `ColourConversionRefused { reason }`, from `convert_colours`; `InkNameRefused { name, reason }` and `InkAliasRefused { reason }`, from `alias_ink`; `PasteNamesCount { fields, names }`, from `paste_fields`; `PastePlacementsCount { fields, placements }`, from `paste_fields_each`; `InfoKeyReserved { key: ReservedInfoKey }` and `InvalidInfoKey { problem: InfoKeyProblem }`, from `set_info_entry`; `XfaNotDynamic` and `XfaSigned`; `SourcePageOutOfRange`: a SOURCE document's page index, kept
distinct from `PageOutOfRange` because the two name different mistakes.)

`Pass 270.2` added `AnnotationContentsLocked` — **Table 165 bit 10,
`LockedContents`**, raised by `set_markup_note` / `clear_markup_note` when the
annotation's contents are locked. ★ **It is deliberately NOT
`AnnotationLocked`, and a shell must not treat the two as one refusal:** bit 8
`Locked` forbids deletion, position, size and properties *while permitting the
comment edit*; bit 10 forbids *the comment edit* while permitting deletion,
moving and restyling. They are close to complements. Collapsing them refuses a
permitted edit on one document and permits a forbidden one on another. The
recovery also differs — `LockedContents` explicitly allows property changes, so
`set_annotation_flags` can clear it, whereas `Locked` blocks its own remedy and
the message says so.

The two added since `Pass 255.0` are `StylePropertyNotApplicable` (a
`MarkupStyle` property set on a subtype that has none -- a `width` or `dash`
on a text markup, `endings` on anything but a `/Line` or `/PolyLine`, `border_effect` on anything but a `/Square` or `/Polygon`; it was a **silent
no-op** until `Pass 258.0`) and `FreeTextNoteConflictsWithText` (a
`/FreeText` authored with a `MarkupOptions::note` whose words differ from the
`TextAnnotSpec::FreeText::text` being painted -- for that subtype the two are
the same key, `/Contents`, and there is no defensible winner to pick).
No inherent `impl EditError` block and **no `is_*` classification helpers**
(`NOT FOUND — searched `impl EditError` in `edit.rs`); callers discriminate with
`matches!`.

> ★ **This paragraph carried TWO different stale figures at once** — *"88
> variants"* here and *"the five groups below partition all 57"* one sentence
> later — against a real count of 113. They were not merely out of date; **they
> contradicted each other inside one paragraph**, and had done for long enough
> that neither reading looked odd.
>
> That is worth a sentence rather than a silent correction, because it names
> the failure mode: a number in prose has no reader who is obliged to check it,
> so two of them drift independently and the contradiction between them is
> nobody's error to notice. `tools/check-core-api-verbs.py` gates the *verb*
> count and the *stated* variant count; it does not gate a second figure
> phrased as a group total, and it caught only one of these two.
>
> The count is **checkable by command**, which is the only durable form:
>
> ```
> awk '/^pub enum EditError \{/,/^\}/' crates/pdfcer-core/src/edit.rs \
>   | grep -cE '^    [A-Z][A-Za-z0-9_]*( \{|\(|,|$)'
> ```
>
> The five groups below are a **reading aid, not a partition** — they do not
> claim to cover every variant, and the earlier wording that said they did was
> the second of the two wrong numbers.

`edit.rs`: *"Every variant names a
condition the operator (or the calling front end) can act on. There is
deliberately no catch-all 'edit failed'."*

Grouped for a shell's error presenter:

**Refusals a shell should render as policy, not failure**
`DocumentEncrypted` 2765 · `CertificationForbidsChange` 2722 ·
`SidecarWrittenByNewerBuild` 2415 · `ObjectCreationWouldExposeHiddenObjects` 2355 ·
`FieldLockedBySignature` 3044 · `AnnotationLocked` 2917 · `AnnotationIsTrapNet` 2945 ·
`AnnotationIsWidget` 2877 · `FieldAuthoringRefusedXfa` 2504 · `AttachmentTreeUnsupported` 2374 ·
`TabsNeedPdf20` · `TabsBreakPdfUa` · `NoSignatureToValidate` · `DssUnderNoChangesCertification` ·
`DocumentTitleMissing` · `DocumentNotTagged` · `PdfuaIdentificationWithheld` · `XmpPacketUnwritable` ·
`SignedInputRefused` (`convert_to_pdfa` on a signed document without `allow_signed` or `remove_signatures`)

**Bad argument from the shell (a bug in the shell, not the document)**
`PageOutOfRange` 2303 · `InvertedPageRange` · `RotationNotMultipleOf90` 2316 · `NotAPermutation` 3090 ·
`WidgetIndexOutOfRange` 2582 · `FieldNameEmpty` 2696 · `FieldRectDegenerate` 2517 ·
`ImageRectDegenerate` 3130 · `EmptyGeometry` 2771 · `TabsValueUndefined` · `LanguageTagMalformed` ·
`NotACircularDimension` 2468 · `AreaNeedsThreeVertices` · `AreaNeedsClosedOutline` · `InvalidTolerance` 2481 · `NotARedactionMark` 2832 ·
`ChoiceEditRequiresCombo` 2568 · `ChoiceRequiresMultiSelect` 3053 ·
`ChoiceValueNotInOptions` 3067 · `CheckBoxOnStateInvalid` 2654 ·
`ChoiceOptionDuplicate` 2665 · `RadioExportValueTaken` 2621 · `CombPreconditionUnmet` 2531 ·
`TooltipDecisionRequired` 2686 · `NotAGroupingNode` 2974 · `WouldRemoveEveryPage` 2735 ·
`ValidationMaterialUnreadable` (a supplied blob; feature `signing`)

**Not found**
`AttachmentNotFound` 2386 · `DimensionNotFound` 2395 · `DimensionGroupNotFound` 2700 ·
`FieldNotFound` 2954 · `AnnotationNotFound` 2850 · `NoInteractiveForm` 3078 ·
`NoFontsToUnembed` 2784 · `NoFontsToEmbed` 2804

**Document is malformed or unsupported**
`PageTree` 2311 (from `PageTreeError`) · `NotADictionary` 2327 ·
`ObjectNumbersExhausted` 2336 · `AnnotsNotAnArray` 2819 · `WidgetRectMissing` 2600 ·
`RadioGroupUsesPositionalOpt` 2644 · `FieldNotFillable` 3014 · `FieldIsRichText` 3007 ·
`FieldNotRichText` · `InvalidRichText` (wraps `richtext::RichTextError`) ·
`FreeTextAppearanceForeign` · `FreeTextIsRichText` (G148; both lift with `TextAnnotStyle::redraw_as_plain`) ·
`FieldStateUnknown` 3023 · `NotAPushButton` · `TextExtraction` 3099 · `VectorEditNoContents` 3114 ·
the three **structural-carrier** refusals — `FieldObjectIsInPageTree`,
`AnnotationObjectIsStructural`, `CarrierIsNotAStream` (§6.8, cited by name)

**Wrapped subsystem errors** (`#[from]` — a shell should unwrap and present the inner)
`FieldAuthoring(FormAuthorError)` 2560 · `SeparationSplit(SeparationSplitRefused)` 2748 ·
`VariableText(VarTextError)` 2812 · `FormData(FdfError)` 3081 ·
`VectorEdit(VectorEditError)` 3105 · `VectorEditContent(ContentError)` 3110

**Not in this taxonomy at all:** the five page-text verbs
(`edit_text`, `format_text`, `preview_style_resolution`, `reflow_block`,
`add_text`) return `crate::text_edit`'s own error types, and encryption there
surfaces as `text_edit::EditError::Encrypted`, **not** `EditError::DocumentEncrypted`
(guards at `edit.rs`).

### 6.8 The structural-carrier guards — one defect class, eleven verbs, TWO different answers

> #### ★ Added `Pass 191.1`. Read this before writing error handling for any deletion verb.

**The class, in one sentence:** *a verb dereferences a dictionary key, assumes
the pointee is the kind of object that key is **defined** to hold, and deletes it
— or deletes and overwrites objects reached through it.*

Found at `/AcroForm` `/Fields` (`Pass 185.1`), again at a page's `/Annots`
(`Pass 190.1`), again at `/AP` `/N` (`Pass 191.0`), and then audited across **all
eleven object-removal sites in `pdfcer-core`**. **Eight more were confirmed by
measurement — twelve hostile cases, every one of which returned `Ok` and wrote a
file that reloads with no walkable page tree.** All twelve **panic in a debug
build** (`debug_assert_page_tree_still_walks`) and **return `Ok` in release**,
which is exactly why they survived: the assertion knew, and the build an operator
runs did not. The measurement is
`crates/pdfcer-core/tests/deletion_collateral_structural.rs` (12 hostile cases +
8 controls) and `crates/pdfcer-core/examples/collateral_probe.rs`.

#### ★★ Two guards — and only ONE of them produces an error

Which guard applies is decided by **what the object is to the command**, not by
which key named it. ⚠️ **A shell that gets this backwards writes error handling
for a case that can never fire.**

| The pointee is… | pdfcer… | What the caller sees | Guard |
|---|---|---|---|
| **Collateral** — an object removed *in addition to* what the caller named: an appearance stream, an `/EF` stream, a `/CIDSet` | **filters** it — declines to free a pointee of the wrong kind and carries on | ⚠️ **`Ok`. The command SUCCEEDS.** There is **no error to handle here**; the only visible effect is a count that does not include the skipped object. | `resolves_to_stream` |
| **The target** the verb exists to act on, or an object it is about to **overwrite wholesale** | **refuses**, before any mutation (§6.3) | `Err(FieldObjectIsInPageTree)` — the object is also a page or a page-tree node — or `Err(CarrierIsNotAStream)` | `refuse_if_in_page_tree` · `refuse_if_occupied_by_non_stream` |

The asymmetry is deliberate, and argued on `refuse_if_occupied_by_non_stream`
itself: refusing on collateral would make a malformed `/AP` render a redaction
mark **permanently undeletable**, and the mark is what the operator asked to
remove. Refusing on a target or on an overwrite is the only honest answer,
because proceeding acts on — or destroys — the wrong object. This is **not** a
rule 4 exception: declining to free an object that is not the kind the standard
says it is is a correctness constraint, not an inference about intent, and the
counts a verb discloses report what it actually did.

#### `CarrierIsNotAStream` — the new variant

```rust
CarrierIsNotAStream { key: &'static str, id: ObjId, what: &'static str, verb: &'static str }
```

`key` is written as an operator sees it (`/AP /N`, `the ce-dimension sidecar's
/Ap`); `what` is what the object actually resolved to, in the operator's terms
(`a page`, `a page-tree node`, `the document catalog`, `an annotation`, `an
array`, `a dictionary`); `verb` names what was refused, so the message says what
did not happen rather than only what was wrong.

It is the **categorical** form of `AnnotationObjectIsStructural`: that variant
refuses an *enumerated* set of structural objects and so has to be extended every
time something new turns out to be worth protecting, while this one refuses
**everything that is not a stream** on a key the standard defines as holding one
(`/AP` `/N` §12.5.5; `/EF` `/F`/`/UF` §7.11.4 Table 45; `/CIDSet` §9.7.4.2
Table 117). ★ **An absent or null id passes** — that is exactly what an
appearance a verb is *about to author for the first time* looks like, and
§7.3.10 resolves a dangling reference to null rather than to an error.

#### ★ `FieldObjectIsInPageTree`'s MESSAGE changed — re-read it if you display it

**This is not an API break.** The variant and both field names (`name: String`,
`object: u32`) are unchanged, and `matches!` on it still works. **The rendered
string is different.**

It used to read *"The file says that object is BOTH a form field and a page"* —
true while the guard had three callers and all three were form verbs. `Pass
191.1` gave it seven more carriers, and the sentence became **false for every one
of them**: deleting a bookmark reported a collision with a form field the
document does not contain. The message is now **carrier-neutral**, and `name`
carries a phrase rather than a bare field name — `the outline item`, `the
embedded file`, `the redaction mark`, `the ce dimension`, `the annotation`, `the
flattened field`, or `the form field "Order.Qty"`.

⚠️ **A shell that parsed, matched on, or concatenated the old sentence is now
wrong.** Render the `Display` text whole, or render `name` and `object` yourself.
The general lesson, and it applies to every guard a shell wraps: **a guard
written for one carrier is a claim about a class, AND SO IS ITS ERROR MESSAGE.**

#### ★ A guard installed on one ROUTE is not a guard on the VERB

`delete_annotation` **routes** to `delete_redaction_mark` and `delete_dimension`
and guarded before routing. Both of those are also public verbs that the GUI and
`pdfcer` call **directly**, and that route bypassed the guards entirely. Each
guard now lives **inside its own verb** and is simply re-run (idempotently, at
the cost of one page walk) on the routed path.

The same shape one hop further out, inside `delete_annotation` itself: its guard
ran on the *target*, but the command deletes a **set** — the `/Popup` cascade
joins it afterwards — so the guard now runs over the whole removal set, **after**
the cascades rather than before them. `flatten_fields` and `delete_outline_item`
are guarded the same way and for the same reason: the cascade is what adds the
ids nobody named.

#### Where each guard fires

| Verb | **Refuses** (target, or wholesale overwrite) | **Filters** (collateral — still `Ok`) |
|---|---|---|
| `delete_field` · `delete_field_group` · `delete_widget` | the field, its widgets, and every emptied grouping node | — |
| `flatten_fields` | the whole post-cascade delete list | — |
| `delete_annotation` | the whole removal set, `/Popup` cascade included | — |
| `delete_redaction_mark` | the mark itself | `/AP` `/N` |
| `delete_dimension` | the sidecar's `/Annot` | the sidecar's `/Ap` |
| the **14** ce-dimension verbs that re-bake an appearance (list below) | the sidecar's `/Ap`, which they overwrite wholesale | — |
| `delete_outline_item` | the whole `/First`/`/Next` subtree | — |
| `detach_file` | the name-tree value (the filespec dictionary) | `/EF` `/F` and `/UF` |
| `unembed_fonts` | — | `/FontDescriptor` `/CIDSet` |

> ##### ★★ A LABEL EDIT could destroy the page tree — the least destructive-looking verb in the set
>
> Every ce-dimension verb that regenerates an appearance goes through one shared
> path (`regenerate_dimension_writes`), and that path **overwrites the sidecar's
> `/Ap` object wholesale**. The `/PieceInfo` sidecar is ordinary,
> **attacker-writable** PDF content — `check_dimension_sidecar` (§6.1) compares a
> **version integer and nothing else** — so `/Ap` and `/Annot` arrive as object
> ids a hostile file chose. A sidecar naming the page-tree root turned
> `set_dimension_label` into page-tree destruction.
>
> **Refused, not filtered**, and the reason is the SKIP-vs-REFUSE rule above:
> skipping would silently not regenerate the appearance, and the operator would
> see a label change that did not happen.
>
> The 16 verbs that can now return `CarrierIsNotAStream` for this reason:
> `set_dimension_label` · `set_group_scale` · `set_dimension_group` ·
> `delete_dimension_group_with` (**on `GroupDeletion::Reassign` only**) ·
> `set_group_standard` · `set_group_style` · `set_dimension_style` ·
> `set_dimension_display` · `place_dimension` · `move_dimension` ·
> `rotate_dimension` · `move_dimension_vertex` · `insert_dimension_vertex` ·
> `remove_dimension_vertex` · `set_dimension_extension_gap` · `set_dimension_area`.
>
> On a well-formed document authored by pdfcer this refusal is unreachable —
> **treat it as a corrupt/hostile-file diagnostic, not as an ordinary outcome
> the operator caused**, and say so in whatever the shell puts on screen.

### 6.9 `RefusalKind` — a coarse, stable discriminant for front-end routing (2026-09-04)

A front end that wants ONE operator sentence per *category* of refusal — rather
than one per variant, or a grep of the `Display` prose — calls
`refusal_kind()`:

```rust
use pdfcer_core::text_edit::{RefusalClass, RefusalKind};

// impl'd for text_edit::EditError AND text_edit::AddTextError
match err.refusal_kind() {
    RefusalKind::UnsupportedFont => "This text is in a font pdfcer can't edit safely, so it was left alone.",
    RefusalKind::StructureFrozen => "This document is protected, so the edit was refused.",
    RefusalKind::NotFound        => "pdfcer couldn't find what the edit named.",
    RefusalKind::Other           => "That edit was refused; see the diagnostics for the reason.",
}
```

**Match it EXHAUSTIVELY.** `RefusalKind` is deliberately **not**
`#[non_exhaustive]` — the whole point is that the compiler proves your four
sentences are complete. The four buckets are a committed contract: a new
`R-INV-*` code or a split `EditError` variant lands in the SAME bucket (usually
`Other`), so your `match` neither breaks nor silently mis-routes. Growing the
enum is a deliberate breaking change (major bump + a channel note), not a
side effect of the engine learning a new refusal.

Do **not** re-derive this by matching `EditError`/`AddTextError` variants (a
second copy of pdfcer's taxonomy that drifts) or by grepping `Display` (prose,
reworded at will). The mapping lives in `text_edit::refusal_kind` next to the
errors so it moves with them. Trait `RefusalClass` lets a funnel take
`&impl RefusalClass` and treat both error types uniformly.

### 6.10 `ReflowDecline` — can the operator DO anything about it (2026-09-07)

```rust
use pdfcer_core::text_edit::{ReflowApplyError, ReflowDecline};

match err.decline() {
    ReflowDecline::RetryAfterSaveAndReopen => "Save and reopen, then reflow.",
    ReflowDecline::StructureForbids        => "This document is protected.",
    ReflowDecline::NotFound                => "pdfcer couldn't find what was named.",
    ReflowDecline::NotReflowable           => "This paragraph can't be re-wrapped.",
}
// or, for the one question most shells actually ask:
if err.is_recoverable() { /* offer the remedy */ }
```

**Why a SECOND discriminant, and not a fifth `RefusalKind` variant.**
`pdfcer-gui` reported (2026-09-07) that `ReflowApplyError::Unsupported(String)`
carried **ten distinct refusals**, **one** of them recoverable and **the
commonest** — `Pass 251.0`'s guard, which fires whenever text was added to the
page this session and clears on save-and-reopen. With no discriminant the only
honest sentence a shell can print is the weakest one true of all ten, so the
operator was denied a remedy that existed. They named §6.9 as the precedent and
they were right about the shape.

They were **not** right that §6.9's vocabulary fits, and neither was I until I
checked: its four buckets answer *"what kind of thing went wrong"*, and **every
reflow refusal lands in one bucket under them** — so the question would still
be unanswerable. ★★ And §6.9 **could not simply grow a fifth variant**: the
paragraph directly above commits, in writing and on the request channel, that
*"growing the enum is a deliberate breaking change … not a side effect of the
engine learning a new refusal."* Adding one because reflow turned out to have a
recoverable case is exactly what that forbids. So reflow gets its own
discriminant and §6.9 keeps its guarantee.

`ReflowApplyError::PageEditedThisSession` was carved out of `Unsupported` in
the same change — the sentence is unchanged and now lives on a variant, so
nothing needs to match on prose. The other nine stay merged; the requester said
they would word them identically anyway.

`ReflowDecline` is **exhaustive on purpose**, same contract as `RefusalKind`:
your `match` is compiler-proved complete, and a future refusal joins an
existing arm rather than appearing as a silent fall-through. `is_recoverable()`
is derived from `decline()` in one place rather than matched independently —
two readers of one fact is the `R243` shape, and a shell trusting a
disagreeing `is_recoverable()` would offer a remedy that does not work.

---

## 7. Object allocation and byte staging

Two pre-commit mutations exist, and both are bookkeeping rather than document
state.

```rust
fn alloc_number(&mut self) -> Result<u32, EditError>   // edit.rs
fn stage_bytes(&mut self, content: &[u8]) -> ByteSpan  // edit.rs
```

**Object numbers.** `alloc_number` hands out `next_number` and increments it.
`edit.rs`: *"The counter is **not** rewound on undo — §7.5.4/§7.5.7
never reuse a number, so a skipped one is harmless, and rewinding would risk a
collision with a redo."* One site open-codes the same logic
(`set_info_field`, `edit.rs`).

**Consequence for a shell:** a verb that allocates a number and *then* hits a
fallible `?` leaks the number (and possibly staged bytes). This **does not dirty
the document** — `dirty_set` diffs `state`/`deleted`/`trailer`, and no `Command`
was pushed. Pinned by the test `a_refused_comb_stages_nothing` (`edit.rs`).
Do not attempt to reclaim numbers.

**Staging (R45).** Authored appearance streams keep the span model rather than
owning bytes: `stage_bytes` appends to `session.staging` and returns a
`ByteSpan` in the **combined** coordinate system `base.len() + local`. Three
consumers resolve that span, and they are not interchangeable:

| Consumer | Mechanism | Cost |
|---|---|---|
| `view()` | `StreamSource::Split { base, staged }` | one integer comparison, **no allocation** — safe per frame |
| `authored_source()` | `Cow::Owned(base ++ staging)` | full memcpy, ~14 MB on the benchmark document — **once per operation only** |
| the writer | `DirtySet::combined_source` (`writer/mod.rs`), fed by `dirty_set()` step 4 | at save time |

A session that has authored nothing keeps `staging` empty, and the save path is
byte-for-byte identical to the pre-R45 path.

---

## 8. Traps

Ranked by how likely a new GUI is to hit them. Each is verified at HEAD.

### T-00 ★ `set_group_style` returns REGENERATED, not MOVED

**The worked example this document exists for.** Shipped 2026-08-13
(`7ebee12`, `dbc4aa9`).

```rust
pub fn set_group_style(
    &mut self,
    group: GroupId,
    style: crate::dimension::GroupStyle,
) -> Result<usize, EditError>                              // edit.rs
```

Body (`edit.rs`): the returned `usize` is `members.len()`, where
`members` is *every wired member of the group* (`d.annot.is_some() &&
d.ap.is_some()`), unconditionally regenerated.

Method doc, verbatim (`edit.rs`):

> *"**Set a ce dimension GROUP's style defaults** and regenerate every wired
> member, as one undoable command (Pass 69.0). Returns how many members were
> regenerated."*

And on the command kind, `edit.rs`, verbatim:

> *"`members` counts what was REGENERATED, which is every wired member — not
> every member the change was VISIBLE on. Those differ whenever a member
> overrides the property that moved, and the count deliberately reports the
> cheaper, honest number: a regeneration that produced identical bytes still
> happened. A surface that wants to tell the operator how many ce dimensions
> actually MOVED must ask `crate::dimension::style_provenance` per member,
> because only that distinguishes 'followed the group' from 'overrode it'."*

**Why a GUI gets this wrong.** *"Applied to 17 ce dimensions"* is the natural
toast, and it is a confident answer to the wrong question: a member that
overrides the edited property regenerated to byte-identical output and did not
move. The method's own rationale (`edit.rs`) explains why it does
not filter — filtering would duplicate the cascade's logic in a second place
where the two could disagree.

**Two further facts the return value does not carry**, from the body:

- It is **not** the group's membership count either. Un-wired members
  (`annot`/`ap` absent) are excluded from both the regeneration and the number.
- `set_dimension_style` (`edit.rs`) is `Result<usize, EditError>` too, but
  its `usize` is *"how many properties it overrides afterwards"* — a **property**
  count, not a member count. Two sibling methods, identical types, incompatible
  units. A status bar sharing one formatter prints "17 dimensions updated" for a
  3-property override.

**How to compute "actually moved".** For each wired member of the group, call

```rust
pdfcer_dimension::style_provenance(&group, &member_overrides) -> StyleProvenance
//   crates/pdfcer-dimension/src/style.rs
//   re-exported at crates/pdfcer-dimension/src/lib.rs
```

read the `StyleSource` field named after the property you changed
(`StyleProvenance` has one field per property, `style.rs`), and count
those where `StyleSource::follows_group()` is `true` (`style.rs`).

**Sub-trap — do not hand-match the variant.** `follows_group` is
`matches!(self, Self::Factory | Self::Group)`. `Factory` **counts as moving**:
`style.rs` — *"a factory-sourced property DOES follow a group edit,
because the group has simply not spoken yet."* Counting only `Group` under-reports
by every member sitting on a factory default, which on a fresh document is most
of them.

**Sub-trap — four properties are two-tier only.** `style_provenance` never
returns `Factory` for `unit`, `fraction`, `decimal_marker`, or `standard`,
because the group's tier for those is a concrete field rather than an `Option`
(`style.rs`: *"saying otherwise would be a lie an operator could act on
('that will follow the factory default' — it will not; it follows the group)"*).
A "Factory" chip on those four in an inheritance panel is unreachable dead UI.

**Sub-trap — `StyleOverrides::tolerance`'s `None` is not "no tolerance."**
`style.rs`: `None` means *inherit*; "no tolerance" is
`Some(Tolerance::None)`, *"deliberately distinct from `None`"*. A checkbox that
writes `None` to mean "off" silently re-enables the group's tolerance.

**Sub-trap — pair the two queries against one snapshot.** `resolve_style` and
`style_provenance` are deliberately separate functions (`style.rs`);
values and sources are computed independently. Rendering a value from one and a
source from a stale call to the other shows mismatched pairs.

### T-01 ★ `document()` is the base; the canvas must render `view()`

§2.3. Shipped as a defect for 13 Passes. `edit.rs`.

### T-02 ★ `delete_subpath` has NO doc comment, and `delete_node`'s rustdoc opens with subpath semantics

`edit.rs` — `pub fn delete_subpath` has **no `///` block at all**. The
preceding `///` run is one contiguous block and therefore
documents `delete_node` (`edit.rs`) in full. Its first half describes
subpath deletion — *"Content-stream surgery via `plan_delete_subpath`… Lands as
one `CommandKind::DeleteSubpath`… **Deleting the only subpath deletes the
object**"* — and only then continues with `delete_node`'s actual contract.

**Consequence:** a GUI author reading `delete_node`'s rustdoc will implement
subpath semantics for a node delete, and will find `delete_subpath` documented
nowhere. `missing_docs` is **not** enforced on this crate (it appears only as an
aspirational comment at `crates/pdfcer-core/Cargo.toml`), so nothing catches
it. Trust the **bodies**: `delete_node` → `plan_delete_node` +
`CommandKind::DeleteNode`; `delete_subpath` → `plan_delete_subpath` +
`CommandKind::DeleteSubpath`.

### T-03 ★ An absence assertion over incrementally-saved bytes is vacuous

§5.3. Applies to tests, audits, and any "removed permanently" UI copy.

### T-04 ★ R58 is documentation only — nothing forces a full rewrite for non-redaction removals

§5.4. `force_full` / `requires_full` / `RequiresFullRewrite`: **NOT FOUND** in
`crates/**/*.rs`.

### T-05 `find_text` is a wildcard search; `find_text_with` is not; `mark_redactions_by_search` is literal

`find_text` (`edit.rs`) hard-codes `with_wildcards(true)`, so `#` matches
any ASCII digit and `?` matches any character — *"Searching for a literal `?`
therefore matches every character on the page"* (`edit.rs`).
`TextSearchOptions::wildcards` defaults to **`false`** (`edit.rs`).
`mark_redactions_by_search` matches **literally**, so pairing the two behind a
"redact every hit" control produces *"the search highlights hits the redaction
then declines to mark."*

**Fixed in the front end by design, not in the function** — a Find bar must call
`find_text_with` with default options and offer wildcards as an explicit toggle.

### T-06 `move_dimension` re-measures; `place_dimension` is what a drag does

Both in `edit.rs`. `place_dimension` writes only fields the value
function does not read — value-preserving by construction. `move_dimension`
translates the measured points, *"it does take the ce dimension off the feature
it was measuring."* A drag handler wired to `move_dimension` silently changes
what the ce dimension says.

### T-07 `AnnotationDeletion::appearance_streams_removed == 0` means "not tracked", not "none"

`edit.rs`, verbatim: *"**Not a count of zero — a 'not tracked'.**"*
Always `0` on the delegated routes (`delete_redaction_mark`, `delete_dimension`)
and always `0` from `annotation_deletion_preview` (`edit.rs`:
*"reported as **0**, not computed"*).

### T-08 `FillOutcome::xfa_may_disagree` — a success return that is not a success

`edit.rs`: the document also carries an XFA packet, so the filled value may
not be what an XFA-aware viewer shows, and *"which one an operator sees depends
on their viewer."* Rendering the new value with no warning shows a value some
readers will never display.

### T-09 `FieldRename::descendants_renamed` — one request can rename six fields

`edit.rs`, `edit.rs`: only one dictionary is written; every
descendant's FQN re-derives. *"an operator not told so has silently broken every
FDF and JavaScript reference that named them (rule 4)."* A tree
view refreshing only the renamed row shows stale FQNs.
⚠️ **This quotation used to end "and submit mapping", and that third of it
stopped being true on 2026-08-30**: `Pass 184.0` made a rename **repair** the
button actions naming the field, reported as
`FieldRename::action_targets_retargeted`. An FDF and a JavaScript still break,
and still silently. Related:
`new_partial` is **one path segment**; feeding a displayed FQN back yields
`Personal.Address.Personal.Address.Zip`, and a period is refused outright.

### T-10 `InfoText::exact == false` ⇒ do not write the field back

`edit.rs`. Re-encoding would not reproduce the original bytes. A
metadata dialog that writes all fields on OK silently corrupts non-exact values.

### T-11 Never loop a singular vector verb over a selection

`edit.rs`: indices go stale between iterations (each call re-splices
the stream), and N calls are N undo entries. Use `move_objects`,
`delete_objects`, `move_nodes`.

### T-12 `find_text`, `find_text_with`, `field_group_deletion_preview` take `&mut self` but change nothing

`edit.rs`. They read `self.view()` or run a preflight,
so the borrow is exclusive. A shell holding any other borrow of the session
while the Find bar updates will not compile; a `RefCell`/`RwLock` wrapper must
take the **write** lock to search. Note the asymmetry:
`annotation_deletion_preview` and `reset_preview` are
`&self`.

### T-13 `import_form_data` is N undo entries; `set_info_field` may be zero

§3.4.

### T-14 `reflow_block` used to refuse after an in-session text edit on the same page — RETIRED `Pass 257.0`

Until `Pass 257.0` it was planned against the **base** document, so it returned
`ReflowApplyError::Unsupported` when `edit_text`/`format_text` had already
rewritten that page's content object this session (*"Save and reopen to reflow
after an in-session edit of the same page"*), and likewise once the page set had
changed. Both refusals are gone: the planner reads the session view, so the
reflow composes (`edit.rs` test
`reflow_after_an_in_session_edit_of_the_same_page_composes`). The one reflow
refusal that remains is a page carrying a content stream APPENDED this session
(`Pass 251.0`) — see the verb row.

### T-15 One object, one merged write per command — last write wins, silently

`ARCHITECTURE.md` §11.1 correction (2026-08-03, Pass 17.1) and
`edit.rs`. `EditSession` applies a command's `ObjectWrite`s in
sequence against the **pre-command** state, so a second whole-dictionary write to
the same id **replaces** the first. Found via `flatten_fields`, which issued
three whole-dict writes to one page object (`/Contents`, `/Resources /XObject`,
`/Annots`); the last landed and silently discarded the other two, so every
flattened form lost its burned-in values **while still reporting correct
counters**. Binding rule: accumulate ONE merged dictionary write per id per
command.

Related, for anything building a multi-object command:
`edit.rs` — *"a parent this same call had just created is NOT there to
read — its `ObjectWrite` is still pending in the command being assembled, and
`self.value` sees committed state."*

### T-16 Redaction marks must be placed against the session, not the base

`edit.rs`: after `delete_pages` / `reorder_pages`, base page indices
and `page_slots` diverge, and a mark lands *"on a **different page** than the one
holding the matched text — silently, with correct-looking geometry."* A shell
caching `find_text` results across a page reorder and then redacting them
reproduces exactly this.

### T-17 `reset_form` removes `/V`, does not blank it, and never recomputes

`edit.rs`: *"An absent key and a key holding an empty string are
different bytes, a different incremental delta, and — for a choice field — a
different meaning."* Skipped push-button / signature / read-only fields are
**counted**, never silently cleared. `/DV` is never written. Calculated fields
are **not** recomputed (`edit.rs`). `reset_preview` returns a row for
**every** field in scope including no-ops — filter on `would_change`.

### T-18 `delete_field` / `delete_field_group` / `delete_widget` remove different amounts

`edit.rs`. `delete_field_group` on a terminal returns
`NotAGroupingNode` and is *"deliberately not redirected to `delete_field` — the
two remove different amounts, and guessing which the caller meant is exactly the
sneakiness rule 4 forbids"* (`edit.rs`). Preview with
`field_group_deletion_preview` before offering the group verb.

### T-19 `TextSearchOptions::whole_word` does not fix cross-run matching

`edit.rs`: *"Matching itself remains **per run** … a needle split
across two runs is still not found at all, with or without this option."*
`word_boundary` is ignored when `whole_word` is `false` but must not be reset on
toggle (`edit.rs`).

### T-20 A successful push-button creation yields a control that does nothing

`edit.rs`: *"the only creation verb whose successful result is a
control that does not work."* The disclosure says so; a shell that reports
"field created" without it ships a dead button.

### T-21 `FieldDefaults` caption ambiguity is silently resolved

`edit.rs`: `caption` and `on_state` are read from the **first** widget
of a multi-widget field. On-state disagreement is reported
(`defaults_on_state_ambiguous`, `edit.rs`); **caption disagreement is
not.** A "copy defaults from" UI picks one of N captions with no flag.

### T-22 `set_dimension_display` commits on a no-op; `set_info_field` does not

§3.4. `edit.rs` argues the inverse policy deliberately: *"an early
return on `show_diameter == current` would make an undo stack that sometimes
gains an entry from a control press and sometimes does not."* Two same-shaped
setters, opposite policies. A caller wanting suppression must compare first.

### T-23 `embed_fonts` grows the file regardless of save mode; `unembed_fonts`'s saving depends on it

Both in `edit.rs`. Same-shaped plan struct, one figure is
mode-dependent and one is not.

### T-24 `add_radio_button` can return `Err` after committing

§6.3. The only verb where an `Err` does not mean "nothing happened."

---

## 9. Stability notes, per area

Evidence: `git log -- crates/pdfcer-core/src/edit.rs` shows **68 commits since
2026-07-25**. `EditError` and `CommandKind` are both `#[non_exhaustive]`, so a
consumer must have a `_ =>` arm on every match; adding variants is not a
breaking change and the project treats it as routine.

| Area | Assessment | Evidence |
|---|---|---|
| Session construction, overlay model, `commit`/`undo`/`redo`, `dirty_set` | **Stable.** Shipped Pass 3.1 (2026-07-31) and unchanged in shape since; `ARCHITECTURE.md` §11.5 records it as the executable form of a design-locked section, pinned by a 2,897-file corpus assertion. | `edit.rs`, `ARCHITECTURE.md` §11.5 |
| `to_incremental_bytes` / `to_full_bytes` / `SaveReport` | **Stable.** Two-method shape unchanged since Pass 3.x; `SaveReport` is `#[non_exhaustive]` and has gained fields additively (`objects_deleted`, `delinearized`). | `writer/save.rs` |
| Guard model (encryption / certification / `/Size`) | **Stable in shape, still growing in coverage.** The three-gate certification split is argued as a permanent design (`edit.rs`). The encryption guard is explicitly a *forward-compatible seam* — `edit.rs` records that no loadable file currently reaches it, so its behaviour when encrypted loading ships is **UNVERIFIED — re-check when `Pass 5` (Encryption) delivers a decrypting loader**. | `edit.rs` |
| Forms (authoring, structure, values) | **Recently active.** Four of the last fifteen `edit.rs` commits touch forms (`3fe8a19` border spec, `ce5642d` hybrid fail-open, `f83be5a` four authoring properties, `7d2b71b` reset-form). Expect additive changes to `New*Field` specs and to `FieldAuthorDisclosures`. | `git log -15 -- crates/pdfcer-core/src/edit.rs` |
| ce dimensions (see §1's ce-dimension block for the current set) | **★ Actively changing — the least stable area.** `set_group_style` / `set_dimension_style` and the whole `dimension::style` cascade shipped 2026-08-13 (`7ebee12`), `dimension::tolerance` in the next commit (`dbc4aa9`, same day), and `set_dimension_label` on 2026-08-30 (`c7ac578`). The project has an explicit, argued policy about when `SIDECAR_VERSION` bumps (`ARCHITECTURE.md` §12) and it is now emitted **per document** rather than per build. Treat every ce-dimension signature as provisional. | `git log -3 -- crates/pdfcer-dimension/src/style.rs` |
| Attachments (`attach_file` / `detach_file`) | **New.** Shipped 2026-08-12 (`74582ca`, `95c3416`). Only two verbs; the refused name-tree shape (`AttachmentTreeUnsupported`) is a known boundary. | `ARCHITECTURE.md` §12 (Q) |
| Fonts (`embed_*` / `unembed_*`) | **New.** Shipped 2026-08-12–13 (`f3acd24`, `d87fb58`). These are the only two verbs whose `*_refusal` accessor is load-bearing, which may or may not be a pattern the project generalises. **UNVERIFIED — whether the other four refusal accessors will be made load-bearing; nothing in the source states an intent either way.** | `edit.rs` |
| Vector geometry (11 verbs) | **Stable in shape, `Vec<String>` return is a weak contract.** Every verb returns an untyped disclosure list. `ARCHITECTURE.md` §4.1 (C) records decision 027 already changed five `EditSession` signatures in this family once and removed two error variants. **UNVERIFIED — whether `Vec<String>` will become a typed disclosure struct; decision 027 moved in that direction for `PlannedEdit` but stopped at the session boundary.** | `edit.rs`, `ARCHITECTURE.md` §4.1 (C) |
| Page-text editing (5 verbs) | **Stable, but separate error universe.** These return `text_edit`'s types and have done since Pass 14.3. A shell needs a second error presenter for them. | `edit.rs` |

---

## 10. What this document could not establish

- **UNVERIFIED — whether any consumer is expected to call `to_full_bytes` for
  non-redaction removals.** The doc comments say front ends "must say so"
  (disclose), not "must choose full". `pdfce-gui` never offers it; `pdfcer`
  offers `--full-rewrite` opt-in. There is no stated project position on what a
  *new* shell should default to. Ask the operator, or follow the CLI.
- **UNVERIFIED — the behaviour of the encryption guard on a loadable encrypted
  document.** No such document can currently be loaded, so the 38 guard sites
  are untested against a real path. Re-check when `Pass 5` delivers a
  decrypting loader.
- **UNVERIFIED — whether `EditSession` will ever gain a session-level save
  outcome type.** `SaveOutcome` is private to `pdfce-gui`; `WriteReport` does
  not exist. A new shell must define its own and map from `SaveReport` +
  `SignatureImpact`.
- **`impl EditError` block / `EditError::is_*` helpers — NOT FOUND.** Callers
  must use `matches!`.
- **`begin_command` / `push_command` / any transaction API — NOT FOUND.** The
  `Command` value is the transaction.
- **`WriteReport` — NOT FOUND** anywhere in the workspace.
- **`force_full` / `forces_full` / `requires_full` / `RequiresFullRewrite` —
  NOT FOUND** anywhere in `crates/**/*.rs`.

---

*Part 1: `01-reading-and-model.md` — loading a `Document`, the object model,
the read-only graph, page trees, extraction.*
*Part 3: `03-capabilities.md` — the per-feature guides: ce dimensions, forms,
annotations, redaction, OCR, printing.*
