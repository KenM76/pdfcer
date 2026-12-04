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
