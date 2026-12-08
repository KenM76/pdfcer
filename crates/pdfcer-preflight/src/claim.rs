//! Whether a document claims PDF/A or PDF/UA conformance in its XMP
//! metadata (ISO 19005, ISO 14289), and the bounded XMP readers behind it.
//! Re-exported by `pdfcer-core` as `font_unembed::{PdfaClaim, detect_pdfa}`.

#![allow(clippy::arithmetic_side_effects)] // pre-lint debt moved from core (decision 230)

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Object};
use pdfcer_model::view::DocumentView;

/// A packet larger than the bound is scanned to the limit and, if no claim is
/// found there, reported as [`PdfaClaim::None`] — not as "unreadable",
/// because the scan succeeded; it simply did not find a claim in the region
/// where one is written.
pub use pdfcer_model::limits::MAX_METADATA_SCAN_BYTES;

/// Whether the document identifies itself as PDF/A.
///
/// **A detection, never a validation.** The presence of `pdfaid:part` is a
/// *claim the file makes about itself*; pdfcer does not check conformance
/// and this type must never be rendered as "this file is valid PDF/A".
/// Equally, [`Self::None`] is not proof the file is not PDF/A — although it
/// is strong evidence, because every part of ISO 19005 requires the
/// identification metadata to be present.
///
/// It matters here because **PDF/A requires fonts to be embedded, in every
/// part**. Unembedding therefore breaks conformance, with certainty, and
/// the operator is told before it happens. Whether Acrobat warns about the
/// same thing is an unresolved GAP in the parity research
/// (`optimize__font_unembedding.md`), so pdfcer is not matching a behaviour
/// here — it is choosing one.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PdfaClaim {
    /// No PDF/A identification found in `/Metadata`, and no PDF/A output
    /// intent.
    None,
    /// The XMP packet carries `pdfaid:part`.
    Identified {
        /// The part number as written (`"1"`, `"2"`, `"3"`, `"4"`), when it
        /// could be read as a short token. `None` when the key was found
        /// but its value was not in a shape worth quoting back.
        part: Option<String>,
        /// The conformance level as written (`"A"`, `"B"`, `"U"`), when
        /// present.
        conformance: Option<String>,
    },
    /// No `pdfaid:part`, but the catalog carries an `/OutputIntent` whose
    /// `/S` is `GTS_PDFA1`.
    ///
    /// Its own state rather than folded into [`Self::Identified`], because
    /// an output intent alone is **not** a PDF/A claim — a plain PDF may
    /// legitimately carry one for colour management. It is reported so an
    /// operator who knows their workflow can recognise the file; it is not
    /// treated as identification.
    OutputIntentOnly,
    /// A `/Metadata` stream is present but its bytes could not be reached
    /// or decoded, so the question was not answered.
    ///
    /// Distinct from [`Self::None`] for the same reason
    /// [`pdfcer_fonts::fontinfo::Program::Unreadable`] is distinct from
    /// `NotEmbedded`: "we looked and there is none" and "we could not look"
    /// lead to different operator decisions.
    MetadataUnreadable,
}

impl PdfaClaim {
    /// Whether unembedding would break a conformance claim this document
    /// makes.
    ///
    /// `true` only for [`Self::Identified`]. An output intent alone is not
    /// a claim, and an unreadable packet is not evidence of one — both are
    /// reported to the operator and neither is treated as identification.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_preflight::claim::PdfaClaim;
    ///
    /// assert!(!PdfaClaim::None.breaks_conformance());
    /// assert!(!PdfaClaim::OutputIntentOnly.breaks_conformance());
    /// assert!(
    ///     PdfaClaim::Identified { part: Some("2".into()), conformance: Some("B".into()) }
    ///         .breaks_conformance()
    /// );
    /// ```
    #[must_use]
    pub const fn breaks_conformance(&self) -> bool {
        matches!(self, Self::Identified { .. })
    }

    /// A stable, locale-invariant token for a machine-readable report.
    #[must_use]
    pub const fn token(&self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Identified { .. } => "pdfa-identified",
            Self::OutputIntentOnly => "output-intent-only",
            Self::MetadataUnreadable => "metadata-unreadable",
        }
    }
}

/// Detect the document's PDF/A self-identification.
///
/// Reads the catalog's `/Metadata` stream (§14.3.2), decodes its filter
/// chain, and looks for the `pdfaid:part` property in either of the two
/// shapes XMP permits — an attribute (`pdfaid:part="2"`) or an element
/// (`<pdfaid:part>2</pdfaid:part>`). Falls back to `/OutputIntents` when no
/// claim is found.
///
/// # Why a byte scan and not an XMP parser
///
/// pdfcer has no XMP parser and this is not the Pass to acquire one. The
/// property name is a fixed ASCII string that cannot appear by accident in
/// a packet that is not making the claim, and the alternative — treating
/// "we have no parser" as "no claim" — would silently omit the one warning
/// this detection exists to produce. The limitation is real and bounded:
/// a claim written with an unusual namespace prefix (XMP allows any prefix
/// bound to the `pdfaid` namespace URI) would be missed. That is why the
/// operator-facing text says a claim was *found*, never that none exists.
///
/// # Never fails
///
/// Every structural fault degrades into a [`PdfaClaim`] variant. A document
/// with no catalog, no `/Metadata`, or an undecodable packet still yields
/// an answer, because refusing to plan an unembed over a metadata question
/// would cost the operator the operation for a disclosure's sake.
#[must_use]
pub fn detect_pdfa(view: &DocumentView<'_>) -> PdfaClaim {
    let graph = view;
    let catalog = graph
        .trailer_entry(b"Root")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_dict)
        .cloned();
    let Some(catalog) = catalog else {
        return PdfaClaim::None;
    };

    if let Some(entry) = catalog.get(b"Metadata") {
        match graph.resolve(entry) {
            Object::Stream(stream) => {
                let decoded = view
                    .slice(stream.data_span)
                    .and_then(|raw| pdfcer_model::filters::decode_stream(&stream.dict, raw).ok());
                match decoded {
                    Some(bytes) => {
                        let window = bytes
                            .get(..bytes.len().min(MAX_METADATA_SCAN_BYTES))
                            .unwrap_or(&bytes);
                        if let Some(claim) = pdfa_claim_in(window) {
                            return claim;
                        }
                    }
                    None => return PdfaClaim::MetadataUnreadable,
                }
            }
            // §7.3.10 makes a dangling reference a `null`, not an error.
            // A `/Metadata` that resolves to a non-stream is a malformation
            // and, like a stream that will not decode, means the question
            // was not answered rather than answered "no".
            Object::Null => {}
            _ => return PdfaClaim::MetadataUnreadable,
        }
    }

    if has_pdfa_output_intent(view, &catalog) {
        return PdfaClaim::OutputIntentOnly;
    }
    PdfaClaim::None
}

/// Whether the document declares PDF/UA conformance: `Some(part)` when its
/// XMP packet carries `pdfuaid:part` (the part verbatim, or `None` when it
/// cannot be read). Same byte scan and bound as [`detect_pdfa`]; a missing
/// or undecodable packet answers `None`, no claim.
#[doc(hidden)] // workspace-internal: used by pdfcer-core, not API
pub fn declared_pdfua_part(view: &DocumentView<'_>) -> Option<Option<String>> {
    let packet = catalog_xmp(view)?;
    find_bytes(&packet, b"pdfuaid:part")?;
    Some(xmp_short_value(&packet, b"pdfuaid:part"))
}

/// The catalog's decoded `/Metadata` packet, cut to
/// [`MAX_METADATA_SCAN_BYTES`]; `None` when absent or undecodable.
#[doc(hidden)] // workspace-internal: used by pdfcer-core, not API
pub fn catalog_xmp(view: &DocumentView<'_>) -> Option<Vec<u8>> {
    let catalog = view
        .trailer_entry(b"Root")
        .map(|o| view.resolve(o))
        .and_then(Object::as_dict)?;
    let Object::Stream(stream) = view.resolve(catalog.get(b"Metadata")?) else {
        return None;
    };
    let mut bytes = view
        .slice(stream.data_span)
        .and_then(|raw| pdfcer_model::filters::decode_stream(&stream.dict, raw).ok())?;
    bytes.truncate(MAX_METADATA_SCAN_BYTES);
    Some(bytes)
}

/// Look for `pdfaid:part` in a decoded XMP packet.
///
/// Returns `None` when the property is absent, so the caller can fall
/// through to the output-intent check rather than committing to "no claim".
#[doc(hidden)] // workspace-internal: used by pdfcer-core, not API
pub fn pdfa_claim_in(packet: &[u8]) -> Option<PdfaClaim> {
    find_bytes(packet, b"pdfaid:part")?;
    Some(PdfaClaim::Identified {
        part: xmp_short_value(packet, b"pdfaid:part"),
        conformance: xmp_short_value(packet, b"pdfaid:conformance"),
    })
}

/// Pull a short scalar value for `key` out of an XMP packet.
///
/// Handles the attribute form (`key="value"`, either quote character) and
/// the element form (`<key>value</key>`). Anything longer than a handful of
/// characters is rejected rather than quoted back: a PDF/A part is one
/// digit and a conformance level is one letter, so a long match means the
/// scan found something that is not the value and reporting it would put
/// arbitrary document bytes into an operator-facing sentence.
#[doc(hidden)] // workspace-internal: used by pdfcer-core, not API
pub fn xmp_short_value(packet: &[u8], key: &[u8]) -> Option<String> {
    /// The longest value worth quoting back. `"1".."4"` and `"A"/"B"/"U"`
    /// are the whole legitimate domain; the slack covers whitespace.
    const MAX_VALUE: usize = 8;

    let start = find_bytes(packet, key)? + key.len();
    let rest = packet.get(start..)?;
    // Attribute form: skip `=` and optional whitespace, then read to the
    // matching quote.
    let mut idx = 0usize;
    while matches!(rest.get(idx), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        idx += 1;
    }
    match rest.get(idx) {
        Some(b'=') => {
            idx += 1;
            while matches!(rest.get(idx), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                idx += 1;
            }
            let quote = *rest.get(idx)?;
            if quote != b'"' && quote != b'\'' {
                return None;
            }
            idx += 1;
            let tail = rest.get(idx..)?;
            let end = tail.iter().position(|b| *b == quote)?;
            short_ascii(tail.get(..end)?, MAX_VALUE)
        }
        Some(b'>') => element_text(rest.get(idx + 1..)?, MAX_VALUE),
        // Element form with attributes, e.g. a namespace declared on the
        // property itself: `<pdfuaid:part xmlns:pdfuaid="…">1</…>`.
        Some(_) if idx > 0 => {
            let open = rest.get(idx..)?;
            let close = open.iter().position(|b| *b == b'>')?;
            if open.get(close.checked_sub(1)?) == Some(&b'/') {
                return None;
            }
            element_text(open.get(close + 1..)?, MAX_VALUE)
        }
        _ => None,
    }
}

/// The text before the next `<`, if short printable ASCII.
fn element_text(tail: &[u8], max: usize) -> Option<String> {
    let end = tail.iter().position(|b| *b == b'<')?;
    short_ascii(tail.get(..end)?, max)
}

/// Accept a candidate value only if it is short, printable ASCII.
fn short_ascii(bytes: &[u8], max: usize) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if text.is_empty() || text.len() > max || !text.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    Some(text.to_owned())
}

/// Whether the catalog carries an `/OutputIntent` with `/S /GTS_PDFA1`.
fn has_pdfa_output_intent(graph: &DocumentView<'_>, catalog: &Dict) -> bool {
    let Some(entry) = catalog.get(b"OutputIntents") else {
        return false;
    };
    let Some(items) = graph.resolve(entry).as_array().map(<[Object]>::to_vec) else {
        return false;
    };
    items.iter().any(|item| {
        graph
            .resolve(item)
            .as_dict()
            .and_then(|d| d.get(b"S"))
            .map(|s| graph.resolve(s))
            .and_then(Object::as_name)
            .is_some_and(|n| n.as_bytes() == b"GTS_PDFA1")
    })
}

/// First index of `needle` in `haystack`.
///
/// `slice::windows` rather than a crate: one call site, no dependency, and
/// the packet is bounded by [`MAX_METADATA_SCAN_BYTES`].
#[doc(hidden)] // workspace-internal: used by pdfcer-core, not API
pub fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a panicking test is a failing test
mod tests {
    use super::*;

    #[test]
    fn short_value_reads_an_element_carrying_its_own_namespace() {
        let packet =
            br#"<pdfuaid:part xmlns:pdfuaid="http://www.aiim.org/pdfua/ns/id/">2</pdfuaid:part>"#;
        assert_eq!(
            xmp_short_value(packet, b"pdfuaid:part").as_deref(),
            Some("2")
        );
        let empty = br#"<pdfuaid:part xmlns:pdfuaid="http://www.aiim.org/pdfua/ns/id/"/>"#;
        assert_eq!(xmp_short_value(empty, b"pdfuaid:part"), None);
    }

    #[test]
    fn pdfa_claim_reads_attribute_form() {
        let packet = br#"<rdf:Description pdfaid:part="2" pdfaid:conformance="B"/>"#;
        assert_eq!(
            pdfa_claim_in(packet),
            Some(PdfaClaim::Identified {
                part: Some("2".to_owned()),
                conformance: Some("B".to_owned()),
            })
        );
    }

    #[test]
    fn pdfa_claim_reads_element_form() {
        let packet = b"<pdfaid:part>1</pdfaid:part><pdfaid:conformance>A</pdfaid:conformance>";
        assert_eq!(
            pdfa_claim_in(packet),
            Some(PdfaClaim::Identified {
                part: Some("1".to_owned()),
                conformance: Some("A".to_owned()),
            })
        );
    }

    #[test]
    fn pdfa_claim_absent_is_none() {
        assert_eq!(
            pdfa_claim_in(b"<x:xmpmeta><dc:title>hi</dc:title></x:xmpmeta>"),
            None
        );
    }

    #[test]
    fn a_long_value_is_not_quoted_back() {
        // Guards against putting arbitrary document bytes into an
        // operator-facing sentence.
        let packet = br#"<rdf:Description pdfaid:part="this is not a part number"/>"#;
        assert_eq!(
            pdfa_claim_in(packet),
            Some(PdfaClaim::Identified {
                part: None,
                conformance: None
            })
        );
    }

    #[test]
    fn only_identification_breaks_conformance() {
        assert!(!PdfaClaim::None.breaks_conformance());
        assert!(!PdfaClaim::OutputIntentOnly.breaks_conformance());
        assert!(!PdfaClaim::MetadataUnreadable.breaks_conformance());
        assert!(
            PdfaClaim::Identified {
                part: None,
                conformance: None
            }
            .breaks_conformance()
        );
    }
}
