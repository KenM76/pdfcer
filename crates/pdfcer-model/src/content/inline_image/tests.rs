#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use crate::content::{ContentStream, ContentTokenKind};

fn inline_data(buf: &[u8]) -> Vec<u8> {
    let cs = ContentStream::parse(buf.to_vec()).unwrap();
    let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
        panic!("expected inline image, got {:?}", cs.tokens[0].kind);
    };
    data.slice(buf).unwrap().to_vec()
}

/// A zlib stream of `parts`, each either deflated or stored verbatim, so a
/// stored part's bytes appear literally in the encoded data.
fn zlib_parts(parts: &[(&[u8], bool)]) -> Vec<u8> {
    let mut out = vec![0x78, 0x9c];
    let mut all = Vec::new();
    for &(bytes, stored) in parts {
        all.extend_from_slice(bytes);
        if stored {
            let len = u16::try_from(bytes.len()).unwrap();
            out.push(0);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(bytes);
        } else {
            let mut z = flate2::Compress::new(flate2::Compression::best(), false);
            let mut chunk = Vec::with_capacity(bytes.len() + 64);
            z.compress_vec(bytes, &mut chunk, flate2::FlushCompress::Sync)
                .unwrap();
            out.extend_from_slice(&chunk);
        }
    }
    out.extend_from_slice(&[3, 0]);
    out.extend_from_slice(&adler32(&all).to_be_bytes());
    out
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in bytes {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn with_header(data: &[u8], filter: &[u8]) -> Vec<u8> {
    let mut buf = b"BI /W 64 /H 64 /BPC 8 /CS /G ".to_vec();
    buf.extend_from_slice(filter);
    buf.extend_from_slice(b" ID ");
    buf.extend_from_slice(data);
    buf.extend_from_slice(b" EI Q");
    buf
}

#[test]
fn a_flate_image_ends_where_its_zlib_stream_ends() {
    let fake = b" EI Q q 1 0 0 rg 0 0 9 9 re f                ";
    let mut tail = fake.to_vec();
    tail.resize(64 * 34, 0);
    let data = zlib_parts(&[(&[0u8; 64 * 30], false), (&tail, true)]);
    let buf = with_header(&data, b"/F /Fl");
    assert_eq!(inline_data(&buf), data);
}

#[test]
fn a_flate_image_spelling_millions_of_ei_is_read_whole() {
    let spelled = b" EI".repeat(20_000);
    let data = zlib_parts(&[(&spelled[..60_000], true)]);
    let buf = with_header(&data, b"/F /Fl");
    assert_eq!(inline_data(&buf), data);
}

#[test]
fn binary_data_spelling_ei_is_passed_over_for_the_real_one() {
    let data = b"\x00\x35 EI \x01\x80\xff\x02\x00\x9a\x10\x00\x00\x00\xfe\x81";
    let buf = with_header(data, b"/F /CCF");
    assert_eq!(inline_data(&buf), data);
}

#[test]
fn an_ei_followed_by_content_still_ends_the_data_first() {
    let data = b"\x00\x35";
    let mut buf = with_header(data, b"/F /CCF");
    buf.extend_from_slice(b" BI /W 1 /H 1 /CS /G /BPC 8 ID \x80 EI");
    assert_eq!(inline_data(&buf), data);
}
