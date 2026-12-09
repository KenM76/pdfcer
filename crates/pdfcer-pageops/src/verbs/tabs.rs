//! Writing a page's `/Tabs` entry.

use pdfcer_annot::annot_change::PageTabs;
use pdfcer_model::PdfVersion;
use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree;
use pdfcer_session::apply::SessionHost;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::boxes::page_dict;
use super::{PageEditError, check_certification, check_permission, commit_writes};

/// `PageOpsMut::set_page_tabs`. `pdfua_part` is the PDF/UA claim of the
/// host's metadata: `None` for no claim, `Some(None)` for one whose part is
/// unreadable.
pub fn set_page_tabs<H: SessionHost + ?Sized>(
    host: &mut H,
    page_index: usize,
    tabs: PageTabs,
    pdfua_part: impl Fn(&H) -> Option<Option<String>>,
) -> Result<PageTabs, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::ModifyContents)?;
    check_certification(core)?;
    let slots = page_tree::page_slots(core)?;
    let page_id = slots
        .get(page_index)
        .ok_or(PageEditError::PageOutOfRange {
            index: page_index,
            count: slots.len(),
        })?
        .id;
    let page = page_dict(core, page_id, "Tabs")?;
    let previous = PageTabs::from_entry(page.get(b"Tabs"));
    let name = tabs_name(&tabs)?;
    check_version(core, page_id, name)?;
    if let Some(part) = pdfua_part(host) {
        check_pdfua(core, page_id, page, name, part)?;
    }
    if previous == tabs {
        return Ok(previous);
    }
    let mut updated = page.clone();
    match name {
        Some(n) => updated.insert(Name::from(b"Tabs"), Object::Name(Name::from(n.as_bytes()))),
        None => {
            updated.remove(b"Tabs");
        }
    }
    let write = core.dict_write(page_id, updated);
    commit_writes(host, CommandKind::SetPageTabs, vec![write]);
    Ok(previous)
}

/// The `/Tabs` name that states `tabs`; `None` removes the entry.
fn tabs_name(tabs: &PageTabs) -> Result<Option<&'static str>, PageEditError> {
    let name = match tabs {
        PageTabs::Absent => return Ok(None),
        PageTabs::Row => "R",
        PageTabs::Column => "C",
        PageTabs::Structure => "S",
        PageTabs::ArrayOrder => "A",
        PageTabs::WidgetOrder => "W",
        PageTabs::Other(v) => {
            return Err(PageEditError::TabsValueUndefined { value: v.clone() });
        }
        // `PageTabs` is non-exhaustive across crates.
        later => {
            return Err(PageEditError::TabsValueUndefined {
                value: format!("{later:?}"),
            });
        }
    };
    Ok(Some(name))
}

/// `/A` and `/W` are ISO 32000-2 additions (Table 31).
fn check_version(
    core: &SessionCore,
    page: ObjId,
    name: Option<&'static str>,
) -> Result<(), PageEditError> {
    let version = core.base.version();
    if let Some(value @ ("A" | "W")) = name
        && version < (PdfVersion { major: 2, minor: 0 })
    {
        return Err(PageEditError::TabsNeedPdf20 {
            page,
            value,
            version,
        });
    }
    Ok(())
}

/// PDF/UA-1 permits only `/S` (ISO 14289-1 §7.18.3), PDF/UA-2 `/A`, `/W` or
/// `/S` (ISO 14289-2 §8.9.3.3), on a page that has annotations.
fn check_pdfua(
    core: &SessionCore,
    page_id: ObjId,
    page: &Dict,
    name: Option<&'static str>,
    part: Option<String>,
) -> Result<(), PageEditError> {
    let (permitted, allowed): (&'static str, &[&str]) = match part.as_deref() {
        Some("2") => ("/A, /W or /S", &["A", "W", "S"]),
        _ => ("/S", &["S"]),
    };
    let offends = match name {
        Some(n) => !allowed.contains(&n),
        None => page_has_annotations(core, page),
    };
    if !offends {
        return Ok(());
    }
    Err(PageEditError::TabsBreakPdfUa {
        page: page_id,
        value: name.map_or_else(|| "no /Tabs entry".to_owned(), |n| format!("/{n}")),
        part: part.unwrap_or_else(|| "?".to_owned()),
        permitted,
    })
}

/// Whether a page dictionary's `/Annots` holds at least one entry.
pub fn page_has_annotations(core: &SessionCore, page: &Dict) -> bool {
    core.deref(page.get(b"Annots"))
        .and_then(Object::as_array)
        .is_some_and(|a| !a.is_empty())
}
