//! Drawing an annotation's `/CA` into its appearance stream.
//!
//! A reader does not apply `/CA` over an appearance stream (ISO 32000-1
//! Table 170: "the appearance stream shall specify any transparency"; ISO
//! 32000-2 §12.5.2), so a translucent annotation pdfcer draws carries its
//! opacity in the `/AP` itself. Table 170 allows exactly that: a regenerated
//! appearance "may incorporate the CA value into the stream's content".
//!
//! The construction, one for every verb: the look becomes a form XObject that
//! is a transparency group (§11.6.6), and the `/AP /N` stream paints that
//! group once under an `ExtGState` whose `/CA` and `/ca` are the opacity
//! (§11.6.4.4 Table 128). Painting the group as one object keeps a seam where
//! the look overlaps itself from darkening.

use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::session::SessionCore;

use super::AnnotEditError;

/// The resource name of the graphics state the `/AP /N` stream selects.
const GS_NAME: &[u8] = b"pdfceGs1";
/// The resource name of the group form holding the look.
const GROUP_NAME: &[u8] = b"pdfceGr1";
/// The whole content of an `/AP /N` stream that paints its look at an opacity.
const GROUP_CONTENT: &[u8] = b"/pdfceGs1 gs /pdfceGr1 Do";

/// Where an annotation's opacity shows after a verb that sets `/CA`:
/// `EditSession::set_annot_opacity`, and `EditSession::edit_widget` for a
/// field widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpacityAppearance {
    /// The annotation has no appearance stream: a reader draws it from its
    /// dictionary and applies `/CA` itself (ISO 32000-1 Table 170).
    NoAppearance,
    /// The appearance stream paints its look at the opacity now on the
    /// dictionary, so every reader shows it.
    Drawn,
    /// The appearance stream was left as it is, and a reader that follows the
    /// standard does not apply `/CA` over it (ISO 32000-2 §12.5.2).
    NotDrawn(OpacityNotDrawn),
}

/// Why an appearance stream was not redrawn at the new opacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpacityNotDrawn {
    /// `/AP /N` is a dictionary of appearance states (§12.5.5), or `/AP` is
    /// not a direct dictionary naming one stream.
    AppearanceStates,
    /// The look already fades itself with its own graphics state; a second
    /// opacity over it would not be the value asked for.
    OwnTransparency,
    /// The appearance is artwork pdfcer keeps as another producer drew it: a
    /// button whose streams are not pdfcer's own drawing, or a signed
    /// signature field, whose appearance belongs to its signer.
    ForeignAppearance,
    /// The stream is shared with another annotation and the `/AP` that names
    /// it is its own object, so it cannot be pointed at a faded copy without
    /// fading the other annotation too (§12.5.2: appearances may be shared).
    SharedAppearance,
}

/// An `/AP /N` stream recognised as one [`stage_appearance`] wrote for a
/// translucent annotation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpacityGroup {
    /// The form XObject holding the look itself.
    pub look_id: ObjId,
    /// The `/CA` the group is painted at.
    pub alpha: f64,
}

/// `annot`'s `/CA` when it is a number below 1, held to `0.0..=1.0`: the
/// opacity an appearance drawn for it has to carry (ISO 32000-1 Table 170).
/// `None` for an opaque annotation, a missing key and a non-number.
#[must_use]
pub fn translucent_alpha<G: ObjectGraph + ?Sized>(graph: &G, annot: &Dict) -> Option<f64> {
    let alpha = graph.resolve(annot.get(b"CA")?).as_number()?;
    (alpha < 1.0).then_some(alpha.max(0.0))
}

/// Whether `ap`, an appearance stream's dictionary, is the wrapper
/// [`stage_appearance`] writes: `/Resources` holding exactly the one graphics
/// state and the one group form. Decided from the dictionary alone, so a
/// reader with no access to stream bytes can ask.
#[must_use]
pub fn opacity_group_of<G: ObjectGraph + ?Sized>(graph: &G, ap: &Dict) -> Option<OpacityGroup> {
    let resources = graph.resolve(ap.get(b"Resources")?).as_dict()?;
    let only = |map: &[u8], name: &[u8]| {
        let d = graph.resolve(resources.get(map)?).as_dict()?;
        (d.0.len() == 1).then(|| d.get(name)).flatten()
    };
    let state = graph.resolve(only(b"ExtGState", GS_NAME)?).as_dict()?;
    let look_id = only(b"XObject", GROUP_NAME)?.as_reference()?;
    Some(OpacityGroup {
        look_id,
        alpha: graph.resolve(state.get(b"CA")?).as_number()?,
    })
}

/// The stream holding the look `ap` draws: the group form when `ap` is an
/// opacity wrapper, else `ap` itself. A verb that compares an appearance with
/// what pdfcer would draw compares this one.
#[must_use]
pub fn look_stream<'a, G: ObjectGraph + ?Sized>(graph: &'a G, ap: &'a Stream) -> &'a Stream {
    match opacity_group_of(graph, &ap.dict).map(|g| graph.value(g.look_id)) {
        Some(Some(Object::Stream(look))) => look,
        _ => ap,
    }
}

/// The opaque appearance a wrapper stands for: the group form's stream with
/// the wrapper's `/Matrix` back on it and the group marking this module added
/// removed. `None` when `ap` is not a wrapper. For a target that forbids
/// transparency (PDF/A-1, ISO 19005-1 §6.4) and for an annotation made opaque.
#[must_use]
pub fn opaque_look<G: ObjectGraph + ?Sized>(graph: &G, ap: &Stream) -> Option<Stream> {
    let group = opacity_group_of(graph, &ap.dict)?;
    let Some(Object::Stream(look)) = graph.value(group.look_id) else {
        return None;
    };
    let mut look = look.clone();
    if look.dict.get(b"Group") == Some(&isolated_group()) {
        look.dict.remove(b"Group");
    }
    if let Some(matrix) = ap.dict.get(b"Matrix") {
        look.dict.insert(Name::from(b"Matrix"), matrix.clone());
    }
    Some(look)
}

/// Stage the appearance `(dict, content)` as object `ap_id`, pushing its
/// write onto `objects`. With `alpha` (an opacity below 1, see
/// [`translucent_alpha`]) the look is drawn at that opacity as described in
/// the module docs, which creates one more object; with `None` the stream is
/// the look, byte for byte what it was before opacity was drawn in.
///
/// # Errors
///
/// Only with `alpha`: [`AnnotEditError::ObjectCreationWouldExposeHiddenObjects`]
/// and [`AnnotEditError::ObjectNumbersExhausted`], for the group form.
pub fn stage_appearance(
    core: &mut SessionCore,
    ap_id: ObjId,
    mut dict: Dict,
    content: &[u8],
    alpha: Option<f64>,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), AnnotEditError> {
    dict.insert(Name::from(b"Length"), length_of(content));
    let look = Stream {
        dict,
        data_span: core.stage_bytes(content),
    };
    match alpha {
        Some(alpha) => stage_stream_at_opacity(core, ap_id, look, alpha, objects),
        None => {
            objects.push(core.object_write(ap_id, Object::Stream(look)));
            Ok(())
        }
    }
}

/// Push the write making `look` the appearance stream `ap_id` of the
/// annotation whose dictionary will be `annot`: drawn at the dictionary's
/// `/CA` when that is below 1, else written as it is. The route for a verb
/// that regenerates an appearance and must keep the opacity already set.
///
/// # Errors
///
/// As [`stage_appearance`].
pub fn stage_look_of(
    core: &mut SessionCore,
    annot: &Dict,
    ap_id: ObjId,
    look: Object,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), AnnotEditError> {
    match (translucent_alpha(core, annot), look) {
        (Some(alpha), Object::Stream(look)) => {
            stage_stream_at_opacity(core, ap_id, look, alpha, objects)
        }
        (_, look) => {
            objects.push(core.object_write(ap_id, look));
            Ok(())
        }
    }
}

/// [`stage_appearance`] for a look that is already a stream, painted at
/// `alpha`: `look` becomes the group form and `ap_id` the stream that paints
/// it. The group form takes a new object number, unless `ap_id` already is
/// such a wrapper around a form this session created, which is rewritten.
///
/// A look that selects a blend mode from its own `/ExtGState` (pdfcer's
/// highlighter is Multiply) would blend against the group's empty backdrop
/// and lose it, so that `/BM` is also written on the wrapper's graphics state
/// and the group blends with the page as the look did (§11.3.5, §11.4.5).
///
/// # Errors
///
/// As [`stage_appearance`].
pub fn stage_stream_at_opacity(
    core: &mut SessionCore,
    ap_id: ObjId,
    look: Stream,
    alpha: f64,
    objects: &mut Vec<ObjectWrite>,
) -> Result<(), AnnotEditError> {
    let look_id = match session_group_form(core, ap_id) {
        Some(id) => id,
        None => new_object_id(core)?,
    };
    let mut outer = Dict::new();
    for key in [&b"Type"[..], b"Subtype", b"FormType", b"BBox", b"Matrix"] {
        if let Some(value) = look.dict.get(key) {
            outer.insert(Name::from(key), value.clone());
        }
    }
    let mut state = Dict::new();
    state.insert(Name::from(b"CA"), Object::Real(alpha));
    state.insert(Name::from(b"ca"), Object::Real(alpha));
    if let Some(blend) = blend_mode_of(core, &look.dict) {
        state.insert(Name::from(b"BM"), blend);
    }
    outer.insert(
        Name::from(b"Resources"),
        Object::Dict(wrapper_resources(state, look_id)),
    );
    outer.insert(Name::from(b"Length"), length_of(GROUP_CONTENT));

    let mut inner = look;
    inner.dict.remove(b"Matrix");
    if !inner.dict.contains_key(b"Group") {
        inner.dict.insert(Name::from(b"Group"), isolated_group());
    }
    objects.push(core.object_write(look_id, Object::Stream(inner)));
    let outer = Stream {
        dict: outer,
        data_span: core.stage_bytes(GROUP_CONTENT),
    };
    objects.push(core.object_write(ap_id, Object::Stream(outer)));
    Ok(())
}

/// The group form of the wrapper now at `ap_id`, when this session created
/// it: nothing in the file on disk can name it, so rewriting it changes no
/// other annotation (§12.5.2: appearance streams may be shared).
fn session_group_form(core: &SessionCore, ap_id: ObjId) -> Option<ObjId> {
    let Some(Object::Stream(current)) = core.value(ap_id) else {
        return None;
    };
    let id = opacity_group_of(core, &current.dict)?.look_id;
    (core.base.get(id).is_none() && core.resolves_to_stream(id)).then_some(id)
}

/// The next object number as an id.
///
/// # Errors
///
/// [`AnnotEditError::ObjectCreationWouldExposeHiddenObjects`] when the file's
/// `/Size` hides objects a new one would expose, and
/// [`AnnotEditError::ObjectNumbersExhausted`].
pub fn new_object_id(core: &mut SessionCore) -> Result<ObjId, AnnotEditError> {
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(AnnotEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let number = core
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    Ok(ObjId::new(number, 0))
}

fn length_of(content: &[u8]) -> Object {
    Object::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX))
}

/// `<< /S /Transparency /I true >>` (§11.6.6 Table 147).
fn isolated_group() -> Object {
    let mut group = Dict::new();
    group.insert(Name::from(b"S"), Object::Name(Name::from(b"Transparency")));
    group.insert(Name::from(b"I"), Object::Boolean(true));
    Object::Dict(group)
}

fn wrapper_resources(state: Dict, look_id: ObjId) -> Dict {
    let mut states = Dict::new();
    states.insert(Name::from(GS_NAME), Object::Dict(state));
    let mut forms = Dict::new();
    forms.insert(Name::from(GROUP_NAME), Object::Reference(look_id));
    let mut resources = Dict::new();
    resources.insert(Name::from(b"ExtGState"), Object::Dict(states));
    resources.insert(Name::from(b"XObject"), Object::Dict(forms));
    resources
}

/// The first non-`Normal` `/BM` among the graphics states in `look`'s own
/// `/Resources`.
fn blend_mode_of(core: &SessionCore, look: &Dict) -> Option<Object> {
    let resources = core.resolve(look.get(b"Resources")?).as_dict()?;
    let states = core.resolve(resources.get(b"ExtGState")?).as_dict()?;
    states.0.iter().find_map(|(_, state)| {
        let blend = core.resolve(core.resolve(state).as_dict()?.get(b"BM")?);
        let name = match blend {
            Object::Name(n) => n,
            Object::Array(items) => core.resolve(items.first()?).as_name()?,
            _ => return None,
        };
        (name.0 != b"Normal" && name.0 != b"Compatible").then(|| blend.clone())
    })
}

/// Whether `look`, an appearance stream's dictionary, already fades itself: a
/// graphics state in its own `/Resources` with `/CA` or `/ca` below 1 or a
/// soft mask (§11.6.4.4, §11.6.5). Drawing a `/CA` over such a look would
/// fade it twice.
#[must_use]
pub fn fades_itself<G: ObjectGraph + ?Sized>(graph: &G, look: &Dict) -> bool {
    let states = look
        .get(b"Resources")
        .and_then(|r| graph.resolve(r).as_dict())
        .and_then(|r| graph.resolve(r.get(b"ExtGState")?).as_dict());
    states.is_some_and(|states| {
        states.0.iter().any(|(_, state)| {
            let Some(state) = graph.resolve(state).as_dict() else {
                return false;
            };
            let below_one = |key: &[u8]| {
                state
                    .get(key)
                    .and_then(|v| graph.resolve(v).as_number())
                    .is_some_and(|a| a < 1.0)
            };
            let masked = state
                .get(b"SMask")
                .is_some_and(|m| matches!(graph.resolve(m), Object::Dict(_) | Object::Stream(_)));
            below_one(b"CA") || below_one(b"ca") || masked
        })
    })
}
