//! The layout that keeps a block's line breaks: every source line keeps its
//! words and its x, and only the baselines move, to the leading.

use std::collections::HashMap;

use super::{
    AlignmentSource, Block, BlockAlignment, DetectedAlignment, EditableTextModel, Layout,
    LineFrame, ReflowDiagnostics, ReflowError, ReflowLine, ReflowRequest, WordTok,
    alignment_disclosure, join_word_text,
};
use crate::model::GlyphRef;

/// One [`ReflowLine`] per source line that holds a word, at its source x,
/// on the baseline `frame.leading` below the line above it.
///
/// # Errors
///
/// [`ReflowError::KeepWithAlignment`] / [`ReflowError::KeepWithWrapWidth`]
/// when `req` also asks for an alignment or a wrap width.
pub(super) fn layout(
    model: &EditableTextModel<'_>,
    block: &Block,
    req: &ReflowRequest,
    words: &[WordTok],
    frame: &LineFrame,
    size: f64,
    diagnostics: &mut ReflowDiagnostics,
) -> Result<Layout, ReflowError> {
    if req.alignment.is_some() {
        return Err(ReflowError::KeepWithAlignment);
    }
    if req.wrap_width.is_some() {
        return Err(ReflowError::KeepWithWrapWidth);
    }
    let rows = source_rows(model, block);
    let row_of = |w: &WordTok| w.glyphs.first().and_then(|g| rows.get(g)).copied();
    let mut lines = Vec::new();
    let mut start = 0;
    for chunk in words.chunk_by(|a, b| row_of(a) == row_of(b)) {
        let range = start..start + chunk.len();
        start = range.end;
        let row = chunk.first().and_then(row_of).unwrap_or(lines.len());
        let (origin_x, natural_width) = extent(model, chunk);
        lines.push(ReflowLine {
            text: join_word_text(words, range.clone()),
            gap_count: range.len().saturating_sub(1),
            words: range,
            origin_x,
            baseline_y: frame.first_baseline - frame.leading * (row as f64),
            natural_width,
            is_overflowing_word: false,
            justified_slack: None,
        });
    }
    diagnostics.lines_after = lines.len();
    let alignment = DetectedAlignment {
        alignment: BlockAlignment::Left,
        source: AlignmentSource::NotApplied,
        left_ragged_pt: 0.0,
        right_ragged_pt: 0.0,
        mid_ragged_pt: 0.0,
        tolerance_pt: 0.0,
    };
    disclose(diagnostics, &alignment, req.leading.is_some());
    Ok(Layout {
        alignment,
        wrap_width: frame.wrap_width,
        new_bbox: frame.block_box(block.line_indices.len(), size),
        lines,
    })
}

/// Each block glyph's source line, counted from the block's first line.
fn source_rows(model: &EditableTextModel<'_>, block: &Block) -> HashMap<GlyphRef, usize> {
    block
        .line_indices
        .iter()
        .enumerate()
        .filter_map(|(row, &li)| model.lines().get(li).map(|l| (row, l)))
        .flat_map(|(row, l)| l.glyphs.iter().map(move |&g| (g, row)))
        .collect()
}

/// The source x of a line's first glyph, and the distance along the writing
/// direction from there to the end of its last glyph's advance.
fn extent(model: &EditableTextModel<'_>, line: &[WordTok]) -> (f64, f64) {
    let glyph = |g: Option<&GlyphRef>| g.and_then(|&g| model.glyph(g));
    let first = glyph(line.first().and_then(|w| w.glyphs.first()));
    let last = glyph(line.last().and_then(|w| w.glyphs.last()));
    let (Some(first), Some(last)) = (first, last) else {
        return (0.0, 0.0);
    };
    let (ux, uy) = (f64::from(first.direction.0), f64::from(first.direction.1));
    let along = f64::from(last.x - first.x) * ux + f64::from(last.y - first.y) * uy;
    (f64::from(first.x), along + f64::from(last.advance))
}

/// What a kept-breaks preview discloses: no alignment, and where the
/// leading came from.
fn disclose(diagnostics: &mut ReflowDiagnostics, alignment: &DetectedAlignment, requested: bool) {
    diagnostics.disclose(
        "reflow: a reviewable preview of the new baselines; nothing is written".to_string(),
    );
    diagnostics.disclose(alignment_disclosure(alignment));
    let leading = diagnostics.leading_pt;
    diagnostics.disclose(if requested {
        format!("reflow: baselines set {leading:.2}pt apart, the requested leading")
    } else if diagnostics.leading_estimated {
        format!(
            "reflow: no leading was requested; baselines set {leading:.2}pt apart, an estimate \
             (1.2 x size): the block has a single source line, so no baseline gap was measurable"
        )
    } else {
        format!(
            "reflow: no leading was requested; baselines set {leading:.2}pt apart, the block's \
             median source baseline gap"
        )
    });
}
