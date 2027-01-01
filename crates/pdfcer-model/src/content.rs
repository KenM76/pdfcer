//! # Content-stream token model (ISO 32000-1 §7.8.2, §8.9.7)
//!
//! The **lossless, byte-span-provenanced token stream** for content
//! streams, with the semantic operator view as a *projection* over it —
//! the architecture mandated by
//! `docs/decisions/001-oxidize-pdf-adopt-vs-build.md` §6.1 item 2.
//! Spec sources: `iso32000__s__7.8.md` (operand/operator rules,
//! resource model), `iso32000__s__8.9.7.md` (inline images — the one
//! lexing exception), `iso32000__s__7.7.3.md` (Contents-array
//! concatenation) in the PDF-spec RAG.
//!
//! ## Why a token stream and not an operator enum
//!
//! The audited prior art parses content into a semantic operator model
//! with **no serializer** — good for text extraction, structurally
//! wrong for editing (001 §5.3). pdfcer's model answers the question an
//! editor asks: *"change one operator and leave the other thousands
//! byte-identical."* Every [`ContentToken`] records its exact span in
//! the **decoded** content buffer; re-serialization emits verbatim
//! spans for untouched tokens and re-encodes only edited ones. (Spans
//! here index the decoded bytes, not the file: editing any token
//! re-encodes the whole stream *object*, but within the stream the
//! untouched majority re-emits exactly, which is what keeps diffs
//! reviewable and content edits minimal.)
//!
//! ## What this layer does and doesn't
//!
//! It tokenizes and structures; it does **not** interpret. Graphics
//! semantics (state machine, resource lookup, `BX`/`EX` tolerance,
//! unknown-operator policy) belong to the interpreter in
//! `pdfcer-render`. Per §7.8.2 the syntax is the standard §7.2 lexer —
//! [`crate::lexer`] is reused, never duplicated — with exactly one
//! divergence: raw image bytes between `ID` and `EI` (§8.9.7),
//! handled here because they must not reach the lexer at all.
//!
//! ## Operand rules enforced at this layer (§7.8.2)
//!
//! - Operands are **direct objects only** — the `N G R` reference
//!   syntax is banned in content streams outright, so this assembler
//!   has no reference lookahead; an `R` keyword simply becomes an
//!   (unknown) operator token for the interpreter to reject or skip.
//! - Dictionaries are legal operand syntax (used by `DP`/`BDC`);
//!   streams are impossible (no `stream` framing in content).
//!
//! ## Inline images (§8.9.7) — the `EI` hazard
//!
//! Before PDF 2.0 an inline image carries no `/Length`; finding the end
//! of its data is the most dangerous parse in the grammar. The strategy
//! ladder (from the RAG's four-case analysis):
//! 0. **PDF 2.0 `/L` (`/Length`)** — ISO 32000-2 §8.9.7, `/L` winning per
//!    errata #3 — taken only when `EI` follows the declared end.
//! 1. **Unfiltered data: compute, don't scan** — exactly
//!    `ceil(W × colors × BPC / 8) × H` bytes.
//! 2. **`AHx`/`A85`: scan for the filter's own EOD** (`>` / `~>`),
//!    which is ASCII-safe; **`RL`: walk the encoding to its EOD byte**,
//!    taken when `EI` follows it.
//! 3. **Other filters: scan for whitespace-delimited `EI`** — NOT
//!    spec-sourced, a documented heuristic (real-world divergence gets
//!    recorded in `C:\personal_rag\pdf\`).
//!
//! Abbreviated keys/values (Table 93/94) are normalized to full names
//! immediately for the semantic view; the raw span still re-emits the
//! original abbreviated bytes for untouched images (round-trip, §5).

use crate::filters::FilterError;
// NOTE: `crate::graph::ObjectGraph` is not imported: `from_page` reaches the
// graph via `DocumentView::graph()`, whose `&dyn ObjectGraph` resolves trait
// methods without the trait being in scope.
use crate::lexer::{Lexer, Token, TokenKind};
/// How deep a chain of form XObjects invoking form XObjects may go before a
/// walker stops descending (ISO 32000-1 §8.10.1).
///
/// # 64, AND THE NUMBER IS CORPUS-CORRECTED RATHER THAN CHOSEN
///
/// Real documents nest two or three deep — a page invokes a template, which
/// invokes a logo — which is exactly what makes a small value *look* safe. But
/// veraPDF's PDF/A-1b §6.1.12 implementation-limits suite ships a
/// **conformant** file with a deliberate chain of **32** nested forms, and a
/// reader that refuses it is wrong. 64 is 2× the deepest conformant structure
/// anyone has measured, and Annex C sets no form-nesting limit at all.
///
/// # It is a backstop, NOT the real defence
///
/// The attack it would have to stop is unbounded *recursion*, and that is
/// caught at any depth by a **cycle guard keyed on the form's object number**
/// — §8.10.1 does not forbid a form invoking itself, and the same stream is
/// reachable under different resource names, so a name-keyed guard misses the
/// cycle entirely. What this value actually bounds is the linear memory a
/// legitimate-but-absurd chain can pin.
///
/// # WHY IT LIVES HERE, WHICH IS THE POINT OF THIS CONSTANT EXISTING
///
/// It was written down **twice** independently — `pdfcer-render`'s
/// `MAX_XOBJECT_DEPTH` and `text_extract`'s `ExtractOptions::max_form_depth`,
/// the second documented as *"matching `pdfcer-render`'s"* — and a third walker
/// (the vector decomposer) was about to add a fourth. Three hand-copied
/// constants that must agree is a disagreement waiting to happen, and the
/// disagreement would show as **the same file yielding different content
/// depending on which walker asked**.
///
/// `text_extract` and `vector` now both take it from here. `pdfcer-render`'s
/// copy is a `pub const` in another crate that its own callers name, so
/// retiring it is a separate, breaking change and is **owed rather than done**.
pub const MAX_FORM_DEPTH: usize = 64;

use crate::object::{Dict, Name, ObjId, Object};
use crate::page_tree::Page;
use crate::source::{ObjectSource, SourceError};
use crate::span::ByteSpan;
use crate::view::DocumentView;

mod chunked;
mod inline_image;

use inline_image::parse_inline_image;

pub use chunked::{ChunkTruncation, ContentChunks};

/// One token of a content stream. `span` indexes the DECODED content
/// buffer the token was parsed from (see module docs).
#[derive(Debug, Clone, PartialEq)]
pub struct ContentToken {
    /// Classification/content.
    pub kind: ContentTokenKind,
    /// Exact bytes in the decoded content buffer.
    pub span: ByteSpan,
}

impl ContentToken {
    /// Whether this token ends an operation (an operator or inline image).
    pub(crate) const fn is_operation_end(&self) -> bool {
        matches!(
            self.kind,
            ContentTokenKind::Operator | ContentTokenKind::InlineImage { .. }
        )
    }
}

/// Content-token classification.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ContentTokenKind {
    /// A complete operand: any direct object (scalar, array,
    /// dictionary), fully assembled. The span covers the whole
    /// composite (`[` through `]`).
    Operand(Object),
    /// An operator keyword (`q`, `cm`, `Tj`, … — also any
    /// unrecognized keyword; recognizing is the interpreter's job).
    /// The bytes are the span.
    Operator,
    /// A complete `BI … ID … EI` inline image (§8.9.7), as ONE token
    /// (they're a single indivisible graphics object; span covers
    /// `BI` through `EI` inclusive).
    InlineImage {
        /// Key–value pairs between `BI` and `ID`, keys AND filter/
        /// colour-space name values normalized from Table 93/94
        /// abbreviations to their full forms.
        params: Dict,
        /// Exact span of the raw (still-encoded) image data bytes.
        data: ByteSpan,
    },
}

/// A parsed content stream: the decoded bytes plus their lossless
/// token stream.
#[derive(Debug, Clone, Default)]
pub struct ContentStream {
    /// The decoded (defiltered, concatenated) content bytes — the
    /// buffer every token span indexes.
    pub buf: Vec<u8>,
    /// The tokens, in stream order.
    pub tokens: Vec<ContentToken>,
}

/// One semantic operation: the projection's unit (module docs).
#[derive(Debug, Clone, Copy)]
pub struct Operation<'a> {
    /// The operand tokens preceding the operator, in order. Their
    /// `Operand` payloads are the arguments ("all of the operands
    /// needed by an operator shall immediately precede that
    /// operator", §7.8.2).
    pub operands: &'a [ContentToken],
    /// The operator token ([`ContentTokenKind::Operator`] — read its
    /// name via [`Operation::operator_name`] — or an
    /// [`ContentTokenKind::InlineImage`], which is its own complete
    /// operation).
    pub operator: &'a ContentToken,
}

impl<'a> Operation<'a> {
    /// The `(start, end)` byte range of the whole operation, operands and
    /// operator, in the decoded buffer its spans index.
    #[must_use]
    pub fn byte_range(&self) -> (usize, usize) {
        let start = self
            .operands
            .first()
            .map_or(self.operator.span.start, |t| t.span.start);
        (start, self.operator.span.end())
    }

    /// The operator's keyword bytes (`b"cm"`, `b"Tj"`, …), or `None`
    /// for an inline image.
    #[must_use]
    pub fn operator_name(&self, buf: &'a [u8]) -> Option<&'a [u8]> {
        match self.operator.kind {
            ContentTokenKind::Operator => self.operator.span.slice(buf),
            _ => None,
        }
    }
}

/// Content-stream tokenization errors.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ContentError {
    /// Lexical failure in the decoded bytes.
    #[error(transparent)]
    Lex(#[from] crate::lexer::LexError),
    /// A container (array/dict) operand was malformed or unterminated.
    #[error("malformed operand at byte {0} of decoded content")]
    BadOperand(usize),
    /// Operand nesting exceeded the parser guard.
    #[error("operand nesting too deep at byte {0}")]
    TooDeep(usize),
    /// `BI` without a well-formed key/value section or no `ID`.
    #[error("malformed inline image parameters at byte {0}")]
    BadInlineParams(usize),
    /// The inline image's data end (`EI`) could not be located.
    #[error("unterminated inline image starting at byte {0}")]
    UnterminatedInlineImage(usize),
    /// Decoding a `Contents` stream failed.
    #[error("content stream decode failed: {0}")]
    Decode(#[from] FilterError),
    /// A page `Contents` id didn't resolve to a stream (page-tree
    /// validation normally prevents this; defensive).
    #[error("page Contents object is not a stream")]
    NotAStream,
}

impl From<SourceError> for ContentError {
    fn from(e: SourceError) -> Self {
        match e {
            SourceError::Filter(f) => Self::Decode(f),
            SourceError::MissingData | SourceError::NotAStream => Self::NotAStream,
        }
    }
}

/// How [`tokenize`] treats damage it can read past.
#[derive(Debug, Default)]
pub(crate) struct Syntax {
    /// Skip an operator keyword inside an array operand instead of failing.
    lenient: bool,
    /// Keywords skipped that way.
    skipped: usize,
    /// More content may follow the buffer: an inline image whose filtered
    /// data runs off its end is unterminated, not a candidate for the scan.
    pub(crate) partial: bool,
}

impl Syntax {
    /// The damaged-prefix read's syntax: array keywords skipped, not fatal.
    pub(crate) const fn lenient() -> Self {
        Self {
            lenient: true,
            skipped: 0,
            partial: false,
        }
    }

    /// Operator keywords skipped inside array operands so far.
    pub(crate) const fn skipped(&self) -> usize {
        self.skipped
    }
}

/// [`ContentStream::parse_from`]'s tokenizer, appending to `tokens`. On an
/// error, `tokens` holds every token that ended before it.
fn tokenize(buf: &[u8], tokens: &mut Vec<ContentToken>, from: usize) -> Result<(), ContentError> {
    tokenize_with(buf, tokens, from, &mut Syntax::default())
}

/// [`tokenize`] under `syntax`.
fn tokenize_with(
    buf: &[u8],
    tokens: &mut Vec<ContentToken>,
    from: usize,
    syntax: &mut Syntax,
) -> Result<(), ContentError> {
    // Sized from the stream's own measured density rather than by
    // doubling -- see `TokenCapacity`, and the 116 MB of slack that
    // motivated it.
    let mut capacity = TokenCapacity::default();
    let total = buf.len();
    let mut lexer = Lexer::at(buf, from.min(total));
    while let Some(tok) = lexer.next_token()? {
        // Exactly one token is pushed per iteration on every branch
        // below, so one call here covers all of them. Putting it at the
        // push sites instead would be six copies of one rule.
        capacity.grow_if_full(tokens, tok.span.start, total);
        match tok.kind {
            TokenKind::Keyword => {
                if tok.lexeme(buf) == Some(b"BI") {
                    let (token, resume_at) =
                        parse_inline_image(buf, &tok, &mut lexer, syntax.partial)?;
                    tokens.push(token);
                    lexer = Lexer::at(buf, resume_at);
                } else {
                    // true/false/null are OPERANDS even though the
                    // lexer classes them as keywords; everything
                    // else is an operator for the interpreter.
                    match tok.lexeme(buf) {
                        Some(b"true") => tokens.push(ContentToken {
                            kind: ContentTokenKind::Operand(Object::Boolean(true)),
                            span: tok.span,
                        }),
                        Some(b"false") => tokens.push(ContentToken {
                            kind: ContentTokenKind::Operand(Object::Boolean(false)),
                            span: tok.span,
                        }),
                        Some(b"null") => tokens.push(ContentToken {
                            kind: ContentTokenKind::Operand(Object::Null),
                            span: tok.span,
                        }),
                        _ => tokens.push(ContentToken {
                            kind: ContentTokenKind::Operator,
                            span: tok.span,
                        }),
                    }
                }
            }
            _ => {
                let (object, span) = assemble_operand(buf, tok, &mut lexer, 0, syntax)?;
                tokens.push(ContentToken {
                    kind: ContentTokenKind::Operand(object),
                    span,
                });
            }
        }
    }
    Ok(())
}

/// Operand container nesting bound (pdfcer policy, ARCHITECTURE.md
/// §10 — same rationale as [`crate::parser::MAX_NESTING_DEPTH`]).
const MAX_OPERAND_DEPTH: usize = 64;

impl ContentStream {
    /// Concatenate, decode, and tokenize a page's `Contents` streams.
    ///
    /// Multiple streams concatenate in order with a single LF between
    /// parts (§7.7.3.3: the split is guaranteed to fall on a token
    /// boundary, but the boundary itself may carry no whitespace — a
    /// separator can never merge tokens and its absence could fail to
    /// separate them).
    ///
    /// ## Which document does `view` mean? (decision 018)
    ///
    /// This used to take `&Document` — always the file as loaded. It now
    /// takes a [`DocumentView`], because the answer genuinely differs by
    /// caller and the type should make the caller say which they meant:
    ///
    /// - `&doc.view()` — **the base revision**. What a one-shot
    ///   `pdfcer` operation, a text/redaction planner, or a save-time
    ///   walk wants: the bytes on disk, no session overlay.
    /// - `&session.view()` — **the edited state**. What the rasterizer and
    ///   the vector object model want, so the operator sees the page they
    ///   are actually editing.
    ///
    /// Getting this wrong is not a crash, it is the Pass 17.0 defect: the
    /// content parses fine and shows the wrong document. Every caller in
    /// the tree was audited when this signature changed, and the ones whose
    /// base-vs-session intent is not obvious from context carry a comment
    /// saying which they are and why.
    ///
    /// # Errors
    ///
    /// [`ContentError`] — decode failures or malformed content syntax.
    pub fn from_page(view: &DocumentView<'_>, page: &Page) -> Result<Self, ContentError> {
        // The view's `stream_raw` reads whichever buffer holds the payload
        // (base or this session's staging), so an edited stream is seen.
        Self::parse(view.page_content(page)?)
    }

    /// One **form XObject's** own decoded content (`Pass 119.0`).
    ///
    /// A form XObject is a content stream in its own right (§8.10.1) — a
    /// separate object with separate bytes, its own `/Resources` and its own
    /// coordinate space. It is emphatically **not** part of the page's
    /// concatenated `/Contents`, which is why [`Self::from_page`] cannot reach
    /// the text inside one and why the edit surgery needed this door opened.
    ///
    /// The `view` argument carries the same base-versus-session meaning as
    /// [`Self::from_page`], and it is *more* load-bearing here: once a session
    /// can edit a form's content, a second edit to the same form must compose
    /// on top of the first, and only a session view resolves the staged value.
    ///
    /// # Errors
    ///
    /// [`ContentError::NotAStream`] when the object is absent or is not a
    /// stream; a decode or syntax error otherwise. The `/Subtype` is **not**
    /// checked here: this decodes whatever stream it is pointed at, and
    /// deciding what counts as an editable form belongs to the caller that
    /// found it (`crate::text_edit::forms`).
    pub fn from_form(view: &DocumentView<'_>, id: ObjId) -> Result<Self, ContentError> {
        let Some(Object::Stream(stream)) = view.graph().value(id) else {
            return Err(ContentError::NotAStream);
        };
        Self::parse(view.decoded_stream(stream)?)
    }

    /// Tokenize decoded content bytes into the lossless token stream.
    ///
    /// # Errors
    ///
    /// [`ContentError`] — malformed syntax; offsets are into `buf`.
    pub fn parse(buf: Vec<u8>) -> Result<Self, ContentError> {
        Self::parse_from(buf, Vec::new(), 0)
    }

    /// Tokenize `buf` from byte `from` onward, appending to `tokens` -- the
    /// tokens already read from `buf[..from]`.
    ///
    /// Equal to [`Self::parse`] of the same `buf` when `from` is a token
    /// boundary of it and `tokens` is exactly what `parse` produced before
    /// that boundary; that is how a caller re-tokenizes only the part of a
    /// concatenated `/Contents` that changed. A `from` past the end reads
    /// nothing more.
    ///
    /// # Errors
    ///
    /// [`ContentError`] -- malformed syntax at or after `from`; offsets are
    /// into `buf`.
    pub fn parse_from(
        buf: Vec<u8>,
        mut tokens: Vec<ContentToken>,
        from: usize,
    ) -> Result<Self, ContentError> {
        tokenize(&buf, &mut tokens, from)?;
        Ok(Self { buf, tokens })
    }

    /// The semantic projection: iterate operations (operand run +
    /// operator, or a standalone inline image). Purely a VIEW over
    /// the token stream — never a second representation (001 §6.1.2).
    ///
    /// Trailing operands with no operator (malformed per §7.8.2
    /// "operands shall not be left over") are simply not yielded —
    /// the tolerance every real viewer applies; the tokens remain in
    /// `self.tokens` for lossless re-emission.
    pub fn operations(&self) -> impl Iterator<Item = Operation<'_>> {
        let mut run_start = 0usize;
        self.tokens
            .iter()
            .enumerate()
            .filter_map(move |(i, tok)| match tok.kind {
                ContentTokenKind::Operand(_) => None,
                _ => {
                    let operands = self.tokens.get(run_start..i).unwrap_or(&[]);
                    run_start = i + 1;
                    Some(Operation {
                        operands,
                        operator: tok,
                    })
                }
            })
    }
}

/// Grows a content stream's token vector using **this stream's own measured
/// token density** instead of `Vec`'s doubling.
///
/// # The problem, measured rather than assumed
///
/// `Vec` grows by doubling, so a vector's final capacity is the next power of
/// two at or above its length and the waste is up to 50 %. On the operator's
/// Toronto street map that is not a rounding detail, it is the whole memory
/// profile:
///
/// ```text
/// peak after start           4.6 MB
/// peak after load           32.7 MB
/// peak after parse          301.7 MB
///   largest form:  2,291,669 tokens = 139.9 MB used
///                  4,194,304 reserved = 256.0 MB   (116.1 MB of slack)
///   sum of ALL forms' tokens         = 241.9 MB
/// ```
///
/// Note which of those two numbers is the peak. The sum is 241.9 MB but
/// every form is dropped as soon as it is interpreted, so only ONE is ever
/// live — the 301.7 MB is `32.7 + 256.0 + the decoded buffer`, and it closes
/// to within a megabyte. The peak was never token VOLUME, which is why the
/// fix is here and not in `ContentToken`'s layout: shrinking the token is a
/// breaking change to a published type that would have addressed the smaller
/// half of the wrong quantity.
///
/// # Why a projection and not a constant
///
/// The obvious estimate is `buf.len() / 5` — measured density across this
/// file is 5.05 bytes per token. It is also a trap, because density is a
/// property of the CONTENT, not of PDF: a vector-heavy stream of `m`/`l`/`c`
/// with short numeric operands runs about 5 bytes per token, while a stream
/// that is mostly long strings, or one `BI … EI` inline image, can run
/// hundreds. A fixed divisor tuned on a street map would over-reserve by
/// orders of magnitude on a scanned page — winning on the file it was
/// measured against and quietly costing everywhere else.
///
/// So the divisor is not fixed: it is **measured from the stream being
/// parsed**, continuously, and used to project the final count.
///
/// # The algorithm
///
/// 1. **Below [`Self::MIN_SAMPLE`] tokens, double.** A density taken from a
///    handful of tokens is noise. Doubling to 4,096 tokens wastes at most
///    256 KB, which is the price of not projecting from nothing.
/// 2. **At or above it, project**: `tokens_so_far × total_bytes ÷
///    bytes_consumed`, plus a margin, and reserve that exactly.
/// 3. **The margin GROWS each time a projection turns out low.** The first
///    projection adds ⅛; every later one adds ¼. That is the adaptive half:
///    a stream whose density is uniform is projected once and never
///    reallocated, and a stream that fooled the first projection is assumed
///    to be able to do it again.
/// 4. **Never grow by less than 25 %**, whatever the projection says, so the
///    amortised cost of `push` stays constant even if the projection is
///    pathological.
///
/// WHY THE MARGIN MATTERS MORE THAN IT LOOKS. A reallocation holds the
/// OLD buffer and the NEW one at the same time. Reallocating a 140 MB vector
/// therefore costs ~310 MB transiently — worse than the slack being removed.
/// So the projection is deliberately made EARLY, while the vector is still
/// 256 KB and a mistake is cheap, and deliberately biased HIGH. An estimator
/// that is exact on average but occasionally low at the end of a large parse
/// would be worse than the doubling it replaces.
#[derive(Debug, Default)]
struct TokenCapacity {
    /// How many times a projection has been made. Only the first is trusted
    /// with the narrow margin; see step 3.
    projections: u32,
}

impl TokenCapacity {
    /// Tokens to accumulate before a density is worth believing.
    const MIN_SAMPLE: usize = 4096;
    /// Floor for the first allocation.
    ///
    /// It is **4**, matching what `Vec` itself would have done, and the
    /// first draft's 64 is why this constant has a comment. 64 was chosen to
    /// "save a series of small allocations" — reasoning with nothing behind
    /// it — and the corpus leg of the harness priced it: across the 372
    /// synthetic fixtures, whose content streams are all small, reserved
    /// memory went **0.7 MB -> 1.6 MB**. The change fixed a 176 MB problem on
    /// one large file and made every small file worse, which is the exact
    /// shape of failure this Pass set out to avoid.
    ///
    /// At 4, a stream below `MIN_SAMPLE` tokens grows through the same
    /// sequence `Vec` would have used, so small streams are byte-for-byte
    /// unaffected by this whole mechanism and only large ones are projected.
    const MIN_CAPACITY: usize = 4;

    /// Called before each push. Does nothing at all unless the vector is
    /// exactly full, so the common case is one `len == capacity` comparison.
    ///
    /// * `consumed` — bytes of the content buffer already tokenized.
    /// * `total` — the buffer's full length.
    fn grow_if_full(&mut self, tokens: &mut Vec<ContentToken>, consumed: usize, total: usize) {
        if tokens.len() < tokens.capacity() {
            return;
        }
        let cap = tokens.capacity();
        let floor = cap.saturating_add(cap / 4).max(Self::MIN_CAPACITY);
        let target = if tokens.len() >= Self::MIN_SAMPLE && consumed > 0 && total > consumed {
            // `u128` because `tokens.len() * total` overflows `usize` on a
            // 32-bit target long before either factor is implausible, and a
            // wrapped projection would reserve a nonsense capacity.
            let projected = u128::from(tokens.len() as u64)
                .saturating_mul(u128::from(total as u64))
                / u128::from(consumed as u64);
            let divisor = if self.projections == 0 { 8 } else { 4 };
            let with_margin = projected.saturating_add(projected / divisor);
            self.projections = self.projections.saturating_add(1);
            usize::try_from(with_margin)
                .unwrap_or(usize::MAX)
                .max(floor)
        } else {
            cap.saturating_mul(2).max(Self::MIN_CAPACITY)
        };
        // `reserve_exact`, not `reserve`: `reserve` may round the request up
        // by its own growth policy, which is the behaviour being replaced.
        tokens.reserve_exact(target.saturating_sub(tokens.len()));
    }
}

/// Assemble one complete operand object starting from `first`,
/// consuming container contents from the lexer. Returns the object and
/// its full composite span.
fn assemble_operand(
    buf: &[u8],
    first: Token,
    lexer: &mut Lexer<'_>,
    depth: usize,
    syntax: &mut Syntax,
) -> Result<(Object, ByteSpan), ContentError> {
    if depth > MAX_OPERAND_DEPTH {
        return Err(ContentError::TooDeep(first.span.start));
    }
    let start = first.span.start;
    match first.kind {
        TokenKind::Integer(v) => Ok((Object::Integer(v), first.span)),
        TokenKind::Real(v) => Ok((Object::Real(v), first.span)),
        TokenKind::String(s) => Ok((Object::String(s), first.span)),
        TokenKind::Name(n) => Ok((Object::Name(Name(n)), first.span)),
        TokenKind::ArrayOpen => assemble_array(buf, start, lexer, depth, syntax),
        TokenKind::DictOpen => assemble_dict(buf, start, lexer, depth, syntax),
        // Braces (Type 4 function syntax) and stray closers are
        // malformed at operand position in a content stream.
        _ => Err(ContentError::BadOperand(start)),
    }
}

/// The rest of an array operand after its `[` at `start`.
fn assemble_array(
    buf: &[u8],
    start: usize,
    lexer: &mut Lexer<'_>,
    depth: usize,
    syntax: &mut Syntax,
) -> Result<(Object, ByteSpan), ContentError> {
    let mut items = Vec::new();
    loop {
        let Some(tok) = lexer.next_token()? else {
            return Err(ContentError::BadOperand(start));
        };
        match tok.kind {
            TokenKind::ArrayClose => {
                return Ok((
                    Object::Array(items),
                    ByteSpan::from_range(start..tok.span.end()),
                ));
            }
            TokenKind::Keyword => match tok.lexeme(buf) {
                Some(b"true") => items.push(Object::Boolean(true)),
                Some(b"false") => items.push(Object::Boolean(false)),
                Some(b"null") => items.push(Object::Null),
                // An operator keyword inside an array operand
                // is malformed (§7.8.2 grammar). Lenient reading
                // drops it and keeps the array, as other readers do
                // with `[(a) 0 Tc (b)] TJ`.
                _ if syntax.lenient => syntax.skipped += 1,
                _ => return Err(ContentError::BadOperand(tok.span.start)),
            },
            _ => {
                let (obj, _) = assemble_operand(buf, tok, lexer, depth + 1, syntax)?;
                items.push(obj);
            }
        }
    }
}

/// The rest of a dictionary operand after its `<<` at `start`.
fn assemble_dict(
    buf: &[u8],
    start: usize,
    lexer: &mut Lexer<'_>,
    depth: usize,
    syntax: &mut Syntax,
) -> Result<(Object, ByteSpan), ContentError> {
    let mut dict = Dict::new();
    loop {
        let Some(tok) = lexer.next_token()? else {
            return Err(ContentError::BadOperand(start));
        };
        match tok.kind {
            TokenKind::DictClose => {
                return Ok((
                    Object::Dict(dict),
                    ByteSpan::from_range(start..tok.span.end()),
                ));
            }
            TokenKind::Name(key) => {
                let Some(value_tok) = lexer.next_token()? else {
                    return Err(ContentError::BadOperand(start));
                };
                let value = match value_tok.kind {
                    TokenKind::Keyword => match value_tok.lexeme(buf) {
                        Some(b"true") => Object::Boolean(true),
                        Some(b"false") => Object::Boolean(false),
                        Some(b"null") => Object::Null,
                        _ => return Err(ContentError::BadOperand(value_tok.span.start)),
                    },
                    _ => assemble_operand(buf, value_tok, lexer, depth + 1, syntax)?.0,
                };
                dict.insert(Name(key), value);
            }
            _ => return Err(ContentError::BadOperand(tok.span.start)),
        }
    }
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

    fn parse(input: &[u8]) -> ContentStream {
        ContentStream::parse(input.to_vec()).unwrap()
    }

    #[test]
    fn parse_from_a_token_boundary_equals_a_whole_parse() {
        let whole: &[u8] = b"q 1 0 0 1 5 5 cm BI /W 1 /H 1 /BPC 8 /CS /G ID x EI Q
0 0 m 9 9 l S";
        let cut = 52;
        let prefix = parse(whole.get(..cut).unwrap()).tokens;
        let resumed = ContentStream::parse_from(whole.to_vec(), prefix, cut).unwrap();
        assert_eq!(resumed.tokens, parse(whole).tokens);
    }

    /// Collect (operator name, operand objects) pairs.
    fn ops(cs: &ContentStream) -> Vec<(Vec<u8>, Vec<Object>)> {
        cs.operations()
            .map(|op| {
                let name = op.operator_name(&cs.buf).unwrap_or(b"<inline>").to_vec();
                let operands = op
                    .operands
                    .iter()
                    .filter_map(|t| match &t.kind {
                        ContentTokenKind::Operand(o) => Some(o.clone()),
                        _ => None,
                    })
                    .collect();
                (name, operands)
            })
            .collect()
    }

    #[test]
    fn basic_operations_projection() {
        let cs = parse(b"q 1 0 0 1 72 712 cm BT /F1 12 Tf (Hello) Tj ET Q");
        let ops = ops(&cs);
        let names: Vec<&[u8]> = ops.iter().map(|(n, _)| n.as_slice()).collect();
        assert_eq!(
            names,
            vec![&b"q"[..], b"cm", b"BT", b"Tf", b"Tj", b"ET", b"Q"]
        );
        // cm has six numeric operands.
        assert_eq!(ops[1].1.len(), 6);
        // Tf: name + number.
        assert_eq!(ops[3].1[0], Object::Name(Name::from(b"F1")));
        // Tj: the string.
        assert_eq!(ops[4].1[0], Object::String(b"Hello".to_vec()));
    }

    #[test]
    fn tj_array_is_one_operand_with_full_span() {
        let buf: &[u8] = b"[(He)-20(llo)] TJ";
        let cs = parse(buf);
        let ops = ops(&cs);
        assert_eq!(ops[0].0, b"TJ");
        assert_eq!(ops[0].1.len(), 1, "the TJ array is ONE operand");
        // Lossless span: the operand token covers the whole array.
        let ContentTokenKind::Operand(_) = &cs.tokens[0].kind else {
            panic!("expected operand");
        };
        assert_eq!(cs.tokens[0].span.slice(buf).unwrap(), b"[(He)-20(llo)]");
    }

    #[test]
    fn dict_operand_for_marked_content() {
        let cs = parse(b"/OC << /Type /OCMD >> BDC EMC");
        let ops = ops(&cs);
        assert_eq!(ops[0].0, b"BDC");
        assert_eq!(ops[0].1.len(), 2);
        assert!(matches!(ops[0].1[1], Object::Dict(_)));
    }

    #[test]
    fn keywords_true_false_null_are_operands_not_operators() {
        let cs = parse(b"true false null gs");
        let ops = ops(&cs);
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].0, b"gs");
        assert_eq!(ops[0].1.len(), 3);
    }

    #[test]
    fn trailing_operands_without_operator_are_not_yielded() {
        // Malformed per §7.8.2; tolerated per module docs — tokens
        // stay recorded, projection just doesn't yield an operation.
        let cs = parse(b"q Q 1 2 3");
        assert_eq!(ops(&cs).len(), 2);
        assert_eq!(cs.tokens.len(), 5, "operand tokens preserved");
    }

    #[test]
    fn unknown_operator_is_a_token_not_an_error() {
        // Recognition is the interpreter's job (BX/EX, log-and-skip).
        let cs = parse(b"1 2 frobnicate");
        assert_eq!(ops(&cs)[0].0, b"frobnicate");
    }

    #[test]
    fn inline_image_unfiltered_computed_length() {
        // 2×2 grayscale 8bpc ⇒ exactly 4 data bytes — which happen to
        // spell "EI x" garbage-free; the COMPUTED path must not scan.
        // Data bytes deliberately contain "EI" to prove no scanning.
        let buf: &[u8] = b"BI /W 2 /H 2 /CS /G /BPC 8 ID \x45\x49\x00\xFF EI Q";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { params, data } = &cs.tokens[0].kind else {
            panic!("expected inline image, got {:?}", cs.tokens[0].kind);
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x45\x49\x00\xFF");
        // Keys and CS value normalized to full names.
        assert!(params.contains_key(b"Width"));
        assert_eq!(
            params
                .get(b"ColorSpace")
                .unwrap()
                .as_name()
                .unwrap()
                .as_bytes(),
            b"DeviceGray"
        );
        // The Q after EI still lexes.
        assert_eq!(ops(&cs).last().unwrap().0, b"Q");
        // The token's own span covers BI..EI for verbatim re-emission.
        assert!(cs.tokens[0].span.slice(buf).unwrap().starts_with(b"BI"));
        assert!(cs.tokens[0].span.slice(buf).unwrap().ends_with(b"EI"));
    }

    #[test]
    fn id_followed_by_crlf_consumes_both_bytes() {
        // §8.9.7 requires ONE white-space CHARACTER after `ID`, and
        // §7.2.2 makes "CR immediately followed by LF" exactly one EOL
        // marker — the same reading §7.3.8.1 gives the `stream`
        // keyword, and the framing real producers actually emit.
        //
        // Consuming only the CR leaves a stray LF at the head of the
        // image data. Measured on the veraPDF corpus (2026-07-30): four
        // inline DCT images failed with "codestream does not begin with
        // SOI" for precisely this reason, so this is a regression test
        // for a real corpus finding, not a hypothetical.
        let buf: &[u8] = b"BI /W 2 /H 2 /CS /G /BPC 8 ID\r\n\x01\x02\x03\x04 EI Q";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
            panic!("expected inline image, got {:?}", cs.tokens[0].kind);
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x01\x02\x03\x04");
    }

    #[test]
    fn id_followed_by_a_single_whitespace_consumes_exactly_one_byte() {
        // The other half of the rule: only a CR *immediately followed
        // by* LF is one marker. Every other single white-space
        // character consumes exactly one byte, so a first data byte
        // that happens to be 0x0A must not be swallowed.
        //
        // The lone-CR case is deliberately tested with a non-LF first
        // data byte, because `ID\r` + a 0x0A data byte is genuinely
        // ambiguous in the format itself — §7.2.2 resolves it in favour
        // of CRLF being one marker, which is exactly why §7.3.8.1
        // forbids CR alone after the `stream` keyword. There is no
        // reading that recovers that data byte, and pretending
        // otherwise would be a test asserting a fiction.
        for (eol, first) in [
            (&b"\r"[..], 0x01u8),
            (b"\n", 0x0A),
            (b" ", 0x0A),
            (b"\t", 0x0A),
        ] {
            let mut buf = b"BI /W 2 /H 2 /CS /G /BPC 8 ID".to_vec();
            buf.extend_from_slice(eol);
            buf.extend_from_slice(&[first, 0x02, 0x03, 0x04]);
            buf.extend_from_slice(b" EI Q");
            let cs = parse(&buf);
            let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
                panic!("expected inline image");
            };
            assert_eq!(
                data.slice(&buf).unwrap(),
                &[first, 0x02, 0x03, 0x04],
                "eol {eol:?} must consume exactly one byte"
            );
        }
    }

    #[test]
    fn inline_image_ascii_hex_self_terminates() {
        let buf: &[u8] = b"BI /W 1 /H 1 /CS /G /BPC 8 /F /AHx ID FF> EI";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { params, data } = &cs.tokens[0].kind else {
            panic!("expected inline image");
        };
        assert_eq!(data.slice(buf).unwrap(), b"FF>");
        assert_eq!(
            params.get(b"Filter").unwrap().as_name().unwrap().as_bytes(),
            b"ASCIIHexDecode"
        );
    }

    #[test]
    fn inline_image_filtered_falls_back_to_ei_scan() {
        // Fl-filtered data of unknown length: whitespace-delimited EI
        // scan (the documented non-spec heuristic).
        let buf: &[u8] = b"BI /W 1 /H 1 /CS /G /BPC 8 /F /Fl ID \x78\x9c\x63\x00\x00 EI";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
            panic!("expected inline image");
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x78\x9c\x63\x00\x00");
    }

    /// RunLengthDecode data containing ` EI ` ends at its EOD byte, not at
    /// the first `EI` (§7.4.5, §8.9.7). Catches the RL walk being dropped,
    /// which cut the arena `inline_ei` image short.
    #[test]
    fn inline_run_length_data_ends_at_its_eod_not_at_an_embedded_ei() {
        // Literal run of 4 (" EI "), repeat 0xAA x3, EOD.
        let buf: &[u8] = b"BI /W 7 /H 1 /CS /G /BPC 8 /F /RL ID \x03 EI \xFE\xAA\x80 EI Q";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
            panic!("expected inline image");
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x03 EI \xFE\xAA\x80");
        assert_eq!(ops(&cs).last().unwrap().0, b"Q");
    }

    /// RL data with no EOD before an `EI` falls back to the scan.
    #[test]
    fn inline_run_length_without_eod_falls_back_to_the_scan() {
        let buf: &[u8] = b"BI /W 2 /H 1 /CS /G /BPC 8 /F /RL ID \x01\x10\x20 EI Q";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
            panic!("expected inline image");
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x01\x10\x20");
    }

    /// PDF 2.0 `/L` gives the data length exactly (§8.9.7), so `EI` inside
    /// Flate data is not taken as the end, and `EI` may follow with no
    /// white-space. `/L` wins over `/Length` (errata #3). Catches the key
    /// being ignored.
    #[test]
    fn inline_ei_abutting_filtered_data_still_ends_the_image() {
        // No white-space before `EI`, and binary bytes that spell `EI`
        // earlier, followed by more binary data.
        let buf = b"BI /W 8 /H 1 /BPC 1 /IM true /F /CCF ID \x01EI\x02\xff\x80@EI\nQ 0 g\n";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
            panic!("expected an inline image");
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x01EI\x02\xff\x80@");
        assert_eq!(cs.tokens.len(), 4);
    }

    #[test]
    fn inline_l_key_bounds_the_data() {
        let buf: &[u8] = b"BI /W 1 /H 1 /CS /G /BPC 8 /F /Fl /Length 2 /L 6 ID \x78 EI \x9cEI Q";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
            panic!("expected inline image");
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x78 EI \x9c");
        assert_eq!(ops(&cs).last().unwrap().0, b"Q");
    }

    /// A `/L` that does not land on `EI` is not trusted; the scan decides.
    #[test]
    fn inline_l_key_that_misses_ei_falls_back() {
        let buf: &[u8] = b"BI /W 1 /H 1 /CS /G /BPC 8 /F /Fl /L 2 ID \x78\x9c\x63\x00 EI Q";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { data, .. } = &cs.tokens[0].kind else {
            panic!("expected inline image");
        };
        assert_eq!(data.slice(buf).unwrap(), b"\x78\x9c\x63\x00");
    }

    #[test]
    fn inline_image_interpolate_vs_indexed_disambiguation() {
        // /I in KEY position = Interpolate; /I in ColorSpace VALUE
        // position (inside the Indexed array) = Indexed.
        let buf: &[u8] = b"BI /W 1 /H 1 /BPC 8 /I true /CS [/I /RGB 0 <000000>] ID \x00 EI";
        let cs = parse(buf);
        let ContentTokenKind::InlineImage { params, .. } = &cs.tokens[0].kind else {
            panic!("expected inline image");
        };
        assert_eq!(params.get(b"Interpolate").unwrap(), &Object::Boolean(true));
        let Object::Array(cs_arr) = params.get(b"ColorSpace").unwrap() else {
            panic!("Indexed array expected");
        };
        assert_eq!(cs_arr[0].as_name().unwrap().as_bytes(), b"Indexed");
        assert_eq!(cs_arr[1].as_name().unwrap().as_bytes(), b"DeviceRGB");
    }

    #[test]
    fn unterminated_inline_image_is_error() {
        let e =
            ContentStream::parse(b"BI /W 9 /H 9 /CS /G /BPC 8 ID \x00\x01".to_vec()).unwrap_err();
        assert!(matches!(e, ContentError::UnterminatedInlineImage(_)));
    }

    #[test]
    fn reference_syntax_in_content_is_just_an_unknown_operator() {
        // §7.8.2 bans indirect references; `1 0 R` lexes as two
        // operands + operator R, which the interpreter will reject.
        let cs = parse(b"1 0 R");
        let ops = ops(&cs);
        assert_eq!(ops[0].0, b"R");
        assert_eq!(ops[0].1.len(), 2);
    }

    #[test]
    fn spans_recover_exact_source_for_every_token() {
        let buf: &[u8] = b"q 0.5 0 0 0.5 0 0 cm /Im1 Do Q";
        let cs = parse(buf);
        // Reconstructing the stream from token spans + inter-token
        // whitespace is the round-trip foundation; here just verify
        // each token's span slices cleanly and in order.
        let mut last_end = 0;
        for t in &cs.tokens {
            assert!(t.span.start >= last_end);
            assert!(t.span.slice(buf).is_some());
            last_end = t.span.end();
        }
    }
}
