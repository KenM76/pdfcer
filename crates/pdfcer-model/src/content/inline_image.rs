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
    partial: bool,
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

    // --- data start: ID + ONE whitespace character (§8.9.7) ---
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
    let data_end = locate_inline_data_end(buf, data_start, &params, partial)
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

/// Find the end of inline image data per the strategy ladder. With
/// `partial`, filtered data that runs off the end of `buf` is `None` (more
/// content is coming), never a reason to scan for an `EI` inside it.
fn locate_inline_data_end(buf: &[u8], start: usize, params: &Dict, partial: bool) -> Option<usize> {
    let filters = inline_filters(params);

    // Case 0: the PDF 2.0 `/L` (`/Length`) key, taken only when `EI` follows.
    if let Some(end) = declared_data_end(buf, start, params, &filters) {
        return Some(end);
    }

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
            b"RunLengthDecode" => match run_length_end(buf, start) {
                Ending::At(end) if ei_follows(buf, end) => return Some(end),
                Ending::Short if partial => return None,
                _ => {}
            },
            b"FlateDecode" => match flate_end(buf, start) {
                Ending::At(end) if ei_follows(buf, end) => return Some(end),
                Ending::Short if partial => return None,
                _ => {}
            },
            _ => {}
        }
    }

    scan_for_ei(buf, start, true).or_else(|| scan_for_ei(buf, start, false))
}

/// The fallback scan (not spec-sourced, module docs): an `EI` followed by
/// white-space, a delimiter or the end. With `spaced` it must also follow
/// white-space, and the offset of that white-space is returned: the first
/// such `EI` whose following bytes read as content, else the first of all,
/// so an `EI` that binary data happens to spell (a CCITT row, say) is passed
/// over when a real one follows. Without `spaced`, `EI` may abut the data (a
/// writer that left the delimiter out), but only when the bytes after it read
/// as content; the offset of `EI` itself is returned.
fn scan_for_ei(buf: &[u8], start: usize, spaced: bool) -> Option<usize> {
    let ws = crate::lexer::is_whitespace;
    let mut first = None;
    for i in start + usize::from(spaced)..buf.len().saturating_sub(1) {
        let Some(rest) = buf.get(i..) else { break };
        let ended = rest.starts_with(b"EI")
            && rest
                .get(2)
                .is_none_or(|&b| ws(b) || crate::lexer::is_delimiter(b));
        if !ended || (spaced && !buf.get(i - 1).copied().is_some_and(ws)) {
            continue;
        }
        let at = if spaced { i - 1 } else { i };
        if reads_as_content(rest.get(2..).unwrap_or_default()) {
            return Some(at);
        }
        if spaced {
            first.get_or_insert(at);
        }
    }
    first
}

/// Whether the bytes after a candidate `EI` look like content rather than
/// more image data: printable or white-space up to 32 bytes, stopping at a
/// literal string's `(` (whose bytes may be binary) and after the next `ID`.
fn reads_as_content(after: &[u8]) -> bool {
    let window = after.get(..after.len().min(32)).unwrap_or_default();
    let window = window.split(|&b| b == b'(').next().unwrap_or_default();
    let stop = window
        .windows(3)
        .position(|t| matches!(t, [b'I', b'D', w] if crate::lexer::is_whitespace(*w)))
        .map_or(window.len(), |p| p + 2);
    window
        .get(..stop)
        .unwrap_or_default()
        .iter()
        .all(|&b| crate::lexer::is_whitespace(b) || b.is_ascii_graphic())
}

/// The end of `FlateDecode` data: just past the zlib stream, found by
/// inflating it to its end and discarding the output (§8.9.7: without
/// `/L`, a reader finds the end of filtered data by decoding it; issue
/// #543). [`Ending::Short`] when the zlib stream is cut off by the end of
/// `buf`; [`Ending::Invalid`] when it is not one, or would inflate past
/// [`crate::filters::MAX_DECODED_LEN`]; the scan decides then.
fn flate_end(buf: &[u8], start: usize) -> Ending {
    use flate2::{Decompress, FlushDecompress, Status};
    let data = buf.get(start..).unwrap_or_default();
    let mut z = Decompress::new(true);
    let mut sink = vec![0u8; 64 * 1024];
    loop {
        let consumed = usize::try_from(z.total_in()).unwrap_or(usize::MAX);
        let Some(rest) = data.get(consumed..) else {
            return Ending::Invalid;
        };
        let before = (z.total_in(), z.total_out());
        match z.decompress(rest, &mut sink, FlushDecompress::None) {
            Ok(Status::StreamEnd) => {
                return Ending::At(start + consumed + (z.total_in() - before.0) as usize);
            }
            Ok(_) => {}
            Err(_) => return Ending::Invalid,
        }
        if z.total_out() > crate::filters::MAX_DECODED_LEN as u64 {
            return Ending::Invalid;
        }
        if (z.total_in(), z.total_out()) == before {
            let used = usize::try_from(z.total_in()).unwrap_or(usize::MAX);
            return if used >= data.len() {
                Ending::Short
            } else {
                Ending::Invalid
            };
        }
    }
}

/// The data end the PDF 2.0 `/L` key declares (ISO 32000-2 §8.9.7: *"the
/// length of the data between the ID and EI operators excluding the
/// white-space delimiting those operators"*; errata #3: `/L` takes precedence
/// over `/Length`). Per NOTE 2, when the final filter is `ASCIIHexDecode` or
/// `ASCII85Decode` the count starts after any further white-space. `None`
/// when the key is absent, out of range, or `EI` does not follow the declared
/// end: the clause is silent on a wrong value, so the ladder below decides.
fn declared_data_end(
    buf: &[u8],
    start: usize,
    params: &Dict,
    filters: &[Vec<u8>],
) -> Option<usize> {
    let len = params
        .get(b"L")
        .or_else(|| params.get(b"Length"))
        .and_then(Object::as_int)
        .and_then(|v| usize::try_from(v).ok())?;
    let ascii = matches!(
        filters.last().map(Vec::as_slice),
        Some(b"ASCIIHexDecode" | b"ASCII85Decode")
    );
    let skip = if ascii {
        buf.get(start..)?
            .iter()
            .take_while(|&&b| crate::lexer::is_whitespace(b))
            .count()
    } else {
        0
    };
    let end = start.checked_add(skip)?.checked_add(len)?;
    (end <= buf.len() && ei_follows(buf, end)).then_some(end)
}

/// The end of `RunLengthDecode` data: just past its EOD byte (§7.4.5: a
/// length byte of 0–127 precedes that many plus one literal bytes, 129–255
/// precedes one byte repeated, 128 is EOD). Walking the encoding finds the
/// end without scanning for `EI` inside the data, the decode-to-find-the-end
/// route the committee names for files without `/L` (§8.9.7, issue #543).
/// [`Ending::Short`] if the data ends before an EOD.
fn run_length_end(buf: &[u8], start: usize) -> Ending {
    let mut at = start;
    loop {
        let Some(&length) = buf.get(at) else {
            return Ending::Short;
        };
        at = match length {
            128 => return Ending::At(at + 1),
            0..=127 => at.saturating_add(usize::from(length) + 2),
            129..=255 => at.saturating_add(2),
        };
    }
}

/// Where a self-delimiting encoding ends.
enum Ending {
    /// Just past its end-of-data.
    At(usize),
    /// The bytes ran out first.
    Short,
    /// Not that encoding, or past the decode ceiling.
    Invalid,
}

/// Whether `EI` follows `at` after optional white-space (§8.9.7 NOTE 2),
/// as a whole token: followed by white-space, a delimiter or the end.
fn ei_follows(buf: &[u8], at: usize) -> bool {
    let rest = buf.get(at..).unwrap_or_default();
    let ws = rest
        .iter()
        .take_while(|&&b| crate::lexer::is_whitespace(b))
        .count();
    let Some(tail) = rest.get(ws..) else {
        return false;
    };
    tail.starts_with(b"EI")
        && tail
            .get(2)
            .is_none_or(|&b| crate::lexer::is_whitespace(b) || crate::lexer::is_delimiter(b))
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

#[cfg(test)]
mod tests;
