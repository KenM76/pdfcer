//! The catalog writes an optimize plan commits: the `/Version` raise
//! (ISO 32000-2 §7.7.2) and the Brotli developer extension (EXTN-BROTLI-1;
//! §7.12.3 Table 49 shape; decision 194).

use pdfcer_model::PdfVersion;
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::{Dict, Name, Object};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

/// The plan note a Brotli change carries. The Reader sentence is measured
/// (Acrobat Reader 25.1, decision 194's render check): a page using any
/// Brotli stream, content or image, is drawn entirely blank, with no error.
pub const BROTLI_NOTE: &str = "Brotli streams need a reader that supports the PDF \
    Association Brotli extension; Acrobat Reader opens the file without an error but draws \
    every page that uses one blank; the catalog gets /Extensions /PDFa and /Version 2.0";

/// The extension's registered URL, which identifies an existing entry.
const URL: &[u8] = b"https://pdfa.org/resource/extension-brotli";

/// The `/PDFa` developer-extensions dictionary for Brotli.
fn brotli_extension() -> Object {
    let name = |s: &[u8]| Object::Name(Name::from(s));
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), name(b"DeveloperExtensions"));
    d.insert(Name::from(b"BaseVersion"), name(b"2.0"));
    d.insert(Name::from(b"ExtensionLevel"), Object::Integer(1));
    d.insert(
        Name::from(b"ExtensionRevision"),
        Object::String(b"2026".to_vec()),
    );
    d.insert(Name::from(b"URL"), Object::String(URL.to_vec()));
    Object::Dict(d)
}

/// The catalog writes an optimize plan commits: `/Version` set to
/// `raise` when that is above the session's version, and the Brotli
/// extension when `brotli`. Empty unless the catalog is an indirect
/// dictionary and something changes.
#[must_use]
pub fn catalog_writes(
    core: &SessionCore,
    raise: Option<PdfVersion>,
    brotli: bool,
) -> Vec<ObjectWrite> {
    let Some(id) = core.catalog_id() else {
        return Vec::new();
    };
    let Some(mut catalog) = core.value(id).and_then(Object::as_dict).cloned() else {
        return Vec::new();
    };
    let mut changed = false;
    if let Some(to) = raise.filter(|to| *to > core.effective_version()) {
        let name = format!("{}.{}", to.major, to.minor);
        catalog.insert(
            Name::from(b"Version"),
            Object::Name(Name::from(name.as_bytes())),
        );
        changed = true;
    }
    let mut writes = Vec::new();
    if brotli {
        let (in_catalog, indirect) = add_brotli_extension(core, &mut catalog);
        changed |= in_catalog;
        writes.extend(indirect);
    }
    if changed {
        writes.push(ObjectWrite {
            id,
            before: core.state.get(&id).cloned(),
            after: Some(Object::Dict(catalog)),
        });
    }
    writes
}

/// Remove the catalog `/Version` (ISO 32000-2 §7.7.2) as one undoable
/// command, so the header alone declares the version. Returns whether
/// there was one to remove.
pub fn drop_catalog_version<H: SessionHost + ?Sized>(host: &mut H) -> bool {
    let core = host.core();
    let Some(id) = core.catalog_id() else {
        return false;
    };
    let Some(mut catalog) = core.value(id).and_then(Object::as_dict).cloned() else {
        return false;
    };
    if catalog.remove(b"Version").is_none() {
        return false;
    }
    let objects = vec![ObjectWrite {
        id,
        before: core.state.get(&id).cloned(),
        after: Some(Object::Dict(catalog)),
    }];
    apply::commit(
        host,
        Command {
            kind: CommandKind::Optimize { count: 1 },
            objects,
            removals: Vec::new(),
            trailer: None,
        },
    );
    true
}

/// Add the Brotli extension to `catalog`'s `/Extensions`, keeping every
/// other developer's entry and any earlier `/PDFa` one. Returns whether
/// `catalog` changed, and the write for an indirect `/Extensions`.
fn add_brotli_extension(core: &SessionCore, catalog: &mut Dict) -> (bool, Option<ObjectWrite>) {
    match catalog.get(b"Extensions") {
        Some(Object::Reference(r)) => {
            let id = *r;
            let Some(ext) = core.value(id).and_then(Object::as_dict) else {
                return (false, None);
            };
            let write = merged_extensions(core, ext).map(|d| ObjectWrite {
                id,
                before: core.state.get(&id).cloned(),
                after: Some(Object::Dict(d)),
            });
            (false, write)
        }
        Some(Object::Dict(ext)) => match merged_extensions(core, ext) {
            Some(d) => {
                catalog.insert(Name::from(b"Extensions"), Object::Dict(d));
                (true, None)
            }
            None => (false, None),
        },
        _ => {
            let mut d = Dict::new();
            d.insert(Name::from(b"PDFa"), brotli_extension());
            catalog.insert(Name::from(b"Extensions"), Object::Dict(d));
            (true, None)
        }
    }
}

/// `ext` with the Brotli entry added, or `None` when it is already there.
fn merged_extensions(core: &SessionCore, ext: &Dict) -> Option<Dict> {
    let mut out = ext.clone();
    let value = match ext.get(b"PDFa") {
        None => brotli_extension(),
        Some(v) if names_brotli(core, v) => return None,
        Some(Object::Array(items)) => {
            let mut items = items.clone();
            items.push(brotli_extension());
            Object::Array(items)
        }
        Some(other) => Object::Array(vec![other.clone(), brotli_extension()]),
    };
    out.insert(Name::from(b"PDFa"), value);
    Some(out)
}

/// Whether a `/PDFa` value (a dictionary, or an array of them, either
/// possibly indirect) already declares the Brotli extension.
fn names_brotli(core: &SessionCore, value: &Object) -> bool {
    let resolve = |o: &Object| match o {
        Object::Reference(r) => core.value(*r).cloned(),
        other => Some(other.clone()),
    };
    let is_brotli = |o: &Object| {
        resolve(o)
            .as_ref()
            .and_then(Object::as_dict)
            .and_then(|d| d.get(b"URL"))
            .is_some_and(|u| matches!(u, Object::String(s) if s == URL))
    };
    match resolve(value) {
        Some(Object::Array(items)) => items.iter().any(is_brotli),
        Some(other) => is_brotli(&other),
        None => false,
    }
}
