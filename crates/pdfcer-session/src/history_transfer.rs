//! Moving an edit session, undo history included, to another process
//! (pdfcer-gui request G184): the codec half of `EditSession::export_history`
//! and `EditSession::import_history`.
//!
//! The export is the overlay -- every touched object's current value,
//! deletions, the working trailer, authored stream bytes -- plus the undo and
//! redo stacks, keyed to the base revision by SHA-256. It does not contain the
//! base document. Stream values keep their byte spans, which index the base
//! buffer and the staging bytes the export carries, so the base must be
//! byte-identical.
//!
//! Format: `PDFCERHIST` magic, a version, the base length and digest, then the
//! fields in [`export`]'s order (see [`crate::history_codec`]).

use std::collections::{BTreeMap, BTreeSet};

use pdfcer_model::object::{Dict, ObjId, Object};

use crate::history::{Command, Entry, ObjectWrite, Removal};
use crate::history_codec::{Malformed, Reader, Writer};
use crate::history_kind::{ReadKind, read_kind, write_kind};
use crate::session::SessionCore;

const MAGIC: &[u8] = b"PDFCERHIST";
const VERSION: u64 = 1;

/// Why `EditSession::import_history` refused. A refusal changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum HistoryError {
    /// The bytes are not an exported history.
    #[error("not a pdfcer edit history")]
    NotAHistory,
    /// Written by a format version this build does not read.
    #[error("edit history format version {found} is not supported (this build reads {supported})")]
    UnsupportedVersion {
        /// The version in the bytes.
        found: u64,
        /// The version this build writes and reads.
        supported: u64,
    },
    /// The receiving session was opened from different bytes than the one
    /// that exported the history.
    #[error("the edit history belongs to a different revision of the document")]
    BaseMismatch,
    /// The receiving session already has edits or history of its own.
    #[error("the receiving edit session already has edits; import into a freshly opened one")]
    SessionNotPristine,
    /// The history names a command kind this build does not have (a build
    /// newer or older than the exporter's).
    #[error("the edit history contains a command this build does not know: {name}")]
    UnknownCommand {
        /// The command kind's name as written.
        name: String,
    },
    /// The bytes are damaged or truncated.
    #[error("the edit history is damaged at byte {offset}")]
    Malformed {
        /// Where decoding stopped.
        offset: usize,
    },
}

impl From<Malformed> for HistoryError {
    fn from(m: Malformed) -> Self {
        Self::Malformed { offset: m.offset }
    }
}

/// What `EditSession::import_history` restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct HistoryImport {
    /// Commands now on the undo stack.
    pub undo_steps: usize,
    /// Commands now on the redo stack.
    pub redo_steps: usize,
}

/// Everything `import_history` decodes before it touches the session.
pub struct Decoded {
    // fields are read only by `install`
    staging: Vec<u8>,
    trailer: Dict,
    next_number: Option<u32>,
    state: BTreeMap<ObjId, Object>,
    deleted: BTreeSet<ObjId>,
    redacted: bool,
    redaction_pending: bool,
    undo: Vec<Command>,
    redo: Vec<Command>,
}

/// The session-state half of an export: `base_digest` is the SHA-256 of the
/// base bytes, which the wrapper computes; `redacted` and `redaction_pending`
/// are the wrapper's save-guard flags.
#[must_use]
pub fn export(
    core: &SessionCore,
    base_digest: &[u8],
    redacted: bool,
    redaction_pending: bool,
) -> Vec<u8> {
    let mut w = Writer::default();
    w.out.extend_from_slice(MAGIC);
    w.uint(VERSION);
    w.usize(core.base.bytes().len());
    w.out.extend_from_slice(base_digest);
    w.bytes(&core.staging);
    w.dict(&core.trailer);
    w.bool(core.next_number.is_some());
    w.uint(u64::from(core.next_number.unwrap_or(0)));
    w.usize(core.state.len());
    for (id, value) in &core.state {
        w.id(*id);
        w.object(value);
    }
    w.usize(core.deleted.len());
    for id in &core.deleted {
        w.id(*id);
    }
    w.bool(redacted);
    w.bool(redaction_pending);
    for stack in [&core.undo, &core.redo] {
        w.usize(stack.len());
        for entry in stack {
            write_command(&mut w, entry);
        }
    }
    w.out
}

/// Whether `core` has no edit or history of its own.
#[must_use]
pub fn is_pristine(core: &SessionCore, redacted: bool, redaction_pending: bool) -> bool {
    core.undo.is_empty()
        && core.redo.is_empty()
        && core.state.is_empty()
        && core.deleted.is_empty()
        && core.staging.is_empty()
        && core.evictions == 0
        && !redacted
        && !redaction_pending
        && &core.trailer == core.base.trailer()
}

/// Decode `bytes` against `core`'s base, whose SHA-256 is `base_digest`,
/// touching nothing.
///
/// # Errors
///
/// [`HistoryError`] for bytes that are not a history of this base.
pub fn decode(
    core: &SessionCore,
    base_digest: &[u8],
    bytes: &[u8],
) -> Result<Decoded, HistoryError> {
    let Some(body) = bytes.strip_prefix(MAGIC) else {
        return Err(HistoryError::NotAHistory);
    };
    let mut r = Reader::new(body);
    let version = r.uint()?;
    if version != VERSION {
        return Err(HistoryError::UnsupportedVersion {
            found: version,
            supported: VERSION,
        });
    }
    let base = core.base.bytes();
    let base_len = r.usize()?;
    let digest = r.take(32)?;
    if base_len != base.len() || digest != base_digest {
        return Err(HistoryError::BaseMismatch);
    }
    let staging = r.bytes()?;
    r.span_limit = base.len().saturating_add(staging.len());
    let trailer = r.dict(0)?;
    let has_next = r.bool()?;
    let next = u32::try_from(r.uint()?).or_else(|_| r.fail())?;
    let mut state = BTreeMap::new();
    for _ in 0..r.count()? {
        let id = r.id()?;
        state.insert(id, r.object()?);
    }
    let mut deleted = BTreeSet::new();
    for _ in 0..r.count()? {
        deleted.insert(r.id()?);
    }
    let redacted = r.bool()?;
    let redaction_pending = r.bool()?;
    let undo = read_stack(&mut r)?;
    let redo = read_stack(&mut r)?;
    if !r.at_end() {
        return r.fail::<Decoded>().map_err(HistoryError::from);
    }
    Ok(Decoded {
        staging,
        trailer,
        next_number: has_next.then_some(next),
        state,
        deleted,
        redacted,
        redaction_pending,
        undo,
        redo,
    })
}

/// Install a decoded history into `core`; the caller applies the two flags
/// and clears its own caches.
pub fn install(core: &mut SessionCore, decoded: Decoded) -> (HistoryImport, bool, bool) {
    let report = HistoryImport {
        undo_steps: decoded.undo.len(),
        redo_steps: decoded.redo.len(),
    };
    core.staging = decoded.staging;
    core.trailer = decoded.trailer;
    core.next_number = decoded.next_number;
    core.state = decoded.state;
    core.deleted = decoded.deleted;
    core.undo = decoded.undo.into_iter().map(Entry::new).collect();
    core.redo = decoded.redo.into_iter().map(Entry::new).collect();
    (report, decoded.redacted, decoded.redaction_pending)
}

fn write_command(w: &mut Writer, c: &Command) {
    write_kind(w, c.kind);
    w.usize(c.objects.len());
    for o in &c.objects {
        w.id(o.id);
        w.opt_object(o.before.as_ref());
        w.opt_object(o.after.as_ref());
    }
    w.usize(c.removals.len());
    for rm in &c.removals {
        w.id(rm.id);
        w.bool(rm.was_deleted);
        w.bool(rm.is_deleted);
    }
    w.bool(c.trailer.is_some());
    if let Some((before, after)) = &c.trailer {
        w.dict(before);
        w.dict(after);
    }
}

fn read_stack(r: &mut Reader<'_>) -> Result<Vec<Command>, HistoryError> {
    let n = r.count()?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(read_command(r)?);
    }
    Ok(out)
}

fn read_command(r: &mut Reader<'_>) -> Result<Command, HistoryError> {
    let kind = match read_kind(r)? {
        ReadKind::Known(k) => k,
        ReadKind::Unknown(name) => return Err(HistoryError::UnknownCommand { name }),
    };
    let mut objects = Vec::new();
    for _ in 0..r.count()? {
        objects.push(ObjectWrite {
            id: r.id()?,
            before: r.opt_object()?,
            after: r.opt_object()?,
        });
    }
    let mut removals = Vec::new();
    for _ in 0..r.count()? {
        removals.push(Removal {
            id: r.id()?,
            was_deleted: r.bool()?,
            is_deleted: r.bool()?,
        });
    }
    let trailer = if r.bool()? {
        Some((r.dict(0)?, r.dict(0)?))
    } else {
        None
    };
    Ok(Command {
        kind,
        objects,
        removals,
        trailer,
    })
}
