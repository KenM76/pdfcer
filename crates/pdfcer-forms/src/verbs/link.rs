//! Author and edit `/Link` annotations (§12.5.6.5, pdfcer-gui request G161):
//! create one over a page rectangle, change where it goes, change its border.
//!
//! Workspace-internal bodies: `pdfcer_core::edit::LinksMut` and `Links` are the
//! public surface, and each method there is a delegator mapping
//! [`LinkEditError`] onto `pdfcer_core::edit::EditError` variant for variant.

use pdfcer_annot::annot::AnnotFlags;
use pdfcer_annot::options::QuadPointOrder;
use pdfcer_annot::outline::{DestView, Destination, DestinationReader};
use pdfcer_annot::verbs::outline::{OutlineEditError, page_destination};
use pdfcer_annot::verbs::{
    AnnotEditError, annots_append, check_certification_for_annotation, locate_annotation,
};
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_model::page_tree::{PageTreeError, Rect, page_slots};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::{AnnotKind, CommandKind};
use pdfcer_session::session::{SessionCore, encryption_forbids};

use crate::annot_author::{self, BorderDash, Color, ColorEntry, MarkupSpec};

/// A refusal from a link verb, one variant per `pdfcer_core::edit::EditError`
/// variant of the same name and shape (the two wrapped enums map through
/// their own `From`); the meaning and the operator-facing message live on
/// that type.
///
/// Workspace-internal. Exhaustive on purpose, so core's `From` impl fails to
/// compile when a variant is added here without its counterpart.
#[derive(Debug, Clone)]
#[allow(missing_docs)] // each variant is documented on its EditError twin
pub enum LinkEditError {
    Annot(AnnotEditError),
    Outline(OutlineEditError),
    LinkVerbOnOther { id: ObjId, subtype: String },
    LinkUriInvalid { reason: &'static str },
    LinkBorderWidthInvalid { given: f64 },
    EmptyGeometry,
    NamedDestinationNotFound { name: String },
}

impl From<AnnotEditError> for LinkEditError {
    fn from(e: AnnotEditError) -> Self {
        Self::Annot(e)
    }
}

impl From<OutlineEditError> for LinkEditError {
    fn from(e: OutlineEditError) -> Self {
        Self::Outline(e)
    }
}

impl From<PageTreeError> for LinkEditError {
    fn from(e: PageTreeError) -> Self {
        Self::Annot(e.into())
    }
}

/// Where a link goes when activated.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum LinkTarget {
    /// A page of this document, written as an explicit `/Dest` array
    /// (§12.3.2.2 Table 151).
    Page {
        /// 0-based page index.
        page_index: usize,
        /// The view on arrival. [`DestView::Unknown`] and
        /// [`DestView::Absent`] are refused.
        view: DestView,
    },
    /// A named destination this document defines (§12.3.2.3), written as
    /// the key so the link follows the destination if pages move.
    Named(Vec<u8>),
    /// A web address, written as a `/URI` action (ISO 32000-1 §12.6.4.7,
    /// ISO 32000-2 §12.6.4.8). 7-bit ASCII only: 1.7 requires it and 2.0's
    /// UTF-8 admits it, so percent-encode anything else first.
    Uri(String),
}

/// A visible link border: a stroked rectangle inside `/Rect`.
///
/// No border at all is `None` wherever a `LinkBorder` is taken.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LinkBorder {
    /// Stroke width in points; finite and greater than zero.
    pub width: f64,
    /// Stroke colour, written as `/C`.
    pub color: Color,
    /// `/BS /D`, or `None` for a solid border.
    pub dash: Option<BorderDash>,
}

impl LinkBorder {
    /// A solid border of `width` points in `color`.
    #[must_use]
    pub fn new(width: f64, color: Color) -> Self {
        Self {
            width,
            color,
            dash: None,
        }
    }

    /// The same border, dashed.
    #[must_use]
    pub fn with_dash(mut self, dash: BorderDash) -> Self {
        self.dash = Some(dash);
        self
    }
}

/// A link as `EditSession::link` reads it: the values
/// `EditSession::set_link_target` and `EditSession::set_link_border`
/// take, so a form seeded from it and applied unchanged writes nothing new.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LinkReading {
    /// The link, echoed.
    pub annot_id: ObjId,
    /// Where the link goes, as written: a `/Dest` name or string is
    /// [`LinkTarget::Named`] (never resolved to its page), an explicit
    /// `/Dest` array or `/GoTo` `/D` is [`LinkTarget::Page`], a `/URI`
    /// action is [`LinkTarget::Uri`]. `None` when there is no destination,
    /// when an explicit one names no page of this document, or when the
    /// action is of another type (see [`Self::action`]).
    pub target: Option<LinkTarget>,
    /// `/S` of the link's `/A` when [`Self::target`] cannot state it
    /// (`GoToR`, `JavaScript`, `Launch`, a `GoTo` or `URI` whose operand is
    /// unreadable); `"?"` when `/S` itself is unreadable.
    pub action: Option<String>,
    /// The visible border, or `None` when none is drawn: a width of 0, or a
    /// zero-length `/C` (§12.5.2 Table 166 "no colour"). Width is `/BS /W`,
    /// else `/Border` element 2, else 1 (Tables 164, 168); `/Border` is
    /// ignored when `/BS` is present. A `/BS /S` other than `/D` reads as
    /// solid. With no colour stated, `color` is black.
    pub border: Option<LinkBorder>,
    /// How `/C` read. [`ColorEntry::Absent`] or [`ColorEntry::Malformed`]
    /// with a border means its black colour is pdfcer's default, not the
    /// file's.
    pub border_color: ColorEntry,
}

/// The link target a `/Dest` value states, without resolving a name.
fn dest_target<G: ObjectGraph + ?Sized>(graph: &G, dest: &Object) -> Option<LinkTarget> {
    match graph.resolve(dest) {
        Object::Name(name) => Some(LinkTarget::Named(name.as_bytes().to_vec())),
        Object::String(bytes) => Some(LinkTarget::Named(bytes.clone())),
        array @ Object::Array(_) => {
            let mut carrier = Dict::new();
            carrier.insert(Name::from(b"Dest"), array.clone());
            match DestinationReader::new(graph).destination(graph, &carrier) {
                Some(Destination::Page { page_index, view }) => {
                    Some(LinkTarget::Page { page_index, view })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A link's target and, when that cannot state it, its action's `/S`.
/// `/Dest` wins over `/A`, as the outline reader takes it (Table 176).
fn read_link_target<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
) -> (Option<LinkTarget>, Option<String>) {
    if let Some(dest) = dict.get(b"Dest") {
        return (dest_target(graph, dest), None);
    }
    let Some(Object::Dict(action)) = dict.get(b"A").map(|o| graph.resolve(o)) else {
        return (None, None);
    };
    let kind = action
        .get(b"S")
        .map(|o| graph.resolve(o))
        .and_then(Object::as_name)
        .map_or_else(
            || "?".to_owned(),
            |n| String::from_utf8_lossy(n.as_bytes()).into_owned(),
        );
    let target = match kind.as_str() {
        "URI" => match action.get(b"URI").map(|o| graph.resolve(o)) {
            Some(Object::String(bytes)) => {
                Some(LinkTarget::Uri(String::from_utf8_lossy(bytes).into_owned()))
            }
            _ => None,
        },
        "GoTo" => action.get(b"D").and_then(|d| dest_target(graph, d)),
        _ => None,
    };
    match target {
        Some(t) => (Some(t), None),
        None => (None, Some(kind)),
    }
}

/// A link's visible border as the file states it; see
/// [`LinkReading::border`].
fn read_link_border<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
) -> (Option<LinkBorder>, ColorEntry) {
    let entry = annot_author::color_entry(graph, dict, b"C");
    let numbers = |o: Option<&Object>| -> Option<Vec<f64>> {
        match graph.resolve(o?) {
            Object::Array(items) => items.iter().map(|i| graph.resolve(i).as_number()).collect(),
            _ => None,
        }
    };
    let (width, dash) = match dict.get(b"BS").map(|o| graph.resolve(o)) {
        Some(Object::Dict(bs)) => {
            let width = bs
                .get(b"W")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_number);
            let dashed = bs
                .get(b"S")
                .map(|o| graph.resolve(o))
                .and_then(Object::as_name)
                .is_some_and(|n| n.as_bytes() == b"D");
            let dash = dashed
                .then(|| numbers(bs.get(b"D")).unwrap_or_else(|| vec![3.0]))
                .and_then(BorderDash::new);
            (width.unwrap_or(1.0), dash)
        }
        _ => match dict.get(b"Border").map(|o| graph.resolve(o)) {
            Some(Object::Array(items)) => (
                items
                    .get(2)
                    .map(|o| graph.resolve(o))
                    .and_then(Object::as_number)
                    .unwrap_or(1.0),
                numbers(items.get(3)).and_then(BorderDash::new),
            ),
            _ => (1.0, None),
        },
    };
    let drawn = width.is_finite() && width > 0.0 && entry != ColorEntry::Empty;
    let border = drawn.then(|| LinkBorder {
        width,
        color: entry.color().unwrap_or(Color::Gray(0.0)),
        dash,
    });
    (border, entry)
}

/// What `EditSession::set_link_target` replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LinkTargetChange {
    /// The link, unchanged in identity.
    pub annot_id: ObjId,
    /// The `/S` type of the `/A` action that was removed, when the link
    /// had one (`GoTo`, `URI`, `JavaScript`, …). A chained `/Next` action
    /// goes with it. `None` when the link had a `/Dest` or nothing.
    pub replaced_action: Option<String>,
}

/// What `EditSession::set_link_border` did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LinkBorderChange {
    /// The link, unchanged in identity.
    pub annot_id: ObjId,
    /// The link carried an `/AP` that is now replaced (visible border) or
    /// removed (no border). A link drawn by another producer may have had
    /// artwork there; disclose it.
    pub appearance_replaced: bool,
}

fn link_gates(core: &SessionCore) -> Result<(), LinkEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::Annotate]) {
        return Err(AnnotEditError::DocumentEncrypted.into());
    }
    Ok(check_certification_for_annotation(core)?)
}

/// The current dictionary and `/Rect` of the `/Link` `annot_id`, refused
/// when it is another subtype or Locked.
fn editable_link(
    core: &SessionCore,
    annot_id: ObjId,
) -> Result<(Dict, Option<Rect>), LinkEditError> {
    let (target, _all) = locate_annotation(core, annot_id)?;
    let subtype = String::from_utf8_lossy(&target.subtype).into_owned();
    if subtype != "Link" {
        return Err(LinkEditError::LinkVerbOnOther {
            id: annot_id,
            subtype,
        });
    }
    if target.flags.locked() {
        return Err(AnnotEditError::AnnotationLocked {
            id: annot_id,
            subtype,
        }
        .into());
    }
    match core.value(annot_id) {
        Some(Object::Dict(d)) => Ok((d.clone(), target.rect)),
        _ => Err(AnnotEditError::NotADictionary {
            id: annot_id,
            key: "Subtype",
        }
        .into()),
    }
}

/// `/S` of an action dictionary, or `"?"` when unreadable.
fn action_type(core: &SessionCore, action: &Object) -> String {
    core.deref_dict(Some(action))
        .and_then(|d| d.get(b"S").and_then(Object::as_name).cloned())
        .map_or_else(
            || "?".to_owned(),
            |n| String::from_utf8_lossy(n.as_bytes()).into_owned(),
        )
}

/// The `/Dest` or `/A` entry that sends a link to `target`. `named` is what
/// the caller's destination resolver returned for a [`LinkTarget::Named`]
/// (the resolver lives above this crate); `None` means nothing defines it.
fn link_target_keys(
    core: &SessionCore,
    target: &LinkTarget,
    named: Option<&Object>,
) -> Result<(&'static [u8], Object), LinkEditError> {
    match target {
        LinkTarget::Page { page_index, view } => {
            let array = page_destination(core, *page_index, view)?;
            Ok((b"Dest", Object::Array(array)))
        }
        LinkTarget::Named(name) => {
            let reference =
                named
                    .cloned()
                    .ok_or_else(|| LinkEditError::NamedDestinationNotFound {
                        name: String::from_utf8_lossy(name).into_owned(),
                    })?;
            Ok((b"Dest", reference))
        }
        LinkTarget::Uri(uri) => {
            check_uri(uri)?;
            let mut action = Dict::new();
            action.insert(Name::from(b"S"), Object::Name(Name::from(b"URI")));
            action.insert(Name::from(b"URI"), Object::String(uri.as_bytes().to_vec()));
            Ok((b"A", Object::Dict(action)))
        }
    }
}

/// Write `border`, drawn inside its rectangle, into `annot` and return
/// the new appearance stream's write, if any.
fn apply_link_border(
    core: &mut SessionCore,
    quad_point_order: QuadPointOrder,
    annot: &mut Dict,
    border: Option<(Rect, &LinkBorder)>,
) -> Result<Vec<ObjectWrite>, LinkEditError> {
    let Some((rect, border)) = border else {
        annot.insert(
            Name::from(b"Border"),
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(0),
            ]),
        );
        return Ok(Vec::new());
    };
    if !border.width.is_finite() || border.width <= 0.0 {
        return Err(LinkEditError::LinkBorderWidthInvalid {
            given: border.width,
        });
    }
    let authored = annot_author::build_appearance_opts(
        &MarkupSpec::Square {
            rect,
            border: Some(border.color),
            interior: None,
            border_width: border.width,
            border_effect: None,
        },
        &annot_author::AppearanceOptions::new(quad_point_order, border.dash.clone(), false),
    );
    for key in [&b"BS"[..], b"C"] {
        if let Some(v) = authored.annot.get(key) {
            annot.insert(Name::from(key), v.clone());
        }
    }
    let number = core
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    let ap_id = ObjId::new(number, 0);
    let mut ap_dict = authored.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let data_span = core.stage_bytes(&authored.ap_content);
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    Ok(vec![ObjectWrite {
        id: ap_id,
        before: None,
        after: Some(Object::Stream(Stream {
            dict: ap_dict,
            data_span,
        })),
    }])
}

fn commit_link<H: SessionHost + ?Sized>(
    host: &mut H,
    annot_id: ObjId,
    annot: Dict,
    mut objects: Vec<ObjectWrite>,
    kind: CommandKind,
) {
    objects.push(ObjectWrite {
        id: annot_id,
        before: host.core().state.get(&annot_id).cloned(),
        after: Some(Object::Dict(annot)),
    });
    apply::commit(
        host,
        Command {
            kind,
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
}

/// Workspace-internal body of `Links::link`.
///
/// # Errors
///
/// `AnnotationNotFound`, `LinkVerbOnOther` for another subtype,
/// `NotADictionary`.
pub fn read_link(core: &SessionCore, annot_id: ObjId) -> Result<LinkReading, LinkEditError> {
    let (found, _all) = locate_annotation(core, annot_id)?;
    if found.subtype != b"Link" {
        return Err(LinkEditError::LinkVerbOnOther {
            id: annot_id,
            subtype: String::from_utf8_lossy(&found.subtype).into_owned(),
        });
    }
    let dict =
        ObjectGraph::resolved(core, annot_id)
            .as_dict()
            .ok_or(AnnotEditError::NotADictionary {
                id: annot_id,
                key: "Subtype",
            })?;
    let (target, action) = read_link_target(core, dict);
    let (border, border_color) = read_link_border(core, dict);
    Ok(LinkReading {
        annot_id,
        target,
        action,
        border,
        border_color,
    })
}

/// Workspace-internal body of `LinksMut::add_link`. `named` is the resolver's
/// reference for a [`LinkTarget::Named`] target and `quad_point_order` the
/// session's setting.
///
/// # Errors
///
/// As that verb.
pub fn add_link<H: SessionHost + ?Sized>(
    host: &mut H,
    quad_point_order: QuadPointOrder,
    named: Option<&Object>,
    page_index: usize,
    rect: Rect,
    target: &LinkTarget,
    border: Option<&LinkBorder>,
) -> Result<ObjId, LinkEditError> {
    link_gates(host.core())?;
    let rect = normalised(rect).ok_or(LinkEditError::EmptyGeometry)?;
    let (key, value) = link_target_keys(host.core(), target, named)?;
    let slots = page_slots(host.core())?;
    let page_id = slots
        .get(page_index)
        .ok_or(AnnotEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let suppressed = host.core().base.suppressed_object_count();
    if suppressed > 0 {
        return Err(
            AnnotEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed }.into(),
        );
    }
    let core = host.core_mut();
    let number = core
        .alloc_number()
        .ok_or(AnnotEditError::ObjectNumbersExhausted)?;
    let annot_id = ObjId::new(number, 0);
    let mut annot = Dict::new();
    annot.insert(Name::from(b"Type"), Object::Name(Name::from(b"Annot")));
    annot.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"Link")));
    annot.insert(Name::from(b"Rect"), rect_object(rect));
    annot.insert(Name::from(b"P"), Object::Reference(page_id));
    annot.insert(
        Name::from(b"F"),
        Object::Integer(i64::from(AnnotFlags::PRINT)),
    );
    annot.insert(Name::from(key), value);
    let mut objects = apply_link_border(
        core,
        quad_point_order,
        &mut annot,
        border.map(|b| (rect, b)),
    )?;
    objects.push(ObjectWrite {
        id: annot_id,
        before: None,
        after: Some(Object::Dict(annot)),
    });
    objects.append(&mut annots_append(core, page_id, &[annot_id], &slots)?);
    apply::commit(
        host,
        Command {
            kind: CommandKind::AddAnnotation {
                kind: AnnotKind::Link,
            },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    Ok(annot_id)
}

/// Workspace-internal body of `LinksMut::set_link_target`.
///
/// # Errors
///
/// As that verb.
pub fn set_link_target<H: SessionHost + ?Sized>(
    host: &mut H,
    named: Option<&Object>,
    annot_id: ObjId,
    target: &LinkTarget,
) -> Result<LinkTargetChange, LinkEditError> {
    link_gates(host.core())?;
    let (mut annot, _) = editable_link(host.core(), annot_id)?;
    let (key, value) = link_target_keys(host.core(), target, named)?;
    annot.remove(b"Dest");
    let replaced_action = annot
        .remove(b"A")
        .map(|action| action_type(host.core(), &action));
    annot.insert(Name::from(key), value);
    commit_link(
        host,
        annot_id,
        annot,
        Vec::new(),
        CommandKind::SetLinkTarget,
    );
    Ok(LinkTargetChange {
        annot_id,
        replaced_action,
    })
}

/// Workspace-internal body of `LinksMut::set_link_border`.
///
/// # Errors
///
/// As that verb.
pub fn set_link_border<H: SessionHost + ?Sized>(
    host: &mut H,
    quad_point_order: QuadPointOrder,
    annot_id: ObjId,
    border: Option<&LinkBorder>,
) -> Result<LinkBorderChange, LinkEditError> {
    link_gates(host.core())?;
    let (mut annot, rect) = editable_link(host.core(), annot_id)?;
    let appearance_replaced = annot.contains_key(b"AP");
    for key in [&b"Border"[..], b"BS", b"C", b"AP"] {
        annot.remove(key);
    }
    let core = host.core_mut();
    let objects = match border {
        None => apply_link_border(core, quad_point_order, &mut annot, None)?,
        Some(b) => {
            let rect = rect
                .and_then(normalised)
                .ok_or(LinkEditError::EmptyGeometry)?;
            apply_link_border(core, quad_point_order, &mut annot, Some((rect, b)))?
        }
    };
    commit_link(host, annot_id, annot, objects, CommandKind::SetLinkBorder);
    Ok(LinkBorderChange {
        annot_id,
        appearance_replaced,
    })
}

/// `rect` with its edges ordered, or `None` when it has no area or a
/// non-finite edge.
fn normalised(rect: Rect) -> Option<Rect> {
    let r = Rect {
        llx: rect.llx.min(rect.urx),
        lly: rect.lly.min(rect.ury),
        urx: rect.llx.max(rect.urx),
        ury: rect.lly.max(rect.ury),
    };
    let finite = [r.llx, r.lly, r.urx, r.ury].iter().all(|v| v.is_finite());
    (finite && r.urx > r.llx && r.ury > r.lly).then_some(r)
}

fn rect_object(r: Rect) -> Object {
    Object::Array(
        [r.llx, r.lly, r.urx, r.ury]
            .into_iter()
            .map(Object::Real)
            .collect(),
    )
}

/// ISO 32000-1 §12.6.4.7: a URI action's `/URI` is 7-bit ASCII (2.0's
/// UTF-8 is a superset, so ASCII satisfies both editions). Control
/// characters are refused too: no URI syntax admits them.
fn check_uri(uri: &str) -> Result<(), LinkEditError> {
    let reason = if uri.is_empty() {
        "it is empty"
    } else if !uri.is_ascii() {
        "it is not 7-bit ASCII; percent-encode it first"
    } else if uri.bytes().any(|b| b.is_ascii_control()) {
        "it contains a control character"
    } else {
        return Ok(());
    };
    Err(LinkEditError::LinkUriInvalid { reason })
}
