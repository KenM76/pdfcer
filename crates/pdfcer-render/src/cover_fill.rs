//! A solid rectangle that covers the whole clip is composited through the
//! clip mask directly.
//!
//! A page-sized fill under a clip is the clip's shape in the fill's colour;
//! tiny-skia builds and walks the rectangle's spans and runs a five-stage
//! pipeline over every pixel of them, zero mask or not. Where the rectangle
//! holds every non-zero mask pixel with a pixel to spare, its own coverage
//! is 1 throughout, so the result is the source-over of the colour scaled
//! by the mask, in the arithmetic of tiny-skia's low-precision pipeline
//! (`uniform_color`, `mask_u8`, `load_dst`, `source_over`, `store`), byte
//! for byte.

use tiny_skia::{BlendMode, Paint, Path, PathSegment, Pixmap, Point, Shader, Transform};

use crate::clip_band::Clip;

/// The share of its area a fill taking this route is charged against the
/// page coverage ceiling ([`crate::page_budget::COVERAGE_PER_CANVAS`]).
/// Measured: a page-sized fill under a round clip costs about 26 times less
/// here than through the general pipeline.
pub(crate) const DIRECT_FILL_SHARE: u64 = 16;

/// tiny-skia's low-precision division by 255.
const fn div255(v: u16) -> u16 {
    (v + 255) >> 8
}

/// Paint `paint` through `clip` when `path` under `ts` is a device rectangle
/// holding the clip's whole non-zero region. Returns `false`, having drawn
/// nothing, when it is anything else.
pub(crate) fn fill(
    px: &mut Pixmap,
    path: &Path,
    paint: &Paint,
    ts: Transform,
    clip: Clip<'_>,
) -> bool {
    let (Some(mask), Some(bbox)) = clip else {
        return false;
    };
    let Shader::SolidColor(color) = paint.shader else {
        return false;
    };
    let (w, h) = (px.width(), px.height());
    if paint.blend_mode != BlendMode::SourceOver
        || paint.force_hq_pipeline
        || (mask.width(), mask.height()) != (w, h)
        || crate::clip_band::disabled()
    {
        return false;
    }
    let Some((x0, y0, x1, y1)) = covered(path, ts, bbox, w, h) else {
        return false;
    };
    let c = color.premultiply();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // in 0..=1
    let rgba = [c.red(), c.green(), c.blue(), c.alpha()].map(|v| (v * 255.0 + 0.5) as u16);
    let (w, x0, x1) = (w as usize, x0 as usize, x1 as usize);
    for y in y0 as usize..y1 as usize {
        let row = y * w;
        let (Some(cover), Some(dst)) = (
            mask.data().get(row + x0..row + x1),
            px.data_mut().get_mut((row + x0) * 4..(row + x1) * 4),
        ) else {
            return true;
        };
        blend_row(dst, cover, rgba);
    }
    true
}

/// Source-over of `rgba` (premultiplied, 0..=255) scaled by `cover` onto
/// `dst` (RGBA8). Eight pixels at a time where the clip is all out or, for
/// an opaque colour, all in: a clip is mostly one or the other.
fn blend_row(dst: &mut [u8], cover: &[u8], rgba: [u16; 4]) {
    #![allow(clippy::cast_possible_truncation)] // at most 255, as tiny-skia stores
    let solid = rgba.map(|v| v as u8);
    let all_in = if solid[3] == 255 { u64::MAX } else { 0 };
    let (dst8, dst_tail) = dst.as_chunks_mut::<32>();
    let (cover8, cover_tail) = cover.as_chunks::<8>();
    for (d, c) in dst8.iter_mut().zip(cover8) {
        let run = u64::from_ne_bytes(*c);
        if run == 0 {
            continue;
        }
        let pixels = d.as_chunks_mut::<4>().0;
        if run == all_in {
            pixels.fill(solid);
        } else {
            blend_pixels(pixels, c, rgba);
        }
    }
    blend_pixels(dst_tail.as_chunks_mut::<4>().0, cover_tail, rgba);
}

fn blend_pixels(dst: &mut [[u8; 4]], cover: &[u8], rgba: [u16; 4]) {
    #![allow(clippy::cast_possible_truncation)] // at most 255, as tiny-skia stores
    for (d, &m) in dst.iter_mut().zip(cover) {
        if m == 0 {
            continue;
        }
        let s = rgba.map(|v| div255(v * u16::from(m)));
        let inv = 255 - s[3];
        for (out, src) in d.iter_mut().zip(s) {
            *out = (src + div255(u16::from(*out) * inv)) as u8;
        }
    }
}

/// The clip's pixel window on a `w` x `h` raster when `path` under `ts` is
/// a device rectangle holding all of it; `None` when it is not.
pub(crate) fn covered(
    path: &Path,
    ts: Transform,
    bbox: (f32, f32, f32, f32),
    w: u32,
    h: u32,
) -> Option<(u32, u32, u32, u32)> {
    let (x0, y0, x1, y1) = window(bbox, w, h)?;
    let (l, t, r, b) = device_rect(path, ts)?;
    #[allow(clippy::cast_precision_loss)] // a raster edge
    let holds = l <= x0 as f32 && t <= y0 as f32 && r >= x1 as f32 && b >= y1 as f32;
    holds.then_some((x0, y0, x1, y1))
}

/// The pixels `(x0, y0, x1, y1)` holding every non-zero pixel of a clip
/// with device bounds `bbox`, two spare each side: anti-aliasing tints the
/// boundary pixel.
fn window(bbox: (f32, f32, f32, f32), w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let (l, t, r, b) = bbox;
    if !(l < r && t < b) || ![l, t, r, b].iter().all(|v| v.is_finite()) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to the raster
    let px = |v: f32, edge: u32| v.clamp(0.0, edge as f32) as u32;
    let (x0, y0) = (px(l.floor() - 2.0, w), px(t.floor() - 2.0, h));
    let (x1, y1) = (px(r.ceil() + 2.0, w), px(b.ceil() + 2.0, h));
    (x0 < x1 && y0 < y1).then_some((x0, y0, x1, y1))
}

/// `(left, top, right, bottom)` when `path` under `ts` is one rectangle
/// with device-axis sides. A fill closes an open contour, so the closing
/// operator is optional.
fn device_rect(path: &Path, ts: Transform) -> Option<(f32, f32, f32, f32)> {
    let mut pts = [Point::zero(); 4];
    let mut n = 0;
    let mut closed = false;
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) if n == 0 => {
                *pts.get_mut(0)? = p;
                n = 1;
            }
            PathSegment::LineTo(p) if (1..4).contains(&n) && !closed => {
                *pts.get_mut(n)? = p;
                n += 1;
            }
            PathSegment::LineTo(p) if n == 4 && !closed && Some(&p) == pts.first() => closed = true,
            PathSegment::Close if n == 4 => closed = true,
            _ => return None,
        }
    }
    if n != 4 {
        return None;
    }
    ts.map_points(&mut pts);
    let [a, b, c, d] = pts;
    let upright = a.y == b.y && b.x == c.x && c.y == d.y && d.x == a.x;
    let sideways = a.x == b.x && b.y == c.y && c.x == d.x && d.y == a.y;
    (upright || sideways).then(|| (a.x.min(c.x), a.y.min(c.y), a.x.max(c.x), a.y.max(c.y)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use tiny_skia::{Color, FillRule, Mask, PathBuilder, Rect};

    use super::*;
    use crate::device_clip::FitPaint;

    /// A mask with every coverage value, zero runs and a bounding box that
    /// leaves the edges of a 67x41 raster clear.
    fn mask() -> (Mask, (f32, f32, f32, f32)) {
        let mut m = Mask::new(67, 41).unwrap();
        let mut seed = 0x2545_f491_u32;
        for y in 5..33 {
            for x in 9..58 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let v = (seed >> 24) as u8;
                m.data_mut()[y * 67 + x] = match v % 5 {
                    0 => 0,
                    1 => 255,
                    _ => v,
                };
            }
        }
        (m, (9.0, 5.0, 58.0, 33.0))
    }

    fn page() -> Pixmap {
        let mut p = Pixmap::new(67, 41).unwrap();
        for (i, px) in p.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = (i * 37 % 256) as u8;
            *px = [v, v / 2, v / 3, 255];
        }
        p
    }

    #[test]
    fn matches_the_general_fill_byte_for_byte() {
        let (m, bbox) = mask();
        let mut open = PathBuilder::new();
        open.move_to(-20.0, 500.0);
        open.line_to(500.0, 500.0);
        open.line_to(500.0, -20.0);
        open.line_to(-20.0, -20.0);
        let path = open.finish().unwrap();
        for (r, g, b, a) in [
            (0.2, 0.9, 0.4, 1.0),
            (1.0, 0.0, 0.5, 0.37),
            (0.0, 0.0, 0.0, 1.0),
        ] {
            for aa in [true, false] {
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba(r, g, b, a).unwrap());
                paint.anti_alias = aa;
                let ts = Transform::from_scale(0.5, 0.5);
                let (mut fast, mut slow) = (page(), page());
                assert!(fill(&mut fast, &path, &paint, ts, (Some(&m), Some(bbox))));
                slow.fill_path_fit(&path, &paint, FillRule::Winding, ts, Some(&m));
                assert!(
                    fast.data() == slow.data(),
                    "colour {r} {g} {b} {a}, aa {aa}"
                );
            }
        }
    }

    #[test]
    fn declines_what_is_not_a_covering_rectangle() {
        let (m, bbox) = mask();
        let paint = Paint::default();
        let id = Transform::identity();
        let small = PathBuilder::from_rect(Rect::from_ltrb(0.0, 0.0, 50.0, 41.0).unwrap());
        assert!(!fill(
            &mut page(),
            &small,
            &paint,
            id,
            (Some(&m), Some(bbox))
        ));
        let big = PathBuilder::from_rect(Rect::from_ltrb(-9.0, -9.0, 99.0, 99.0).unwrap());
        let turned = Transform::from_rotate(10.0);
        assert!(!fill(
            &mut page(),
            &big,
            &paint,
            turned,
            (Some(&m), Some(bbox))
        ));
        assert!(!fill(&mut page(), &big, &paint, id, (None, Some(bbox))));
        let multiply = Paint {
            blend_mode: BlendMode::Multiply,
            ..Paint::default()
        };
        assert!(!fill(
            &mut page(),
            &big,
            &multiply,
            id,
            (Some(&m), Some(bbox))
        ));
    }
}
