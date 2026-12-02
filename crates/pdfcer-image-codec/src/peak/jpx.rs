//! JPX (T.800) peak, measured on hayro-jpeg2000. Whole-image: an f32
//! interleaved buffer over all components, code-block bookkeeping, then
//! pdfcer's 8-bit samples. Per tile, one tile live at a time: an f32
//! coefficient plane per component and the inverse-wavelet scratch planes.
//! Field layout: `PDF_Spec/filters/filter__jpx_codestream_main_header.md`.

use super::{be, len};

/// Working bytes above `data` for a JPX decode: a raw codestream, or a JP2
/// file whose `jp2c` box holds one. `None` if no SIZ marker is found.
pub(super) fn working_bytes(data: &[u8]) -> Option<u64> {
    let siz = codestream(data).and_then(|cs| cs.strip_prefix(&[0xFF, 0x4F, 0xFF, 0x51]))?;
    let Siz {
        width,
        height,
        tile,
        components,
    } = size(siz)?;
    let pixels = width.saturating_mul(height);
    let (tw, th) = (tile.0.min(width), tile.1.min(height));
    // A tile straddling the subsampling grid spans one extra sample.
    let planes: u64 = components
        .iter()
        .map(|c| {
            let w = c.extent.0.min(tw.div_ceil(c.step.0) + 1);
            let h = c.extent.1.min(th.div_ceil(c.step.1) + 1);
            w.saturating_mul(h).saturating_mul(4)
        })
        .fold(0, u64::saturating_add);
    let nc = len(&components);
    let interleaved = pixels.saturating_mul(nc).saturating_mul(4);
    // Two wavelet scratch planes, 4 + 1 bytes per padded tile sample.
    let scratch = (tw + 2).saturating_mul(th + 2).saturating_mul(5);
    // Code-block and packet bookkeeping, measured at under (nc + 1) / 8
    // bytes per pixel; a quarter keeps the doubling steps inside the bound.
    let bookkeeping = pixels.saturating_mul(nc + 1) / 4;
    let output = pixels.saturating_mul(nc);
    Some(
        planes
            .saturating_add(interleaved)
            .saturating_add(scratch)
            .saturating_add(bookkeeping)
            .saturating_add(output),
    )
}

/// The codestream: `data` itself when it starts with SOC, else the
/// contents of the first top-level `jp2c` box (T.800 Annex I.4).
fn codestream(data: &[u8]) -> Option<&[u8]> {
    if data.starts_with(&[0xFF, 0x4F]) {
        return Some(data);
    }
    let mut at = 0usize;
    while at < data.len() {
        let lbox = be::<4>(data, at)?;
        let kind = data.get(at + 4..at + 8)?;
        let (header, total) = match lbox {
            0 => (8, len(data) - u64::try_from(at).ok()?),
            1 => (16, be::<8>(data, at + 8)?),
            n => (8, n),
        };
        let end = at.checked_add(usize::try_from(total).ok()?)?;
        if kind == b"jp2c" {
            return data.get(at + header..end.min(data.len()));
        }
        if total < header as u64 {
            return None;
        }
        at = end;
    }
    None
}

/// What the predictor reads from SIZ.
struct Siz {
    width: u64,
    height: u64,
    /// `(XTsiz, YTsiz)`; a zero (malformed) reads as unbounded.
    tile: (u64, u64),
    components: Vec<Component>,
}

struct Component {
    /// `(width, height)` in samples.
    extent: (u64, u64),
    /// `(XRsiz, YRsiz)`, at least 1.
    step: (u64, u64),
}

/// SIZ (T.800 A.5.1, after its marker): Lsiz, Rsiz, then Xsiz, Ysiz,
/// XOsiz, YOsiz, XTsiz, YTsiz, XTOsiz, YTOsiz, Csiz, and (Ssiz, XRsiz,
/// YRsiz) per component. Image extent is Xsiz - XOsiz; component c spans
/// ceil(Xsiz / XRsiz) - ceil(XOsiz / XRsiz) samples (B.2).
fn size(p: &[u8]) -> Option<Siz> {
    let (x, y, x0, y0) = (
        be::<4>(p, 4)?,
        be::<4>(p, 8)?,
        be::<4>(p, 12)?,
        be::<4>(p, 16)?,
    );
    let unbounded = |t: u64| if t == 0 { u64::MAX } else { t };
    let tile = (unbounded(be::<4>(p, 20)?), unbounded(be::<4>(p, 24)?));
    let count = usize::try_from(be::<2>(p, 36)?).ok()?;
    let specs = p.get(38..38 + 3 * count)?;
    let components = specs
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[_, xr, yr]| {
            let (xr, yr) = (u64::from(xr.max(1)), u64::from(yr.max(1)));
            Component {
                extent: (
                    x.div_ceil(xr).saturating_sub(x0.div_ceil(xr)),
                    y.div_ceil(yr).saturating_sub(y0.div_ceil(yr)),
                ),
                step: (xr, yr),
            }
        })
        .collect();
    Some(Siz {
        width: x.saturating_sub(x0),
        height: y.saturating_sub(y0),
        tile,
        components,
    })
}

#[cfg(test)]
mod tests {
    use super::working_bytes;

    /// Two components each at 2^32 - 1 square: every per-component plane
    /// saturates, and summing them must saturate too rather than overflow
    /// (found by the `image_codec_dct` fuzz target).
    #[test]
    fn huge_components_saturate() {
        let mut cs = vec![0xFF, 0x4F, 0xFF, 0x51, 0x00, 0x2F, 0x00, 0x00];
        cs.extend_from_slice(&[0xFF; 8]); // Xsiz, Ysiz
        cs.extend_from_slice(&[0; 8]); // XOsiz, YOsiz
        cs.extend_from_slice(&[0xFF; 8]); // XTsiz, YTsiz
        cs.extend_from_slice(&[0; 8]); // XTOsiz, YTOsiz
        cs.extend_from_slice(&[0x00, 0x02]); // Csiz
        cs.extend_from_slice(&[7, 1, 1, 7, 1, 1]);
        assert_eq!(working_bytes(&cs), Some(u64::MAX));
    }
}
