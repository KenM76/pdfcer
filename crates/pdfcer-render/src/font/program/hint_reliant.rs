//! Glyphs of TrueType fonts whose outlines are only right once their own
//! instructions have run.
//!
//! Some CJK faces (`DFKaiShu`, `MingLiU` and others) store each stroke
//! of a composite glyph in a parked position and move it into place with
//! bytecode; drawn without it, strokes collapse or vanish. ISO 32000-1
//! §9.9 makes `cvt`, `fpgm` and `prep` part of the embedded program for
//! such fonts. `skrifa` keeps the list, by name and by table checksum.

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{
    DrawSettings, Engine, HintingInstance, HintingOptions, OutlineGlyph, OutlineGlyphCollection,
    Target,
};

use super::SkiaPen;

/// One font's answer to whether it relies on its instructions, and the
/// state its set-up programs leave, found at the first glyph.
#[derive(Default)]
pub(super) enum Instructions {
    #[default]
    Unasked,
    NotNeeded,
    Ready(Box<HintingInstance>),
}

impl Instructions {
    /// Run the font's set-up programs at one pixel per font unit, where
    /// grid rounding moves a point by less than a unit at every later scale.
    fn prepare(outlines: &OutlineGlyphCollection<'_>, upem: f32) -> Self {
        if !outlines.require_interpreter() {
            return Self::NotNeeded;
        }
        let options = HintingOptions {
            engine: Engine::Interpreter,
            target: Target::Mono,
        };
        let at = LocationRef::default();
        HintingInstance::new(outlines, Size::new(upem), at, options)
            .map_or(Self::NotNeeded, |ready| Self::Ready(Box::new(ready)))
    }

    /// `glyph` in font units with its instructions applied, or `None` when
    /// the font does not rely on them or they fail to run.
    pub(super) fn draw(
        &mut self,
        outlines: &OutlineGlyphCollection<'_>,
        glyph: &OutlineGlyph<'_>,
        upem: f32,
    ) -> Option<SkiaPen> {
        if matches!(self, Self::Unasked) {
            *self = Self::prepare(outlines, upem);
        }
        let Self::Ready(ready) = self else {
            return None;
        };
        let mut pen = SkiaPen::default();
        glyph
            .draw(DrawSettings::hinted(ready, false), &mut pen)
            .ok()?;
        Some(pen)
    }
}

#[cfg(test)]
#[path = "hint_reliant_tests.rs"]
mod tests;
