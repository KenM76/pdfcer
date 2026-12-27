//! The error type of every image decode.

use super::*;

/// Why an image stream could not be turned into samples.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ImageCodecError {
    /// A byte-stream filter in the chain's prefix failed.
    #[error(transparent)]
    Filter(#[from] FilterError),
    /// The codec itself is recognized but not implemented in this
    /// build. Should be **zero** once Pass 2.3 lands; the variant is
    /// kept afterwards so a regression stays visible.
    #[error("{} images are not supported in this build", .codec.name())]
    Unsupported {
        /// Which codec.
        codec: Codec,
    },
    /// A specific codec **sub-feature** is unimplemented (rule R27).
    /// `feature` is a stable diagnostic key such as `"DCT/arithmetic"`
    /// or `"DCT/12-bit"`, suitable for counting by name.
    #[error("unsupported codec feature: {feature}")]
    FeatureUnsupported {
        /// Stable, greppable feature key.
        feature: &'static str,
    },
    /// The codestream is malformed or truncated.
    #[error("corrupt {} data: {detail}", .codec.name())]
    Corrupt {
        /// Which codec reported it.
        codec: Codec,
        /// Human-readable detail from the underlying decoder.
        detail: String,
    },
    /// The codestream declares more geometry than its own bytes could
    /// encode (decision 227): any conforming encoding of `declared` takes
    /// at least `min_bytes`, and the codec was handed `have_bytes`. Refused
    /// before anything is sized from the declared geometry.
    /// [`ImageCodecError::refusal_key`] names the codec's bound.
    #[error(
        "{} data declares {declared} but is {have_bytes} bytes; encoding that takes at \
         least {min_bytes} bytes",
        .codec.name()
    )]
    DeclaredGeometryExceedsData {
        /// Which codec's bound refused it.
        codec: Codec,
        /// The geometry the codestream or its parameters declared.
        declared: DeclaredGeometry,
        /// Fewest bytes any conforming encoding of `declared` takes.
        min_bytes: u64,
        /// Bytes the codec was given.
        have_bytes: u64,
    },
    /// An image with no terminal codec declares more sample bytes than
    /// its stream could decode to (decision 227): `expected_bytes` is
    /// `h * ceil(w * nc * bpc / 8)`, and `max_bytes` is `have_bytes` times
    /// each filter's largest expansion (Flate 1032, RunLength 64, ASCII85
    /// 4, ASCIIHex 1/2). Refused before anything is sized from the
    /// geometry. A chain containing LZW or Brotli is never refused this way.
    #[error(
        "image declares {expected_bytes} sample bytes but its {have_bytes}-byte stream decodes to at most {max_bytes}"
    )]
    DeclaredSizeExceedsStream {
        /// `h * ceil(w * nc * bpc / 8)` from the image dictionary.
        expected_bytes: u64,
        /// Most bytes the stream's filters could produce.
        max_bytes: u64,
        /// Bytes in the stream.
        have_bytes: u64,
    },
    /// The allocator refused a buffer the image needed. The image is
    /// within pdfcer's ceilings; the machine lacks the memory (decision
    /// 226). Never an abort, because on wasm32 an abort traps the module.
    #[error("not enough memory to decode the image ({bytes} bytes needed)")]
    AllocationFailed {
        /// Size of the refused allocation.
        bytes: u64,
    },
    /// The image crosses the caller's [`DecodeOptions::limits`] (decision
    /// 227): the decode would need `needed` against `allowed`, in the
    /// limit's [`SizeLimit::unit`]. Refused before any filter runs.
    #[error(
        "image needs {needed} {} against an allowed {allowed} ({})",
        .limit.unit(),
        .limit.refusal_key()
    )]
    LimitExceeded {
        /// Which limit refused it.
        limit: SizeLimit,
        /// What the image needs.
        needed: u64,
        /// What the limit allows.
        allowed: u64,
    },
    /// The codec is forbidden inside an inline image (§7.4.7, §8.9.7).
    #[error("{} data may not appear in an inline image", .codec.name())]
    NotAllowedInline {
        /// Which codec.
        codec: Codec,
    },
    /// `/BrotliDecode` appeared in an **inline image's** filter chain, which
    /// EXTN-BROTLI-1 §5.2 forbids outright.
    ///
    /// Distinct from [`ImageCodecError::NotAllowedInline`] deliberately: that
    /// one names a terminal **codec** the inline form does not admit, while
    /// this is a **byte-stream filter** that is legal everywhere else a
    /// stream is legal. Collapsing the two would report "codec not allowed
    /// inline" about something that is not a codec, and an operator chasing
    /// that message would look in the wrong half of the file.
    #[error(
        "/BrotliDecode may not appear in an inline image (EXTN-BROTLI-1 \u{a7}5.2); \
         it is legal in any other stream"
    )]
    BrotliNotAllowedInline,
    /// Two or more terminal codecs in one `/Filter` chain, or a codec
    /// followed by further filters. Neither is meaningful: a codec
    /// consumes a codestream and produces samples, so nothing can be
    /// chained after it.
    #[error("/Filter chain has an image codec that is not the final filter")]
    CodecNotTerminal,
    /// The caller's cancel poll answered `true` mid-decode
    /// ([`decode_image_view_cancellable`]). A cancel inside the filter
    /// prefix arrives as [`ImageCodecError::Filter`] carrying
    /// [`FilterError::Cancelled`] instead; callers treat both alike.
    #[error("image decode cancelled by the caller")]
    Cancelled,
}
