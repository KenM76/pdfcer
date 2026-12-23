//! Text lines stamped along a page edge: Bates labels and headers/footers
//! share one writer, [`write_page_labels`].

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, Page};
use pdfcer_pagemarks::bates::{
    BatesError, BatesOutcome, BatesPosition, BatesRemoval, BatesStamp, helvetica_width,
    label_content_as, label_matrix, label_room, names_resource, parse_label, winansi_bytes,
};
use pdfcer_pagemarks::running_text::{RunningText, RunningTextError, RunningTextOutcome};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::page_overlay::append_page_content;
use pdfcer_session::session::{SessionCore, encryption_forbids};

use super::{PageEditError, check_certification, commit_writes};

/// How a set of edge labels is drawn.
pub struct LabelStyle<'a> {
    /// Which edge position the labels sit at.
    pub position: BatesPosition,
    /// Distance from the page edge, in points.
    pub margin: f64,
    /// Text size, in points.
    pub font_size: f64,
    /// The artifact `/Subtype` (`Bates`, `Header`, `Footer`).
    pub subtype: &'a [u8],
    /// Prefix of the page font resource name.
    pub font_prefix: &'a str,
}

/// The refusals every page-stamping verb shares: encryption forbidding
/// content changes, a certification forbidding page changes, hidden
/// objects a new object number could expose.
///
/// # Errors
///
/// [`PageEditError::DocumentEncrypted`],
/// [`PageEditError::CertificationForbidsChange`] or
/// [`PageEditError::ObjectCreationWouldExposeHiddenObjects`].
pub fn check_page_stamp(core: &SessionCore) -> Result<(), PageEditError> {
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(PageEditError::DocumentEncrypted);
    }
    check_certification(core)?;
    let suppressed = core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(PageEditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    Ok(())
}

/// `selection` (`None` = every page) sorted and deduplicated, refusing an
/// index at or past `count`. May be empty.
///
/// # Errors
///
/// [`PageEditError::PageOutOfRange`].
pub fn selected_pages(
    selection: Option<&[usize]>,
    count: usize,
) -> Result<Vec<usize>, PageEditError> {
    let mut selected = selection.map_or_else(|| (0..count).collect(), <[usize]>::to_vec);
    selected.sort_unstable();
    selected.dedup();
    if let Some(&index) = selected.iter().find(|&&i| i >= count) {
        return Err(PageEditError::PageOutOfRange { index, count });
    }
    Ok(selected)
}

/// Put `name -> value` in `resources`' `category` sub-dictionary,
/// copying an indirect one (§7.3.10) inline.
fn put_resource(
    core: &SessionCore,
    resources: &mut Dict,
    category: &[u8],
    name: &[u8],
    value: Object,
) {
    let mut sub = resources
        .get(category)
        .map(|o| core.resolve(o).clone())
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    sub.insert(Name(name.to_vec()), value);
    resources.insert(Name(category.to_vec()), Object::Dict(sub));
}

/// `{prefix}{n}` for the least `n >= 1` not in `resources`' `category`.
pub(super) fn free_name_in(
    core: &SessionCore,
    resources: &Dict,
    category: &[u8],
    prefix: &str,
) -> Vec<u8> {
    let present = resources
        .get(category)
        .map(|o| core.resolve(o))
        .and_then(|o| o.as_dict().cloned())
        .unwrap_or_default();
    (1u32..)
        .map(|n| format!("{prefix}{n}").into_bytes())
        .find(|c| present.get(c.as_slice()).is_none())
        .unwrap_or_default()
}

/// The first label wider than the room its position has on its page.
struct TooWide {
    /// Index into the `labels` slice measured.
    nth: usize,
    /// The 1-based page number.
    page: usize,
    /// Rounded points.
    width: String,
    /// Rounded points.
    room: String,
}

/// The first of `labels` (in order) that does not fit its page, measured as
/// [`write_page_labels`] will place it, or `None` when every one fits.
fn first_too_wide(
    pages: &[Page],
    labels: &[(usize, Vec<u8>)],
    style: &LabelStyle<'_>,
) -> Option<TooWide> {
    labels.iter().enumerate().find_map(|(nth, (index, label))| {
        let page = pages.get(*index)?;
        let width = helvetica_width(label) * style.font_size;
        let room = label_room(page.crop_box, page.rotate, style.position, style.margin);
        (width > room + 1e-6).then(|| TooWide {
            nth,
            page: index.saturating_add(1),
            width: format!("{width:.0}"),
            room: format!("{room:.0}"),
        })
    })
}

/// Write `labels` (`(page index, WinAnsi bytes)`) onto `pages`: one shared
/// Helvetica font object, one self-contained label stream per page,
/// existing content wrapped not rewritten. Returns the writes for one
/// command.
///
/// # Errors
///
/// [`PageEditError::ObjectNumbersExhausted`].
pub fn write_page_labels(
    core: &mut SessionCore,
    pages: &[Page],
    labels: &[(usize, Vec<u8>)],
    style: &LabelStyle<'_>,
) -> Result<Vec<ObjectWrite>, PageEditError> {
    let exhausted = || PageEditError::ObjectNumbersExhausted;
    let mut objects = Vec::new();
    let mut wrap = None;
    let font_id = ObjId::new(core.alloc_number().ok_or_else(exhausted)?, 0);
    let mut font = Dict::new();
    for (k, v) in [
        (&b"Type"[..], &b"Font"[..]),
        (b"Subtype", b"Type1"),
        (b"BaseFont", b"Helvetica"),
        (b"Encoding", b"WinAnsiEncoding"),
    ] {
        font.insert(Name::from(k), Object::Name(Name::from(v)));
    }
    objects.push(ObjectWrite {
        id: font_id,
        before: None,
        after: Some(Object::Dict(font)),
    });
    for (index, label) in labels {
        let Some(page) = pages.get(*index) else {
            continue;
        };
        let width = helvetica_width(label) * style.font_size;
        let m = label_matrix(
            page.crop_box,
            page.rotate,
            style.position,
            style.margin,
            style.font_size,
            width,
        );
        let mut resources = page.resources.clone();
        let font_name = free_name_in(core, &resources, b"Font", style.font_prefix);
        put_resource(
            core,
            &mut resources,
            b"Font",
            &font_name,
            Object::Reference(font_id),
        );
        let content = label_content_as(style.subtype, &font_name, m, label);
        let label_id = core
            .new_stream(Dict::new(), &content, &mut objects)
            .ok_or_else(exhausted)?;
        let before = core.value(page.id).cloned();
        let mut updated = core
            .resolved(page.id)
            .as_dict()
            .cloned()
            .unwrap_or_default();
        updated.insert(Name::from(b"Resources"), Object::Dict(resources));
        append_page_content(core, &mut updated, label_id, &mut wrap, &mut objects)
            .ok_or_else(exhausted)?;
        objects.push(ObjectWrite {
            id: page.id,
            before,
            after: Some(Object::Dict(updated)),
        });
    }
    Ok(objects)
}

/// `EditSession::stamp_running_text`.
pub fn stamp_running_text<H: SessionHost + ?Sized>(
    host: &mut H,
    stamp: &RunningText,
) -> Result<RunningTextOutcome, PageEditError> {
    check_page_stamp(host.core())?;
    stamp.check()?;
    let pages = page_tree::pages_in(host.core())?;
    let selected = selected_pages(stamp.pages.as_deref(), pages.len())?;
    if selected.is_empty() {
        return Err(RunningTextError::NoPages.into());
    }
    let texts: Vec<String> = selected
        .iter()
        .map(|&i| stamp.label(i.saturating_add(1), pages.len()))
        .collect();
    let labels: Vec<(usize, Vec<u8>)> = selected
        .iter()
        .zip(&texts)
        .map(|(&i, t)| (i, winansi_bytes(t)))
        .collect();
    let style = LabelStyle {
        position: stamp.position(),
        margin: stamp.margin,
        font_size: stamp.font_size,
        subtype: stamp.kind.subtype().as_bytes(),
        font_prefix: "Hdr",
    };
    if let Some(over) = first_too_wide(&pages, &labels, &style) {
        return Err(RunningTextError::TooWide {
            page: over.page,
            line: texts.get(over.nth).cloned().unwrap_or_default(),
            width: over.width,
            room: over.room,
        }
        .into());
    }
    let objects = write_page_labels(host.core_mut(), &pages, &labels, &style)?;
    commit_writes(host, CommandKind::StampRunningText, objects);
    Ok(RunningTextOutcome::new(
        selected,
        texts.into_iter().next().unwrap_or_default(),
    ))
}

/// `EditSession::stamp_bates`.
pub fn stamp_bates<H: SessionHost + ?Sized>(
    host: &mut H,
    stamp: &BatesStamp,
    first: u64,
) -> Result<BatesOutcome, PageEditError> {
    check_page_stamp(host.core())?;
    stamp.numbering.check()?;
    let finite = stamp.margin.is_finite() && stamp.font_size.is_finite();
    if !finite || stamp.margin < 0.0 || stamp.font_size <= 0.0 {
        return Err(BatesError::Geometry {
            margin: stamp.margin.to_string(),
            size: stamp.font_size.to_string(),
        }
        .into());
    }

    let pages = page_tree::pages_in(host.core())?;
    let selected = selected_pages(stamp.pages.as_deref(), pages.len())?;
    let Some(span) = u64::try_from(selected.len()).ok().filter(|&n| n > 0) else {
        return Err(BatesError::NoPages.into());
    };
    let last = first
        .checked_add(span.saturating_sub(1))
        .ok_or(BatesError::Overflow {
            number: u64::MAX,
            digits: stamp.numbering.digits,
        })?;
    let first_label = stamp.numbering.label(first)?;
    let last_label = stamp.numbering.label(last)?;

    let mut texts = Vec::with_capacity(selected.len());
    for offset in 0..span {
        texts.push(stamp.numbering.label(first.saturating_add(offset))?);
    }
    let labels: Vec<(usize, Vec<u8>)> = selected
        .iter()
        .zip(&texts)
        .map(|(&i, t)| (i, winansi_bytes(t)))
        .collect();
    let style = LabelStyle {
        position: stamp.position,
        margin: stamp.margin,
        font_size: stamp.font_size,
        subtype: b"Bates",
        font_prefix: "Bates",
    };
    if let Some(over) = first_too_wide(&pages, &labels, &style) {
        return Err(BatesError::TooWide {
            page: over.page,
            label: texts.get(over.nth).cloned().unwrap_or_default(),
            width: over.width,
            room: over.room,
        }
        .into());
    }
    let objects = write_page_labels(host.core_mut(), &pages, &labels, &style)?;
    commit_writes(host, CommandKind::StampBates, objects);
    Ok(BatesOutcome::new(
        first,
        last.saturating_add(1),
        selected,
        first_label,
        last_label,
    ))
}

/// One page's Bates removal write, or `None` when it carries no label.
fn remove_page_labels(
    core: &SessionCore,
    page: &Page,
    removal: &mut BatesRemoval,
    index: usize,
) -> Option<ObjectWrite> {
    let view = core.view();
    let dict = core.resolved(page.id).as_dict().cloned()?;
    let Some(Object::Array(items)) = dict.get(b"Contents").map(|c| view.resolve(c)) else {
        return None;
    };
    let decoded = |item: &Object| {
        let Object::Stream(stream) = view.resolve(item) else {
            return None;
        };
        pdfcer_model::filters::decode_stream(&stream.dict, view.slice(stream.data_span)?).ok()
    };
    let mut labels = Vec::new();
    let mut fonts = Vec::new();
    let mut kept: Vec<Option<Vec<u8>>> = Vec::new();
    for item in items {
        let bytes = decoded(item);
        match bytes.as_deref().and_then(parse_label) {
            Some((font, text)) => {
                fonts.push(font);
                labels.push(text);
            }
            None => kept.push(bytes),
        }
    }
    if labels.is_empty() {
        return None;
    }
    let mut updated = dict.clone();
    match page_tree::remove_overlays(&view, dict.get(b"Contents"), |_, b| {
        parse_label(b).is_some()
    }) {
        Some(contents) => {
            updated.insert(Name::from(b"Contents"), contents);
        }
        None => {
            updated.remove(b"Contents");
        }
    }
    if let Some(Object::Dict(mut resources)) = updated.get(b"Resources").cloned()
        && let Some(Object::Dict(mut font_dict)) = resources.get(b"Font").cloned()
    {
        let named = |font: &[u8]| {
            kept.iter()
                .any(|b| b.as_deref().is_some_and(|b| names_resource(b, font)))
        };
        for font in &fonts {
            if !named(font) {
                font_dict.remove(font);
            }
        }
        resources.insert(Name::from(b"Font"), Object::Dict(font_dict));
        updated.insert(Name::from(b"Resources"), Object::Dict(resources));
    }
    removal.pages.push(index);
    removal.labels.extend(labels);
    Some(ObjectWrite {
        id: page.id,
        before: core.value(page.id).cloned(),
        after: Some(Object::Dict(updated)),
    })
}

/// `EditSession::remove_bates`.
pub fn remove_bates<H: SessionHost + ?Sized>(
    host: &mut H,
    pages: Option<&[usize]>,
) -> Result<BatesRemoval, PageEditError> {
    let core = host.core();
    if encryption_forbids(&core.base, &[PermissionBit::ModifyContents]) {
        return Err(PageEditError::DocumentEncrypted);
    }
    check_certification(core)?;
    let all = page_tree::pages_in(core)?;
    let selected = selected_pages(pages, all.len())?;
    let mut removal = BatesRemoval::default();
    let mut objects = Vec::new();
    for &index in &selected {
        let Some(page) = all.get(index) else {
            continue;
        };
        objects.extend(remove_page_labels(core, page, &mut removal, index));
    }
    if !objects.is_empty() {
        commit_writes(host, CommandKind::RemoveBates, objects);
    }
    Ok(removal)
}
