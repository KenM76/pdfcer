//! # `pdfcer-password-history` — password-field values left in a file's revisions.
//!
//! ISO 32000-1 §12.7.4.3 Table 228 bit 14 (`Password`): a reader "should never
//! store the value of the text field in the PDF file". pdfcer withholds `/V`
//! when it fills such a field, but an incremental update (§7.5.6) appends and
//! never removes, so a value stored by an earlier revision stays in the bytes.
//! This scan finds those values; it names the field and the revision, never the
//! value.
//!
//! A revision is the file up to and including one `%%EOF` marker (§7.5.6: each
//! update ends with its own trailer and `%%EOF`). A prefix that does not open
//! as a document — a linearized file's first-page section, or a marker inside
//! a stream — is counted in `PasswordValueScan::unreadable_revisions` rather
//! than guessed at.
//!
//! A revision that opens is still counted unreadable when its catalog or
//! `/AcroForm` would not load, when the form read stopped short
//! (`AcroForm::cut_short`), or when a password field's value could not be
//! loaded or decoded: the scan never answers "no value" for something it
//! could not look at. A dangling reference is not unreadable (§7.3.10: an
//! undefined object is null).
//!
//! At most [`MAX_REVISIONS`] revisions are opened; the rest are counted in
//! `unreadable_revisions`, so a file with a flood of `%%EOF` markers costs
//! bounded work and is disclosed rather than silently skipped.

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

use pdfcer_forms::forms::{self, FieldFlags, FieldType};
use pdfcer_model::document::{DocError, Document};
use pdfcer_model::filters::{ReadStatus, StreamDecoder};
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Object, Stream};

/// The most revisions [`scan_stored_password_values`] opens.
pub const MAX_REVISIONS: usize = 1024;

/// Decoded bytes one revision's scan reads from stream values in all
/// (ARCHITECTURE §10: every decoder has a ceiling). Past it a stream value
/// is unreadable, not empty.
pub const MAX_VALUE_BYTES: usize = 64 << 20;

/// Elements of an array `/V` that are read; a longer array that holds no
/// value in its first elements counts its revision unreadable.
pub const MAX_VALUE_ELEMENTS: usize = 64;

/// One password field holding a stored `/V` in one revision.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StoredPasswordValue {
    /// The field's fully qualified name in that revision.
    pub field: String,
    /// Zero-based revision index; the last revision is the file as a reader
    /// opens it.
    pub revision: usize,
}

/// The result of [`scan_stored_password_values`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PasswordValueScan {
    /// How many revisions the file has (`%%EOF`-delimited, at least 1).
    pub revisions: usize,
    /// Revisions the scan could not fully look at: the prefix did not open,
    /// the catalog or `/AcroForm` would not load, the form read stopped
    /// short, or a password field's value would not load or decode. Values
    /// found in such a revision are still listed in [`Self::stored`].
    pub unreadable_revisions: usize,
    /// Every stored value found, in revision order.
    pub stored: Vec<StoredPasswordValue>,
}

impl PasswordValueScan {
    /// Values stored in the revision a reader opens. A full rewrite that
    /// removes them is needed for the file to hold no value at all.
    pub fn in_latest(&self) -> impl Iterator<Item = &StoredPasswordValue> {
        let last = self.revisions.saturating_sub(1);
        self.stored.iter().filter(move |s| s.revision == last)
    }

    /// Values in superseded revisions: invisible to a reader, still in the
    /// bytes, and removable only by a full rewrite.
    pub fn in_superseded(&self) -> impl Iterator<Item = &StoredPasswordValue> {
        let last = self.revisions.saturating_sub(1);
        self.stored.iter().filter(move |s| s.revision < last)
    }
}

/// The end offset of each revision: one past each `%%EOF` marker and its
/// line ending. The last entry is always `bytes.len()`, so trailing bytes
/// after the final marker belong to the last revision.
#[must_use]
pub fn revision_ends(bytes: &[u8]) -> Vec<usize> {
    const MARKER: &[u8] = b"%%EOF";
    let mut ends = Vec::new();
    let mut at = 0;
    while let Some(rest) = bytes.get(at..) {
        let Some(pos) = rest.windows(MARKER.len()).position(|w| w == MARKER) else {
            break;
        };
        let mut end = at.saturating_add(pos).saturating_add(MARKER.len());
        match (bytes.get(end), bytes.get(end.saturating_add(1))) {
            (Some(b'\r'), Some(b'\n')) => end = end.saturating_add(2),
            (Some(b'\r' | b'\n'), _) => end = end.saturating_add(1),
            _ => {}
        }
        ends.push(end);
        at = end;
    }
    match ends.last_mut() {
        Some(last) => *last = bytes.len(),
        None => ends.push(bytes.len()),
    }
    ends
}

/// List every Password text field that stores a `/V` value, in every revision.
///
/// `open` parses one revision's bytes; pass the same password and load
/// options used to open the whole file, so an encrypted file's revisions
/// decrypt. The scan is read-only and never reports the value itself.
///
/// # Example
///
/// ```
/// use pdfcer_model::document::Document;
/// use pdfcer_password_history::scan_stored_password_values;
///
/// let bytes = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n\
///     trailer\n<< /Root 1 0 R >>\n%%EOF\n";
/// let scan = scan_stored_password_values(bytes, Document::from_bytes);
/// assert_eq!(scan.revisions, 1);
/// assert!(scan.stored.is_empty());
/// ```
pub fn scan_stored_password_values<F>(bytes: &[u8], mut open: F) -> PasswordValueScan
where
    F: FnMut(Vec<u8>) -> Result<Document, DocError>,
{
    let ends = revision_ends(bytes);
    let mut scan = PasswordValueScan {
        revisions: ends.len(),
        ..PasswordValueScan::default()
    };
    for (revision, &end) in ends.iter().enumerate() {
        if revision >= MAX_REVISIONS {
            scan.unreadable_revisions = scan.unreadable_revisions.saturating_add(1);
            continue;
        }
        let Some(prefix) = bytes.get(..end) else {
            scan.unreadable_revisions = scan.unreadable_revisions.saturating_add(1);
            continue;
        };
        let Ok(doc) = open(prefix.to_vec()) else {
            scan.unreadable_revisions = scan.unreadable_revisions.saturating_add(1);
            continue;
        };
        scan_form(&doc, revision, &mut scan);
    }
    scan
}

/// Scan one opened revision's form into `scan`.
fn scan_form(doc: &Document, revision: usize, scan: &mut PasswordValueScan) {
    let unread = match forms::parse_acroform(doc) {
        Some(form) => {
            let mut unread = form.cut_short;
            let mut budget = MAX_VALUE_BYTES;
            let passwords = form.fields.iter().filter(|f| {
                f.field_type == Some(FieldType::Text) && f.flags.has(FieldFlags::PASSWORD)
            });
            for field in passwords {
                match stored_value(doc, field.raw_value.as_ref(), &mut budget) {
                    Stored::Yes => scan.stored.push(StoredPasswordValue {
                        field: field.fully_qualified_name.clone(),
                        revision,
                    }),
                    Stored::No => {}
                    Stored::Unreadable => unread = true,
                }
            }
            unread
        }
        None => form_unreadable(doc),
    };
    if unread {
        scan.unreadable_revisions = scan.unreadable_revisions.saturating_add(1);
    }
}

/// `parse_acroform` found no form: a clean revision only when the catalog
/// loaded and its `/AcroForm` is absent or dangling, not when it would not load.
fn form_unreadable(doc: &Document) -> bool {
    let Ok(catalog) = doc.catalog() else {
        return true;
    };
    catalog
        .get(b"AcroForm")
        .is_some_and(|o| doc.unreadable_in_chain(o))
}

/// Whether one `/V` holds a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stored {
    Yes,
    No,
    /// Could not be loaded or decoded, so the scan cannot say.
    Unreadable,
}

/// A non-empty string, a name, a stream that decodes to text, or an array
/// holding one of those (ISO 32000-1 §12.7.4.3 allows a text string or a
/// text stream; the rest are malformed but still store something).
fn stored_value(doc: &Document, raw: Option<&Object>, budget: &mut usize) -> Stored {
    let Some(raw) = raw else {
        return Stored::No;
    };
    if doc.unreadable_in_chain(raw) {
        return Stored::Unreadable;
    }
    let Object::Array(items) = doc.resolve(raw) else {
        return one_value(doc, doc.resolve(raw), budget);
    };
    let mut seen = if items.len() > MAX_VALUE_ELEMENTS {
        Stored::Unreadable
    } else {
        Stored::No
    };
    for item in items.iter().take(MAX_VALUE_ELEMENTS) {
        let found = if doc.unreadable_in_chain(item) {
            Stored::Unreadable
        } else {
            one_value(doc, doc.resolve(item), budget)
        };
        match found {
            Stored::Yes => return Stored::Yes,
            Stored::Unreadable => seen = Stored::Unreadable,
            Stored::No => {}
        }
    }
    seen
}

fn one_value(doc: &Document, obj: &Object, budget: &mut usize) -> Stored {
    match obj {
        Object::String(bytes) => holds(bytes),
        Object::Name(name) => holds(name.as_bytes()),
        Object::Stream(stream) => stream_value(doc, stream, budget),
        _ => Stored::No,
    }
}

/// Decode only as far as needed to see whether the stream holds text, and
/// never past `budget` bytes in all.
fn stream_value(doc: &Document, stream: &Stream, budget: &mut usize) -> Stored {
    let Some(raw) = ObjectGraph::stream_raw(doc, stream) else {
        return Stored::Unreadable;
    };
    let Ok(mut decoder) = StreamDecoder::new(&stream.dict, raw) else {
        return Stored::Unreadable;
    };
    let mut out = Vec::new();
    loop {
        if *budget == 0 {
            return Stored::Unreadable;
        }
        let before = out.len();
        let status = decoder.read(&mut out);
        *budget = budget.saturating_sub(out.len().saturating_sub(before));
        // Three bytes outlast any byte-order mark, so text already seen
        // stays text whatever the rest of the stream does.
        let seen = out.len() >= 3 && holds(&out) == Stored::Yes;
        match status {
            _ if seen => return Stored::Yes,
            Ok(ReadStatus::More) => {}
            Ok(ReadStatus::End) => return holds(&out),
            Ok(_) => return Stored::Unreadable,
            Err(_) => return Stored::Unreadable,
        }
    }
}

/// Text is present unless the bytes are empty or only a text-string
/// byte-order mark (§7.9.2.2: UTF-16BE `FE FF`, and UTF-8 `EF BB BF` in
/// ISO 32000-2). `FF FE` is not a PDF mark: it is two PDFDocEncoding
/// characters, so it is text.
fn holds(bytes: &[u8]) -> Stored {
    let text = bytes
        .strip_prefix(&[0xFE, 0xFF])
        .or_else(|| bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]))
        .unwrap_or(bytes);
    if text.is_empty() {
        Stored::No
    } else {
        Stored::Yes
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // fixture-building test code
mod tests {
    use super::*;

    /// A one-page form with a Password text field whose `/V` is `value`
    /// (`None` = no `/V`).
    fn base(value: Option<&str>) -> Vec<u8> {
        let v = value.map_or(String::new(), |v| format!(" /V ({v})"));
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Annots [4 0 R] >>".to_owned(),
            format!(
                "<< /Type /Annot /Subtype /Widget /FT /Tx /Ff 8192 /T (pin) \
                 /Rect [10 10 100 30] /P 3 0 R{v} >>"
            ),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offs = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref_at = out.len();
        out.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
        for off in offs {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
        );
        out
    }

    /// Append an incremental update redefining object 4 with `/V` = `value`.
    fn append_update(mut file: Vec<u8>, value: Option<&str>) -> Vec<u8> {
        let prev = Document::from_bytes(file.clone()).map_or(0, |doc| doc.base_startxref());
        let v = value.map_or(String::new(), |v| format!(" /V ({v})"));
        let off = file.len();
        file.extend_from_slice(
            format!(
                "4 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Tx /Ff 8192 /T (pin) \
                 /Rect [10 10 100 30] /P 3 0 R{v} >>\nendobj\n"
            )
            .as_bytes(),
        );
        let xref_at = file.len();
        file.extend_from_slice(
            format!(
                "xref\n0 1\n0000000000 65535 f \n4 1\n{off:010} 00000 n \n\
                 trailer\n<< /Size 5 /Root 1 0 R /Prev {prev} >>\nstartxref\n{xref_at}\n%%EOF\n"
            )
            .as_bytes(),
        );
        file
    }

    #[test]
    fn a_value_stored_by_an_earlier_revision_is_found_after_it_is_withheld() {
        let file = append_update(base(Some("hunter2")), None);
        let scan = scan_stored_password_values(&file, Document::from_bytes);
        assert_eq!(scan.revisions, 2);
        assert_eq!(scan.unreadable_revisions, 0);
        assert_eq!(
            scan.stored,
            vec![StoredPasswordValue {
                field: "pin".to_owned(),
                revision: 0
            }]
        );
        assert_eq!(scan.in_superseded().count(), 1);
        assert_eq!(scan.in_latest().count(), 0);
    }

    #[test]
    fn a_value_in_the_latest_revision_is_reported_as_latest() {
        let scan = scan_stored_password_values(&base(Some("hunter2")), Document::from_bytes);
        assert_eq!(scan.revisions, 1);
        assert_eq!(scan.in_latest().count(), 1);
        assert_eq!(scan.in_superseded().count(), 0);
    }

    #[test]
    fn a_clean_file_reports_nothing() {
        let file = append_update(base(None), None);
        let scan = scan_stored_password_values(&file, Document::from_bytes);
        assert_eq!(scan.revisions, 2);
        assert!(scan.stored.is_empty());
    }

    #[test]
    fn a_plain_text_field_value_is_not_a_password_value() {
        let text = String::from_utf8_lossy(&base(Some("hunter2"))).replace("/Ff 8192", "/Ff 0");
        let scan = scan_stored_password_values(text.as_bytes(), Document::from_bytes);
        assert!(scan.stored.is_empty());
    }

    #[test]
    fn a_revision_that_does_not_open_is_counted_not_guessed() {
        let mut file = b"%PDF-1.4\n%%EOF\n".to_vec();
        file.extend_from_slice(&base(Some("hunter2"))[9..]);
        let scan = scan_stored_password_values(&file, Document::from_bytes);
        assert_eq!(scan.revisions, 2);
        assert_eq!(scan.unreadable_revisions, 1);
    }

    #[test]
    fn revision_ends_take_the_line_ending_and_the_tail() {
        assert_eq!(revision_ends(b"a%%EOF\r\nb%%EOF\nzz"), vec![8, 17]);
        assert_eq!(revision_ends(b"no marker"), vec![9]);
        assert_eq!(revision_ends(b"x%%EOF"), vec![6]);
    }
}
