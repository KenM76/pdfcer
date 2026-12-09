//! Small builders shared by every crate that authors objects into a
//! [`DirtySet`]: a raw replacement stream, a fresh `/Font` resource name, and
//! the one-shot completion of an [`OverlayAppend`].

use crate::object::{Dict, Name, ObjId, Object, Stream};
use crate::page_tree::{OverlayAppend, WRAP_RESTORE, WRAP_SAVE, WrapStreams};
use crate::span::ByteSpan;
use crate::writer::DirtySet;

/// An unfiltered stream whose data is `span` and whose `/Length` is `len`.
///
/// The span is usually a staged one (`base.len() + local`, see
/// [`DirtySet::set_staging`]), so the whole replacement object is built here
/// rather than in the writer.
#[doc(hidden)] // workspace-internal
#[must_use]
pub fn make_raw_stream(span: ByteSpan, len: usize) -> Object {
    let mut dict = Dict::new();
    dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(len).unwrap_or(i64::MAX)),
    );
    Object::Stream(Stream {
        dict,
        data_span: span,
    })
}

/// Pick a `/Font` resource name not already present in `existing`.
///
/// `pdfceF1`, then `pdfceF2`, … — the first unused, so the new name can never
/// shadow a font the original content stream depends on (ISO 32000-2 §7.8.3:
/// resource names are local to the stream, but the page and the appended
/// stream SHARE one effective resource dict). The prefix keeps it clear of the
/// common `/F{n}` producer convention.
#[doc(hidden)] // workspace-internal
#[must_use]
pub fn pick_font_name(existing: &Dict) -> Vec<u8> {
    (1u32..=u32::MAX)
        .map(|n| format!("pdfceF{n}"))
        .find(|cand| existing.get(cand.as_bytes()).is_none())
        .unwrap_or_else(|| "pdfceFx".to_owned())
        .into_bytes()
}

impl OverlayAppend {
    /// For the one-shot writers: the `/Contents` value with `content_id`
    /// appended, staging a [`WRAP_SAVE`]/[`WRAP_RESTORE`] pair at
    /// `first_free` and the number after it when [`Self::needs_wrap`].
    /// `None` when the object numbers run out.
    ///
    /// `base_len` is the base file's length and `staging` the buffer that
    /// becomes [`DirtySet::set_staging`]'s argument.
    #[doc(hidden)] // workspace-internal
    pub fn finish_staged(
        &self,
        content_id: ObjId,
        first_free: Option<u32>,
        base_len: usize,
        staging: &mut Vec<u8>,
        dirty: &mut DirtySet,
    ) -> Option<Object> {
        let pair = if self.needs_wrap() {
            let save = ObjId::new(first_free?, 0);
            let restore = ObjId::new(save.num.checked_add(1)?, 0);
            for (id, bytes) in [(save, WRAP_SAVE), (restore, WRAP_RESTORE)] {
                let span = ByteSpan::new(base_len + staging.len(), bytes.len());
                staging.extend_from_slice(bytes);
                dirty.replace(id, make_raw_stream(span, bytes.len()));
            }
            Some(WrapStreams { save, restore })
        } else {
            None
        };
        self.finish(content_id, pair)
    }
}
