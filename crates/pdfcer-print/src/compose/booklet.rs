//! Booklet composition: each face of each printed sheet is one composed
//! page, with any booklet bands, their cut lines and printed assembly
//! instructions.

use super::*;

/// Booklet: each side of each printed sheet is one composed page, in the
/// order the planner first names it. Band cut lines go on front faces.
pub(super) fn plan_booklet(
    srcs: &[Src],
    sequence: &[usize],
    req: &Request<'_>,
    spec: BookletSpec,
    notes: &mut Vec<String>,
) -> Result<Vec<Sheet>, ComposeError> {
    let base = common_rotate(srcs, sequence, "a booklet")?;
    let sizes: Vec<(f64, f64)> = sequence
        .iter()
        .filter_map(|&i| srcs.get(i))
        .map(|s| s.size())
        .collect();
    let plan = |turn: u16, spec: &BookletSpec| {
        let (_, area) = req.paper.frame(turn);
        imposition::plan_booklet((area.width, area.height), &sizes, spec)
            .map(|l| (l, area))
            .map_err(ComposeError::from)
    };
    let first = sheet_turn(base, req, false);
    let (mut layout, mut area) = plan(first, &spec)?;
    let mut rotate = first;
    if layout
        .slots
        .iter()
        .any(|s| s.fit.is_some_and(|f| f.rotated))
    {
        rotate = sheet_turn(base, req, true);
        (layout, area) = plan(
            rotate,
            &BookletSpec {
                auto_rotate: false,
                ..spec
            },
        )?;
    }
    notes.extend(layout.bands_note(&spec.bands));
    let mut sheets = booklet_sheets(&layout, sequence, area, rotate);
    sheets.extend(instruction_sheet(req, &spec));
    Ok(sheets)
}

/// One composed page per printed side, in the order the planner first
/// names it; cut lines and any margin instruction go on front faces.
fn booklet_sheets(
    layout: &imposition::BookletLayout,
    sequence: &[usize],
    area: Rect,
    rotate: u16,
) -> Vec<Sheet> {
    let at = |p: (f64, f64)| (area.x + p.0, area.y + p.1);
    let cuts: Vec<_> = layout
        .cut_marks
        .iter()
        .map(|m| (at(m.from), at(m.to)))
        .collect();
    let margin: Vec<_> = layout
        .margin_instruction
        .iter()
        .map(|l| text_of(l, area))
        .collect();
    let mut order: Vec<(usize, imposition::BookletSide)> = Vec::new();
    let mut sheets: Vec<Sheet> = Vec::new();
    for slot in &layout.slots {
        let key = (slot.printed_sheet, slot.side);
        let at = order.iter().position(|k| *k == key).unwrap_or_else(|| {
            order.push(key);
            let front = slot.side == imposition::BookletSide::Front;
            sheets.push(Sheet {
                rotate,
                lines: if front { cuts.clone() } else { Vec::new() },
                texts: if front { margin.clone() } else { Vec::new() },
                ..Sheet::default()
            });
            order.len() - 1
        });
        let (Some(fit), Some(&source), Some(sheet)) = (
            slot.fit,
            slot.source.and_then(|s| sequence.get(s)),
            sheets.get_mut(at),
        ) else {
            continue;
        };
        sheet.items.push(Item {
            source,
            rect: moved(fit.rect, area),
            crop: None,
        });
    }
    sheets
}

/// An instruction line as sheet text: baseline origin, size, text.
fn text_of(line: &imposition::InstructionLine, area: Rect) -> ((f64, f64), f64, String) {
    let r = moved(line.rect, area);
    (
        (r.x, r.bottom() - 0.22 * r.height),
        r.height,
        line.text.clone(),
    )
}

/// The appended page of assembly steps, upright, when the spec asks for
/// one.
fn instruction_sheet(req: &Request<'_>, spec: &BookletSpec) -> Option<Sheet> {
    let (_, area) = req.paper.frame(0);
    let lines = spec.instruction_page((area.width, area.height));
    (!lines.is_empty()).then(|| Sheet {
        texts: lines.iter().map(|l| text_of(l, area)).collect(),
        ..Sheet::default()
    })
}
