//! What a save writes: the session's overlay as a diff against the base
//! revision (`ARCHITECTURE.md` §11.1), computed at save time from values,
//! never from the undo history.

use pdfcer_model::object::{Name, ObjId, Object};
use pdfcer_model::span::ByteSpan;
use pdfcer_model::writer::{
    self, DirtySet, EditedStreamCompression, SaveOptions, SaveReport, WriteError,
};

use crate::session::SessionCore;

/// Everything that differs from the base revision now.
///
/// An object edited and then undone holds a value equal to the base's and
/// is skipped, which is what makes *edit, undo, save* byte-identical.
/// Equality is `Object`'s derived `PartialEq`, sound here because both
/// sides index the same retained buffer. Deletions and trailer keys are
/// diffed the same way: an id the base never defined is not "deleted"
/// into it (§7.5.6). A non-empty staging buffer travels with the set so
/// an authored stream's span resolves.
#[must_use]
pub fn dirty_set(core: &SessionCore) -> DirtySet {
    let mut dirty = DirtySet::empty();
    for (id, value) in &core.state {
        // A deleted id keeps its last value for undo, but a save must not
        // write it as an orphan.
        if core.deleted.contains(id) {
            continue;
        }
        match core.base.get(*id) {
            Some(io) if io.value == *value => {}
            _ => dirty.replace(*id, value.clone()),
        }
    }
    for id in &core.deleted {
        if core.base.get(*id).is_some() {
            dirty.delete(*id);
        }
    }
    for (key, value) in core.trailer.iter() {
        if core.base.trailer().get(key.as_bytes()) != Some(value) {
            dirty.patch_trailer(key.clone(), value.clone());
        }
    }
    for (key, _) in core.base.trailer().iter() {
        if core.trailer.get(key.as_bytes()).is_none() {
            dirty.remove_trailer_key(key.clone());
        }
    }
    if !core.staging.is_empty() {
        dirty.set_staging(core.staging.clone());
    }
    dirty
}

/// [`dirty_set`] as a save writes it. Under
/// [`EditedStreamCompression::KeepSourceFilter`], a replaced stream whose
/// base value was single-filter `/FlateDecode` and whose new value carries
/// no `/Filter` or `/DecodeParms` is zlib-encoded (§7.4.4) into the staging
/// buffer. Kept apart from [`dirty_set`] because that one runs per frame.
#[must_use]
pub fn save_dirty_set(core: &SessionCore, compression: EditedStreamCompression) -> DirtySet {
    let mut dirty = dirty_set(core);
    if compression != EditedStreamCompression::KeepSourceFilter {
        return dirty;
    }
    let base_len = core.base.bytes().len();
    let mut staging: Option<Vec<u8>> = None;
    let ids: Vec<ObjId> = dirty.iter().collect();
    for id in ids {
        let Some(Object::Stream(new)) = dirty.replacement(id) else {
            continue;
        };
        if new.dict.contains_key(b"Filter") || new.dict.contains_key(b"DecodeParms") {
            continue;
        }
        let was_flate = core.base.get(id).is_some_and(|io| match &io.value {
            Object::Stream(old) => is_single_flate(old.dict.get(b"Filter")),
            _ => false,
        });
        if !was_flate {
            continue;
        }
        let Some(raw) = span_bytes(core, new.data_span).filter(|r| !r.is_empty()) else {
            continue;
        };
        let Some(encoded) = flate_encode_for_save(raw) else {
            continue;
        };
        let buf = staging.get_or_insert_with(|| core.staging.clone());
        let Some(start) = base_len.checked_add(buf.len()) else {
            continue;
        };
        buf.extend_from_slice(&encoded);
        let mut stream = new.clone();
        stream.data_span = ByteSpan::new(start, encoded.len());
        stream.dict.insert(
            Name::from(b"Filter"),
            Object::Name(Name::from(b"FlateDecode")),
        );
        dirty.replace(id, Object::Stream(stream));
    }
    if let Some(buf) = staging {
        dirty.set_staging(buf);
    }
    dirty
}

/// The bytes `span` names: in the base below `base.len()`, in staging at
/// or past it. `None` when the span runs off either buffer.
fn span_bytes(core: &SessionCore, span: ByteSpan) -> Option<&[u8]> {
    let base = core.base.bytes();
    if span.start >= base.len() {
        let local = span.start.checked_sub(base.len())?;
        core.staging.get(local..local.checked_add(span.len)?)
    } else {
        base.get(span.start..span.start.checked_add(span.len)?)
    }
}

fn is_single_flate(filter: Option<&Object>) -> bool {
    match filter {
        Some(Object::Name(n)) => n.as_bytes() == b"FlateDecode",
        Some(Object::Array(a)) => {
            matches!(a.as_slice(), [Object::Name(n)] if n.as_bytes() == b"FlateDecode")
        }
        _ => false,
    }
}

/// Zlib at the default level: this runs at every save, on streams that can
/// be tens of megabytes. `None` only if the in-memory encoder fails, in
/// which case the stream is written unfiltered.
#[must_use]
pub fn flate_encode_for_save(data: &[u8]) -> Option<Vec<u8>> {
    use std::io::Write as _;
    let mut e = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 4),
        flate2::Compression::default(),
    );
    e.write_all(data).ok()?;
    e.finish().ok()
}

/// The session saved as an incremental update over its base file: the base
/// bytes unchanged, then one appended revision holding only the
/// [`save_dirty_set`] (ARCHITECTURE.md §5, §11.1).
///
/// Feature-owned refusals (an unapplied redaction) are the caller's to make
/// before calling this.
///
/// # Errors
///
/// The writer's [`WriteError`].
pub fn to_incremental_bytes(
    core: &SessionCore,
    options: &SaveOptions,
) -> Result<(Vec<u8>, SaveReport), WriteError> {
    let dirty = save_dirty_set(core, options.edited_stream_compression);
    writer::save_incremental(&core.base, &dirty, options)
}

/// The session saved as a full rewrite: untouched objects re-emitted
/// byte-identical, edited ones from the overlay (ARCHITECTURE.md §5).
///
/// # Errors
///
/// The writer's [`WriteError`].
pub fn to_full_bytes(
    core: &SessionCore,
    options: &SaveOptions,
) -> Result<(Vec<u8>, SaveReport), WriteError> {
    let dirty = save_dirty_set(core, options.edited_stream_compression);
    writer::save_full(&core.base, &dirty, options)
}

/// Whether the unsaved edits include a structural change: a page added,
/// removed or moved.
///
/// Computed from the page tree, not the command history, so an undone edit is
/// not a change. A tree that cannot be walked on either side is reported as
/// structural: the alternative is claiming "nothing structural happened"
/// about a document pdfcer cannot describe.
#[must_use]
pub fn changes_structure(core: &SessionCore) -> bool {
    if !core.deleted.is_empty() {
        return true;
    }
    let (Ok(before), Ok(after)) = (
        pdfcer_model::page_tree::page_slots(&*core.base),
        pdfcer_model::page_tree::page_slots(core),
    ) else {
        return true;
    };
    before.len() != after.len()
        || before
            .iter()
            .zip(after.iter())
            .any(|(a, b)| a.id != b.id || a.parent != b.parent)
}
