//! Writing a derived look as a real `/AP` for markup annotations that have
//! none (the opt-in half of the derived-appearance rule).

use pdfcer_annot::annot::{self, Appearance};
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation};
use pdfcer_forms::annot_author::{
    self, DERIVED_SUBTYPES, DerivedAppearance, FreeTextC, rect_array,
};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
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
    /// `/CA` when below 1: the opacity the look is painted at unbaked.
    alpha: Option<f64>,
    dict: Dict,
}

/// `AnnotationsMut::bake_missing_appearances`: write the look pdfcer draws for
/// each `/AP`-less markup annotation as its `/AP /N`, one undo entry; nothing
/// to bake commits nothing.
///
/// A `/CA` below 1 is drawn into the stream, as an isolated transparency
/// group painted at that opacity, because a reader does not apply `/CA`
/// over an appearance stream (ISO 32000-1 Table 170: "if the compliant
/// viewer regenerates the annotation's appearance stream, it may incorporate
/// the CA value into the stream's content"). The `/CA` key is kept.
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
    bake(host, free_text_c, true)
}

/// [`bake_missing_appearances`] with every look written opaque, whatever the
/// annotation's `/CA`: for a target that forbids transparency (PDF/A-1,
/// ISO 19005-1 §6.4), whose caller also sets `/CA` to 1.
///
/// # Errors
///
/// Those of [`bake_missing_appearances`].
pub fn bake_missing_appearances_opaque<H: SessionHost + ?Sized>(
    host: &mut H,
    free_text_c: FreeTextC,
) -> Result<BakeAppearancesOutcome, AnnotEditError> {
    bake(host, free_text_c, false)
}

fn bake<H: SessionHost + ?Sized>(
    host: &mut H,
    free_text_c: FreeTextC,
    at_ca: bool,
) -> Result<BakeAppearancesOutcome, AnnotEditError> {
    let core = host.core();
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted);
    }
    check_certification_for_annotation(core)?;
    let mut outcome = BakeAppearancesOutcome::default();
    let mut derived = Vec::new();
    for mut c in bake_candidates(core)? {
        c.alpha = c.alpha.filter(|_| at_ca);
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
                alpha: annot.constant_alpha.filter(|a| *a < 1.0),
                dict: dict.clone(),
            });
        }
    }
    Ok(out)
}

/// The form that paints the look `(dict, content)` at `alpha` as one object:
/// the look becomes an isolated transparency group (§11.6.6) staged into
/// `objects`, and the returned form keeps the look's `/BBox` and `/Matrix`
/// and paints that group under an `ExtGState` `/CA` and `/ca` of `alpha`.
fn at_opacity(
    core: &mut SessionCore,
    dict: Dict,
    content: &[u8],
    alpha: f64,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(Dict, Vec<u8>), AnnotEditError> {
    let mut outer = dict.clone();
    let mut inner = dict;
    inner.remove(b"Matrix");
    let mut group = Dict::new();
    group.insert(Name::from(b"S"), Object::Name(Name::from(b"Transparency")));
    group.insert(Name::from(b"I"), Object::Boolean(true));
    inner.insert(Name::from(b"Group"), Object::Dict(group));
    let inner_id = core
        .new_stream(inner, content, objects)
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    let mut gs = Dict::new();
    gs.insert(Name::from(b"CA"), Object::Real(alpha));
    gs.insert(Name::from(b"ca"), Object::Real(alpha));
    let mut states = Dict::new();
    states.insert(Name::from(b"pdfceGs1"), Object::Dict(gs));
    let mut forms = Dict::new();
    forms.insert(Name::from(b"pdfceGr1"), Object::Reference(inner_id));
    let mut resources = Dict::new();
    resources.insert(Name::from(b"ExtGState"), Object::Dict(states));
    resources.insert(Name::from(b"XObject"), Object::Dict(forms));
    outer.insert(Name::from(b"Resources"), Object::Dict(resources));
    Ok((outer, b"/pdfceGs1 gs /pdfceGr1 Do".to_vec()))
}

/// Stage the `/AP /N` stream and the annotation's new dictionary.
fn bake_one(
    core: &mut SessionCore,
    c: Candidate,
    look: DerivedAppearance,
    objects: &mut Vec<ObjectWrite>,
) -> Result<BakedAppearance, AnnotEditError> {
    let placed = look.place(c.rect);
    let (ap_dict, ap_content) = match c.alpha {
        Some(alpha) => at_opacity(core, placed.ap_dict, &look.ap_content, alpha, objects)?,
        None => (placed.ap_dict, look.ap_content),
    };
    let ap_id = core
        .new_stream(ap_dict, &ap_content, objects)
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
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
