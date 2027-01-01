//! The disclosures a reflow-apply makes about what it wrote.

use super::reflow::{LineBreaks, ReflowPreview};
use super::reflow_style::{BlockFonts, Emitted};
use crate::edit::trust_disclosure;

/// What the apply did to the block's lines, and that the layout was chosen
/// by pdfcer rather than stated by the file.
fn layout_notes(block_index: usize, preview: &ReflowPreview) -> [String; 2] {
    if preview.line_breaks == LineBreaks::Keep {
        return [
            format!(
                "reflow: block {block_index} kept its {} line(s) and every word's x; only the \
                 baselines moved, to {:.2}pt apart; no alignment was detected or applied and \
                 nothing was re-wrapped; only the block's own content-stream object was \
                 re-emitted, everything else is byte-verbatim (R32/R46, minimal-diff)",
                preview.lines_after, preview.leading,
            ),
            "reflow: the line breaks are the ones pdfcer READ from glyph positions (ISO 32000-1 \
             §14.8 S1-S9); the file never stated them"
                .to_owned(),
        ];
    }
    [
        format!(
            "reflow: block {block_index} re-wrapped from {} to {} line(s) (alignment {}); only the \
         block's own content-stream object was re-emitted — everything else is byte-verbatim \
         (R32/R46, minimal-diff)",
            preview.lines_before,
            preview.lines_after,
            preview.alignment.alignment.as_str(),
        ),
        "reflow: the new line breaks, per-line origins and block box are DERIVED layout the file \
         never stated (ISO 32000-1 §14.8 S1-S9) — this was an explicit, reviewable re-wrap \
         (decision 015 §3.3/R75), not a silent re-layout"
            .to_owned(),
    ]
}

/// The disclosures of what the apply stage itself did.
pub(super) fn apply_disclosures(
    block_index: usize,
    preview: &ReflowPreview,
    fonts: &BlockFonts,
    emitted: &Emitted,
) -> Vec<String> {
    let mut disclosures: Vec<String> = fonts
        .order
        .iter()
        .filter_map(|n| fonts.info.get(n))
        .map(|f| trust_disclosure(f.embedded, &f.base_font))
        .collect();
    disclosures.push(
        "save: this reflow was written INCREMENTALLY (R34/R70); the prior text survives in the \
         document's revision history by design. To truly remove text, use redaction (Pass 8) — a \
         distinct, security operation."
            .to_owned(),
    );
    disclosures.extend(layout_notes(block_index, preview));
    disclosures.push(
        "reflow: every glyph kept its own code, font, size, text state and colour, and the \
         source's positioning inside each word (TJ kerning, §9.4.3) was kept; no new pair \
         kerning was applied"
            .to_owned(),
    );
    if emitted.synthetic_spaces > 0 {
        disclosures.push(format!(
            "reflow: {} word gap(s) were written with a code-32 space the block never showed, \
             at an assumed width of {:.2}pt",
            emitted.synthetic_spaces, preview.diagnostics.space_width_pt,
        ));
    }
    if emitted.positioned_gaps > 0 {
        disclosures.push(format!(
            "reflow: {} word gap(s) were written as a TJ displacement of {:.2}pt (§9.4.3), not \
             a glyph: the font has no space glyph to show",
            emitted.positioned_gaps, preview.diagnostics.space_width_pt,
        ));
    }
    if emitted.pinned_gaps > 0 {
        disclosures.push(format!(
            "reflow: {} word gap(s) carry a TJ displacement (§9.4.3) so the word after each \
             starts at its source x",
            emitted.pinned_gaps,
        ));
    }
    if emitted.leak_closed {
        disclosures.push(
            "reflow: the re-emitted text object leaves text state, colour or font different \
             from what followed the block, so an explicit restore was appended inside the text \
             object (R88 restore-by-value — q/Q are not permitted inside BT … ET, §8.2 Table \
             51). Content following the block is therefore unaffected."
                .to_owned(),
        );
    }
    if emitted.justified_lines > 0 {
        disclosures.push(format!(
            "reflow: {} full line(s) were JUSTIFIED — inter-word slack distributed as per-gap TJ \
             numbers (§9.4.3); the last line of the paragraph is left un-stretched (decision 015 \
             §3.1)",
            emitted.justified_lines,
        ));
    }
    disclosures
}

/// The preview's still-true disclosures, and the overflow, tagging and
/// multi-stream notes.
pub(super) fn carried_disclosures(
    disclosures: &mut Vec<String>,
    preview: &ReflowPreview,
    mcid: Option<i64>,
    extra_emptied: u64,
) {
    // Preview notes about the READ-ONLY stage would be false here.
    for note in &preview.diagnostics.disclosures {
        let preview_only = note.contains("READ-ONLY")
            || note.contains("nothing is written")
            || note.contains("not applied");
        if !preview_only && !disclosures.contains(note) {
            disclosures.push(note.clone());
        }
    }
    if let Some(ov) = preview.overflow {
        if ov.past_bottom_pt > 0.0 {
            disclosures.push(format!(
                "reflow: the re-wrap grows the block {:.1}pt past the page bottom (cropbox); {} \
                 line(s) fall outside the visible page — the content was EMITTED at its true \
                 off-page position, NOT clipped or dropped (decision 015 §3.5, R76)",
                ov.past_bottom_pt, ov.lines_outside,
            ));
        }
        if ov.past_right_pt > 0.0 {
            disclosures.push(format!(
                "reflow: the wrap width put the block {:.1}pt past the page RIGHT edge (cropbox), \
                 so the re-wrapped text runs off the page — EMITTED at its true off-page \
                 position, NOT clipped. The width was measured from the block's own box, which \
                 an earlier edit may have widened past the margin; re-run with an explicit width \
                 to wrap to the original margin (R148, R76)",
                ov.past_right_pt,
            ));
        }
    }
    if let Some(mcid) = mcid {
        disclosures.push(format!(
            "tagged PDF: the block is inside a marked-content sequence (/MCID {mcid}); its \
             BDC/EMC+MCID wrapper was PRESERVED (structure references stay valid), but the \
             structure tree's /ActualText and reading order were NOT updated and are now STALE \
             (a stale /ActualText wins on extraction, §14.9.4). pdfcer discloses this rather than \
             silently corrupting the accessibility tree (R72)."
        ));
    }
    if extra_emptied > 0 {
        disclosures.push(format!(
            "multi-stream page: {extra_emptied} additional /Contents stream(s) were collapsed \
             into the first and emptied so the reflow's byte offsets stay coherent."
        ));
    }
}
