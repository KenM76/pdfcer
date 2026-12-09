//! Finding the OCR layers pdfcer wrote, so a re-run can replace them rather
//! than stack a second invisible copy of every word.
//!
//! # The marker
//!
//! `super::layer::build_layer_content` wraps each layer in one marked-content
//! sequence (ISO 32000-1 §14.6, Table 320) with an inline property list
//! (§14.6.2: every value is direct, so inline is permitted):
//!
//! ```text
//! /pdfc_OCR << /Producer (pdfcer) /Version 1 /Engine (ocrs) >> BDC
//! q BT 3 Tr … ET Q
//! EMC
//! ```
//!
//! `BDC … EMC` encloses `q … Q`, which encloses `BT … ET`: properly nested as
//! §14.6.1 requires. A reader that does not know the tag ignores it.
//!
//! The tag is a second-class name (Annex E: four-character prefix, `_`,
//! name; the `_` form is valid in both 1.7 and 2.0). The `pdfc` prefix is
//! **not yet registered** with the Adobe names list; registering it is a
//! public filing and the operator's call. No standard or registered OCR tag
//! exists (`iso32000__annex__e.md`).
//!
//! In a Tagged PDF the layer's text is neither structure content nor an
//! artifact; PDF/UA wants one or the other. That is unchanged by the marker.
//!
//! # What counts as a layer
//!
//! A **whole content stream** of the page's `/Contents` whose first operation
//! is that `BDC`, whose property list says `/Producer (pdfcer)`, and whose
//! last operation is the `EMC` that closes it. pdfcer always writes a layer as
//! its own appended stream, so the stream is the unit of identity and of
//! removal. A stream that merely *contains* the tag somewhere is not a layer:
//! removing it would remove content pdfcer did not write.
//!
//! Layers written by other software (unmarked mode-3 text) are not found. They
//! cannot be told apart from clipped or deliberately hidden text, so removing
//! them would be a guess.

use crate::content::{ContentStream, ContentTokenKind, Operation};
use crate::graph::ObjectGraph;
use crate::object::{Dict, ObjId, Object};
use crate::page_tree::{self, Page, PageTreeError};
use crate::view::DocumentView;

/// The marked-content tag around a pdfcer OCR layer, and the `/Producer`
/// value that makes a tagged stream pdfcer's own. Defined beside the
/// extraction that recognises them, so writer and reader share one spelling.
pub use crate::text_extract::{OCR_LAYER_PRODUCER as LAYER_PRODUCER, OCR_LAYER_TAG as LAYER_TAG};

/// The `/Version` of the marker this build writes.
pub const LAYER_VERSION: i64 = 1;

/// The `BDC` opening a pdfcer layer section, ending in a newline. The
/// matching `EMC` must be the stream's last operator ([`page_ocr_layers`]).
///
/// `editable` adds `/Output /EditableText`: the layer's text replaced the
/// scan's glyphs ([`super::editable`]).
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn open_marker(out: &mut Vec<u8>, engine: Option<&str>, editable: bool) {
    use crate::writer::content::emit_literal_string;
    out.push(b'/');
    out.extend_from_slice(LAYER_TAG);
    out.extend_from_slice(b" << /Producer ");
    emit_literal_string(out, LAYER_PRODUCER);
    out.extend_from_slice(b" /Version ");
    out.extend_from_slice(LAYER_VERSION.to_string().as_bytes());
    if let Some(engine) = engine {
        out.extend_from_slice(b" /Engine ");
        emit_literal_string(out, engine.as_bytes());
    }
    if editable {
        out.extend_from_slice(b" /Output /EditableText");
    }
    out.extend_from_slice(b" >> BDC\n");
}

/// One OCR layer pdfcer wrote, as found on a page.
///
/// Valid for the revision it was found in. After any edit that rewrites the
/// page, find again rather than reuse it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct OcrLayerRef {
    /// Zero-based page index.
    pub page_index: usize,
    /// The layer's content stream (one entry of the page's `/Contents`).
    pub content: ObjId,
    /// The `/Engine` recorded in the marker, if one was.
    pub engine: Option<String>,
    /// The marker's `/Version`.
    pub version: i64,
    /// The `/Resources /Font` names the layer's `Tf` operators use.
    pub font_names: Vec<Vec<u8>>,
    /// The optional-content group the layer's text is on, when it was written
    /// with [`super::layer::OcrLayerOptions::on_layer`].
    pub optional_content: Option<ObjId>,
    /// The layer is visible text whose glyphs were erased from the scan
    /// ([`super::editable::OcrOutput::EditableText`]). Replacing or removing
    /// it is refused: the text is no longer in the image.
    pub editable: bool,
}

/// Every pdfcer OCR layer in the document, page by page, in `/Contents` order.
///
/// # Errors
///
/// [`PageTreeError`] if the page tree cannot be walked. A content stream that
/// cannot be decoded or parsed is not a layer and is skipped.
pub fn find_ocr_layers(view: &DocumentView<'_>) -> Result<Vec<OcrLayerRef>, PageTreeError> {
    let pages = page_tree::pages_in(view)?;
    Ok(pages
        .iter()
        .enumerate()
        .flat_map(|(i, p)| page_ocr_layers(view, p, i))
        .collect())
}

/// The pdfcer OCR layers on one page — the cheap probe.
///
/// Decodes only this page's own content streams; no text extraction, no
/// form walk.
#[must_use]
pub fn page_ocr_layers(
    view: &DocumentView<'_>,
    page: &Page,
    page_index: usize,
) -> Vec<OcrLayerRef> {
    content_stream_ids(view, page)
        .into_iter()
        .filter_map(|id| {
            let (engine, version, font_names, editable) = read_marker(view, id)?;
            Some(OcrLayerRef {
                page_index,
                content: id,
                engine,
                version,
                font_names,
                optional_content: super::group::layer_groups(view, page, id).0,
                editable,
            })
        })
        .collect()
}

/// The indirect content streams named by the page's `/Contents`.
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn content_stream_ids(view: &DocumentView<'_>, page: &Page) -> Vec<ObjId> {
    let Some(page_dict) = view.resolved(page.id).as_dict() else {
        return Vec::new();
    };
    let Some(contents) = page_dict.get(b"Contents") else {
        return Vec::new();
    };
    let items: Vec<&Object> = match contents {
        Object::Reference(_) => match view.resolve(contents) {
            Object::Array(a) => a.iter().collect(),
            _ => vec![contents],
        },
        Object::Array(a) => a.iter().collect(),
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|o| match o {
            Object::Reference(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// Whether stream `id` is exactly one pdfcer OCR layer.
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn is_layer_stream(view: &DocumentView<'_>, id: ObjId) -> bool {
    read_marker(view, id).is_some()
}

/// The inline property list of `op` when it opens a pdfcer OCR layer
/// (`/pdfc_OCR << /Producer (pdfcer) … >> BDC`), else `None`.
pub(crate) fn layer_props<'a>(op: &Operation<'a>, buf: &'a [u8]) -> Option<&'a Dict> {
    if op.operator_name(buf)? != b"BDC" {
        return None;
    }
    let operand = |i: usize| match op.operands.get(i).map(|t| &t.kind) {
        Some(ContentTokenKind::Operand(o)) => Some(o),
        _ => None,
    };
    if operand(0)?.as_name()?.as_bytes() != LAYER_TAG {
        return None;
    }
    let props = operand(1)?.as_dict()?;
    match props.get(b"Producer") {
        Some(Object::String(s)) if s.as_slice() == LAYER_PRODUCER => Some(props),
        _ => None,
    }
}

/// What a marker records: engine, version, font names, editable.
type MarkerFacts = (Option<String>, i64, Vec<Vec<u8>>, bool);

/// The [`MarkerFacts`] when stream `id` is exactly one pdfcer OCR layer,
/// else `None`.
fn read_marker(view: &DocumentView<'_>, id: ObjId) -> Option<MarkerFacts> {
    let Object::Stream(stream) = view.resolved(id) else {
        return None;
    };
    let raw = view.slice(stream.data_span)?;
    let decoded = crate::filters::decode_stream(&stream.dict, raw).ok()?;
    let cs = ContentStream::parse(decoded).ok()?;
    let buf = cs.buf.as_slice();
    let ops: Vec<_> = cs.operations().collect();
    let (first, last) = (ops.first()?, ops.last()?);
    if last.operator_name(buf)? != b"EMC" {
        return None;
    }
    let props = layer_props(first, buf)?;
    // The opening BDC must be closed by the final EMC, not earlier: a stream
    // that closes the layer and then draws more is not wholly pdfcer's.
    let mut depth = 0_i64;
    let mut font_names: Vec<Vec<u8>> = Vec::new();
    for (i, op) in ops.iter().enumerate() {
        match op.operator_name(buf) {
            Some(b"BDC" | b"BMC") => depth += 1,
            Some(b"EMC") => {
                depth -= 1;
                if depth == 0 && i + 1 != ops.len() {
                    return None;
                }
            }
            Some(b"Tf") => {
                if let Some(ContentTokenKind::Operand(Object::Name(n))) =
                    op.operands.first().map(|t| &t.kind)
                    && !font_names.iter().any(|f| f.as_slice() == n.as_bytes())
                {
                    font_names.push(n.as_bytes().to_vec());
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    let engine = match props.get(b"Engine") {
        Some(Object::String(s)) => Some(String::from_utf8_lossy(s).into_owned()),
        _ => None,
    };
    let version = props.get(b"Version").and_then(Object::as_int).unwrap_or(0);
    let editable =
        matches!(props.get(b"Output"), Some(Object::Name(n)) if n.as_bytes() == b"EditableText");
    Some((engine, version, font_names, editable))
}

/// What taking some layers off one page removes from it.
#[doc(hidden)] // workspace-internal: pdfcer-core
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayerStrip {
    /// Content streams to drop from the page's `/Contents`.
    pub contents: Vec<ObjId>,
    /// `/Font` names to drop from the page's resources: those the layers used
    /// and no remaining content stream of the page names in a `Tf`.
    pub font_names: Vec<Vec<u8>>,
}

impl LayerStrip {
    /// Nothing to remove.
    pub fn is_empty(&self) -> bool {
        self.contents.is_empty()
    }
}

/// The strip that removes `layers` (all on `page`) from it.
///
/// A font name is kept when any content stream left on the page uses it, so a
/// name the page's own content shares with a layer is never orphaned. Streams
/// that cannot be decoded count as using every name: keeping an unused font
/// entry costs bytes, dropping a used one breaks the page.
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn plan_strip(view: &DocumentView<'_>, page: &Page, layers: &[OcrLayerRef]) -> LayerStrip {
    let contents: Vec<ObjId> = layers.iter().map(|l| l.content).collect();
    let remaining: Vec<ObjId> = content_stream_ids(view, page)
        .into_iter()
        .filter(|id| !contents.contains(id))
        .collect();
    let mut used: Vec<Vec<u8>> = Vec::new();
    let mut opaque = false;
    for id in remaining {
        match tf_names(view, id) {
            Some(names) => used.extend(names),
            None => opaque = true,
        }
    }
    let mut font_names: Vec<Vec<u8>> = Vec::new();
    if !opaque {
        for name in layers.iter().flat_map(|l| &l.font_names) {
            if !used.contains(name) && !font_names.contains(name) {
                font_names.push(name.clone());
            }
        }
    }
    LayerStrip {
        contents,
        font_names,
    }
}

/// Every font name stream `id` selects with `Tf`, or `None` if it cannot be
/// read.
fn tf_names(view: &DocumentView<'_>, id: ObjId) -> Option<Vec<Vec<u8>>> {
    let Object::Stream(stream) = view.resolved(id) else {
        return None;
    };
    let raw = view.slice(stream.data_span)?;
    let decoded = crate::filters::decode_stream(&stream.dict, raw).ok()?;
    let cs = ContentStream::parse(decoded).ok()?;
    let buf = cs.buf.as_slice();
    let mut out: Vec<Vec<u8>> = Vec::new();
    for op in cs.operations() {
        if op.operator_name(buf) == Some(b"Tf")
            && let Some(ContentTokenKind::Operand(Object::Name(n))) =
                op.operands.first().map(|t| &t.kind)
        {
            out.push(n.as_bytes().to_vec());
        }
    }
    Some(out)
}

/// `contents` (a page's `/Contents` value) without the streams in `drop`, and
/// without an overlay wrapper left with nothing after it
/// ([`crate::page_tree::remove_overlays`]).
///
/// Unchanged input is returned as-is, so a reference to a shared array stays a
/// reference. A changed array is written direct. `None` when nothing is left.
#[doc(hidden)] // workspace-internal: pdfcer-core
pub fn contents_without(
    view: &DocumentView<'_>,
    contents: Option<&Object>,
    drop: &[ObjId],
) -> Option<Object> {
    crate::page_tree::remove_overlays(
        view,
        contents,
        |item, _| matches!(item, Object::Reference(id) if drop.contains(id)),
    )
}
