//! Inline images (§8.9.7): the `BI … ID … EI` sequence as one token.

use super::{ContentError, ContentToken, ContentTokenKind, assemble_operand};
use crate::lexer::{Lexer, Token, TokenKind};
use crate::object::{Dict, Name, Object};
use crate::span::ByteSpan;

/// Parse a complete inline image. `bi` is the already-consumed `BI`
/// operator token. Returns the token and the buffer offset to resume
/// lexing at (just past `EI`).
pub(super) fn parse_inline_image(
    buf: &[u8],
    bi: &Token,
    lexer: &mut Lexer<'_>,
) -> Result<(ContentToken, usize), ContentError> {
    // --- key/value pairs until ID (bare pairs, not a dictionary) ---
    let mut params = Dict::new();
    let id_end;
    loop {
        let Some(tok) = lexer.next_token()? else {
            return Err(ContentError::BadInlineParams(bi.span.start));
        };
        match tok.kind {
            TokenKind::Keyword if tok.lexeme(buf) == Some(b"ID") => {
                id_end = tok.span.end();
                break;
            }
            TokenKind::Name(key) => {
                let Some(value_tok) = lexer.next_token()? else {
                    return Err(ContentError::BadInlineParams(bi.span.start));
                };
                let value = match value_tok.kind {
                    TokenKind::Keyword => match value_tok.lexeme(buf) {
                        Some(b"true") => Object::Boolean(true),
                        Some(b"false") => Object::Boolean(false),
                        Some(b"null") => Object::Null,
                        _ => return Err(ContentError::BadInlineParams(value_tok.span.start)),
                    },
                    _ => {
                        assemble_operand(buf, value_tok, lexer, 0, &mut super::Syntax::default())
                            .map_err(|_| ContentError::BadInlineParams(bi.span.start))?
                            .0
                    }
                };
                let key = normalize_key(&key);
                let value = normalize_value(&key, value);
                params.insert(key, value);
            }
            _ => return Err(ContentError::BadInlineParams(tok.span.start)),
        }
    }

    // --- data start: ID + ONE whitespace character (§8.9.7's byte
    // rule; for AHx/A85 the spec relaxes this, but a single skipped
    // whitespace is still correct there since those filters ignore
    // whitespace anyway) ---
    //
    // "ONE whitespace CHARACTER" is not the same as "one whitespace
    // BYTE", and the difference is load-bearing. §7.2.2: "CR (0Dh) and
    // LF (0Ah) are both EOL markers. CR immediately followed by LF =
    // ONE EOL marker." So a producer that writes `ID\r\n` has written
    // `ID` plus a single white-space character, exactly as §8.9.7
    // requires — and it is the common habit, because it is the same
    // framing §7.3.8.1 mandates after the `stream` keyword.
    //
    // Consuming only the CR leaves a stray LF at the head of the image
    // data, which every non-ASCII filter then chokes on: a JPEG that
    // does not start with `FF D8`, a zlib stream with a garbage header,
    // an LZW stream whose first code is shifted. Measured on the
    // veraPDF corpus (2026-07-30): four inline DCT images failed with
    // "codestream does not begin with SOI" for exactly this reason.
    // CR alone and LF alone are still one character each.
    let data_start = match (buf.get(id_end).copied(), buf.get(id_end + 1).copied()) {
        (Some(b'\r'), Some(b'\n')) => id_end + 2,
        (Some(b), _) if crate::lexer::is_whitespace(b) => id_end + 1,
        _ => id_end,
    };

    // --- data end: the strategy ladder (module docs) ---
    let data_end = locate_inline_data_end(buf, data_start, &params)
        .ok_or(ContentError::UnterminatedInlineImage(bi.span.start))?;

    // --- EI ---
    let mut tail = Lexer::at(buf, data_end);
    let Ok(Some(ei)) = tail.next_token() else {
        return Err(ContentError::UnterminatedInlineImage(bi.span.start));
    };
    if !(matches!(ei.kind, TokenKind::Keyword) && ei.lexeme(buf) == Some(b"EI")) {
        return Err(ContentError::UnterminatedInlineImage(bi.span.start));
    }

    Ok((
        ContentToken {
            kind: ContentTokenKind::InlineImage {
                params,
                data: ByteSpan::from_range(data_start..data_end),
            },
            span: ByteSpan::from_range(bi.span.start..ei.span.end()),
        },
        ei.span.end(),
    ))
}

/// Find the end of inline image data per the strategy ladder.
fn locate_inline_data_end(buf: &[u8], start: usize, params: &Dict) -> Option<usize> {
    let filters = inline_filters(params);

    if filters.is_empty() {
        // Case 1: unfiltered — compute, don't scan.
        if let Some(len) = unfiltered_data_len(params) {
            let end = start.checked_add(len)?;
            return (end <= buf.len()).then_some(end);
        }
        // Missing W/H/BPC: malformed, but fall through to the scan so
        // the error becomes "unterminated" only if EI truly absent.
    } else if let Some(first) = filters.first() {
        // Case 2: ASCII filters self-terminate.
        let region = buf.get(start..)?;
        match first.as_slice() {
            b"ASCIIHexDecode" => {
                let eod = region.iter().position(|&b| b == b'>')?;
                return Some(start + eod + 1);
            }
            b"ASCII85Decode" => {
                let eod = region.windows(2).position(|w| w == b"~>")?;
                return Some(start + eod + 2);
            }
            _ => {}
        }
    }

    // Case 3 fallback (NOT spec-sourced — module docs): scan for `EI`
    // preceded by whitespace and followed by whitespace/delimiter/EOF.
    let mut i = start;
    while i + 1 < buf.len() {
        if buf.get(i) == Some(&b'E')
            && buf.get(i + 1) == Some(&b'I')
            && i > start
            && buf
                .get(i - 1)
                .copied()
                .is_some_and(crate::lexer::is_whitespace)
        {
            let after = buf.get(i + 2).copied();
            let terminated = match after {
                None => true,
                Some(b) => crate::lexer::is_whitespace(b) || crate::lexer::is_delimiter(b),
            };
            if terminated {
                // Return the offset of the whitespace before EI so the
                // caller's lexer re-lexes EI itself.
                return Some(i - 1);
            }
        }
        i += 1;
    }
    None
}

/// Byte length of unfiltered inline data:
/// `ceil(W × colors × BPC / 8) × H` (§8.9.7 case 1; row-padded per
/// §7.4.4.4 rule 2's shared convention for sampled data).
fn unfiltered_data_len(params: &Dict) -> Option<usize> {
    let get_u64 = |key: &[u8]| -> Option<u64> {
        params
            .get(key)
            .and_then(Object::as_int)
            .and_then(|v| u64::try_from(v).ok())
    };
    let w = get_u64(b"Width")?;
    let h = get_u64(b"Height")?;
    let image_mask = matches!(params.get(b"ImageMask"), Some(Object::Boolean(true)));
    let bpc = if image_mask {
        1
    } else {
        get_u64(b"BitsPerComponent")?
    };
    let colors = if image_mask {
        1
    } else {
        match params.get(b"ColorSpace") {
            Some(Object::Name(n)) => match n.as_bytes() {
                b"DeviceRGB" => 3,
                b"DeviceCMYK" => 4,
                // DeviceGray, Indexed (1 index component), and named
                // resource spaces (component count unknown → treat as
                // 1 and let the scan fallback correct a mismatch).
                _ => 1,
            },
            Some(Object::Array(_)) => 1, // Indexed [ /I base hival lookup ]
            _ => 1,
        }
    };
    let row_bytes = (w.checked_mul(colors)?.checked_mul(bpc)?).div_ceil(8);
    usize::try_from(row_bytes.checked_mul(h)?).ok()
}

/// The inline image's filter chain as full (normalized) names.
fn inline_filters(params: &Dict) -> Vec<Vec<u8>> {
    match params.get(b"Filter") {
        Some(Object::Name(n)) => vec![n.as_bytes().to_vec()],
        Some(Object::Array(items)) => items
            .iter()
            .filter_map(|o| o.as_name().map(|n| n.as_bytes().to_vec()))
            .collect(),
        _ => Vec::new(),
    }
}

/// Normalize a Table 93 abbreviated KEY to its full name.
fn normalize_key(key: &[u8]) -> Name {
    Name(
        match key {
            b"BPC" => &b"BitsPerComponent"[..],
            b"CS" => b"ColorSpace",
            b"D" => b"Decode",
            b"DP" => b"DecodeParms",
            b"F" => b"Filter",
            b"H" => b"Height",
            b"IM" => b"ImageMask",
            b"I" => b"Interpolate", // key position ⇒ Interpolate, not Indexed
            b"W" => b"Width",
            other => other,
        }
        .to_vec(),
    )
}

/// Normalize Table 94 abbreviated VALUES — only where they can occur
/// (`Filter` and `ColorSpace` values, including inside arrays). `I`
/// here means `Indexed` (value position), disambiguated from the
/// `Interpolate` KEY by context exactly as the RAG's gotcha requires.
fn normalize_value(key: &Name, value: Object) -> Object {
    fn map_name(bytes: &[u8]) -> Option<&'static [u8]> {
        Some(match bytes {
            b"G" => b"DeviceGray",
            b"RGB" => b"DeviceRGB",
            b"CMYK" => b"DeviceCMYK",
            b"I" => b"Indexed",
            b"AHx" => b"ASCIIHexDecode",
            b"A85" => b"ASCII85Decode",
            b"LZW" => b"LZWDecode",
            b"Fl" => b"FlateDecode",
            b"RL" => b"RunLengthDecode",
            b"CCF" => b"CCITTFaxDecode",
            b"DCT" => b"DCTDecode",
            _ => return None,
        })
    }
    if !matches!(key.as_bytes(), b"Filter" | b"ColorSpace") {
        return value;
    }
    match value {
        Object::Name(n) => match map_name(n.as_bytes()) {
            Some(full) => Object::Name(Name(full.to_vec())),
            None => Object::Name(n),
        },
        Object::Array(items) => Object::Array(
            items
                .into_iter()
                .map(|o| match o {
                    Object::Name(n) => match map_name(n.as_bytes()) {
                        Some(full) => Object::Name(Name(full.to_vec())),
                        None => Object::Name(n),
                    },
                    other => other,
                })
                .collect(),
        ),
        other => other,
    }
}
