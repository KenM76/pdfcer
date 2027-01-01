//! Windowed reading of content: [`ContentChunks`].
//!
//! The renderer reads a page's `/Contents` (or a form, pattern or glyph
//! procedure) through this rather than [`ContentStream::from_page`], so a
//! content stream of any size is decoded and tokenized a window at a time
//! and never held whole.
//!
//! Each window ends just after an operator or inline image, so no
//! operation straddles two windows and a consumer that runs each window's
//! [`ContentStream::operations`] in turn sees exactly the operations a
//! whole parse would yield. Tokens ending within a few bytes of the bytes
//! read so far are held back to the next window, because a number, name or
//! `EI` cut by the window edge looks complete.

use std::borrow::Cow;
use std::collections::HashMap;

use super::{ContentError, ContentStream, Syntax, tokenize_with};
use crate::filters::{ReadStatus, StreamDecoder, with_direct_filter_entries};
use crate::graph::ObjectGraph;
use crate::object::{Dict, ObjId, Object};
use crate::page_tree::Page;
use crate::view::DocumentView;

/// Bytes aimed for per window.
const WINDOW: usize = 4 << 20;
/// Largest window tried before a parse error or operator-less run is final.
const MAX_WINDOW: usize = 256 << 20;
/// Tokens ending this close to the bytes read so far wait for more.
const MARGIN: usize = 16;

/// Why a [`ContentChunks`] stopped before the end of its content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChunkTruncation {
    /// A stream decoded past the budget [`ContentChunks::with_decode_floor`]
    /// set.
    Budget,
    /// No complete operator within the largest window.
    Overlong,
}

/// A content stream read a window at a time (module docs).
///
/// # Examples
///
/// ```
/// use pdfcer_model::content::ContentChunks;
/// use pdfcer_model::object::Dict;
///
/// let dict = Dict::new();
/// let mut chunks = ContentChunks::from_stream(&dict, b"0 0 m 10 10 l S");
/// let mut ops = 0;
/// while let Some(window) = chunks.next_chunk()? {
///     ops += window.operations().count();
/// }
/// assert_eq!(ops, 3);
/// # Ok::<(), pdfcer_model::content::ContentError>(())
/// ```
#[derive(Debug)]
pub struct ContentChunks<'a> {
    sources: Vec<(Cow<'a, Dict>, &'a [u8])>,
    next: usize,
    cur: Option<StreamDecoder<'a>>,
    started: bool,
    buf: Vec<u8>,
    window: usize,
    ended: bool,
    pending: Option<ContentError>,
    truncation: Option<ChunkTruncation>,
    primed: Option<ContentStream>,
    emitted: usize,
    floor: Option<usize>,
    syntax: Option<Syntax>,
    damage: Option<ContentError>,
    /// Whether every byte the current source has decoded so far is
    /// whitespace.
    blank: bool,
    /// The sources read to their end as whitespace only, by their encoded
    /// bytes' address and length, each to the first such source.
    blank_sources: HashMap<(usize, usize), usize>,
    #[cfg(test)]
    opened: usize,
}

impl<'a> ContentChunks<'a> {
    /// A page's `/Contents`, concatenated exactly as
    /// [`ContentStream::from_page`] concatenates them.
    ///
    /// # Errors
    ///
    /// [`ContentError::NotAStream`] when a `/Contents` entry does not
    /// resolve to a stream. Decoding has not started yet.
    pub fn from_page(view: &DocumentView<'a>, page: &Page) -> Result<Self, ContentError> {
        let sources = page
            .contents
            .iter()
            .map(|id| stream_of(view, *id))
            .collect::<Result<_, _>>()?;
        Ok(Self::resolved(sources))
    }

    /// A form XObject's own content, as [`ContentStream::from_form`] reads it.
    ///
    /// # Errors
    ///
    /// [`ContentError::NotAStream`] when `id` is absent or not a stream.
    pub fn from_form(view: &DocumentView<'a>, id: ObjId) -> Result<Self, ContentError> {
        Ok(Self::resolved(vec![stream_of(view, id)?]))
    }

    /// One stream given by its dictionary and encoded bytes.
    #[must_use]
    pub fn from_stream(dict: &'a Dict, raw: &'a [u8]) -> Self {
        Self::new(vec![(dict, raw)])
    }

    /// [`Self::from_stream`] for a stream of `graph`, whose `/Filter` and
    /// `/DecodeParms` may be indirect references (§7.3.10); see
    /// [`crate::filters::with_direct_filter_entries`].
    #[must_use]
    pub fn from_graph<G: ObjectGraph + ?Sized>(graph: &G, dict: &'a Dict, raw: &'a [u8]) -> Self {
        Self::resolved(vec![(with_direct_filter_entries(graph, dict), raw)])
    }

    fn new(sources: Vec<(&'a Dict, &'a [u8])>) -> Self {
        Self::resolved(
            sources
                .into_iter()
                .map(|(d, r)| (Cow::Borrowed(d), r))
                .collect(),
        )
    }

    fn resolved(sources: Vec<(Cow<'a, Dict>, &'a [u8])>) -> Self {
        Self {
            sources,
            next: 0,
            cur: None,
            started: false,
            buf: Vec::new(),
            window: WINDOW,
            ended: false,
            pending: None,
            truncation: None,
            primed: None,
            emitted: 0,
            floor: None,
            syntax: None,
            damage: None,
            blank: true,
            blank_sources: HashMap::new(),
            #[cfg(test)]
            opened: 0,
        }
    }

    /// Stop decoding a stream past `max(floor, MAX_DECODE_RATIO × its
    /// encoded size)` bytes, reported as [`ChunkTruncation::Budget`]. Off by
    /// default: a window holds memory, not the whole stream, so a stream
    /// that expands far (600 MB of comments) is read to its end.
    #[must_use]
    pub fn with_decode_floor(mut self, floor: usize) -> Self {
        self.floor = Some(floor);
        self
    }

    /// Read damaged content up to the damage instead of failing.
    ///
    /// A decode error or a syntax error then ends the content where it
    /// lies: every operator before it is returned and the error is kept in
    /// [`Self::damage`]. An operator keyword inside an array operand is
    /// skipped and the array kept ([`Self::keywords_skipped`]). Content
    /// with nothing readable before its damage still fails. For readers
    /// that draw; an editor must not rewrite content read this way.
    #[must_use]
    pub fn keep_damaged_prefix(mut self) -> Self {
        self.syntax = Some(Syntax::lenient());
        self
    }

    /// The damage a [`Self::keep_damaged_prefix`] read stopped at, once it has.
    #[must_use]
    pub fn damage(&self) -> Option<&ContentError> {
        self.damage.as_ref()
    }

    /// Operator keywords a [`Self::keep_damaged_prefix`] read skipped
    /// inside array operands.
    #[must_use]
    pub fn keywords_skipped(&self) -> usize {
        self.syntax.as_ref().map_or(0, Syntax::skipped)
    }

    /// Tokenize `buf` under this reader's syntax.
    fn tokenize(
        &mut self,
        tokens: &mut Vec<super::ContentToken>,
        partial: bool,
    ) -> Result<(), ContentError> {
        let mut strict = Syntax::default();
        let syntax = self.syntax.as_mut().unwrap_or(&mut strict);
        syntax.partial = partial;
        tokenize_with(&self.buf, tokens, 0, syntax)
    }

    /// Read the first window now, so a caller can report an error in it
    /// before committing to the content; [`Self::next_chunk`] then returns
    /// that window first.
    ///
    /// # Errors
    ///
    /// As [`Self::next_chunk`] for its first window.
    pub fn prime(&mut self) -> Result<(), ContentError> {
        if self.primed.is_none() && self.emitted == 0 {
            self.primed = self.next_chunk()?;
        }
        Ok(())
    }

    /// Why reading stopped early, once it has.
    #[must_use]
    pub fn truncation(&self) -> Option<ChunkTruncation> {
        self.truncation
    }

    /// The next window, or `None` after the last.
    ///
    /// # Errors
    ///
    /// A decode or syntax error. In the first window every error is
    /// returned, as [`ContentStream::from_page`] would return it. After
    /// that, a decode error ends the content: the windows decoded before it
    /// are returned first, then the error once.
    pub fn next_chunk(&mut self) -> Result<Option<ContentStream>, ContentError> {
        if let Some(primed) = self.primed.take() {
            return Ok(Some(primed));
        }
        let mut window = self.window;
        loop {
            self.fill(window);
            let lenient = self.syntax.is_some();
            if self.emitted == 0
                && (!lenient || self.buf.is_empty())
                && let Some(e) = self.pending.take()
            {
                self.buf.clear();
                return Err(e);
            }
            if self.buf.is_empty() && self.ended {
                return match self.pending.take() {
                    Some(e) if lenient => {
                        self.damage.get_or_insert(e);
                        Ok(None)
                    }
                    pending => pending.map_or(Ok(None), Err),
                };
            }
            let complete =
                self.ended && (self.pending.is_none() || lenient) && self.truncation.is_none();
            let mut tokens = Vec::new();
            let parsed = self.tokenize(&mut tokens, !complete);
            if complete {
                return self.last_window(tokens, parsed);
            }
            if let Some(chunk) = self.cut(tokens, window) {
                self.emitted += 1;
                return Ok(Some(chunk));
            }
            if self.ended {
                self.buf.clear();
            } else if self.drop_blank_prefix() {
                window = self.window;
            } else if window >= MAX_WINDOW {
                self.ended = true;
                self.buf.clear();
                parsed?;
                self.truncation = Some(ChunkTruncation::Overlong);
            } else {
                window = window.max(self.buf.len()).saturating_mul(2);
            }
        }
    }

    /// The rest of the content as one window. A lenient read keeps the
    /// operators before any damage and records it; a strict one fails.
    fn last_window(
        &mut self,
        mut tokens: Vec<super::ContentToken>,
        parsed: Result<(), ContentError>,
    ) -> Result<Option<ContentStream>, ContentError> {
        let buf = std::mem::take(&mut self.buf);
        let decode = self.pending.take();
        let damage = match (parsed, decode) {
            (Ok(()), None) => None,
            (Err(e), _) if self.syntax.is_none() => return Err(e),
            (Err(e), _) | (Ok(()), Some(e)) => Some(e),
        };
        if let Some(e) = damage {
            // Decoded bytes stop mid-stream, so a token touching the end
            // may be cut short: keep only operators followed by a byte.
            let end = tokens
                .iter()
                .filter(|t| t.span.end() < buf.len() && t.is_operation_end())
                .map(|t| t.span.end())
                .next_back();
            tokens.retain(|t| end.is_some_and(|end| t.span.end() <= end));
            if tokens.is_empty() && self.emitted == 0 {
                return Err(e);
            }
            self.damage = Some(e);
        }
        self.emitted += 1;
        Ok(Some(ContentStream { buf, tokens }))
    }

    /// Split off the bytes and tokens up to the last operator that ends at
    /// or before `window` (or the first beyond it), outside the margin.
    fn cut(
        &mut self,
        mut tokens: Vec<super::ContentToken>,
        window: usize,
    ) -> Option<ContentStream> {
        let limit = self.buf.len().saturating_sub(MARGIN);
        let ends = tokens
            .iter()
            .filter(|t| t.is_operation_end())
            .map(|t| t.span.end())
            .take_while(|&end| end <= limit);
        let mut cut = None;
        for end in ends {
            if cut.is_some() && end > window {
                break;
            }
            cut = Some(end);
        }
        let cut = cut?;
        tokens.retain(|t| t.span.end() <= cut);
        let rest = self.buf.split_off(cut);
        let buf = std::mem::replace(&mut self.buf, rest);
        Some(ContentStream { buf, tokens })
    }

    /// Drop the whitespace and whole comments (§7.2.3, §7.2.4) that start
    /// the buffer, so a run of them longer than a window is read through
    /// instead of growing the window; `false` when there are none.
    fn drop_blank_prefix(&mut self) -> bool {
        let mut at = 0;
        while let Some(&b) = self.buf.get(at) {
            if b == b'%' {
                let Some(eol) = self
                    .buf
                    .get(at..)
                    .and_then(|rest| rest.iter().position(|&c| c == b'\n' || c == b'\r'))
                else {
                    break;
                };
                at += eol;
            } else if !is_white(b) {
                break;
            }
            at += 1;
        }
        self.buf.drain(..at);
        at > 0
    }

    /// Decode until `buf` holds `window` bytes or the content ends.
    fn fill(&mut self, window: usize) {
        while self.buf.len() < window && !self.ended {
            if self.cur.is_none() && !self.open_next() {
                break;
            }
            let Some(dec) = self.cur.as_mut() else { break };
            let before = self.buf.len();
            let status = dec.read(&mut self.buf);
            let white = all_white(self.buf.get(before..).unwrap_or(&[]));
            self.blank &= white;
            if self.buf.len() > before && !self.started {
                self.started = true;
                // ContentStream::from_page's separator, only where there
                // is something to separate.
                if self.next > 1 {
                    self.buf.insert(before, b'\n');
                }
            }
            match status {
                Ok(ReadStatus::BudgetSpent) => {
                    self.truncation = Some(ChunkTruncation::Budget);
                    self.ended = true;
                }
                Ok(ReadStatus::End) => {
                    self.cur = None;
                    if self.blank {
                        let key = source_key(self.sources.get(self.next - 1));
                        self.blank_sources.entry(key).or_insert(self.next - 1);
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    self.pending = Some(e.into());
                    self.ended = true;
                }
            }
            // Only at a token boundary: whitespace inside a string is data.
            if before == 0 {
                if white {
                    self.buf.clear();
                } else {
                    self.drop_blank_prefix();
                }
            }
        }
    }

    /// Whether source `i` is a repeat of a source already read to its end
    /// as whitespace only: the same encoded bytes under an equal
    /// dictionary decode to the same whitespace again, which separates
    /// tokens exactly as the `\n` between sources does (§7.7.3.3, Table 30:
    /// sources divide only between lexical tokens), so it is
    /// skipped instead of decoded again.
    fn is_blank_repeat(&self, i: usize) -> bool {
        let Some(source) = self.sources.get(i) else {
            return false;
        };
        self.blank_sources
            .get(&source_key(Some(source)))
            .and_then(|&first| self.sources.get(first))
            .is_some_and(|(dict, _)| *dict == source.0)
    }

    /// Start the next source; `false` (and ended) when there is none.
    fn open_next(&mut self) -> bool {
        while self.is_blank_repeat(self.next) {
            self.next += 1;
        }
        let Some((dict, raw)) = self.sources.get(self.next) else {
            self.ended = true;
            return false;
        };
        self.next += 1;
        self.started = false;
        self.blank = true;
        #[cfg(test)]
        {
            self.opened += 1;
        }
        match StreamDecoder::with_floor(dict, raw, self.floor.unwrap_or(usize::MAX)) {
            Ok(dec) => {
                self.cur = Some(dec);
                true
            }
            Err(e) => {
                self.pending = Some(e.into());
                self.ended = true;
                false
            }
        }
    }
}

/// A white-space character (ISO 32000-1 §7.2.2, Table 1).
fn is_white(b: u8) -> bool {
    matches!(b, 0 | b'\t' | b'\n' | 0x0c | b'\r' | b' ')
}

/// Whether every byte of `bytes` is white space, without a per-byte branch
/// (a decoded bomb passes gigabytes through here).
fn all_white(bytes: &[u8]) -> bool {
    bytes.iter().fold(true, |all, &b| all & is_white(b))
}

/// A source's identity for [`ContentChunks::is_blank_repeat`]: the address
/// and length of its encoded bytes.
fn source_key(source: Option<&(Cow<'_, Dict>, &[u8])>) -> (usize, usize) {
    source.map_or((0, 0), |(_, raw)| (raw.as_ptr() as usize, raw.len()))
}

fn stream_of<'a>(
    view: &DocumentView<'a>,
    id: ObjId,
) -> Result<(Cow<'a, Dict>, &'a [u8]), ContentError> {
    let Some(Object::Stream(stream)) = view.graph().value(id) else {
        return Err(ContentError::NotAStream);
    };
    let raw = view
        .slice(stream.data_span)
        .ok_or(ContentError::NotAStream)?;
    Ok((with_direct_filter_entries(view, &stream.dict), raw))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::content::ContentTokenKind;
    use crate::filters::flate;
    use crate::object::Name;

    /// Every operation's meaning (operand values, operator bytes, inline
    /// image parameters and data), which a window split must not change.
    fn ops_of(windows: &[ContentStream]) -> Vec<Vec<String>> {
        windows
            .iter()
            .flat_map(|w| {
                w.operations().map(move |op| {
                    op.operands
                        .iter()
                        .chain(std::iter::once(op.operator))
                        .map(|t| match &t.kind {
                            ContentTokenKind::Operand(o) => format!("{o:?}"),
                            ContentTokenKind::Operator => {
                                format!("{:?}", t.span.slice(&w.buf).unwrap())
                            }
                            ContentTokenKind::InlineImage { params, data } => {
                                format!("{params:?} {:?}", data.slice(&w.buf).unwrap())
                            }
                        })
                        .collect()
                })
            })
            .collect()
    }

    fn drain(mut c: ContentChunks<'_>) -> Vec<ContentStream> {
        let mut out = Vec::new();
        while let Some(w) = c.next_chunk().unwrap() {
            out.push(w);
        }
        out
    }

    fn sample() -> Vec<u8> {
        let mut s = Vec::new();
        for i in 0..300u32 {
            s.extend_from_slice(
                format!("q {i} 0 0 1 0 0 cm /F1 12 Tf ({i}) Tj [<0041> -{i} (b)] TJ Q\n")
                    .as_bytes(),
            );
            if i % 97 == 0 {
                s.extend_from_slice(b"BI /W 2 /H 1 /CS /G /BPC 8 ID \x00\xFF EI\n");
            }
        }
        s
    }

    /// Whether `at` falls inside a `BI … EI` line of [`sample`], where a
    /// stream split would not be on a token boundary.
    fn in_inline_image(s: &[u8], at: usize) -> bool {
        let line = s[..at]
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        s[line..].starts_with(b"BI") && !s[line..at].ends_with(b"EI\n")
    }

    fn flate_dict() -> Dict {
        let mut d = Dict::new();
        d.insert(
            Name::from(b"Filter".as_slice()),
            Object::Name(Name::from(b"FlateDecode".as_slice())),
        );
        d
    }

    /// §8.9.7: a Flate inline image ends where its zlib stream does, so a
    /// window that cuts the stream waits for the rest rather than ending
    /// the image at an ` EI ` its stored (uncompressed) data spells.
    #[test]
    fn a_window_cutting_flate_inline_data_waits_for_its_end() {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::none());
        z.write_all(&b" EI Q ".repeat(50_000)).unwrap();
        let data = z.finish().unwrap();
        let mut plain = b"q BI /W 500 /H 600 /CS /G /BPC 8 /F /Fl ID ".to_vec();
        plain.extend_from_slice(&data);
        plain.extend_from_slice(b"\nEI Q 0 g\n");
        let whole = ContentStream::parse(plain.clone()).unwrap();
        let expected = ops_of(std::slice::from_ref(&whole));
        assert_eq!(expected.len(), 4);
        let enc = flate::encode(&plain);
        let dict = flate_dict();
        let mut c = ContentChunks::from_stream(&dict, &enc);
        c.window = 64;
        assert_eq!(ops_of(&drain(c)), expected);
    }

    #[test]
    fn windows_are_invisible_at_every_size() {
        let plain = sample();
        let whole = ContentStream::parse(plain.clone()).unwrap();
        let expected = ops_of(std::slice::from_ref(&whole));
        let enc = flate::encode(&plain);
        let dict = flate_dict();
        for window in [1, 2, 7, 4096] {
            let mut c = ContentChunks::from_stream(&dict, &enc);
            c.window = window;
            let windows = drain(c);
            assert!(windows.len() > 1 || window > plain.len(), "window {window}");
            assert_eq!(ops_of(&windows), expected, "window {window}");
        }
    }

    #[test]
    fn an_operator_cut_by_the_read_edge_waits_for_its_tail() {
        // Unfiltered bytes arrive a decoder chunk at a time, so the first
        // read ends exactly between the `B` and `T` of `BT`.
        let mut plain = vec![b' '; crate::filters::CHUNK - 1];
        plain.extend_from_slice(
            b"BT /F1 12 Tf ET
",
        );
        let expected = ops_of(&[ContentStream::parse(plain.clone()).unwrap()]);
        let dict = Dict::new();
        let mut c = ContentChunks::from_stream(&dict, &plain);
        c.window = 4096;
        assert_eq!(ops_of(&drain(c)), expected);
    }

    #[test]
    fn streams_are_separated_even_without_trailing_whitespace() {
        let dict = Dict::new();
        let sources: Vec<(&Dict, &[u8])> =
            vec![(&dict, b"0 0 m"), (&dict, b""), (&dict, b"1 1 l S")];
        let expected = ops_of(&[ContentStream::parse(
            b"0 0 m
1 1 l S"
                .to_vec(),
        )
        .unwrap()]);
        assert_eq!(ops_of(&drain(ContentChunks::new(sources))), expected);
    }

    #[test]
    fn split_contents_streams_concatenate_like_from_page() {
        let plain = sample();
        let expected = ops_of(&[ContentStream::parse(plain.clone()).unwrap()]);
        let empty = Dict::new();
        for part in [1usize, 2, 7, 4096] {
            // Split on whitespace boundaries only (§7.7.3.3 guarantees token
            // boundaries; a split inside a token is not a valid page).
            let mut sources: Vec<(&Dict, &[u8])> = Vec::new();
            let mut start = 0;
            while start < plain.len() {
                let mut end = (start + part).min(plain.len());
                while end < plain.len()
                    && (!crate::lexer::is_whitespace(plain[end - 1])
                        || in_inline_image(&plain, end))
                {
                    end += 1;
                }
                sources.push((&empty, &plain[start..end]));
                sources.push((&empty, b""));
                start = end;
            }
            let windows = drain(ContentChunks::new(sources));
            assert_eq!(ops_of(&windows), expected, "part {part}");
        }
    }

    /// A source already read to its end as white space is not decoded
    /// again where the same bytes under an equal dictionary repeat, and the
    /// operations are those of the whole concatenation.
    #[test]
    fn a_repeated_blank_stream_is_decoded_once() {
        let flate = flate_dict();
        let blank = flate::encode(&[b' '; 1 << 16]);
        let plain = Dict::new();
        let mut other = Dict::new();
        other.insert(Name::from(b"Foo".as_slice()), Object::Integer(1));
        let spaces = [b'\0'; 64];
        let mut sources: Vec<(&Dict, &[u8])> = vec![(&flate, &blank); 50];
        sources.extend([(&plain, b"0 0".as_slice()), (&flate, &blank)]);
        sources.extend([
            (&plain, &spaces[..]),
            (&other, &spaces[..]),
            (&plain, &spaces[..]),
        ]);
        sources.push((&plain, b"m 1 1 l S"));
        let expected = ops_of(&[ContentStream::parse(b"0 0 m 1 1 l S".to_vec()).unwrap()]);
        let mut c = ContentChunks::new(sources);
        let mut windows = Vec::new();
        while let Some(w) = c.next_chunk().unwrap() {
            windows.push(w);
        }
        assert_eq!(ops_of(&windows), expected);
        // The blank Flate stream once, `0 0`, the NUL run under each of the
        // two dictionaries once, and the last stream.
        assert_eq!(c.opened, 5);
    }

    /// White space inside a string is data, so a run of it longer than one
    /// decoder read is kept, not dropped as a blank run.
    #[test]
    fn a_blank_run_inside_a_string_is_kept() {
        let mut plain = b"BT (a".to_vec();
        plain.extend_from_slice(&[b' '; 200 << 10]);
        plain.extend_from_slice(b"b) Tj ET");
        let expected = ops_of(&[ContentStream::parse(plain.clone()).unwrap()]);
        let enc = flate::encode(&plain);
        let dict = flate_dict();
        assert_eq!(
            ops_of(&drain(ContentChunks::from_stream(&dict, &enc))),
            expected
        );
    }

    /// A run of comments longer than a window is read through at the
    /// window's size, not gathered into one ever-larger window.
    #[test]
    fn a_comment_run_keeps_windows_small() {
        let mut plain = b"1 g\r\n".to_vec();
        plain.extend_from_slice(&b"% a comment line\n".repeat(1000));
        plain.extend_from_slice(b"%\r 0 0 m 1 1 l S\n");
        let expected = ops_of(&[ContentStream::parse(plain.clone()).unwrap()]);
        let dict = Dict::new();
        let mut c = ContentChunks::from_stream(&dict, &plain);
        c.window = 64;
        let windows = drain(c);
        assert_eq!(ops_of(&windows), expected);
        let largest = windows.iter().map(|w| w.buf.len()).max();
        assert!(largest < Some(256), "{largest:?}");
    }

    /// Without [`ContentChunks::with_decode_floor`] nothing caps how far a
    /// stream expands: comments compressing about 1000x are read to the end.
    #[test]
    fn expansion_alone_does_not_truncate() {
        let mut line = [b' '; 128];
        line[0] = b'%';
        line[127] = b'\n';
        let mut plain = b"0 0 m\n".to_vec();
        plain.extend_from_slice(&line.repeat(64 << 10));
        plain.extend_from_slice(b"1 1 l S\n");
        let enc = flate::encode(&plain);
        assert!(
            plain.len() > 64 * enc.len(),
            "the fixture must expand past 64x"
        );
        let dict = flate_dict();
        let mut c = ContentChunks::from_stream(&dict, &enc);
        let mut ops = 0usize;
        while let Some(w) = c.next_chunk().unwrap() {
            ops += w.operations().count();
        }
        assert_eq!((ops, c.truncation()), (3, None));
    }

    #[test]
    fn a_bomb_draws_its_prefix_and_reports_truncation() {
        let line = b"0 0 m 1 1 l S\n";
        let plain = line.repeat((8 << 20) / line.len());
        let enc = flate::encode(&plain);
        let floor = 1 << 20;
        let budget = floor.max(enc.len() * crate::filters::MAX_DECODE_RATIO);
        assert!(budget < plain.len(), "the fixture must be a bomb");
        let dict = flate_dict();
        let mut c = ContentChunks::from_stream(&dict, &enc).with_decode_floor(floor);
        let mut ops = 0usize;
        while let Some(w) = c.next_chunk().unwrap() {
            ops += w.operations().count();
        }
        assert_eq!(c.truncation(), Some(ChunkTruncation::Budget));
        // Every whole line inside the budget ran; nothing past it did.
        let lines = budget / line.len();
        assert!(
            ops >= (lines - 2) * 3 && ops <= lines * 3,
            "{ops} vs {lines} lines"
        );
    }

    #[test]
    fn a_later_decode_error_follows_the_windows_before_it() {
        // Large enough that the damage lies past the first decoded chunk.
        let plain = sample().repeat(16);
        let enc = flate::encode(&plain);
        let cut = &enc[..enc.len() * 3 / 4];
        let dict = flate_dict();
        // A whole-stream read reports the damage up front, as today.
        assert!(ContentChunks::from_stream(&dict, cut).next_chunk().is_err());
        let mut c = ContentChunks::from_stream(&dict, cut);
        c.window = 4096;
        let mut ops = 0;
        let err = loop {
            match c.next_chunk() {
                Ok(Some(w)) => ops += w.operations().count(),
                Ok(None) => panic!("expected the decode error"),
                Err(e) => break e,
            }
        };
        assert!(matches!(err, ContentError::Decode(_)), "{err:?}");
        assert!(ops > 0);
    }

    fn lenient_ops<'a>(
        dict: &'a Dict,
        raw: &'a [u8],
        window: usize,
    ) -> (Vec<String>, ContentChunks<'a>) {
        let mut c = ContentChunks::from_stream(dict, raw).keep_damaged_prefix();
        c.window = window;
        let mut ops = Vec::new();
        while let Some(w) = c.next_chunk().unwrap() {
            for op in w.operations() {
                ops.push(
                    String::from_utf8_lossy(op.operator_name(&w.buf).unwrap_or(b"EI")).into_owned(),
                );
            }
        }
        (ops, c)
    }

    #[test]
    fn a_truncated_flate_stream_keeps_its_whole_operators() {
        // Varied numbers, so the cut falls well past the deflate header.
        let plain: Vec<u8> = (0..2000u32)
            .flat_map(|i| format!("{i} {} m {} 7 l S\n", i * 7 % 13, i * 31 % 97).into_bytes())
            .collect();
        let enc = flate::encode(&plain);
        let cut = &enc[..enc.len() / 2];
        let dict = flate_dict();
        for window in [WINDOW, 64] {
            let (ops, c) = lenient_ops(&dict, cut, window);
            assert!(ops.len() > 6, "{window}: {ops:?}");
            assert!(
                ops.iter()
                    .all(|o| ["m", "l", "S", "rg", "re", "f"].contains(&o.as_str()))
            );
            assert!(
                matches!(c.damage(), Some(ContentError::Decode(_))),
                "{:?}",
                c.damage()
            );
        }
        // The strict read still fails.
        assert!(ContentChunks::from_stream(&dict, cut).next_chunk().is_err());
    }

    #[test]
    fn a_syntax_error_ends_a_lenient_read_after_the_operators_before_it() {
        let dict = Dict::new();
        let (ops, c) = lenient_ops(&dict, b"0 0 m 1 1 l S { 2 2 m", WINDOW);
        assert_eq!(ops, ["m", "l", "S"]);
        assert!(matches!(c.damage(), Some(ContentError::BadOperand(_))));
    }

    #[test]
    fn an_operator_inside_an_array_is_skipped_and_counted() {
        let raw = b"BT [(a) 0.0 Tc -250 (b) 0 Tc (c)] TJ ET";
        let dict = Dict::new();
        let (ops, c) = lenient_ops(&dict, raw, WINDOW);
        assert_eq!(ops, ["BT", "TJ", "ET"]);
        assert_eq!(c.keywords_skipped(), 2);
        assert!(c.damage().is_none());
        assert!(ContentChunks::from_stream(&dict, raw).next_chunk().is_err());
    }

    #[test]
    fn damage_with_nothing_before_it_still_fails() {
        let dict = Dict::new();
        let mut c = ContentChunks::from_stream(&dict, b"(unterminated").keep_damaged_prefix();
        assert!(c.next_chunk().is_err());
        let flate = flate_dict();
        let mut c = ContentChunks::from_stream(&flate, b"not zlib").keep_damaged_prefix();
        assert!(c.next_chunk().is_err());
    }

    #[test]
    fn a_syntax_error_in_complete_content_is_still_an_error() {
        let dict = Dict::new();
        let mut c = ContentChunks::from_stream(&dict, b"0 0 m (unterminated");
        assert!(c.next_chunk().is_err());
    }
}
