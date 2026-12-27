//! The codec identity and what a decode returns: samples, colour model, notes.

/// Which terminal image codec a `/Filter` chain ends in.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
#[non_exhaustive]
pub enum Codec {
    /// `DCTDecode` / `DCT` (§7.4.8) — JPEG, ITU-T T.81.
    Dct,
    /// `CCITTFaxDecode` / `CCF` (§7.4.6) — Group 3/4 fax, T.4/T.6.
    Ccitt,
    /// `JBIG2Decode` (§7.4.7) — ITU-T T.88.
    Jbig2,
    /// `JPXDecode` (§7.4.9) — JPEG 2000, ITU-T T.800.
    Jpx,
    /// `JXLDecode` — JPEG XL, ISO/IEC 18181. **Not in ISO 32000**: the
    /// de-facto name PDFium and PdfCraft read. Every image sets
    /// [`CodecNotes::jxl_nonstandard`].
    Jxl,
}

impl Codec {
    /// The canonical (unabbreviated) filter name, for diagnostics.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dct => "DCTDecode",
            Self::Ccitt => "CCITTFaxDecode",
            Self::Jbig2 => "JBIG2Decode",
            Self::Jpx => "JPXDecode",
            Self::Jxl => "JXLDecode",
        }
    }

    /// Does the codestream carry its own colour space, bit depth and
    /// alpha, so that Table 89's `JPXDecode` rules apply: `/ColorSpace`
    /// optional (the dictionary wins when present), `/BitsPerComponent`
    /// ignored, `/Decode` ignored unless `/ImageMask`. True for `Jpx`
    /// and for the non-standard `Jxl`, which readers treat the same way.
    #[must_use]
    pub const fn is_self_describing(self) -> bool {
        matches!(self, Self::Jpx | Self::Jxl)
    }

    /// May this codec appear in an **inline image** (`BI`/`ID`/`EI`)?
    ///
    /// §8.9.7 restricts inline-image filters, and §7.4.7 states the
    /// JBIG2 case outright: JBIG2-encoded data may not be used in an
    /// inline image. JPXDecode is likewise excluded from Table 94's
    /// abbreviation set and from the inline-image filter list. `DCT`
    /// and `CCF` *are* legal inline abbreviations (Table 94), so both
    /// route through the ordinary path.
    #[must_use]
    pub const fn allowed_inline(self) -> bool {
        match self {
            Self::Dct | Self::Ccitt => true,
            Self::Jbig2 | Self::Jpx | Self::Jxl => false,
        }
    }

    /// Recognize a `/Filter` name, full or Table 94 abbreviation.
    pub(crate) const fn from_name(name: &[u8]) -> Option<Self> {
        match name {
            b"DCTDecode" | b"DCT" => Some(Self::Dct),
            b"CCITTFaxDecode" | b"CCF" => Some(Self::Ccitt),
            b"JBIG2Decode" => Some(Self::Jbig2),
            b"JPXDecode" => Some(Self::Jpx),
            b"JXLDecode" => Some(Self::Jxl),
            _ => None,
        }
    }
}

/// The colour model of [`CodedImage::samples`], as the **codec**
/// declares it — *not* a PDF colour space.
///
/// Mapping this onto `/ColorSpace` is `pdfcer-render`'s job (rule R26).
/// The distinction matters because a JPEG's component meaning comes
/// from its own APP14 marker under Table 13's precedence rules, which
/// can disagree with the image dictionary, and because for JPX the
/// codestream outranks the dictionary outright (Table 89).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum CodecColorModel {
    /// One component per sample.
    Gray,
    /// Three components, already transformed to RGB by the codec —
    /// Table 13's `ColorTransform 1` for a 3-component image (the
    /// default when no Adobe marker and no `/DecodeParms` entry say
    /// otherwise).
    Rgb,
    /// Three components delivered **untransformed** — Table 13's
    /// `ColorTransform 0`. Per §7.4.8 this does not mean "no colour
    /// space": it means the codestream's components already *are* the
    /// `/ColorSpace` components, so the caller interprets them through
    /// `/ColorSpace` directly.
    Untransformed3,
    /// Four components in CMYK order, **raw**: no `/Decode` applied and
    /// no "Adobe inversion" applied — there is none to apply (decision
    /// 006, rule R29: the four-engine consensus is never-invert, and
    /// `/Decode` is the sole polarity control, applied downstream by
    /// `pdfcer-render`). For YCCK storage the mandated §13.1 inverse
    /// already recovered true ink; for raw-CMYK storage with no
    /// `/Decode` the residual ambiguity is counted by name
    /// ([`CodecNotes::cmyk_polarity_unverifiable`], rule R30).
    Cmyk,
    /// Bit depth 1, one component — where `CCITTFaxDecode` and
    /// `JBIG2Decode` land (§8.9.5 Table 89: both "shall always deliver
    /// 1-bit samples"). The samples are in the **normal PDF convention**
    /// for bilevel data, `0 = black`, which Table 11's `BlackIs1`
    /// description states from the other side. Each adapter has already
    /// translated its codec's native polarity into that convention:
    /// CCITT via `/BlackIs1` → `invert_black`, JBIG2 by the
    /// unconditional inverse of T.88's `1 = black`.
    Bilevel,
    /// **No terminal codec ran.** The stream went through byte-stream
    /// filters only, so the samples are exactly the layout §8.9.3
    /// describes and only the image dictionary describes them. The
    /// geometry fields of [`CodedImage`] are then dictionary echoes,
    /// never independent declarations.
    Unspecified,
    /// The codestream declared a component count pdfcer has no PDF
    /// mapping for. Never rendered; counted by name (rule R27).
    Unknown {
        /// Components per sample as declared by the codestream.
        components: u8,
    },
}

/// Per-image honesty counters produced by the codec layer
/// (decision 005 §6.4; the same disclosure discipline as rule R20).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodecNotes {
    /// The codestream's geometry disagreed with the image dictionary
    /// (`/Width`, `/Height`, `/BitsPerComponent`, or the component
    /// count implied by `/ColorSpace`). For JPX the codestream *wins*
    /// by Table 89; for DCT a mismatch is a producer bug. Counted
    /// either way, never silent.
    pub geometry_mismatch: bool,
    /// This is a 4-component DCT image whose effective `ColorTransform`
    /// is 1 or 2 (YCCK/YUVK storage) — the **benign census** half of
    /// decision 006 §4.4's split. The mandated YCCK→CMYK inverse ran
    /// (TN #5116 §13.1; it recovers true ink directly), the samples
    /// carry no residual polarity ambiguity, and pdfcer's output
    /// pixel-matches pdfium on every such file in the corpus (9 as of
    /// 2026-07-31 — the earlier "zero exist" claim here was wrong
    /// twice over; see 005's addenda). A pure volume counter: no
    /// warning is warranted (rule R30 covers the shape that does
    /// warrant one, below).
    pub cmyk_image: bool,
    /// This is a 4-component DCT image with effective `ColorTransform`
    /// **0** (raw CMYK storage) and **no `/Decode` array** — the one
    /// shape where the undocumented Photoshop inverted-storage
    /// convention can still produce a photographic negative, because
    /// neither the codestream nor the dictionary disambiguates the
    /// polarity (decision 006 §5.3/§5.4, rule **R30**). Reported,
    /// never repaired: all four reference engines render this shape
    /// un-inverted and share the gap; pdfcer's differentiator is that
    /// it names it. Zero exist in the conformance corpus (the 9
    /// four-component files are all transform 2).
    pub cmyk_polarity_unverifiable: bool,
    /// This JPX image's `/SMaskInData` is **2**: Table 89's "the
    /// image's data stream includes colour channels that have been
    /// **preblended with a background**; the image data also includes an
    /// opacity channel", for which a reader "may create a soft-mask
    /// image **with a `Matte` entry**".
    ///
    /// Recognized and deferred, never approximated (see [`jpx`](crate::jpx)). The
    /// colour samples are returned exactly as stored — i.e. already
    /// composited over that backdrop, which is a recognizable picture
    /// rather than a grey box — and the opacity channel is *not*
    /// exposed, because using it without un-premultiplying would
    /// double-darken every partially transparent pixel. Un-premultiplying
    /// needs the `Matte` backdrop colour and clause 11's transparency
    /// model, which decision 005 §7 assigns to `ROADMAP.md` Pass 1.1
    /// item 6.3.
    pub jpx_smask_in_data_preblended: bool,
    /// A JP2 **palette** was left unresolved because the image dictionary
    /// carries its own `/Indexed` colour space (§8.9 Table 89).
    ///
    /// # Why this is worth a field rather than being silent
    ///
    /// Two lookup tables describe the same image — the codestream's
    /// `pclr`/`cmap` boxes and the PDF's `/Indexed` array — and **exactly
    /// one of them may be applied**. Applying both maps a colour value
    /// through a palette a second time and paints whatever entry that
    /// index happens to hit, or black when it hits nothing.
    ///
    /// So this records which authority won, and it is not a shortfall:
    /// Table 89 makes the dictionary's space the answer whenever it is
    /// present. It is disclosed because the decision is **invisible in the
    /// output** — a correct render and a double-resolved one are both just
    /// coloured pixels, and the difference only shows up as the wrong
    /// colour, which nothing downstream can detect.
    pub jpx_palette_left_to_pdf: bool,
    /// The image used the non-standard `/JXLDecode` filter (JPEG XL). It
    /// decoded, but a conforming PDF reader need not display it, so the
    /// shells disclose it; preflight flags it.
    pub jxl_nonstandard: bool,
    /// LZW framing anomalies seen in the byte-stream prefix of the
    /// chain (see [`FilterNotes::lzw_framing_anomalies`](pdfcer_model::filters::FilterNotes::lzw_framing_anomalies)).
    pub lzw_framing_anomalies: usize,
}

/// A decoded image as the **codec** describes it — before any PDF-level
/// interpretation.
///
/// Nothing here has had `/Decode` applied, and nothing here has been
/// colour-converted beyond the codec's own mandated transform
/// (rule R26). That is `pdfcer-render`'s job.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodedImage {
    /// Interleaved samples, row-major, row 0 at the top, packed per
    /// [`bits_per_component`](CodedImage::bits_per_component) with rows
    /// padded to a byte boundary (§8.9.3) — the same layout the
    /// byte-stream filters produce, so `pdfcer-render`'s existing
    /// unpacking path is unchanged.
    pub samples: Vec<u8>,
    /// Which codec produced `samples`, or `None` when the chain was
    /// byte-stream filters only. When `None`, every geometry field
    /// below is an echo of the image dictionary and carries no
    /// independent authority.
    pub codec: Option<Codec>,
    /// Width in samples **as the codestream declares it**. May disagree
    /// with `/Width`; the caller decides which wins and
    /// [`CodecNotes::geometry_mismatch`] records the divergence.
    pub width: u32,
    /// Height in samples as the codestream declares it.
    pub height: u32,
    /// Components per sample as the codestream declares it. `0` means
    /// "not declared by any codec" (see [`CodedImage::codec`]).
    pub components: u8,
    /// Bit depth as the codestream declares it. For DCT this is always
    /// 8 (§7.4.8: "each component value shall occupy a byte", and
    /// Table 89's "shall always deliver 8-bit samples"). For JPX it
    /// will be authoritative and `/BitsPerComponent` ignored (Table 89).
    pub bits_per_component: u8,
    /// The colour model the samples are actually in.
    pub color_model: CodecColorModel,
    /// An ICC profile carried inside the codestream, if any (JPEG APP2
    /// / JPX `Icc`). Reconciled against `/ColorSpace` by the caller;
    /// never applied here.
    pub icc_profile: Option<Vec<u8>>,
    /// Alpha carried **inside** the codestream, one 8-bit sample per
    /// pixel in the same row-major order as
    /// [`samples`](CodedImage::samples).
    ///
    /// JPX is the only codec that produces this, and `/SMaskInData`
    /// (Table 89) is what decides whether it is populated: **0 — the
    /// default — means "encoded soft-mask image information shall be
    /// ignored"**, so the common case is `None` even for a codestream
    /// that does carry an opacity channel. `1` fills it in. `2` leaves
    /// it `None` and sets
    /// [`CodecNotes::jpx_smask_in_data_preblended`], because that value
    /// means the colour channels were preblended with a backdrop and
    /// reconstructing them needs clause 11's `Matte` machinery (see
    /// [`jpx`](crate::jpx)).
    ///
    /// The opacity channel is **always** removed from `samples`
    /// regardless — it is not a colour component, and leaving it
    /// interleaved would shift every colour one position to the right.
    pub embedded_alpha: Option<Vec<u8>>,
    /// Per-image honesty counters.
    pub notes: CodecNotes,
}
