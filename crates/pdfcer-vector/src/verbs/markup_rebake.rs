//! Re-baking a `/FreeText` annotation's appearance from the words now in its
//! `/Contents`.

use pdfcer_forms::annot_author;
use pdfcer_forms::verbs::markup_ap;
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_session::apply::SessionHost;

use super::markup_regen::{RegeneratedMarkup, regenerate_markup_appearance};

/// Re-bake a `/FreeText`'s `/AP` `/N` from the words now in its
/// `/Contents`, when and only when the appearance on disk is one pdfcer
/// would have drawn.
///
/// It is `/FreeText` only: a sticky note's `/Contents` is shown by the
/// reader's popup and never painted, and a `/Stamp`'s is a comment about the
/// stamp, so both are already correct.
///
/// `before` is the state the file is in and `after` already carries the new
/// `/Contents`. The spec and the appearance comparison both read `before`:
/// the measurement is "does the stream on disk match a bake of the words
/// that were there when it was drawn". Reading them from `after` compares
/// the new words against the old picture, never matches, and silently
/// disables the re-bake. `after` is only the base for the keys this verb
/// does not own.
///
/// The byte comparison answers two questions at once. `multiline` is not
/// recoverable from the dictionary (§12.5.6.6 gives the subtype no such key),
/// so the original text is baked both ways and each compared to the bytes on
/// disk: a match says which layout drew it and that the appearance is
/// pdfcer's own, so re-baking is lossless; no match means it is foreign
/// (Acrobat's, a designer's, anything with a shadow or image in it) and it
/// is left alone and reported.
///
/// Returns `None` when the annotation is not a `/FreeText`, its spec cannot
/// be read, the new text cannot be laid out, or the appearance is foreign.
pub fn rebake_free_text_appearance<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    before: &Dict,
    after: &Dict,
    new_text: &str,
) -> Option<RegeneratedMarkup> {
    let original = annot_author::text_spec_from_dict(host.core(), before).ok()?;
    let annot_author::TextAnnotSpec::FreeText {
        rect,
        text: old_text,
        font,
        font_size,
        color,
        quadding,
        border,
        border_width,
        frame,
        ..
    } = original
    else {
        return None;
    };

    // Which layout drew what is on disk? Measured, not assumed, through the
    // shared helper so this and the style verb cannot disagree about it.
    let spec_with = |text: &str, multiline: bool| annot_author::TextAnnotSpec::FreeText {
        rect,
        text: text.to_owned(),
        font,
        font_size,
        color,
        quadding,
        multiline,
        border,
        border_width,
        frame: frame.clone(),
    };
    let multiline =
        markup_ap::measure_free_text_multiline(host.core(), before, &spec_with(&old_text, false))?;

    let authored = annot_author::build_text_annotation(&spec_with(new_text, multiline)).ok()?;
    // The regeneration plumbing is shared with restyle, so the
    // appearance-slot rules (which refuse to rewrite a stream a second
    // annotation also references) apply here exactly as they do there.
    regenerate_markup_appearance(
        host,
        annot_id,
        after,
        annot_author::AuthoredAppearance {
            annot: authored.annot,
            ap_dict: authored.ap_dict,
            ap_content: authored.ap_content,
            rect: authored.rect,
        },
    )
    .ok()
}
