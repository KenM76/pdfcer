//! Page labels (`/PageLabels`, §12.4.2) and named pages.

use std::collections::BTreeMap;

use pdfcer_model::crypto::PermissionBit;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, ObjId, Object};
use pdfcer_model::page_tree::{self, PageTreeError};
use pdfcer_pagemarks::page_labels::{self, LabelFormat, Range};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::{PageEditError, check_certification, check_permission, commit_writes};

/// `PageOpsMut::set_named_pages`.
pub fn set_named_pages<H: SessionHost + ?Sized>(
    host: &mut H,
    names: Vec<Object>,
) -> Result<(), PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::ModifyContents)?;
    let catalog_id = core.catalog_id().ok_or(PageEditError::NotADictionary {
        id: ObjId::new(0, 0),
        key: "Root",
    })?;
    let Some(Object::Dict(catalog)) = core.value(catalog_id) else {
        return Err(PageEditError::NotADictionary {
            id: catalog_id,
            key: "Root",
        });
    };
    let mut updated = catalog.clone();
    let mut names_dict = core.deref_dict(catalog.get(b"Names")).unwrap_or_default();

    // One flat `/Names` node: §7.9.6's `/Kids` split is for trees far larger
    // than a stamp collection.
    let mut tree = Dict::new();
    tree.insert(Name::from(b"Names"), Object::Array(names));
    let number = host
        .core_mut()
        .alloc_number()
        .ok_or(PageEditError::ObjectNumbersExhausted)?;
    let tree_id = ObjId::new(number, 0);

    names_dict.insert(Name::from(b"Pages"), Object::Reference(tree_id));
    updated.insert(Name::from(b"Names"), Object::Dict(names_dict));

    let tree_write = ObjectWrite {
        id: tree_id,
        before: None,
        after: Some(Object::Dict(tree)),
    };
    let catalog_write = host.core().dict_write(catalog_id, updated);
    let writes = vec![tree_write, catalog_write];
    commit_writes(host, CommandKind::SetNamedPages, writes);
    Ok(())
}

/// `PageOpsMut::set_page_labels`.
pub fn set_page_labels<H: SessionHost + ?Sized>(
    host: &mut H,
    first: usize,
    last: usize,
    format: &LabelFormat,
) -> Result<usize, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::Assemble)?;
    check_certification(core)?;
    if first > last {
        return Err(PageEditError::InvertedPageRange { first, last });
    }
    let count = page_tree::page_slots(core)?.len();
    if last >= count {
        return Err(PageEditError::PageOutOfRange { index: last, count });
    }
    let Some((catalog_id, mut catalog)) = staged_catalog(core, &BTreeMap::new()) else {
        return Err(PageEditError::PageTree(PageTreeError::NoPageTreeRoot));
    };
    let target = catalog
        .get(b"PageLabels")
        .map(|t| page_labels::ranges(core, t))
        .unwrap_or_default();
    let ranges = page_labels::relabelled(&target, count, first, last, format.to_dict());
    catalog.insert(Name::from(b"PageLabels"), page_labels::tree(&ranges));
    let ranges = ranges.len();
    let write = core.dict_write(catalog_id, catalog);
    commit_writes(host, CommandKind::SetPageLabels { ranges }, vec![write]);
    Ok(ranges)
}

/// `PageOpsMut::clear_page_labels`.
pub fn clear_page_labels<H: SessionHost + ?Sized>(host: &mut H) -> Result<bool, PageEditError> {
    let core = host.core();
    check_permission(core, PermissionBit::Assemble)?;
    check_certification(core)?;
    let Some((catalog_id, mut catalog)) = staged_catalog(core, &BTreeMap::new()) else {
        return Ok(false);
    };
    if catalog.remove(b"PageLabels").is_none() {
        return Ok(false);
    }
    let write = core.dict_write(catalog_id, catalog);
    commit_writes(host, CommandKind::ClearPageLabels, vec![write]);
    Ok(true)
}

/// The catalog and its id, preferring `scratch` over the session.
fn staged_catalog(core: &SessionCore, scratch: &BTreeMap<ObjId, Object>) -> Option<(ObjId, Dict)> {
    let id = core.catalog_id()?;
    Some((id, core.staged_dict(id, scratch)?))
}

/// Replace the `/PageLabels` tree in the staged catalog with `relabel` of
/// its ranges, returning the new range count; `0`, writing nothing, when
/// the document has no tree.
pub(super) fn restage_labels(
    core: &SessionCore,
    scratch: &mut BTreeMap<ObjId, Object>,
    relabel: impl FnOnce(&[Range]) -> Vec<Range>,
) -> usize {
    let Some((id, mut catalog)) = staged_catalog(core, scratch) else {
        return 0;
    };
    let Some(tree) = catalog.get(b"PageLabels") else {
        return 0;
    };
    let ranges = relabel(&page_labels::ranges(core, tree));
    catalog.insert(Name::from(b"PageLabels"), page_labels::tree(&ranges));
    scratch.insert(id, Object::Dict(catalog));
    ranges.len()
}
