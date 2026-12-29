//! Re-deriving a stream's extent from its `endstream` keyword (§7.3.8.2)
//! when `/Length` disagrees, and the meter that keeps many such parses over
//! one buffer linear.

use std::cell::Cell;

use super::{ParseError, Parser, StreamLengthPolicy};
use crate::lexer::{Lexer, is_regular};
use crate::object::{Dict, Name, Object, Stream};
use crate::span::ByteSpan;

impl Parser<'_> {
    /// The `/Length`-disagreement fork: under [`StreamLengthPolicy::Strict`]
    /// re-raise `strict_err` unchanged; under
    /// [`StreamLengthPolicy::RecoverFromEndstream`] re-derive the data
    /// extent from the `endstream` keyword.
    ///
    /// ## Why the keyword is a legitimate authority here
    ///
    /// §7.3.8.2 Table 5 defines `/Length` *as* "the number of bytes from
    /// the beginning of the line following the keyword `stream` to the last
    /// byte just before the keyword `endstream`". The keyword is therefore
    /// not a heuristic landmark invented by this function — it is the other
    /// half of the spec's own definition. When the two halves disagree, the
    /// keyword is the one that is still physically present in the bytes,
    /// which is why every mature reader (qpdf, pdfium, poppler, pdf.js)
    /// prefers it during damage recovery.
    ///
    /// ## Why the scan starts at `data_start`, not at the stored end
    ///
    /// The stored length can be wrong in either direction. Too short (the
    /// dominant real-world case: a file whose `/Length` values were
    /// computed for LF line endings and then converted to CRLF, so every
    /// stream grew by one byte per line) leaves `endstream` *after* the
    /// stored end; too long leaves it *before*. Scanning forward from the
    /// first data byte finds the first terminator in both directions, so a
    /// single rule covers both. The cost is that a stream whose binary data
    /// happens to contain the literal bytes `endstream` is truncated at
    /// that point — acceptable only because this path is unreachable except
    /// on a file whose cross-reference machinery has already failed, where
    /// the alternative outcome is not "correct data" but "no document".
    ///
    /// ## The EOL back-off
    ///
    /// §7.3.8.1 says an EOL marker "should" precede `endstream` and is not
    /// counted in `/Length`. One such marker (`\r\n`, `\n`, or a lone `\r`)
    /// is therefore removed from the end of the derived span. Exactly one —
    /// removing more would eat real data from a stream that legitimately
    /// ends in blank lines.
    ///
    /// ## `/Length` is rewritten to match
    ///
    /// The returned [`Stream`]'s dictionary carries the **derived** length,
    /// not the file's stale one, so the dictionary and the data span never
    /// disagree. See the inline commentary at the rewrite for why this is a
    /// correctness requirement rather than tidiness.
    ///
    /// # Errors
    ///
    /// `strict_err` verbatim under `Strict`; the same error under
    /// `RecoverFromEndstream` when no `endstream` keyword follows the data
    /// at all (nothing to recover *from*, so the refusal stands — recovery
    /// never invents an extent out of nothing).
    pub(super) fn recover_stream_extent(
        &mut self,
        dict: Dict,
        data_start: usize,
        strict_err: ParseError,
    ) -> Result<Stream, ParseError> {
        if self.stream_length_policy != StreamLengthPolicy::RecoverFromEndstream {
            return Err(strict_err);
        }
        let found = match self.meter {
            Some(meter) => meter.find_endstream(self.buf, data_start),
            None => find_keyword(self.buf, data_start, b"endstream"),
        };
        let Some(kw_at) = found else {
            return Err(strict_err);
        };
        // Back off exactly one EOL marker (§7.3.8.1: "should" be there, and
        // it is not part of the data).
        let mut data_end = kw_at;
        if data_end > data_start && self.buf.get(data_end - 1) == Some(&b'\n') {
            data_end -= 1;
        }
        if data_end > data_start && self.buf.get(data_end - 1) == Some(&b'\r') {
            data_end -= 1;
        }

        // Resume token scanning at the keyword so the caller's `endobj`
        // expectation is evaluated exactly as on the clean path.
        self.lexer = Lexer::at(self.buf, kw_at);
        self.peeked.clear();
        let end_tok = self.expect_any()?;
        if !self.is_keyword(&end_tok, b"endstream") {
            return Err(strict_err);
        }

        // Rewrite `/Length` to the extent actually found.
        //
        // This is not cosmetic — it is required for correctness, and the
        // round-trip harness is what proves it. `Stream` carries the
        // dictionary and the data span as two statements of one fact, and
        // the rest of the crate reads them independently: the filter layer
        // decodes `data_span`, while the writer re-emits `dict` verbatim.
        // Leaving the stale number in the dictionary next to a repaired
        // span would make pdfcer *emit* the very inconsistency it just
        // recovered from — a saved file whose `/Length` under-runs its own
        // data, i.e. a file pdfcer itself would then refuse to reload.
        //
        // §5.6's "never normalize" is not in tension here: it governs clean
        // passthrough, and this branch is unreachable except on a document
        // whose cross-reference machinery already failed, which always
        // saves as a full rewrite. Correcting a provably-wrong length is
        // the only way such a rewrite can be a valid PDF at all.
        //
        // If `/Length` was an indirect reference (§7.3.10 EXAMPLE 3), it is
        // replaced by a direct integer and the length object is simply left
        // unreferenced — harmless, and more honest than updating a separate
        // object the writer may not re-emit.
        let mut dict = dict;
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(data_end - data_start).unwrap_or(0)),
        );

        self.stream_lengths_recovered += 1;
        Ok(Stream {
            dict,
            data_span: ByteSpan::from_range(data_start..data_end),
        })
    }
}

/// Work done by, and a search memo shared across, every parse of one
/// recovery or one load over **one** buffer.
///
/// Scan recovery parses every `N G obj` candidate, and a load parses every
/// table entry; a damaged file can make each of those parses run to the end
/// of the buffer (80,000 streams with no `endstream`, 250,000 unterminated
/// strings), which is quadratic in total. The memo makes the repeated
/// `endstream` search linear without changing any answer; the work count
/// lets the caller stop at a bound and disclose what it did not examine.
#[derive(Debug, Default)]
pub(crate) struct ParseMeter {
    work: Cell<usize>,
    /// What the `endstream` searches so far prove: no keyword stands in
    /// `[start, found)` (to the end of the buffer when `found` is `None`).
    endstream: Cell<Option<(usize, Option<usize>)>>,
    #[cfg(test)]
    searches: Cell<usize>,
}

impl ParseMeter {
    /// Bytes parsed so far, as reported through [`Self::add_work`].
    pub(crate) fn work(&self) -> usize {
        self.work.get()
    }

    /// Count `bytes` more of parsing.
    pub(crate) fn add_work(&self, bytes: usize) {
        self.work.set(self.work.get().saturating_add(bytes));
    }

    /// Whether the parsing so far exceeds what a `buf_len`-byte file can
    /// justify: every byte read sixteen times over, plus 64 MiB. An intact
    /// file reads each byte about once; only a file whose damage makes
    /// parse after parse run to its end gets near this.
    pub(crate) fn exhausted(&self, buf_len: usize) -> bool {
        self.work() > buf_len.saturating_mul(16).saturating_add(64 << 20)
    }

    /// [`find_keyword`] for `endstream`, answered from the memo when `from`
    /// lies in the keyword-free run it records. Below the run only the
    /// bytes up to it are searched, and a miss there extends the run down;
    /// so parses visiting offsets in either order read each byte about once.
    pub(super) fn find_endstream(&self, buf: &[u8], from: usize) -> Option<usize> {
        const KEYWORD: &[u8] = b"endstream";
        let found = match self.endstream.get() {
            Some((start, found)) if start <= from && found.is_none_or(|at| at >= from) => {
                return found;
            }
            Some((start, found)) if from < start => {
                // A keyword starting before `start`, with the byte after it.
                let window = buf
                    .get(..start.saturating_add(KEYWORD.len()))
                    .unwrap_or(buf);
                self.count_search();
                find_keyword(window, from, KEYWORD)
                    .filter(|&at| at < start)
                    .or(found)
            }
            _ => {
                self.count_search();
                find_keyword(buf, from, KEYWORD)
            }
        };
        self.endstream.set(Some((from, found)));
        found
    }

    fn count_search(&self) {
        #[cfg(test)]
        self.searches.set(self.searches.get() + 1);
    }
}

/// First occurrence of `needle` in `buf` at or after `from` that stands as
/// its own token — i.e. the byte after it is not a regular character, so
/// `endstreamx` never matches.
///
/// The byte *before* is deliberately NOT constrained: a stream whose
/// declared length was too long, or whose final EOL is missing, can put
/// `endstream` flush against the last data byte, and refusing that shape
/// would defeat the recovery this helper exists for.
fn find_keyword(buf: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let hay = buf.get(from..)?;
    let n = needle.len();
    let mut base = 0usize;
    while let Some(rel) = hay.get(base..)?.windows(n).position(|w| w == needle) {
        let at = base + rel;
        let after_ok = !hay.get(at + n).is_some_and(|&b| is_regular(b));
        if after_ok {
            return Some(from + at);
        }
        base = at + 1;
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // a panic fails the test
mod tests {
    use super::*;
    use crate::object::ObjId;

    /// `count` objects whose `/Length` is wrong and that have no
    /// `endstream`, then one stream that does.
    fn streams_without_endstream(count: u32) -> (Vec<u8>, Vec<usize>) {
        let mut buf = Vec::new();
        let mut offsets = Vec::new();
        for n in 1..=count {
            offsets.push(buf.len());
            buf.extend_from_slice(
                format!("{n} 0 obj << /Length 9 >> stream\nabc\nendobj\n").as_bytes(),
            );
        }
        offsets.push(buf.len());
        buf.extend_from_slice(b"999 0 obj << /Length 1 >> stream\nabc\nendstream endobj\n");
        (buf, offsets)
    }

    fn parse_all(buf: &[u8], offsets: &[usize], meter: Option<&ParseMeter>) -> Vec<String> {
        offsets
            .iter()
            .map(|&at| {
                let mut p = Parser::at(buf, at)
                    .with_stream_length_policy(StreamLengthPolicy::RecoverFromEndstream);
                if let Some(m) = meter {
                    p = p.with_meter(m);
                }
                format!("{:?}", p.parse_indirect_object(&mut |_: ObjId| None))
            })
            .collect()
    }

    #[test]
    fn many_streams_without_endstream_search_the_buffer_once_each_way() {
        let (buf, offsets) = streams_without_endstream(500);
        let meter = ParseMeter::default();
        let memoized = parse_all(&buf, &offsets, Some(&meter));
        assert_eq!(memoized, parse_all(&buf, &offsets, None));
        // Every one of the 500 finds the last object's keyword; one search
        // proves the run free up to it.
        assert_eq!(meter.searches.get(), 1);
        assert!(memoized[0].contains("Ok"), "{}", memoized[0]);
    }

    #[test]
    fn searches_out_of_order_still_answer_exactly() {
        let (buf, mut offsets) = streams_without_endstream(200);
        offsets.reverse();
        let meter = ParseMeter::default();
        assert_eq!(
            parse_all(&buf, &offsets, Some(&meter)),
            parse_all(&buf, &offsets, None)
        );
        for at in [buf.len() - 20, 0, 7, buf.len() - 20, 3, buf.len()] {
            assert_eq!(
                meter.find_endstream(&buf, at),
                find_keyword(&buf, at, b"endstream")
            );
        }
    }
}
