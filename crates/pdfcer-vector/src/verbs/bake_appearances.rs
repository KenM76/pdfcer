//! Writing a derived look as a real `/AP` for markup annotations that have
//! none (the opt-in half of the derived-appearance rule).

use pdfcer_annot::annot::{self, Appearance};
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation};
use pdfcer_forms::annot_author::{
    self, DERIVED_SUBTYPES, DerivedAppearance, FreeTextC, rect_array,
};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{self, Rect};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

/// One annotation [`bake_missing_appearances`] gave an `/AP`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct BakedAppearance {
    /// The annotation, unchanged in identity.
    pub annot_id: ObjId,
    /// Its `/Subtype`.
    pub subtype: String,
    /// The new `/AP /N` form XObject.
    pub ap_id: ObjId,
    /// `/Rect` was rewritten to hold the look (e.g. a line's end caps); see
    /// [`annot_author::DerivedAppearance::place`].
    pub rect_changed: bool,
    /// What was settled rather than read (font substitution, `/C` reading).
    pub notes: Vec<String>,
}

/// One annotation [`bake_missing_appearances`] left as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SkippedAppearance {
    /// The annotation.
    pub annot_id: ObjId,
    /// Its `/Subtype`.
    pub subtype: String,
    /// Why, in words.
    pub reason: String,
}

/// What [`bake_missing_appearances`] did.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct BakeAppearancesOutcome {
    /// Annotations that now carry an `/AP`, in page order.
    pub baked: Vec<BakedAppearance>,
    /// Annotations of a derivable subtype that were left without one.
    pub skipped: Vec<SkippedAppearance>,
}

/// An in-class annotation with no `/AP /N`, and its dictionary.
struct Candidate {
    id: ObjId,
    subtype: String,
    rect: Option<Rect>,
    locked: bool,
    dict: Dict,
}

/// `AnnotationsMut::bake_missing_appearances`: write the look pdfcer draws for
/// each `/AP`-less markup annotation as its `/AP /N`, one undo entry; nothing
/// to bake commits nothing.
///
/// # Errors
///
/// [`AnnotEditError::DocumentEncrypted`] (no annotate permission), the
/// certification gate, [`AnnotEditError::ObjectCreationWouldExposeHiddenObjects`]
/// when there is something to bake, [`AnnotEditError::ObjectNumbersExhausted`],
/// and page-tree errors.
pub fn bake_missing_appearances<H: SessionHost + ?Sized>(
    host: &mut H,
    free_text_c: FreeTextC,
) -> Result<BakeAppearancesOutcome, AnnotEditError> {
    let core = host.core();
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    check_certification_for_annotation(core)?;
    let mut outcome = BakeAppearancesOutcome::default();
    let mut derived = Vec::new();
    for c in bake_candidates(core)? {
        let skip = |reason: String| SkippedAppearance {
            annot_id: c.id,
            subtype: c.subtype.clone(),
            reason,
        };
        if c.locked {
            outcome.skipped.push(skip("it is locked".to_owned()));
            continue;
        }
        match annot_author::derive_appearance(core, &c.dict, free_text_c) {
            Ok(look) => derived.push((c, look)),
            Err(why) => outcome.skipped.push(skip(why.reason)),
        }
    }
    if derived.is_empty() {
        return Ok(outcome);
    }
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AnnotEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let mut objects = Vec::new();
    for (c, look) in derived {
        outcome
            .baked
            .push(bake_one(host.core_mut(), c, look, &mut objects)?);
    }
    apply::commit(
        host,
        Command {
            kind: CommandKind::BakeAppearances {
                count: outcome.baked.len(),
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(outcome)
}

/// Every indirect, derivable-subtype annotation with no `/AP /N`.
fn bake_candidates(core: &SessionCore) -> Result<Vec<Candidate>, AnnotEditError> {
    let mut out = Vec::new();
    for slot in page_tree::page_slots(core)? {
        for annot in annot::page_annotations(core, slot.id) {
            let subtype = annot.subtype_label();
            if !DERIVED_SUBTYPES.contains(&subtype.as_str())
                || !matches!(annot.appearance, Appearance::None)
            {
                continue;
            }
            let Some(id) = annot.id else { continue };
            let Some(Object::Dict(dict)) = core.value(id) else {
                continue;
            };
            out.push(Candidate {
                id,
                subtype,
                rect: annot.rect,
                locked: annot.flags.locked(),
                dict: dict.clone(),
            });
        }
    }
    Ok(out)
}

/// Stage the `/AP /N` stream and the annotation's new dictionary.
fn bake_one(
    core: &mut SessionCore,
    c: Candidate,
    look: DerivedAppearance,
    objects: &mut Vec<ObjectWrite>,
) -> Result<BakedAppearance, AnnotEditError> {
    let placed = look.place(c.rect);
    let number = core
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    let ap_id = ObjId::new(number, 0);
    let mut ap_dict = placed.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(look.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let data_span = core.stage_bytes(&look.ap_content);
    objects.push(ObjectWrite {
        id: ap_id,
        before: None,
        after: Some(Object::Stream(Stream {
            dict: ap_dict,
            data_span,
        })),
    });
    let mut updated = c.dict;
    if placed.rect_changed {
        updated.insert(Name::from(b"Rect"), rect_array(placed.rect));
    }
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    updated.insert(Name::from(b"AP"), Object::Dict(ap));
    objects.push(ObjectWrite {
        id: c.id,
        before: core.state.get(&c.id).cloned(),
        after: Some(Object::Dict(updated)),
    });
    Ok(BakedAppearance {
        annot_id: c.id,
        subtype: c.subtype,
        ap_id,
        rect_changed: placed.rect_changed,
        notes: look.notes,
    })
}
