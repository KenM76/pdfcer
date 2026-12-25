//! Page operations that build a new document (extract, merge, insert,
//! split, the page copier, scaling plans, separation repair) live in
//! `pdfcer-pageops`, re-exported here whole. The in-place verbs are on
//! [`crate::edit::EditSession`], and [`region`] drives a session, so it lives
//! in core too.

pub use pdfcer_pageops::*;

/// Export a rectangle of one page as a one-page PDF. It drives an edit
/// session, so it lives in [`crate::edit`]; this path re-exports it.
pub mod region {
    pub use crate::edit::region::{RegionError, RegionExport, RegionReport, extract_region};
}
pub use region::{RegionError, RegionExport, RegionReport, extract_region};

#[cfg(test)]
pub(crate) mod tests_support {
    //! Fixture builders shared by this module's test suites.
    //!
    //! Deliberately `pub(crate)` and `#[cfg(test)]`: a builder that
    //! produces deliberately-minimal PDFs is a testing tool, not part of
    //! the engine's API, and exposing it would invite production code to
    //! construct documents outside the one object model.

    use pdfcer_model::document::Document;

    /// Build an offset-consistent classic PDF from `(number, body)`
    /// pairs, all at generation 0.
    #[allow(clippy::expect_used)]
    pub fn build_pdf(objects: &[(u32, &str)]) -> Document {
        Document::from_bytes(build_pdf_bytes(objects)).expect("fixture must load")
    }

    /// A stream object's body: `dict` plus `/Length`, then `data`.
    pub fn stream(dict: &str, data: &str) -> String {
        format!(
            "<< {dict} /Length {} >>\nstream\n{data}\nendstream",
            data.len()
        )
    }

    /// As [`build_pdf`], but returning the raw bytes.
    pub fn build_pdf_bytes(objects: &[(u32, &str)]) -> Vec<u8> {
        let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets: Vec<(u32, usize)> = Vec::new();
        for (num, body) in objects {
            offsets.push((*num, buf.len()));
            buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
        }
        let xref_at = buf.len();
        let max_num = objects.iter().map(|(n, _)| *n).max().unwrap_or(0);
        buf.extend_from_slice(format!("xref\n0 {}\n", max_num + 1).as_bytes());
        buf.extend_from_slice(b"0000000000 65535 f \n");
        for num in 1..=max_num {
            match offsets.iter().find(|(n, _)| *n == num) {
                Some((_, off)) => {
                    buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
                }
                None => buf.extend_from_slice(b"0000000000 65535 f \n"),
            }
        }
        buf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
                max_num + 1
            )
            .as_bytes(),
        );
        buf
    }
}

#[cfg(test)]
mod session_tests;
