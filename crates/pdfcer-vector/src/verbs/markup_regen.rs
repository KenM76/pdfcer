//! Regenerating a markup annotation's appearance: the two object writes a
//! restyle or reshape stages, and the one undoable command that commits them.
//!
//! One route for every verb that redraws a markup from its geometry, so a
//! cloud bakes the same whichever verb touched it.

use pdfcer_annot::verbs::{AnnotEditError, ap_opacity, existing_appearance_id};
use pdfcer_forms::annot_author;
use pdfcer_forms::verbs::markup_ap::{self, AppearanceSlot};
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::Command;
use pdfcer_session::kind::CommandKind;

use crate::annot_outcome::AppearanceWrite;

/// The two object writes of a markup regeneration, staged but not yet
/// committed. See `EditSession::regenerate_markup_appearance`.
pub struct RegeneratedMarkup {
    /// The replacement annotation dictionary. The caller may still add
    /// keys the bake does not own (`/CA`, `/M`) before committing.
    pub updated: Dict,
    /// The `/AP` `/N` stream's object id — existing (in place) or new.
    pub ap_id: ObjId,
    /// The stream object itself, its bytes already staged.
    pub ap_stream: Object,
    /// How `ap_id` relates to what the file had.
    pub appearance: AppearanceWrite,
    /// The recomputed `/Rect`.
    pub rect_after: page_tree::Rect,
}

/// Put the file's own `/BM` back after a regeneration has merged pdfcer's
/// authored keys over it.
///
/// # Why `/BM` is not pdfcer's to overwrite, and not pdfcer's to delete
///
/// `/BM` on an **annotation dictionary** (as opposed to in a graphics state)
/// is the blend mode a conformant reader uses when compositing that
/// annotation's appearance onto the page. It is not decoration and it is not
/// a hint: it changes the pixels.
///
/// It is easy to believe otherwise, because ISO 32000-2 as printed lists
/// `BM` among the keys a reader *"shall ignore … when rendering the
/// appearance dictionary"*. **The PDF Association errata (issue #56, closed
/// 2021-07-09, label `ISO approved`) REMOVED `BM` from that list** while
/// adding `MK` to it — see
/// `iso32000__s__12.5.6.19.md` §4.3 in the spec corpus. So the printed
/// standard and the standard-as-corrected disagree about this exact key, and
/// the corrected reading is the operative one: `/BM` is honoured.
///
/// # What this function decides
///
/// **The file's `/BM` wins over pdfcer's.** pdfcer authors `/BM /Multiply`
/// for a `/Highlight` (so overlapping highlights do not darken), and that is
/// the right *default for a highlight pdfcer is creating from nothing*. It is
/// not a licence to retype an existing annotation's blend mode during an
/// unrelated restyle — an operator who set `/Darken` in Acrobat and then
/// changed the colour in pdfcer did not ask for `/Multiply`.
///
/// A file with no `/BM` keeps whatever the authoring path supplied, which
/// preserves the highlight default exactly as before.
///
/// # The two routes had drifted, and neither looked wrong on its own reading
///
/// - **resize** merged authored keys over a clone of the file's dictionary
///   and never cleared `/BM`, so a foreign blend mode survived — by
///   accident rather than by decision, and only until an authored `/BM`
///   could overwrite it. (Measured: it survives. See the note at that
///   branch for why its collision case is unreachable today.)
/// - **restyle / reshape** — this caller — listed `/BM` among the keys it
///   cleared before merging, so a foreign blend mode was **deleted
///   outright**, silently, with no [`DroppedProperty`] to report it.
///   Deleting a key that changes how an annotation composites is a
///   rendering change wearing a normalisation's clothes.
///
/// A guard applied to one member of a family and not the rest is invisible
/// precisely because the guarded member looks correct.
///
/// Nothing is disclosed here because nothing is lost. Rule 4 cuts both ways —
/// reporting a loss that did not happen trains the operator to discount the
/// reports that matter.
fn preserve_blend_mode(before: &Dict, updated: &mut Dict) {
    if let Some(bm) = before.get(b"BM") {
        updated.insert(Name::from(b"BM"), bm.clone());
    }
}

/// A fresh object number for the appearance stream, refused while hidden
/// objects would be exposed. Only the paths that create an object pay the
/// `/Size` guard `set_info_field` established.
fn allocate_appearance_id<H: SessionHost + ?Sized>(host: &mut H) -> Result<ObjId, AnnotEditError> {
    let suppressed = host.core().base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AnnotEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let number = host
        .core_mut()
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

/// The file's dictionary with every key `build_appearance` owns replaced by
/// the authored one; every key this verb does not own survives. `/BM` is
/// not on the removal list (see [`preserve_blend_mode`]).
fn merge_authored_keys(current: &Dict, authored: &Dict) -> Dict {
    let mut updated = current.clone();
    for key in [
        &b"Rect"[..],
        b"C",
        b"IC",
        b"BS",
        b"LE",
        b"L",
        b"Vertices",
        b"InkList",
        b"QuadPoints",
    ] {
        updated.remove(key);
    }
    for (key, value) in authored.0.iter() {
        // /Type and /Subtype are re-asserted identically.
        updated.insert(key.clone(), value.clone());
    }
    preserve_blend_mode(current, &mut updated);
    updated
}

/// Build the two object writes a markup regeneration consists of — the
/// annotation dictionary with its geometry keys replaced, and the
/// `/AP` `/N` stream — without committing them.
///
/// Factored out of `EditSession::set_markup_style` in `Pass 255.0`
/// so that restyle and reshape are **one** regeneration route: same
/// slot choice (reuse / copy-on-write / create), same key ownership,
/// same `/Size` guard. Two copies of this would be two chances for a
/// cloud to bake differently depending on which verb touched it.
///
/// Stages the appearance bytes and may allocate an object number, so
/// it is `&mut self`; the caller decides what else goes into the
/// dictionary (a `/CA`, an `/M`) and then commits via
/// `EditSession::commit_regenerated_markup`.
pub fn regenerate_markup_appearance<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    current: &Dict,
    authored: annot_author::AuthoredAppearance,
) -> Result<RegeneratedMarkup, AnnotEditError> {
    // Where does the new appearance go? Three cases, cheapest first.
    let ap_slot = markup_ap::appearance_slot(host.core(), annot_id, current)?;
    let new_ap_id = match ap_slot {
        AppearanceSlot::Reuse(id) => id,
        AppearanceSlot::Allocate => allocate_appearance_id(host)?,
    };

    // Build the replacement annotation dictionary: start from what the
    // file has (so every key this verb does not own survives), then
    // overwrite exactly the keys `build_appearance` owns.
    //
    // `/BM` IS NOT ON THE REMOVAL LIST, and it used to be. See
    // `preserve_blend_mode` for why deleting it was a silent rendering
    // change rather than the harmless normalisation it looked like.
    let mut updated = merge_authored_keys(current, &authored.annot);
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(new_ap_id));
    updated.insert(Name::from(b"AP"), Object::Dict(ap));

    // The appearance stream object.
    let mut ap_dict = authored.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let ap_span = host.core_mut().stage_bytes(&authored.ap_content);
    let ap_stream = Object::Stream(Stream {
        dict: ap_dict,
        data_span: ap_span,
    });

    let appearance = match ap_slot {
        AppearanceSlot::Reuse(id) => AppearanceWrite::InPlace(id),
        AppearanceSlot::Allocate => match existing_appearance_id(current) {
            Some(from) => AppearanceWrite::CopiedOnWrite {
                from,
                to: new_ap_id,
            },
            None => AppearanceWrite::Created(new_ap_id),
        },
    };

    Ok(RegeneratedMarkup {
        updated,
        ap_id: new_ap_id,
        ap_stream,
        appearance,
        rect_after: authored.rect,
    })
}

/// Commit a [`RegeneratedMarkup`] as one undoable command of `kind`. The
/// appearance is drawn at the `/CA` the dictionary ends up with (ISO 32000-1
/// Table 170), whichever verb set it.
///
/// # Errors
///
/// For a translucent annotation only, the two
/// [`ap_opacity::stage_appearance`] raises.
pub fn commit_regenerated_markup<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    regen: RegeneratedMarkup,
    kind: CommandKind,
) -> Result<(), AnnotEditError> {
    let core = host.core_mut();
    let mut objects = Vec::new();
    ap_opacity::stage_look_of(
        core,
        &regen.updated,
        regen.ap_id,
        regen.ap_stream,
        &mut objects,
    )?;
    objects.insert(0, core.dict_write(annot_id, regen.updated));
    let command = Command {
        kind,
        objects,
        removals: Vec::new(),
        trailer: None,
    };
    apply::commit(host, command);
    Ok(())
}
