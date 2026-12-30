//! Opacity for any annotation, and colour for the icon-style marker
//! subtypes (pdfcer-gui request G150).

use pdfcer_annot::annot::Annotation;
use pdfcer_annot::verbs::{AnnotEditError, check_certification_for_annotation, locate_annotation};
use pdfcer_forms::annot_author::restyle::StyleEdit;
use pdfcer_forms::annot_author::{
    self, AttachmentIcon, AuthoredTextAnnot, CaretSpec, CaretSymbol, Color, ColorEntry,
    FileAttachmentSpec, ScreenSpec, SoundIcon, SoundSpec,
};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::Rect;
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::Command;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use crate::annot_outcome::AppearanceWrite;

pub use super::annot_opacity::{OpacityAppearance, OpacityNotDrawn};
use super::annot_opacity::{redraw_at_opacity, settled};
use super::markup_regen;
use super::markup_style::is_ce_dimension;

/// The colour pdfcer draws a marker in when its `/C` names none; `None`
/// outside [`MARKER_SUBTYPES`]. The authoring specs' own defaults.
pub fn marker_default_color(subtype: &[u8]) -> Option<Color> {
    let rect = Rect::from_corners(0.0, 0.0, 1.0, 1.0);
    match subtype {
        b"Caret" => Some(CaretSpec::new(rect).color),
        b"FileAttachment" => Some(FileAttachmentSpec::new(rect, "", Vec::new()).color),
        b"Sound" => Some(SoundSpec::new(rect, pdfcer_3d_annot::sound::SoundData::empty()).color),
        b"Screen" => Some(ScreenSpec::new(rect, "", "", Vec::new()).color),
        _ => None,
    }
}

/// What `EditSession::set_annot_opacity` did.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct AnnotOpacityChange {
    /// The annotation, unchanged in identity.
    pub annot_id: ObjId,
    /// `/CA` before the call; `None` when absent (Table 164 default 1.0).
    pub previous: Option<f64>,
    /// `/CA` after the call; `None` when the key was removed.
    pub current: Option<f64>,
    /// The requested value lay outside `0.0..=1.0` and was clamped.
    pub clamped: bool,
    /// Whether the appearance stream shows the new opacity.
    pub appearance: OpacityAppearance,
}

/// A colour restyle of a marker annotation, applied by
/// `EditSession::set_marker_style`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MarkerStyle {
    /// The new icon colour, written as `/C` and drawn into the appearance.
    pub color: Color,
    /// Redraw an appearance another program drew with pdfcer's own icon.
    /// Without it such a marker is refused
    /// (`EditError::MarkerAppearanceForeign`) and left unchanged.
    pub redraw_as_plain: bool,
}

impl MarkerStyle {
    /// Recolour to `color`, refusing a foreign appearance.
    #[must_use]
    pub fn new(color: Color) -> Self {
        Self {
            color,
            redraw_as_plain: false,
        }
    }
}

/// What `EditSession::set_marker_style` did.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct MarkerStyleChange {
    /// The annotation, unchanged in identity.
    pub annot_id: ObjId,
    /// Its `/Subtype`.
    pub subtype: String,
    /// How the new `/AP /N` stream was written.
    pub appearance: AppearanceWrite,
    /// The appearance on disk was not pdfcer's drawing and was replaced
    /// (only possible with [`MarkerStyle::redraw_as_plain`]).
    pub appearance_was_foreign: bool,
}

/// A marker's icon colour as `EditSession::marker_color` reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MarkerColor {
    /// The colour pdfcer draws the icon in: the `/C` colour when it names
    /// one, else the subtype's authoring default.
    pub color: Color,
    /// How `/C` itself read. Anything but [`ColorEntry::Device`] means
    /// `color` is the default; [`ColorEntry::Malformed`] should be shown.
    pub entry: ColorEntry,
}

/// The subtypes `EditSession::set_marker_style` recolours.
pub const MARKER_SUBTYPES: [&[u8]; 4] = [b"Caret", b"FileAttachment", b"Sound", b"Screen"];

/// A refusal from a verb in this module. The variants without an
/// [`AnnotEditError`] twin match `EditError` one for one; core maps them.
#[derive(Debug)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum RestyleError {
    Annot(AnnotEditError),
    StylePropertyNotApplicable {
        id: ObjId,
        subtype: String,
        property: &'static str,
    },
    AnnotationIsCeDimension {
        id: ObjId,
    },
    MarkupOpacityOutOfRange {
        value: f64,
    },
    MarkerAppearanceForeign {
        id: ObjId,
    },
}

impl From<AnnotEditError> for RestyleError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

fn not_applicable(id: ObjId, subtype: String) -> RestyleError {
    RestyleError::StylePropertyNotApplicable {
        id,
        subtype,
        property: "marker colour",
    }
}

/// The guards both restyles share, then the annotation's dictionary.
fn restyle_target(core: &SessionCore, annot_id: ObjId) -> Result<(Dict, Annotation), RestyleError> {
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    check_certification_for_annotation(core)?;
    let (target, _all) = locate_annotation(core, annot_id)?;
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype: target.subtype_label(),
        }
        .into());
    }
    let Some(Object::Dict(current)) = core.value(annot_id) else {
        return Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "Subtype",
        }
        .into());
    };
    Ok((current.clone(), target))
}

/// pdfcer's drawing of the marker described by `dict`, in `color` or
/// else its own `/C` (else the authoring default). `None` for a
/// subtype outside `MARKER_SUBTYPES`.
fn marker_appearance(
    core: &SessionCore,
    dict: &Dict,
    subtype: &[u8],
    rect: Rect,
    color: Option<Color>,
) -> Option<AuthoredTextAnnot> {
    let own = annot_author::read_color(core, dict, b"C");
    let name = |key: &[u8]| match dict.get(key).map(|o| core.resolve(o)) {
        Some(Object::Name(n)) => Some(n.0.clone()),
        _ => None,
    };
    let pick = |default: Color| color.or(own).unwrap_or(default);
    match subtype {
        b"Caret" => {
            let mut spec = CaretSpec::new(rect);
            spec.color = pick(spec.color);
            spec.symbol = name(b"Sy")
                .and_then(|n| CaretSymbol::from_name(&n))
                .unwrap_or_default();
            Some(annot_author::caret(&spec))
        }
        b"FileAttachment" => {
            let mut spec = FileAttachmentSpec::new(rect, "", Vec::new());
            spec.color = pick(spec.color);
            spec.icon = name(b"Name").map_or(AttachmentIcon::PushPin, |n| {
                AttachmentIcon::from_name_lossless(&n)
            });
            Some(annot_author::file_attachment(&spec))
        }
        b"Sound" => {
            let mut spec = SoundSpec::new(rect, pdfcer_3d_annot::sound::SoundData::empty());
            spec.color = pick(spec.color);
            spec.icon =
                name(b"Name").map_or(SoundIcon::Speaker, |n| SoundIcon::from_name_lossless(&n));
            Some(annot_author::sound(&spec))
        }
        b"Screen" => {
            let mut spec = ScreenSpec::new(rect, "", "", Vec::new());
            spec.color = pick(spec.color);
            Some(annot_author::screen(&spec))
        }
        _ => None,
    }
}

/// The icon colour of a marker annotation: the value [`set_marker_style`]
/// writes, read by the rule its drawing uses.
///
/// # Errors
///
/// The annotation is missing or not a dictionary, or its subtype is outside
/// [`MARKER_SUBTYPES`].
pub fn marker_color(core: &SessionCore, annot_id: ObjId) -> Result<MarkerColor, RestyleError> {
    let (target, _all) = locate_annotation(core, annot_id)?;
    let dict = core
        .resolved(annot_id)
        .as_dict()
        .ok_or(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "C",
        })?;
    let default = marker_default_color(&target.subtype)
        .ok_or_else(|| not_applicable(annot_id, target.subtype_label()))?;
    let entry = annot_author::color_entry(core, dict, b"C");
    Ok(MarkerColor {
        color: entry.color().unwrap_or(default),
        entry,
    })
}

/// Set or remove an annotation's constant opacity `/CA` (ISO 32000-2 §12.5.2
/// Table 166; ISO 32000-1 Table 170 for markup annotations). One undo entry.
///
/// A reader does not apply `/CA` over an appearance stream (ISO 32000-2
/// §12.5.2), so the existing `/AP /N` stream is redrawn in the same undo
/// entry to paint its look, unchanged, at the new opacity (ISO 32000-1 Table
/// 170 allows a regenerated appearance to incorporate `/CA`). Where that is
/// not done, [`AnnotOpacityChange::appearance`] says why.
///
/// A finite value outside `0.0..=1.0` is clamped and reported in
/// [`AnnotOpacityChange::clamped`]. A call that changes nothing commits
/// nothing; a call naming the value already there still redraws an
/// appearance that does not show it.
///
/// # Errors
///
/// A NaN or infinite value, a locked annotation (Table 165 bit 8), a ce
/// dimension (its opacity is part of its style), and the lookup, encryption
/// and certification refusals.
pub fn set_annot_opacity<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    opacity: StyleEdit<f64>,
) -> Result<AnnotOpacityChange, RestyleError> {
    let (current, _) = restyle_target(host.core(), annot_id)?;
    if is_ce_dimension(host.core(), annot_id, &current) {
        return Err(RestyleError::AnnotationIsCeDimension { id: annot_id });
    }
    let (wanted, clamped) = match opacity {
        StyleEdit::Set(a) if !a.is_finite() => {
            return Err(RestyleError::MarkupOpacityOutOfRange { value: a });
        }
        StyleEdit::Set(a) => (Some(a.clamp(0.0, 1.0)), !(0.0..=1.0).contains(&a)),
        StyleEdit::Clear => (None, false),
    };
    let on_disk = current.get(b"CA").map(|o| host.core().resolve(o));
    let previous = on_disk.and_then(Object::as_number);
    let malformed = on_disk.is_some() && previous.is_none();
    let mut updated = current;
    let mut objects = Vec::new();
    let mut change = AnnotOpacityChange {
        annot_id,
        previous,
        current: wanted,
        clamped,
        appearance: OpacityAppearance::NoAppearance,
    };
    if previous == wanted
        && !malformed
        && let Some(appearance) = settled(host.core(), &updated)
    {
        change.appearance = appearance;
        return Ok(change);
    }
    match wanted {
        Some(a) => {
            updated.insert(Name::from(b"CA"), Object::Real(a));
        }
        None => {
            updated.remove(b"CA");
        }
    }
    let core = host.core_mut();
    change.appearance = redraw_at_opacity(core, annot_id, &mut updated, &mut objects)?;
    objects.push(core.dict_write(annot_id, updated));
    apply::commit(
        host,
        Command {
            kind: CommandKind::SetAnnotOpacity,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(change)
}

/// Recolour a marker annotation (`Caret`, `FileAttachment`, `Sound`,
/// `Screen`) by redrawing its icon and writing `/C`, as one undo entry.
///
/// The appearance on disk is first compared with pdfcer's drawing of the
/// marker's current colour and icon. A mismatch means another program drew
/// it; that is refused unless [`MarkerStyle::redraw_as_plain`]. A marker with
/// no `/AP` gains one.
///
/// # Errors
///
/// A subtype outside [`MARKER_SUBTYPES`], a foreign appearance, and the
/// rect, lock, lookup, encryption and certification refusals.
pub fn set_marker_style<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    style: &MarkerStyle,
) -> Result<MarkerStyleChange, RestyleError> {
    let (current, target) = restyle_target(host.core(), annot_id)?;
    let subtype = target.subtype_label();
    if !MARKER_SUBTYPES.contains(&target.subtype.as_slice()) {
        return Err(not_applicable(annot_id, subtype));
    }
    let rect = target
        .rect
        .ok_or_else(|| AnnotEditError::AnnotationRectMissing {
            subtype: subtype.clone(),
        })?;
    let as_is = marker_appearance(host.core(), &current, &target.subtype, rect, None);
    let foreign = current.contains_key(b"AP")
        && !as_is.is_some_and(|a| {
            pdfcer_forms::verbs::markup_ap::appearance_matches(host.core(), &current, &a.ap_content)
        });
    if foreign && !style.redraw_as_plain {
        return Err(RestyleError::MarkerAppearanceForeign { id: annot_id });
    }
    let authored = marker_appearance(
        host.core(),
        &current,
        &target.subtype,
        rect,
        Some(style.color),
    )
    .ok_or_else(|| not_applicable(annot_id, subtype.clone()))?;
    let regen = markup_regen::regenerate_markup_appearance(
        host,
        annot_id,
        &current,
        annot_author::AuthoredAppearance {
            annot: authored.annot,
            ap_dict: authored.ap_dict,
            ap_content: authored.ap_content,
            rect: authored.rect,
        },
    )?;
    let appearance = regen.appearance;
    markup_regen::commit_regenerated_markup(host, annot_id, regen, CommandKind::SetMarkerStyle)?;
    Ok(MarkerStyleChange {
        annot_id,
        subtype,
        appearance,
        appearance_was_foreign: foreign,
    })
}
