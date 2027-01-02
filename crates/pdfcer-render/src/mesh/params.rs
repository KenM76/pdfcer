//! The record layout a mesh stream declares (ISO 32000-1 Tables 83 and 84)
//! and the per-record readers built on it.

use pdfcer_function::mesh_shading::MeshPatchPadding;

use super::{
    BitReader, CoordShift, MeshRefusal, ParseInput, Shade, decode_field, decode_shifted, native,
};
use crate::color::{ColorDiagnostics, ColorSpace};

/// The stream-format parameters common to all four mesh types.
///
/// Built once per shading and validated on the way in, so that no later
/// code has to ask whether a width is legal.
#[derive(Debug, Clone)]
pub(super) struct Params {
    /// `BitsPerCoordinate` — `MSH4`.
    pub(super) bpco: u32,
    /// `BitsPerComponent` — `MSH5`. **Note the legal set differs from
    /// `bpco`**: no 24, no 32.
    pub(super) bpcp: u32,
    /// `BitsPerFlag` — `MSH6`. Absent on type 5 (`MSH7`), where it is
    /// stored as 0 and never read.
    pub(super) bpf: u32,
    /// `/Decode`, unpacked as `[x, y, c1, … cn]` ranges — `MSH10`.
    pub(super) decode: Vec<[f32; 2]>,
    /// Colour fields per vertex or corner: the colour space's component
    /// count, or **1** when `/Function` is present (`MSH14` clause 1).
    pub(super) ncomp: usize,
    /// Whether the colour fields are a parametric `t` rather than
    /// components.
    pub(super) parametric: bool,
    /// How a type 6/7 patch record is padded — `MSH-A1`, the ambiguity.
    pub(super) patch_padding: MeshPatchPadding,
    /// The operator's record and triangle caps.
    pub(super) limits: crate::RenderLimits,
    /// [`super::ParseInput::memory_budget`].
    pub(super) memory: u64,
    /// Set for a deep-zoom paint: coordinates decoded in `f64` and stored
    /// relative to its origin.
    pub(super) shift: Option<CoordShift>,
}

/// Everything a vertex colour converts THROUGH: the shading's space, the
/// page's bridges for it, and the fixed CMYK→sRGB table (`Pass 243.0`).
///
/// One struct rather than three parameters because the three are one
/// dependency — a bridge built for a different space or intent is a valid
/// object that answers the wrong question (R237's shape) — and because
/// threading them separately pushed the per-type parsers past clippy's
/// argument ceiling, which is the lint doing its job.
#[derive(Clone, Copy)]
pub(super) struct ShadeContext<'a> {
    pub(super) space: &'a ColorSpace,
    pub(super) bridges: &'a crate::icc::ColorBridges,
    pub(super) intent: pdfcer_color::color::CmykIntent,
    /// The space's source kind and spot operand indices
    /// (`shading::spot_setup`); `None`/empty when it names no spot.
    pub(super) kind: Option<&'a crate::overprint::SourceKind>,
    pub(super) spot_components: &'a [usize],
}

impl Params {
    /// How many records of `bytes` each one mesh may store: the fewer of
    /// `max_mesh_records` and what fits in a quarter of the memory budget,
    /// the share the display list also takes.
    pub(super) fn record_cap(&self, bytes: usize) -> super::RecordCap {
        let per = u64::try_from(bytes.max(1)).unwrap_or(u64::MAX);
        let share = usize::try_from(self.memory / 4 / per).unwrap_or(usize::MAX);
        let limit = self.limits.mesh_records();
        super::RecordCap {
            n: limit.min(share),
            limit: (limit <= share).then_some(crate::limits_reached::Limit::MeshRecords),
        }
    }

    /// Read a coordinate pair and decode it.
    pub(super) fn read_point(&self, r: &mut BitReader<'_>) -> Option<[f32; 2]> {
        let (rx, ry) = (r.read(self.bpco)?, r.read(self.bpco)?);
        if let Some(CoordShift { ranges, origin }) = self.shift {
            return Some([
                decode_shifted(rx, self.bpco, ranges[0], origin[0]),
                decode_shifted(ry, self.bpco, ranges[1], origin[1]),
            ]);
        }
        let x = decode_field(rx, self.bpco, *self.decode.first()?);
        let y = decode_field(ry, self.bpco, *self.decode.get(1)?);
        Some([x, y])
    }

    /// Read one vertex/corner colour and convert it.
    ///
    /// The conversion to sRGB happens **here**, once per vertex, rather
    /// than per pixel — the same trade [`ColorRamp`] makes for the analytic
    /// types, and it matters for the same reason: a `Separation` or
    /// `DeviceN` colour runs an arbitrary `/tintTransform`, and a patch mesh
    /// can have a million corners but only a few pixels each.
    ///
    /// A component the colour space refuses yields `Shade::Rgb(BLACK)`
    /// rather than a failure, because the record has already been consumed
    /// and refusing here would desynchronise the stream. The colour
    /// diagnostics carry the refusal.
    pub(super) fn read_shade(
        &self,
        r: &mut BitReader<'_>,
        cx: ShadeContext<'_>,
        diag: &mut ColorDiagnostics,
        comps: &mut Vec<f32>,
    ) -> Option<Shade> {
        comps.clear();
        for i in 0..self.ncomp {
            let raw = r.read(self.bpcp)?;
            comps.push(decode_field(raw, self.bpcp, *self.decode.get(2 + i)?));
        }
        if self.parametric {
            return comps.first().map(|&t| Shade::Parametric(t));
        }
        Some(native::shade_of(comps, cx, diag))
    }

    /// [`Self::read_shade`] for a type 4 or 5 vertex, keeping the authored
    /// components its triangle may interpolate in ([`native`]).
    pub(super) fn read_vtx(
        &self,
        r: &mut BitReader<'_>,
        cx: ShadeContext<'_>,
        diag: &mut ColorDiagnostics,
        comps: &mut Vec<f32>,
    ) -> Option<native::Vtx> {
        let shade = self.read_shade(r, cx, diag, comps)?;
        Some(native::Vtx::new(shade, comps, self, cx))
    }

    /// Bits in one type 4 or type 5 vertex record, before padding.
    pub(super) const fn vertex_bits(&self, with_flag: bool) -> usize {
        let flag = if with_flag { self.bpf as usize } else { 0 };
        flag + 2 * self.bpco as usize + self.ncomp * self.bpcp as usize
    }
}

/// The record layout `input` declares (Table 83, Table 84), or the refusal
/// it earns. MSH-A4: an `/Indexed` space is a property of the dictionary,
/// so it is refused before any parse.
pub(super) fn params_for(input: &ParseInput<'_>) -> Result<Params, MeshRefusal> {
    if matches!(input.space, ColorSpace::Indexed { .. }) {
        return Err(MeshRefusal::IndexedColorSpace);
    }

    let bpco = input
        .bits_per_coordinate
        .filter(|b| matches!(b, 1 | 2 | 4 | 8 | 12 | 16 | 24 | 32))
        .ok_or(MeshRefusal::BadBitsPerCoordinate)?;
    let bpcp = input
        .bits_per_component
        .filter(|b| matches!(b, 1 | 2 | 4 | 8 | 12 | 16))
        .ok_or(MeshRefusal::BadBitsPerComponent)?;
    // MSH7: type 5 has no flag field and Table 83 does not list the key, so
    // a type 5 file that carries one anyway has it ignored, not validated.
    let bpf = if input.shading_type == 5 {
        0
    } else {
        input
            .bits_per_flag
            .filter(|b| matches!(b, 2 | 4 | 8))
            .ok_or(MeshRefusal::BadBitsPerFlag)?
    };

    // MSH14 clause 1: with /Function each record carries ONE colour field.
    let ncomp = if input.parametric {
        1
    } else {
        input.space.components()
    };
    // MSH10: `[xmin xmax ymin ymax c1,min c1,max … cn,min cn,max]`, and
    // MSH14 clause 2 shrinks it to six numbers when /Function is present.
    let raw_decode = input.decode.ok_or(MeshRefusal::BadDecode)?;
    if ncomp == 0 || raw_decode.len() < 4 + 2 * ncomp {
        return Err(MeshRefusal::BadDecode);
    }
    let decode: Vec<[f32; 2]> = raw_decode
        .as_chunks::<2>()
        .0
        .iter()
        .take(2 + ncomp)
        .copied()
        .collect();

    Ok(Params {
        bpco,
        bpcp,
        bpf,
        decode,
        ncomp,
        parametric: input.parametric,
        patch_padding: input.patch_padding,
        limits: input.limits,
        memory: input.memory_budget,
        shift: None,
    })
}
