//! The trimmed band against the whole band.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]

use super::*;
use tiny_skia::PathBuilder;

const SIDE: u32 = 900;

struct Rng(u32);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % n
    }
    fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.below(10_000) as f32 / 10_000.0
    }
}

fn outline(r: &mut Rng) -> Path {
    let (cx, cy) = (r.between(-20.0, 920.0), r.between(500.0, 740.0));
    let size = r.between(0.2, 60.0);
    let at = |r: &mut Rng| (cx + r.between(-size, size), cy + r.between(-size, size));
    let mut b = PathBuilder::new();
    for _ in 0..=r.below(2) {
        let p = at(r);
        b.move_to(p.0, p.1);
        for _ in 0..2 + r.below(5) {
            let (p, q, s) = (at(r), at(r), at(r));
            match r.below(3) {
                0 => b.line_to(p.0, p.1),
                1 => b.quad_to(p.0, p.1, q.0, q.1),
                _ => b.cubic_to(p.0, p.1, q.0, q.1, s.0, s.1),
            }
        }
        b.close();
    }
    b.finish().unwrap()
}

#[test]
fn a_trimmed_band_paints_what_the_whole_band_does() {
    let mut r = Rng(77);
    let clip_box = (100.0, 520.0, 700.0, 700.0);
    let mut mask = Mask::new(SIDE, SIDE).unwrap();
    for (i, b) in mask.data_mut().iter_mut().enumerate() {
        let (x, y) = (i as u32 % SIDE, i as u32 / SIDE);
        if (100..700).contains(&x) && (520..700).contains(&y) {
            *b = if r.below(5) == 0 { 90 } else { 255 };
        }
    }
    assert!(window(clip_box, SIDE, SIDE).is_some());
    let mut marked = 0;
    for case in 0..400 {
        let path = outline(&mut r);
        let mut paint = Paint::default();
        paint.set_color_rgba8(200, 30, 90, [255, 120][case % 2]);
        paint.anti_alias = case % 7 != 0;
        let rule = [FillRule::Winding, FillRule::EvenOdd][case / 2 % 2];
        let draw = |untrimmed| {
            let mut px = Pixmap::new(SIDE, SIDE).unwrap();
            px.fill(tiny_skia::Color::from_rgba8(10, 200, 100, 160));
            UNTRIMMED.with(|u| u.set(untrimmed));
            let clip = (Some(&mask), Some(clip_box));
            fill(&mut px, &path, &paint, rule, Transform::identity(), clip);
            UNTRIMMED.with(|u| u.set(false));
            px
        };
        let (fast, want) = (draw(false), draw(true));
        assert!(fast.data() == want.data(), "case {case}");
        let first = want.pixels().first().copied();
        marked += usize::from(want.pixels().iter().any(|p| Some(*p) != first));
    }
    assert!(marked > 200, "only {marked} paths marked the page");
}
