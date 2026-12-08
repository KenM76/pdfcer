//! Optional printed assembly instructions for a booklet: a page appended
//! to the job, or one line in a strip reserved below the bands on every
//! printed front.

use super::*;

/// Height reserved for the margin line, in points, below the bands of
/// every printed front (and mirrored behind it on a duplex back).
pub const INSTRUCTION_STRIP_PT: f64 = 12.0;

/// Largest font size of the margin line, in points.
const MARGIN_TEXT_PT: f64 = 7.0;

/// Average Helvetica advance as a fraction of the font size; used only to
/// shrink a line that would overrun its width.
const AVERAGE_ADVANCE: f64 = 0.55;

/// Whether the assembly steps are printed with the job. The on-screen note
/// is given in every case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BookletInstructions {
    /// Nothing extra is printed.
    #[default]
    None,
    /// One extra printed page after the last sheet, listing the steps
    /// ([`BookletSpec::instruction_page`]).
    Page,
    /// One short line on every printed front, in a strip of
    /// [`INSTRUCTION_STRIP_PT`] below the bands that no band overlaps
    /// ([`BookletLayout::margin_instruction`]). With cut marks on, a cut
    /// line separates the strip from the bands.
    Margin,
}

/// One line of printed text, in printable-area points (top-left origin,
/// `+y` down). The font size is `rect.height`; the baseline sits
/// `0.22 × rect.height` above the rectangle's bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct InstructionLine {
    /// The box the line is drawn in.
    pub rect: Rect,
    /// The text, in standard Helvetica.
    pub text: String,
}

impl InstructionLine {
    /// `text` at `size` points with its box's top-left at `at`, shrunk
    /// until its estimated width fits `width`.
    fn fitted(text: String, at: (f64, f64), width: f64, size: f64) -> Self {
        let estimate = text.chars().count() as f64 * AVERAGE_ADVANCE;
        let size = size.min(width / estimate.max(1.0)).max(1.0);
        Self {
            rect: Rect::new(at.0, at.1, width, size),
            text,
        }
    }
}

impl BookletSpec {
    /// The assembly steps for this booklet, one sentence each: cutting and
    /// gathering when several pieces share a sheet, then folding and
    /// binding for the [`BandSides`] mode.
    ///
    /// # Examples
    ///
    /// ```
    /// use pdfcer_print::imposition::BookletSpec;
    ///
    /// let steps = BookletSpec::default().assembly_steps();
    /// assert_eq!(steps.last().map(String::as_str), Some("Staple along the fold."));
    /// ```
    #[must_use]
    pub fn assembly_steps(&self) -> Vec<String> {
        let b = &self.bands;
        let mut steps: Vec<&str> = Vec::new();
        if b.per_sheet > 1 {
            steps.push(if b.cut_marks {
                "Cut each sheet apart along the printed cut lines."
            } else {
                "Cut each sheet apart along the band edges."
            });
            steps.push(match (b.order, b.sides) {
                (BandOrder::CutAndStack, BandSides::Double) => {
                    "Nest the piles in band order, the first band's pile outermost."
                }
                (BandOrder::CutAndStack, _) => {
                    "Stack the piles in band order, the first band's pile on top."
                }
                (BandOrder::Sequential, _) => {
                    "Gather the pieces in order: each sheet's bands in turn, sheet after sheet."
                }
                (BandOrder::Repeat, _) => {
                    "Each pile is one complete copy; assemble every pile the same way."
                }
            });
        }
        steps.extend_from_slice(match b.sides {
            BandSides::Double => &[
                "Fold the stack in half, the first sheet on the outside.",
                "Staple along the fold.",
            ],
            BandSides::SinglePasted => &[
                "Glue each outer face back to back with the inner face that follows it.",
                "Nest the glued sheets in order and fold them in half.",
                "Staple along the fold.",
            ],
            BandSides::SingleFolded => &[
                "Fold each leaf in half with the print on the outside.",
                "Stack the leaves in order, the first leaf on top.",
                "Bind along the open edges: staple, stab or comb.",
            ],
        });
        steps.into_iter().map(String::from).collect()
    }

    /// The steps as one short line, for the sheet margin.
    #[must_use]
    pub fn assembly_line(&self) -> String {
        let b = &self.bands;
        let mut parts: Vec<&str> = Vec::new();
        if b.per_sheet > 1 {
            parts.push("cut apart at the bands");
            parts.push(match (b.order, b.sides) {
                (BandOrder::CutAndStack, BandSides::Double) => "nest piles, first band outermost",
                (BandOrder::CutAndStack, _) => "stack piles, first band on top",
                (BandOrder::Sequential, _) => "keep pieces in band then sheet order",
                (BandOrder::Repeat, _) => "each pile is one copy",
            });
        }
        parts.push(match b.sides {
            BandSides::Double => "fold in half, first sheet outside, staple the fold",
            BandSides::SinglePasted => {
                "glue each outer face to the inner face after it, nest, fold, staple the fold"
            }
            BandSides::SingleFolded => {
                "fold each leaf print-out, stack in order, bind the open edges"
            }
        });
        format!("Assembly: {}.", parts.join("; "))
    }

    /// The lines of the appended instruction page for a printable area of
    /// `printable_pt`: a title, then the numbered steps. Empty unless
    /// [`BookletBands::instructions`] is [`BookletInstructions::Page`].
    #[must_use]
    pub fn instruction_page(&self, printable_pt: (f64, f64)) -> Vec<InstructionLine> {
        if self.bands.instructions != BookletInstructions::Page {
            return Vec::new();
        }
        let inset = 24.0_f64.min(printable_pt.0 / 10.0);
        let width = (printable_pt.0 - 2.0 * inset).max(1.0);
        let title = "How to assemble this booklet".to_owned();
        let mut lines = vec![InstructionLine::fitted(title, (inset, inset), width, 16.0)];
        let mut y = inset + 32.0;
        for (i, step) in self.assembly_steps().into_iter().enumerate() {
            let line =
                InstructionLine::fitted(format!("{}. {step}", i + 1), (inset, y), width, 11.0);
            y += 20.0;
            lines.push(line);
        }
        lines
    }

    /// The area the bands are planned in, inside a printable area of
    /// `printable_pt`, and the margin line below it: the whole area and
    /// `None` unless [`BookletInstructions::Margin`] is asked for.
    pub(in crate::imposition) fn band_area(
        &self,
        printable_pt: (f64, f64),
    ) -> (Rect, Option<InstructionLine>) {
        let (w, h) = printable_pt;
        if self.bands.instructions != BookletInstructions::Margin {
            return (Rect::new(0.0, 0.0, w, h), None);
        }
        let top = h - INSTRUCTION_STRIP_PT;
        let line = InstructionLine::fitted(self.assembly_line(), (0.0, top), w, MARGIN_TEXT_PT);
        let rise = (INSTRUCTION_STRIP_PT - line.rect.height) / 2.0;
        let line = InstructionLine {
            rect: Rect::new(0.0, top + rise, w, line.rect.height),
            ..line
        };
        (Rect::new(0.0, 0.0, w, top.max(0.0)), Some(line))
    }
}

/// `area` as it lies on `side`: a back face mirrors the front's area over
/// the edge the sheet turns on (rows for a stacked binding, columns
/// otherwise), so the bands of both faces stay back to back.
pub(in crate::imposition) fn side_area(
    area: Rect,
    printable_pt: (f64, f64),
    side: BookletSide,
    binding: Binding,
) -> Rect {
    match side {
        BookletSide::Front => area,
        BookletSide::Back if binding.is_stacked() => Rect::new(
            area.x,
            printable_pt.1 - area.bottom(),
            area.width,
            area.height,
        ),
        BookletSide::Back => Rect::new(
            printable_pt.0 - area.right(),
            area.y,
            area.width,
            area.height,
        ),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const LETTER: (f64, f64) = (612.0, 792.0);

    fn spec(sides: BandSides, per_sheet: usize, instructions: BookletInstructions) -> BookletSpec {
        BookletSpec {
            auto_rotate: true,
            bands: BookletBands {
                per_sheet,
                sides,
                instructions,
                ..BookletBands::default()
            },
            ..BookletSpec::default()
        }
    }

    #[test]
    fn none_changes_nothing() {
        let plain = BookletSpec {
            auto_rotate: true,
            ..BookletSpec::default()
        };
        let none = spec(BandSides::Double, 1, BookletInstructions::None);
        assert_eq!(plain, none);
        let layout = plan_booklet(LETTER, &[LETTER; 8], &none).unwrap();
        assert_eq!(layout.margin_instruction, None);
        assert!(none.instruction_page(LETTER).is_empty());
    }

    #[test]
    fn a_plain_booklet_folds_nests_and_staples() {
        let steps = BookletSpec::default().assembly_steps();
        assert_eq!(
            steps,
            [
                "Fold the stack in half, the first sheet on the outside.",
                "Staple along the fold."
            ]
        );
        let page = spec(BandSides::Double, 1, BookletInstructions::Page).instruction_page(LETTER);
        assert_eq!(page.len(), 3);
        assert_eq!(page[0].text, "How to assemble this booklet");
        assert_eq!(page[2].text, "2. Staple along the fold.");
        assert!(page.iter().all(|l| l.rect.right() <= LETTER.0));
    }

    #[test]
    fn each_mode_names_its_own_assembly() {
        let cut = spec(BandSides::SingleFolded, 2, BookletInstructions::Page);
        let steps = cut.assembly_steps();
        assert_eq!(steps[0], "Cut each sheet apart along the band edges.");
        assert!(steps[1].starts_with("Stack the piles"));
        assert_eq!(
            steps.last().unwrap(),
            "Bind along the open edges: staple, stab or comb."
        );
        let pasted = spec(BandSides::SinglePasted, 1, BookletInstructions::Page);
        assert!(pasted.assembly_steps()[0].starts_with("Glue each outer face"));
        assert!(cut.assembly_line().contains("fold each leaf print-out"));
    }

    /// The bands shrink above a strip on every front; nothing overlaps it,
    /// and backs mirror over the turning edge.
    #[test]
    fn margin_reserves_a_strip_below_the_bands() {
        let mut margin = spec(BandSides::Double, 2, BookletInstructions::Margin);
        margin.bands.cut_marks = true;
        let layout = plan_booklet(LETTER, &[LETTER; 8], &margin).unwrap();
        let line = layout.margin_instruction.clone().expect("a margin line");
        let top = LETTER.1 - INSTRUCTION_STRIP_PT;
        assert!(
            line.rect.y >= top && line.rect.bottom() <= LETTER.1,
            "{line:?}"
        );
        assert!(line.text.starts_with("Assembly: cut apart at the bands"));
        for s in layout.slots.iter().filter(|s| s.side == BookletSide::Front) {
            assert!(s.cell.bottom() <= top + 1e-9, "{s:?}");
        }
        assert!(layout.cut_marks.iter().any(|m| m.from.1 == top));
        let mut tall = margin;
        tall.binding = Binding::LeftTall;
        let layout = plan_booklet(LETTER, &[LETTER; 8], &tall).unwrap();
        for s in layout.slots.iter().filter(|s| s.side == BookletSide::Back) {
            assert!(s.cell.y >= INSTRUCTION_STRIP_PT - 1e-9, "{s:?}");
        }
    }
}
