//! Test-only builders for synthetic PDF bytes.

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

/// Whether `needle` occurs in `hay` as a byte run.
pub(crate) fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// A big-endian byte slice of `v` in `width` bytes (xref-stream field).
pub(crate) fn be(v: u64, width: usize) -> Vec<u8> {
    v.to_be_bytes().get(8 - width..).unwrap_or(&[]).to_vec()
}
