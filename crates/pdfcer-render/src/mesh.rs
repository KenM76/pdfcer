//! # Mesh shadings — `ShadingType` 4, 5, 6 and 7 (ISO 32000-1 §8.7.4.5.5–.8)
//!
//! The four shading types whose geometry lives in a **stream** rather than
//! in a dictionary. Everything in this file is sourced label-by-label from
//! the PDF-spec RAG file
//! `D:\Dev\Rag-Specialized\PDF_Spec\iso32000\iso32000__s__8.7.4.5__mesh.md`
//! (labels `MSH1`–`MSH36`, `MSH-A1`–`MSH-A5`, `MSH-N1`–`MSH-N5`). Each
//! function names the labels it implements so a future reader can check the
//! code against the clause without re-deriving anything, and so a claim
//! that is **pdfcer's own** rather than the standard's is visibly marked.
//!
//! ## Why this is a separate module from [`crate::shading`]
//!
//! Not tidiness — the two families are rendered by **opposite** algorithms,
//! and mixing them in one file invites the wrong one being reached for.
//!
//! * The analytic types (1/2/3) are **inverse-mapped**: walk destination
//!   pixels, map each back into the shading's target space, solve for a
//!   parametric `t`, look the colour up in a pre-sampled ramp. There is a
//!   closed form for `t` at every point, so the pixel loop is the whole
//!   algorithm.
//! * A mesh has **no closed form**. Its colour is defined only *on* a set
//!   of triangles or patches, by interpolation between vertices. So it is
//!   **forward-rasterised**: decode the stream into geometry in target
//!   space, map that geometry into device space, and scan-convert it.
//!
//! [`crate::shading::Shading`] still owns the dictionary half — colour
//! space, `/Function`, `/BBox`, `/Background`, the paint route — because
//! Table 78 governs those identically for all seven types (`MSH-N1`:
//! measured zero mentions of `/Background`, `/BBox`, `/AntiAlias`,
//! `/Extend` or smoothness across §8.7.4.5.5–.8, which is a *positive*
//! result — the general rules apply unmodified).
//!
//! ## The data flow, end to end
//!
//! ```text
//!   shading stream bytes  (already through /Filter — MSH1: types 4-7
//!                          "shall be represented as streams")
//!            |
//!            v
//!   BitReader        MSH3: MSB-first, big-endian within each field,
//!            |             fields in the stated order, no straddling
//!            v
//!   raw integers     BitsPerCoordinate / BitsPerComponent / BitsPerFlag
//!            |
//!            v
//!   /Decode          MSH11: y = Dmin + x·(Dmax − Dmin)/(2ⁿ − 1), with a
//!            |             DIFFERENT n for coordinates and components
//!            v
//!   target-space geometry + per-vertex colour
//!            |            (Rgb when the file gives n components;
//!            |             a parametric t when /Function is present —
//!            |             MSH14, and the t is NOT resolved here)
//!            v
//!   Mesh { data: Triangles | Patches }        <- what this module stores
//!            |
//!            v  paint time, device transform known
//!   subdivision (patches only, MSH-A3) -> triangles
//!            |
//!            v
//!   scan conversion with barycentric interpolation -> pixels
//! ```
//!
//! ## Three traps this module is shaped to avoid, all from the RAG's §9
//!
//! 1. **One evaluator, not two.** A Coons patch (type 6) *is* a
//!    tensor-product patch (type 7) whose four internal control points are
//!    derived from its boundary (`MSH30`). So [`Patch`] always holds
//!    **sixteen** points and a type 6 patch is converted on the way in.
//!    Writing a separate Coons evaluator would be a second rendering path
//!    for the same content, which project rule 4's 2026-08-13 narrowing
//!    identifies as a bug class in its own right.
//! 2. **The corner-colour walk-around order** (`MSH24`, `MSH29`). Colours
//!    are given in the order the *control points* walk the boundary —
//!    `(0,0)`, `(0,1)`, `(1,1)`, `(1,0)` — **not** in raster order. Getting
//!    it wrong transposes the patch's colours across one diagonal, which
//!    renders, looks plausible, and is wrong.
//! 3. **`/Function` changes the record size** (`MSH14`). With it, each
//!    vertex or corner carries exactly **one** `BitsPerComponent`-wide
//!    field no matter how many components the colour space has. Sizing the
//!    record from the colour space while `/Function` is present
//!    desynchronises every record after the first, which reads as a corrupt
//!    file rather than as a parse bug.
//!
//! ## What is deliberately NOT done here, and where it is disclosed
//!
//! THIS SECTION LISTED THREE THINGS AND `Pass 137.1` DELIVERED TWO OF
//! THEM. The old text is kept legible rather than silently replaced, because
//! *what it said* is part of why the defect survived as long as it did — a
//! reader who checked this list came away believing the gap was known and
//! tracked, when in fact nothing was tracking it and the operator found it by
//! looking at a page.
//!
//! ~~"**No native-ink (colorant) route.** A mesh resolves its colour to sRGB
//! at parse time (or through the ramp at paint time), so by the time a pixel
//! exists there are no authored colorants left to composite… Making the mesh
//! path native is the mesh half of `Pass 97.1k`."~~ — **DONE**, `Pass 137.1`.
//! [`Shade::Ink`] carries the authored colorants alongside the converted
//! value, [`MeshColorants`] says once and for all whether a mesh has any, and
//! [`paint_cmyk`] composites them into the buffer directly. The premise of
//! the old sentence was right; the implied conclusion — that there was
//! nothing to be done short of a rework — was not. The answer was a
//! **carrier**, not a wider gate.
//!
//! ~~"**No overprint.** Same cause as above and the same disclosure."~~ —
//! **DONE, and it came for free**, which is the part worth noticing.
//! [`paint_cmyk`] takes `rules` because every ink source in this crate does,
//! so a `Separation`/`DeviceN` mesh under `/OP true` gets §11.7.4.3's
//! composite by the same route a path does. Nothing in this module reasons
//! about Table 149; it hands values to the buffer, which already did.
//!
//! * **No anti-aliasing of the mesh outline.** `/AntiAlias` is a hint
//!   (Table 78) and defaults to false; pixel centres decide coverage.
//!   Interior edges between adjacent triangles are seamless regardless
//!   (see `paint::fill_triangle`); it is only the *outer* silhouette that is
//!   hard-edged. **Still true.**
//!
//! What still bridges, so this list stays honest: a mesh whose colour
//! space is **additive** ([`MeshColorants::None`]), and a **parametric** mesh
//! whose ramp carries no colorants. Neither has authored ink to preserve, so
//! the conversion is the honest route rather than a shortfall — and both are
//! still counted in `cmyk_bridged_pixels`.
//!
//! ## The ambiguities this module had to take a position on
//!
//! * **`MSH-A1` — patch-record byte alignment.** §8.7.4.5.5's padding rule
//!   is scoped to *"each set of **vertex** data"*, and a patch has no
//!   vertices; §8.7.4.5.7/.8 defer to it without saying what the padded
//!   unit becomes. Two readings survive the text and **ISO 32000-2 does not
//!   resolve it** (RAG delta `D3`: the sentence is word-for-word
//!   identical). Under the project's standing "a spec ambiguity becomes a
//!   setting" rule this is
//!   [`pdfcer_function::mesh_shading::MeshPatchPadding`], defaulting to
//!   `PerRecord` — the only reading under which the deferral has any
//!   content. It is observable **only** when
//!   `BitsPerFlag + k·BitsPerCoordinate + m·BitsPerComponent` is not a
//!   multiple of 8, which the common real-world combination
//!   (`8`/`16`/`8`, and the `8`/`32`/`8` this project has measured) never
//!   is.
//! * **`MSH-A2` — the interpolation function for types 4/5 is explicitly
//!   left open** ("may be linear or nonlinear"). pdfcer interpolates
//!   linearly in barycentric coordinates, which is what "Gouraud" names and
//!   what every renderer does; the standard permits it and does not require
//!   it.
//! * **`MSH-A3` — nothing states a subdivision density for a patch**, and
//!   `/SM` bounds *colour* error rather than geometric deviation. pdfcer
//!   picks the density from the patch's **device-space size** (see
//!   [`subdivision_for`]), so the approximation is bounded in the units a
//!   viewer actually perceives rather than in patch-parameter units. This
//!   is deliberately **not** a setting: a knob whose right value is a
//!   function of zoom is a knob the operator cannot set correctly.
//! * **`MSH-A4` — an `Indexed` mesh colour space.** The mesh clauses do not
//!   repeat types 1/2/3's blanket exclusion of `Indexed`; a literal read
//!   permits one, in which interpolation would happen **on palette
//!   indices** and produce palette-order rainbows. pdfcer refuses it with a
//!   named disclosure rather than rendering something nobody intended.
//! * **`MSH-N2` — only type 4 states an error condition.** For a truncated
//!   final record, a type-5 stream that is not a whole number of rows, or a
//!   first patch whose flag is nonzero, the standard is silent. pdfcer
//!   paints the complete records it got, discards the partial tail, and
//!   **discloses the discard** (`mesh_truncated`); a nonzero flag on the
//!   *first* patch is unrecoverable and is the one case that refuses
//!   (`mesh_unusable`).

use pdfcer_function::mesh_shading::MeshPatchPadding;

use crate::color::{ColorDiagnostics, ColorSpace};
use crate::limits_reached::Limit;
pub(crate) use bits::CoordShift;
use bits::{BitReader, decode_field, decode_shifted};
#[cfg(feature = "gpu")]
pub(crate) use paint::bary;
use paint::{Scratch, rasterise};
pub(crate) use paint::{map, paint, paint_cmyk};
use params::{Params, ShadeContext, params_for};
pub use patch::Patch;
use patch::parse_patches;
pub(crate) use patch::subdivision_for;
use shade::MAX_SPOTS;
pub use shade::Shade;
pub use triangles::{Iter as TriangleIter, Triangle, TriangleList};
use type4::parse_type4;

mod bits;
mod lattice;
mod native;
mod paint;
mod params;
mod patch;
pub(crate) mod reduced;
mod shade;
mod triangles;
mod type4;
pub(crate) mod walk;

/// Ceiling on triangles emitted for one mesh at one paint.
///
/// Separate from the record cap because subdivision multiplies: a modest
/// patch count at a high zoom is where the product runs away, and the
/// record ceiling cannot see the zoom.
pub(crate) const MAX_TRIANGLES: usize = 4_000_000;

/// How far, in device pixels, a triangle's edge is pushed outward before
/// the coverage test - pdfcer's own choice, and the fix for a defect that is
/// worth naming because it looks like something else.
///
/// # The defect
///
/// Adjacent primitives in a mesh share an edge in the SURFACE but not in
/// the approximation: two patches flatten their common boundary
/// independently, at densities chosen independently from their own device
/// sizes, so the two polylines agree to within the flattening error rather
/// than exactly. That leaves slivers a fraction of a pixel wide between
/// primitives that are mathematically adjacent, and a pixel centre landing
/// in one is painted by NEITHER neighbour.
///
/// Measured on the print-conformance suite's type 7 mesh before this
/// existed: **one** unpainted pixel in a 60x60 cell. What made it worth
/// chasing rather than tolerating is what showed through it - the suite
/// draws its failure marker UNDERNEATH the shading, so a one-pixel hole
/// renders as a black speck on a cyan field. A crack in a gradient does not
/// read as a crack; it reads as a stray mark in the artwork.
///
/// # Why a margin rather than a seam-free tessellation
///
/// A globally consistent tessellation would mean one subdivision density
/// for the whole mesh, chosen from its largest patch - which multiplies the
/// triangle count by the ratio of the largest patch to the smallest, for
/// meshes (like the suite's) where that ratio is large. The margin costs
/// three edge lengths per triangle.
///
/// # What it costs, and the cost the first draft paid by accident
///
/// The margin is applied **only to pixels nothing has painted yet**. That
/// restriction is not caution; it is the difference between fixing a defect
/// and trading it for a subtler one.
///
/// The first draft dilated unconditionally, and on the suite's own type 7
/// mesh it closed the crack and moved the cell's correlation against its
/// printed reference image the WRONG way - 0.9485 to 0.9347. The reason is
/// that primitives are painted in stream order, so an unconditional
/// dilation lets every primitive overwrite up to `CRACK_MARGIN_PX` of its
/// predecessor: every interior colour boundary in the mesh shifts a third
/// of a pixel in the direction of the stream. On a mesh whose adjacent
/// patches carry near-identical colours that is invisible; on one carrying
/// hard-edged artwork it is a systematic edge bias, and it is exactly the
/// kind of plausible-looking wrongness a crack fix should not introduce.
///
/// Restricted to unpainted pixels, the margin can only ever ADD coverage
/// where there is none: an interior edge keeps whichever primitive's exact
/// test claimed it, and a sliver between two primitives gets the colour of
/// whichever reached it first - a colour both of them carry along that
/// shared edge anyway.
///
/// The mesh's OUTER silhouette still grows by this much, because no test
/// can tell an outer edge from a shared one. 0.35 px is under half a pixel,
/// so a silhouette gains at most one pixel of fringe, and only where the
/// true edge already passes within a third of a pixel of a sample centre.
const CRACK_MARGIN_PX: f32 = 0.35;

/// Where a mesh's ink comes from, or that it has none.
///
/// # Why this is a field on [`Mesh`] and not recomputed at paint time
///
/// Deciding it once, at parse, is what makes it **all-or-nothing** — the
/// same discipline [`ColorRamp`](crate::shading::ColorRamp) applies to its own colorant samples, and
/// for the same reason: a mesh that yielded ink for some vertices and not
/// others would composite part of its area natively and part through the
/// bridge, and the two do not agree, so the boundary would show as a seam
/// no file asked for. One flag for the whole mesh cannot produce a seam.
///
/// It also keeps the paint-time test `O(1)`. Walking every vertex on every
/// paint would be `O(n)` on geometry that can run to a megabyte, once per
/// frame, to answer a question whose answer never changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshColorants {
    /// No ink: an additive colour space with nothing to preserve. Painting
    /// must go through the sRGB bridge.
    None,
    /// Every vertex carries authored colorants ([`Shade::Ink`]).
    Vertex,
    /// The mesh is parametric, so its ink — if any — lives in the
    /// [`ColorRamp`](crate::shading::ColorRamp), which is not known at parse time. **A caller must
    /// still check [`ColorRamp::has_colorants`](crate::shading::ColorRamp::has_colorants)**; this variant says only
    /// that the question is the ramp's to answer.
    Parametric,
}

/// The decoded geometry of one mesh shading.
#[derive(Debug, Clone, PartialEq)]
pub enum MeshData {
    /// Types 4 and 5 — a triangle list, already resolved from edge flags
    /// (type 4, `MSH16`–`MSH19`) or from the lattice (type 5, `MSH22`).
    Triangles(TriangleList),
    /// Types 6 and 7 — patches in stream order, which is also **paint
    /// order**: `MSH33` says a later patch paints over an earlier one.
    Patches(Vec<Patch>),
}

/// A parsed mesh shading, ready to rasterise.
///
/// Held behind an [`std::sync::Arc`] on [`crate::shading::Shading`] so that cloning a
/// shading — which happens per paint on some routes — does not copy a
/// megabyte of geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// 4, 5, 6 or 7. Kept for disclosure, not for dispatch: dispatch is on
    /// [`Self::data`], which has already erased the 6-versus-7 difference.
    pub shading_type: u8,
    /// The geometry.
    pub data: MeshData,
    /// Vertex or patch records successfully decoded.
    pub records: usize,
    /// `true` when the stream ended part-way through a record and the
    /// remainder was discarded (`MSH-N2`), or when a type-5 stream did not
    /// contain a whole number of rows. Disclosed as `mesh_truncated`.
    pub truncated: bool,
    /// For type 5 only: the row count *m*, which the dictionary does not
    /// carry and which is therefore **inferred** from the stream length
    /// (`MSH21`). `None` for every other type.
    pub rows_inferred: Option<usize>,
    /// For type 5 only: `Some(s)` when the lattice had more vertices than
    /// its record cap and only every `s`-th row and column, and the last of
    /// each, were kept, so the whole lattice is drawn coarser.
    pub decimated: Option<usize>,
    /// Whether this mesh's colour can reach a compositor **as ink**, and
    /// where that ink lives. Decided once, at parse — see
    /// [`MeshColorants`].
    pub colorants: MeshColorants,
    /// The limits it was parsed under; a patch mesh is subdivided within
    /// their triangle cap.
    pub(crate) limits: crate::RenderLimits,
    /// The record count a type 5, 6 or 7 parse was held to; `None` for
    /// type 4, which is held to the triangle cap.
    pub(crate) record_cap: Option<RecordCap>,
}

/// The records a mesh may store, and what set that number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecordCap {
    /// Records stored at most.
    pub(crate) n: usize,
    /// The limit that set `n`, or for a thinned lattice the one that
    /// thinned it; `None` when the memory share did.
    pub(crate) limit: Option<Limit>,
}

impl Mesh {
    /// The record cap this parse reached and its value: the limit that set
    /// it, or `None` for the memory share.
    fn cap_reached(&self) -> Option<(Option<Limit>, usize)> {
        let (limit, n) = match (&self.data, self.record_cap) {
            (MeshData::Triangles(_), _) if self.shading_type == 4 => {
                (Some(Limit::MeshTriangles), self.limits.mesh_triangles())
            }
            (MeshData::Patches(_), Some(cap)) => (cap.limit, cap.n),
            (MeshData::Triangles(_) | MeshData::Patches(_), _) => return None,
        };
        (self.records >= n).then_some((limit, n))
    }

    /// The render limits that cut or coarsened this parse.
    pub(crate) fn limits_reached(&self) -> crate::LimitsReached {
        let mut out = crate::LimitsReached::default();
        if let Some((Some(limit), _)) = self.cap_reached() {
            out.mark(limit);
        }
        if self.decimated.is_some()
            && let Some(limit) = self.record_cap.and_then(|c| c.limit)
        {
            out.mark(limit);
        }
        out
    }

    /// The shading notes that disclose what this parse discarded, inferred
    /// or coarsened.
    pub(crate) fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.truncated {
            out.push("mesh shading stream ended part-way through a record; the complete records were painted and the remainder discarded".to_owned());
        }
        if let Some(rows) = self.rows_inferred {
            out.push(format!("type 5 mesh row count is not in the dictionary and was inferred from the stream length: {rows} row(s)"));
        }
        match self.cap_reached() {
            Some((Some(limit), n)) => {
                let name = limit.name();
                out.push(format!(
                    "mesh shading reached the {name} limit of {n}; any records after it were not drawn"
                ));
            }
            Some((None, n)) => out.push(format!(
                "mesh shading reached its share of the memory budget at {n} records; any records after it were not drawn"
            )),
            None => {}
        }
        if let Some(step) = self.decimated {
            out.push(format!("type 5 mesh lattice is past the vertex or triangle ceiling; every {} row and column (and the last) were drawn, so the whole lattice is shown coarser", ordinal(step)));
        }
        out
    }

    /// How many triangles this mesh contributes, without subdividing.
    ///
    /// Used only for disclosure and for the ceiling check; a patch mesh's
    /// real triangle count is a paint-time property of the zoom.
    #[must_use]
    pub fn primitive_count(&self) -> usize {
        match &self.data {
            MeshData::Triangles(t) => t.len(),
            MeshData::Patches(p) => p.len(),
        }
    }
}

/// `n` as an English ordinal: `2nd`, `3rd`, `11th`, `21st`.
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// Why a mesh stream could not be turned into geometry at all.
///
/// Every variant is a **disclosure**, never a silent skip: the caller
/// counts it as `mesh_unusable` and names it in the shading notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshRefusal {
    /// The shading object was a dictionary, not a stream. `MSH1` makes
    /// that impossible for a conforming type 4–7 shading.
    NotAStream,
    /// `/Filter` failed, or the stream bytes were unreachable.
    Undecodable,
    /// `BitsPerCoordinate` outside `{1,2,4,8,12,16,24,32}` (`MSH4`).
    BadBitsPerCoordinate,
    /// `BitsPerComponent` outside `{1,2,4,8,12,16}` (`MSH5`).
    BadBitsPerComponent,
    /// `BitsPerFlag` outside `{2,4,8}` (`MSH6`), on a type that needs one.
    BadBitsPerFlag,
    /// `/Decode` absent, or not `4 + 2n` numbers (`MSH10`).
    BadDecode,
    /// `VerticesPerRow` absent or below 2 (type 5, Table 83).
    BadVerticesPerRow,
    /// An `Indexed` `/ColorSpace` — `MSH-A4`. Interpolating palette
    /// **indices** is what a literal reading asks for and is almost
    /// certainly not what any file intends.
    IndexedColorSpace,
    /// The first patch of a type 6/7 mesh carried a nonzero edge flag, so
    /// there is no previous patch for it to inherit from (`MSH-N2`).
    FirstPatchNotNew,
    /// Not one complete record in the stream. For type 6/7 this is
    /// §8.7.4.5.7's *"At least one complete patch shall be specified"*
    /// (`MSH34`); for type 4 it is `MSH20`'s sole "an error occurs".
    NoCompleteRecord,
}

impl MeshRefusal {
    /// A one-line reason, for the shading note list.
    #[must_use]
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NotAStream => "mesh shading (type 4-7) is not a stream; §8.7.4.5.5 requires one",
            Self::Undecodable => "mesh shading stream would not decode through its /Filter",
            Self::BadBitsPerCoordinate => {
                "mesh /BitsPerCoordinate is not one of 1, 2, 4, 8, 12, 16, 24, 32"
            }
            Self::BadBitsPerComponent => "mesh /BitsPerComponent is not one of 1, 2, 4, 8, 12, 16",
            Self::BadBitsPerFlag => "mesh /BitsPerFlag is not one of 2, 4, 8",
            Self::BadDecode => "mesh /Decode is absent or is not 4 + 2n numbers (Table 82)",
            Self::BadVerticesPerRow => {
                "type 5 mesh /VerticesPerRow is absent or below 2 (Table 83)"
            }
            Self::IndexedColorSpace => {
                "mesh /ColorSpace is Indexed; interpolating palette indices is refused rather than guessed (MSH-A4)"
            }
            Self::FirstPatchNotNew => {
                "first patch of a type 6/7 mesh has a nonzero edge flag, so it has no previous patch to inherit from"
            }
            Self::NoCompleteRecord => {
                "mesh stream contains no complete record, so nothing can be painted"
            }
        }
    }
}

/// Everything the parser needs that lives outside the stream.
pub struct ParseInput<'a> {
    /// `ShadingType`, 4–7.
    pub shading_type: u8,
    /// The decoded stream bytes — already through `/Filter`.
    pub data: &'a [u8],
    /// `/Decode`, raw. Validated here rather than by the caller so the
    /// arity rule (`MSH10`: **one** `c` pair when `/Function` is present)
    /// is checked in the same place it is used.
    pub decode: Option<&'a [f32]>,
    /// `/BitsPerCoordinate`.
    pub bits_per_coordinate: Option<u32>,
    /// `/BitsPerComponent`.
    pub bits_per_component: Option<u32>,
    /// `/BitsPerFlag`. Ignored for type 5 (`MSH7`).
    pub bits_per_flag: Option<u32>,
    /// `/VerticesPerRow`. Type 5 only.
    pub vertices_per_row: Option<u32>,
    /// The shading's colour space.
    pub space: &'a ColorSpace,
    /// The page's colour bridges for that space (`Pass 243.0`) — what a
    /// per-vertex colour converts through, so a mesh corner and a fill of
    /// one colour take one route. [`crate::icc::ColorBridges::none`] when
    /// the caller has none.
    pub bridges: &'a crate::icc::ColorBridges,
    /// Whether `/Function` is present — the switch `MSH14` turns.
    pub parametric: bool,
    /// Which `MSH-A1` reading is in force.
    pub patch_padding: MeshPatchPadding,
    /// Which fixed `DeviceCMYK` → sRGB table to use for corner colours.
    pub intent: pdfcer_color::color::CmykIntent,
    /// The record and triangle caps ([`crate::RenderLimits`]).
    pub limits: crate::RenderLimits,
    /// The memory budget in bytes
    /// (`pdfcer_image_codec::DecodeLimits::memory_budget`); the records one
    /// mesh stores are held to a quarter of it.
    pub memory_budget: u64,
}

/// Decode a mesh stream into geometry, or say why not.
///
/// # Errors
///
/// [`MeshRefusal`] — every variant is a disclosure the caller must count
/// and name. There is no silent failure path.
pub fn parse(input: &ParseInput<'_>, diag: &mut ColorDiagnostics) -> Result<Mesh, MeshRefusal> {
    parse_shifted(input, None, diag)
}

/// [`parse`], with every vertex and control point stored relative to
/// `shift`'s origin when one is given (a deep-zoom paint).
pub(crate) fn parse_shifted(
    input: &ParseInput<'_>,
    shift: Option<CoordShift>,
    diag: &mut ColorDiagnostics,
) -> Result<Mesh, MeshRefusal> {
    let params = Params {
        shift,
        ..params_for(input)?
    };
    let mut reader = BitReader::new(input.data);
    let mut truncated = false;
    let mut rows_inferred = None;
    let mut decimated = None;
    let mut record_cap = None;
    // A parametric mesh's spots live in its ramp, not its vertices.
    let (kind, spot_components, _) = if input.parametric {
        (None, Vec::new(), Vec::new())
    } else {
        crate::shading::spot_setup(input.space, input.intent)
    };
    let cx = ShadeContext {
        space: input.space,
        bridges: input.bridges,
        intent: input.intent,
        kind: kind.as_ref(),
        spot_components: &spot_components,
    };
    let data = match input.shading_type {
        4 => MeshData::Triangles(parse_type4(&mut reader, &params, cx, diag, &mut truncated)?),
        5 => {
            let k = input
                .vertices_per_row
                .filter(|v| *v >= 2)
                .ok_or(MeshRefusal::BadVerticesPerRow)? as usize;
            let l = lattice::parse_type5(&mut reader, &params, k, cx, diag, &mut truncated)?;
            rows_inferred = Some(l.rows);
            decimated = l.step;
            record_cap = Some(l.cap);
            MeshData::Triangles(l.triangles)
        }
        6 | 7 => {
            let cap = params.record_cap(std::mem::size_of::<Patch>());
            record_cap = Some(cap);
            let tensor = input.shading_type == 7;
            let (r, t) = (&mut reader, &mut truncated);
            MeshData::Patches(parse_patches(r, &params, tensor, cap.n, cx, diag, t)?)
        }
        _ => return Err(MeshRefusal::NoCompleteRecord),
    };

    // Triangles for types 4/5, patches for types 6/7 -- the unit the
    // operator's question is about ("how much geometry did you get out of
    // this stream?"), not the unit the stream is written in.
    let records = match &data {
        MeshData::Triangles(t) => t.len(),
        MeshData::Patches(p) => p.len(),
    };

    let colorants = classify_colorants(&data_colorant_census(&data));
    Ok(Mesh {
        shading_type: input.shading_type,
        data,
        records,
        truncated,
        rows_inferred,
        decimated,
        colorants,
        limits: params.limits,
        record_cap,
    })
}

/// Census of what the decoded shades actually are: `(ink, rgb, parametric)`.
///
/// Counted rather than sampled. A mesh whose first vertex converts and whose
/// thousandth does not is exactly the case [`MeshColorants`] exists to make
/// impossible, and a first-vertex probe would miss it while looking rigorous.
fn data_colorant_census(data: &MeshData) -> (usize, usize, usize) {
    let mut census = (0usize, 0usize, 0usize);
    let mut count = |s: &Shade| match s {
        Shade::Ink { .. } | Shade::Spot { .. } => census.0 += 1,
        Shade::Rgb(_) => census.1 += 1,
        Shade::Parametric(_) => census.2 += 1,
    };
    match data {
        MeshData::Triangles(tris) => {
            for t in tris {
                for s in &t.shade {
                    count(s);
                }
            }
        }
        MeshData::Patches(patches) => {
            for p in patches {
                for s in &p.corner {
                    count(s);
                }
            }
        }
    }
    census
}

/// Turn the census into a verdict, **all-or-nothing**.
///
/// Any `Rgb` at all demotes the whole mesh to [`MeshColorants::None`], even
/// beside a thousand `Ink` vertices. That is the seam argument in
/// [`MeshColorants`]: half a mesh painted natively and half bridged do not
/// meet, and a visible boundary inside one object is a worse outcome than
/// the whole object taking the conversion every other renderer takes.
///
/// An empty mesh is [`MeshColorants::None`] — there is nothing to paint, so
/// the answer is the one that promises least.
const fn classify_colorants((ink, rgb, parametric): &(usize, usize, usize)) -> MeshColorants {
    if *parametric > 0 {
        return MeshColorants::Parametric;
    }
    if *ink > 0 && *rgb == 0 {
        return MeshColorants::Vertex;
    }
    MeshColorants::None
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::patch::{MAX_SUBDIVISION, PATCH_ORDER, coons_internals};
    use super::*;
    use crate::gstate::Rgb;

    #[test]
    fn a_decimation_step_reads_as_an_ordinal() {
        let got: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 103, 111]
            .map(ordinal)
            .into();
        assert_eq!(
            got,
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "103rd",
                "111th"
            ]
        );
    }

    // -----------------------------------------------------------------
    // MSH30 — the Coons -> tensor internal points
    // -----------------------------------------------------------------

    fn planar_grid() -> [[[f32; 2]; 4]; 4] {
        // A flat 3x3 unit grid: p[i][j] = (i, j). Every boundary point is
        // on the plane, so an affine operator must put the internals on it
        // too — at exactly (1,1), (1,2), (2,1), (2,2).
        let mut g = [[[0.0f32; 2]; 4]; 4];
        for (i, col) in g.iter_mut().enumerate() {
            for (j, cell) in col.iter_mut().enumerate() {
                *cell = [i as f32, j as f32];
            }
        }
        g
    }

    #[test]
    fn coons_internals_are_affine_so_a_planar_patch_stays_planar() {
        // The coefficients sum to 9 and the operator is therefore a
        // partition of unity — the free invariant the RAG names.
        let mut g = planar_grid();
        let want = [g[1][1], g[1][2], g[2][1], g[2][2]];
        // Blank the internals so the test cannot pass by leaving them
        // untouched — the vacuous-assertion failure mode of
        // `NEXT_SESSION.md` §2 item 2.
        g[1][1] = [99.0, 99.0];
        g[1][2] = [99.0, 99.0];
        g[2][1] = [99.0, 99.0];
        g[2][2] = [99.0, 99.0];
        coons_internals(&mut g);
        let got = [g[1][1], g[1][2], g[2][1], g[2][2]];
        for (a, b) in got.iter().zip(want.iter()) {
            assert!(
                (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3,
                "planar patch moved: got {a:?}, want {b:?}"
            );
        }
    }

    // -----------------------------------------------------------------
    // MSH28 / MSH29 — the surface and the stream order
    // -----------------------------------------------------------------

    #[test]
    fn the_surface_interpolates_its_four_corners_exactly() {
        let patch = Patch {
            p: planar_grid(),
            corner: [
                Shade::Rgb(Rgb {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                }),
                Shade::Rgb(Rgb {
                    r: 0.0,
                    g: 1.0,
                    b: 0.0,
                }),
                Shade::Rgb(Rgb {
                    r: 0.0,
                    g: 0.0,
                    b: 1.0,
                }),
                Shade::Rgb(Rgb {
                    r: 1.0,
                    g: 1.0,
                    b: 0.0,
                }),
            ],
        };
        // Bernstein basis sums to 1 and is 1 at the ends, so S(0,0) = p00
        // and S(1,1) = p33.
        let a = patch.at(0.0, 0.0);
        let d = patch.at(1.0, 1.0);
        assert!((a[0] - 0.0).abs() < 1e-4 && (a[1] - 0.0).abs() < 1e-4);
        assert!((d[0] - 3.0).abs() < 1e-4 && (d[1] - 3.0).abs() < 1e-4);
        // And the corner COLOURS land on the corners in walk-around order,
        // which is the transposition trap of MSH24: (0,0)=c00, (0,1)=c03,
        // (1,1)=c33, (1,0)=c30.
        assert_eq!(patch.shade_at(0.0, 0.0), patch.corner[0]);
        assert_eq!(patch.shade_at(0.0, 1.0), patch.corner[1]);
        assert_eq!(patch.shade_at(1.0, 1.0), patch.corner[2]);
        assert_eq!(patch.shade_at(1.0, 0.0), patch.corner[3]);
    }

    #[test]
    fn the_patch_stream_order_walks_the_boundary_then_cycles_the_internals() {
        // MSH29's table, asserted as data rather than trusted as a comment.
        // The first twelve are the boundary counterclockwise from p00; the
        // last four are the CYCLE p11 -> p12 -> p22 -> p21, not row-major.
        assert_eq!(
            PATCH_ORDER,
            [
                (0, 0),
                (0, 1),
                (0, 2),
                (0, 3),
                (1, 3),
                (2, 3),
                (3, 3),
                (3, 2),
                (3, 1),
                (3, 0),
                (2, 0),
                (1, 0),
                (1, 1),
                (1, 2),
                (2, 2),
                (2, 1),
            ]
        );
        // The four boundary curves MSH25 names must be the four edges of
        // the tensor grid — the check that catches an unreversed edge.
        let d1 = [
            PATCH_ORDER[0],
            PATCH_ORDER[1],
            PATCH_ORDER[2],
            PATCH_ORDER[3],
        ];
        assert_eq!(d1, [(0, 0), (0, 1), (0, 2), (0, 3)], "D1 is the u=0 edge");
        let c2 = [
            PATCH_ORDER[3],
            PATCH_ORDER[4],
            PATCH_ORDER[5],
            PATCH_ORDER[6],
        ];
        assert_eq!(c2, [(0, 3), (1, 3), (2, 3), (3, 3)], "C2 is the v=1 edge");
        let d2 = [
            PATCH_ORDER[9],
            PATCH_ORDER[8],
            PATCH_ORDER[7],
            PATCH_ORDER[6],
        ];
        assert_eq!(
            d2,
            [(3, 0), (3, 1), (3, 2), (3, 3)],
            "D2 is the u=1 edge, and the stream gives it REVERSED"
        );
        let c1 = [
            PATCH_ORDER[0],
            PATCH_ORDER[11],
            PATCH_ORDER[10],
            PATCH_ORDER[9],
        ];
        assert_eq!(
            c1,
            [(0, 0), (1, 0), (2, 0), (3, 0)],
            "C1 is the v=0 edge, and the stream gives it REVERSED"
        );
    }

    // -----------------------------------------------------------------
    // MSH-A3 — subdivision
    // -----------------------------------------------------------------

    #[test]
    fn subdivision_scales_with_device_size_and_is_bounded_at_both_ends() {
        assert_eq!(subdivision_for(0.0), 1);
        assert_eq!(subdivision_for(3.0), 1);
        assert_eq!(subdivision_for(40.0), 10);
        assert_eq!(subdivision_for(100_000.0), MAX_SUBDIVISION);
        assert_eq!(subdivision_for(f32::NAN), 1);
    }

    // -----------------------------------------------------------------
    // MSH14 — the parametric form interpolates t, not colour
    // -----------------------------------------------------------------

    #[test]
    fn a_parametric_shade_interpolates_the_parameter_not_a_colour() {
        let a = Shade::Parametric(0.0);
        let b = Shade::Parametric(1.0);
        assert_eq!(a.lerp(b, 0.25), Shade::Parametric(0.25));
        // And the resolution step is separate, so f(lerp(t)) is what
        // happens rather than lerp(f(t)) — the distinction MSH14 clause 3
        // exists for.
        assert_eq!(Shade::Parametric(0.5).resolve(None), None);
    }

    /// The ink survives interpolation, and it survives it **in its own
    /// space** rather than as a by-product of the sRGB result.
    #[test]
    fn ink_and_srgb_are_interpolated_independently() {
        let a = Shade::Ink {
            rgb: Rgb {
                r: 0.0,
                g: 0.0,
                b: 0.0,
            },
            cmyk: [0.0, 0.0, 0.0, 1.0],
        };
        let b = Shade::Ink {
            rgb: Rgb {
                r: 1.0,
                g: 1.0,
                b: 1.0,
            },
            cmyk: [1.0, 0.0, 0.0, 0.0],
        };
        let Shade::Ink { rgb, cmyk } = a.lerp(b, 0.25) else {
            panic!(
                "lerp of two Ink shades must stay Ink — if it falls back to \
                    Rgb the colorants are lost silently, which is the whole \
                    defect this variant exists to prevent"
            );
        };
        assert!((rgb.r - 0.25).abs() < 1e-6);
        assert!((cmyk[0] - 0.25).abs() < 1e-6);
        assert!((cmyk[3] - 0.75).abs() < 1e-6);
    }

    /// `resolve_cmyk` must never invent ink from an additive shade.
    ///
    /// A `Some(converted)` here would make every counter read as though the
    /// page composited natively while it had in fact done the exact round
    /// trip the ink path exists to avoid — a wrong answer that reports
    /// itself as the right one.
    #[test]
    fn an_additive_shade_has_no_ink_and_does_not_manufacture_any() {
        let rgb = Shade::Rgb(Rgb {
            r: 0.5,
            g: 0.5,
            b: 0.5,
        });
        assert_eq!(rgb.resolve_cmyk(None), None);
        // ...and a parametric shade with no ramp is likewise None rather
        // than a default, for the same reason.
        assert_eq!(Shade::Parametric(0.5).resolve_cmyk(None), None);
    }

    /// The classification is **all-or-nothing**, and one additive vertex
    /// demotes the whole mesh.
    ///
    /// Asserted rather than left to the comment because the failure it
    /// prevents is a *seam* — half a mesh composited natively and half
    /// bridged, meeting along a line no file asked for — and a seam is
    /// exactly the kind of defect that survives review by looking like
    /// anti-aliasing.
    #[test]
    fn one_additive_vertex_demotes_the_whole_mesh() {
        assert_eq!(classify_colorants(&(9, 0, 0)), MeshColorants::Vertex);
        assert_eq!(classify_colorants(&(9, 1, 0)), MeshColorants::None);
        assert_eq!(classify_colorants(&(0, 9, 0)), MeshColorants::None);
        // Parametric wins outright: the ramp, not the vertices, owns the
        // answer, and the caller is told to go ask it.
        assert_eq!(classify_colorants(&(0, 0, 9)), MeshColorants::Parametric);
        // An empty mesh promises least.
        assert_eq!(classify_colorants(&(0, 0, 0)), MeshColorants::None);
    }
}
