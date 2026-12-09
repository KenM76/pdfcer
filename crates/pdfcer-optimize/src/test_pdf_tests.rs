//! Test-only builders for synthetic PDF bytes.

#![allow(clippy::indexing_slicing)] // test helpers: fixed-width slices of known bytes

use pdfcer_model::object::ObjId;

/// A stream object body with `dict` entries and an exact `/Length`.
pub(crate) fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "<< {dict} /Length {} >>
stream
",
        data.len()
    )
    .into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(
        b"
endstream",
    );
    out
}

/// `PdfVersion { major, minor }`, short.
pub(crate) fn v(major: u8, minor: u8) -> pdfcer_model::PdfVersion {
    pdfcer_model::PdfVersion { major, minor }
}

/// A classic-xref file whose object `i + 1` is `bodies[i]`.
pub(crate) fn build(bodies: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f\r\n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n\r\n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    buf
}

/// `n` incompressible bytes.
pub(crate) fn noise(n: usize) -> Vec<u8> {
    let mut x = 0x2545_f491_u32;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x.to_le_bytes()[0]
        })
        .collect()
}

/// Object `n`, generation 0.
pub(crate) fn id(n: u32) -> ObjId {
    ObjId::new(n, 0)
}
