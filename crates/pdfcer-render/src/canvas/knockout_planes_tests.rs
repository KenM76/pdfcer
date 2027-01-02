//! A group that tracks and recycles its region against one that starts from
//! fresh planes and covers the whole target.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use super::*;
use crate::canvas::knockout::marked_region;
use crate::canvas::{Canvas, DeviceBounds, LayerPaint};
use tiny_skia::{
    BlendMode, FillRule, Mask, Paint, PathBuilder, PremultipliedColorU8, Rect, Transform,
};

const SIDE: u32 = 48;

struct Rng(u32);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % n
    }
}

const MODES: [BlendMode; 3] = [
    BlendMode::SourceOver,
    BlendMode::Multiply,
    BlendMode::Screen,
];

fn element(k: &mut KnockoutTarget, r: &mut Rng) {
    let at = |r: &mut Rng| r.below(SIDE * 10) as f32 / 10.0;
    let (x, y) = (at(r), at(r));
    let (w, h) = (1.0 + at(r) / 4.0, 1.0 + at(r) / 4.0);
    let path = PathBuilder::from_rect(Rect::from_xywh(x, y, w, h).unwrap());
    let mut paint = Paint::default();
    let c = |r: &mut Rng| r.below(256) as u8;
    paint.set_color_rgba8(c(r), c(r), c(r), 255);
    let bounds = DeviceBounds {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    let opacity = [1.0, 0.5, 0.0].get(r.below(3) as usize).copied().unwrap();
    let mode = MODES.get(r.below(3) as usize).copied().unwrap();
    k.element(Some(bounds), opacity, mode, |p| {
        p.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    });
}

fn group(c: &mut Canvas<'_>, r: &mut Rng, slow: bool, depth: u32, mask: &Mask) {
    if slow {
        release_spare();
    }
    let paint = LayerPaint {
        opacity: [1.0, 0.6].get(r.below(2) as usize).copied().unwrap(),
        blend: MODES.get(r.below(3) as usize).copied().unwrap(),
        nonseparable: None,
    };
    let isolated = r.below(2) == 0;
    let mask = (r.below(3) == 0).then_some(mask);
    let done = c.group(paint, isolated, true, mask, None, |c| {
        if slow && let Canvas::Knockout(k) = c {
            k.touch(k.whole());
        }
        for _ in 0..r.below(4) {
            if depth > 0 && r.below(3) == 0 {
                group(
                    c,
                    r,
                    slow,
                    depth - 1,
                    mask.unwrap_or(&Mask::new(1, 1).unwrap()),
                );
            } else if r.below(8) == 0 {
                direct(c, r);
            } else if let Canvas::Knockout(k) = c {
                element(k, r);
            }
        }
        ((), false)
    });
    assert!(done.is_some());
}

/// A paint that reads its destination, so it bypasses the group's planes.
fn direct(c: &mut Canvas<'_>, r: &mut Rng) {
    let Some(p) = c.pixmap_mut() else {
        panic!("a knockout canvas hands out its accumulator")
    };
    let at = r.below(SIDE * SIDE) as usize;
    let v = r.below(200) as u8;
    *p.pixels_mut().get_mut(at).unwrap() = PremultipliedColorU8::from_rgba(v, v / 2, 0, v).unwrap();
}

fn page(seed: u32, slow: bool) -> Vec<u8> {
    let mut r = Rng(seed * 7919 + 1);
    let mut page = Pixmap::new(SIDE, SIDE).unwrap();
    if seed.is_multiple_of(2) {
        page.fill(tiny_skia::Color::from_rgba8(200, 120, 40, 180));
    }
    let mut mask = Mask::new(SIDE, SIDE).unwrap();
    for b in mask.data_mut() {
        *b = [0, 255, 255, 128]
            .get(r.below(4) as usize)
            .copied()
            .unwrap();
    }
    let mut c = Canvas::Paint(&mut page);
    for _ in 0..4 {
        group(&mut c, &mut r, slow, 2, &mask);
    }
    page.data().to_vec()
}

#[test]
fn a_recycled_partial_group_equals_a_fresh_whole_one() {
    release_spare();
    for seed in 0..300 {
        let fast = page(seed, false);
        assert!(fast == page(seed, true), "seed {seed}");
        // Leave spare planes that the next fast page will take.
        page(seed + 1000, false);
    }
    release_spare();
}

#[test]
fn a_group_on_another_page_size_takes_its_own_planes() {
    release_spare();
    page(3, false);
    let mut small = Pixmap::new(5, 7).unwrap();
    let path = PathBuilder::from_rect(Rect::from_xywh(1.0, 1.0, 2.0, 2.0).unwrap());
    let mut c = Canvas::Paint(&mut small);
    let neutral = LayerPaint {
        opacity: 1.0,
        blend: BlendMode::SourceOver,
        nonseparable: None,
    };
    c.group(neutral, false, true, None, None, |c| {
        let Canvas::Knockout(k) = c else {
            panic!("a knockout group")
        };
        k.element(None, 1.0, BlendMode::SourceOver, |p| {
            p.fill_path(
                &path,
                &Paint::default(),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        });
        ((), false)
    });
    let painted = small.pixels().iter().filter(|p| p.alpha() == 255).count();
    assert_eq!(painted, 4);
    release_spare();
}

#[test]
fn the_marked_region_reaches_every_painted_pixel_and_no_further() {
    let blank = Pixmap::new(9, 6).unwrap();
    assert_eq!(marked_region(&blank), None);
    for (x0, y0, x1, y1) in [(0, 0, 9, 6), (8, 5, 9, 6), (2, 1, 7, 4), (3, 0, 4, 6)] {
        let mut buf = Pixmap::new(9, 6).unwrap();
        // Two opposite corners are enough to fix the rectangle.
        for (x, y) in [(x0, y1 - 1), (x1 - 1, y0)] {
            let at = (y * 9 + x) as usize;
            *buf.pixels_mut().get_mut(at).unwrap() =
                PremultipliedColorU8::from_rgba(0, 0, 0, 1).unwrap();
        }
        assert_eq!(marked_region(&buf), Some((x0, y0, x1, y1)));
    }
}
