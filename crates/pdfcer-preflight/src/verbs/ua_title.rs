//! The PDF/UA title and identification writes (ISO 14289-1 §7.1, XMP
//! `pdfuaid`): `/DisplayDocTitle`, `dc:title` and the `pdfuaid:part` claim.
//!
//! Workspace-internal: `pdfcer_core::edit::EditSession` keeps the public
//! methods and delegates here through a [`TitleHost`], mapping
//! [`TitleFault`] onto its error variant for variant.

use pdfcer_metadata::verbs::{Metadata, metadata, unfiltered_stream};
use pdfcer_metadata::xmp_rewrite::{self, Change, Packet, Policy, Property, Shape};
use pdfcer_model::PdfVersion;
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::history::{Command, ObjectWrite};
use pdfcer_session::kind::CommandKind;
use pdfcer_session::session::SessionCore;

use super::write_of;
use crate::{
    FindingKind, PdfuaPart, PdfuaReport, Severity, pdfua_header_ok, validate_pdfua, xmp_has_title,
};

const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
const PDFUAID_NS: &str = "http://www.aiim.org/pdfua/ns/id/";
const EMPTY_PACKET: &str = "<?xpacket begin=\"\u{FEFF}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n \
<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n  \
<rdf:Description rdf:about=\"\"/>\n \
</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>";
/// The rows the identification claim itself satisfies.
const IDENTIFICATION_ROWS: &[&str] = &["PUI-06-002", "PUI2-5-1", "PUI2-5-2", "PUI2-5-5"];

/// Why a title or identification write failed, one for one with the
/// `pdfcer_core::edit::EditError` variants of the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleFault {
    /// No `dc:title` and no `/Info /Title`, and none supplied.
    DocumentTitleMissing,
    /// A finding other than the identification rows still fails.
    PdfuaIdentificationWithheld {
        /// The part's number.
        part: u8,
        /// `rule: message` of each finding.
        reasons: Vec<String>,
    },
    /// The XMP packet cannot be read or rewritten.
    XmpPacketUnwritable {
        /// Why.
        reason: &'static str,
    },
    /// Creating an object would expose hidden cross-reference entries.
    ObjectCreationWouldExposeHiddenObjects {
        /// How many.
        count: usize,
    },
    /// A language tag that is not a well-formed BCP 47 tag.
    LanguageTagMalformed {
        /// The tag as given, trimmed.
        tag: String,
    },
    /// The trailer has no `/Root`.
    NoPageTreeRoot,
    /// An object that must be a dictionary is not.
    NotADictionary {
        /// The object.
        id: ObjId,
        /// The key the edit wanted to write.
        key: &'static str,
    },
    /// No object number is left.
    ObjectNumbersExhausted,
}

/// A session the title writes run on: [`SessionHost`] plus the guards and
/// undo grouping only the wrapping session holds.
pub trait TitleHost: SessionHost + Sized {
    /// The host's error; the verbs' own faults convert into it.
    type Error: From<TitleFault>;

    /// Refuse when the document's permissions or certification forbid a
    /// metadata edit.
    fn check_metadata_edit(&self) -> Result<(), Self::Error>;
    /// `/Info /Title` as displayable text, when present.
    fn info_title(&self) -> Option<String>;
    /// Set `/Info /Title` to `title`.
    fn set_info_title(&mut self, title: &str) -> Result<(), Self::Error>;
    /// How the XMP mirror treats languages and authors.
    fn xmp_policy(&self) -> Policy;
    /// Run `f` so its commits fold into one undo entry of `kind`.
    fn grouped<R>(&mut self, kind: CommandKind, f: impl FnOnce(&mut Self) -> R) -> R;
    /// The serial of the newest undo entry, `0` when there is none.
    fn undo_top_serial(&self) -> u64;
}

/// Where a display title came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Source {
    /// The XMP packet already had `dc:title`.
    Existing,
    /// The caller supplied it.
    Supplied,
    /// Copied from `/Info /Title`.
    CopiedFromInfo,
}

/// What [`set_display_doc_title`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TitleOutcome {
    /// Whether any command was committed.
    pub changed: bool,
    /// Where the title came from.
    pub source: Source,
    /// Whether a new XMP packet had to be created.
    pub packet_created: bool,
}

/// Make the title bar show the document title: `dc:title` in the XMP
/// packet and `/ViewerPreferences /DisplayDocTitle true`.
pub fn set_display_doc_title<H: TitleHost>(
    host: &mut H,
    title: Option<&str>,
) -> Result<TitleOutcome, H::Error> {
    host.check_metadata_edit()?;
    let title = title.map(str::trim).filter(|t| !t.is_empty());
    let packet = crate::claim::catalog_xmp(&host.core().view());
    let has_dc = packet.as_deref().is_some_and(xmp_has_title);
    let info = host.info_title().filter(|t| !t.trim().is_empty());
    let (source, write): (Source, Option<String>) = match (title, has_dc, info) {
        (Some(t), _, _) => (Source::Supplied, Some(t.to_owned())),
        (None, true, _) => (Source::Existing, None),
        (None, false, Some(i)) => (Source::CopiedFromInfo, Some(i)),
        (None, false, None) => return Err(TitleFault::DocumentTitleMissing.into()),
    };
    let before = host.undo_top_serial();
    let mut packet_created = false;
    host.grouped(
        CommandKind::SetDisplayDocTitle,
        |s| -> Result<(), H::Error> {
            if let Some(t) = &write {
                if source == Source::Supplied {
                    s.set_info_title(t)?;
                }
                let prop = dc_title();
                packet_created =
                    write_xmp(s, CommandKind::SetDisplayDocTitle, &[(prop, t.as_str())])?.1;
            }
            Ok(set_viewer_preference_true(s, b"DisplayDocTitle")?)
        },
    )?;
    Ok(TitleOutcome {
        changed: host.undo_top_serial() != before,
        source,
        packet_created,
    })
}

/// Set the catalog `/Lang` to `tag` (ISO 14289-1 §7.2); whether anything
/// changed. A tag already held is not rewritten.
///
/// # Errors
///
/// [`TitleFault::LanguageTagMalformed`]; the host's metadata-edit refusals.
pub fn set_document_language<H: TitleHost>(host: &mut H, tag: &str) -> Result<bool, H::Error> {
    host.check_metadata_edit()?;
    let tag = tag.trim();
    if !crate::lang_well_formed(tag) {
        return Err(TitleFault::LanguageTagMalformed {
            tag: tag.to_owned(),
        }
        .into());
    }
    let (id, mut catalog) = catalog_entry(host.core())?;
    if document_language(host.core()).as_deref() == Some(tag) {
        return Ok(false);
    }
    catalog.insert(
        Name::from(b"Lang"),
        Object::String(pdfcer_fonts::textstring::encode_text_string(tag)),
    );
    let write = write_of(host.core(), id, Object::Dict(catalog));
    commit_one(host, CommandKind::SetDocumentLanguage, vec![write]);
    Ok(true)
}

/// The catalog `/Lang` as text, when present.
#[must_use]
pub fn document_language(core: &SessionCore) -> Option<String> {
    let (_, catalog) = catalog_entry(core).ok()?;
    let value = match catalog.get(b"Lang")? {
        Object::Reference(id) => core.value(*id)?,
        direct => direct,
    };
    match value {
        Object::String(bytes) => Some(pdfcer_fonts::textstring::decode_text_string(bytes).text),
        _ => None,
    }
}

/// Write the `pdfuaid:part` identification when nothing else fails
/// validation; whether the packet changed.
pub fn write_pdfua_identification<H: TitleHost>(
    host: &mut H,
    part: PdfuaPart,
) -> Result<bool, H::Error> {
    host.check_metadata_edit()?;
    let report = validate(host.core(), part);
    let mut reasons: Vec<String> = report
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .filter(|f| !IDENTIFICATION_ROWS.contains(&f.rule_id.as_str()))
        .map(|f| format!("{}: {}", f.rule_id, f.message))
        .collect();
    let version = host.core().effective_version();
    if part == PdfuaPart::Ua2 && version < (PdfVersion { major: 2, minor: 0 }) {
        reasons.push(format!(
            "ISO 14289-2 §5: PDF/UA-2 is over PDF 2.0, and this file is PDF {version}"
        ));
    }
    if !reasons.is_empty() {
        return Err(TitleFault::PdfuaIdentificationWithheld {
            part: part.number(),
            reasons,
        }
        .into());
    }
    let number = part.number().to_string();
    let mut props = vec![(pdfuaid("part"), number.as_str())];
    if part == PdfuaPart::Ua2 {
        props.push((pdfuaid("rev"), "2024"));
    }
    Ok(write_xmp(host, CommandKind::WritePdfuaIdentification, &props)?.0)
}

/// The PDF/UA findings of the session's current state; the header-only
/// "incomplete" finding is dropped when the file's header is in order.
#[must_use]
pub fn validate(core: &SessionCore, part: PdfuaPart) -> PdfuaReport {
    let mut report = validate_pdfua(&core.view(), part);
    if core.base.view().bytes().is_some_and(pdfua_header_ok) {
        report
            .findings
            .retain(|f| !(f.rule_id == "PUI-V-6.1-1" && f.kind == FindingKind::Incomplete));
    }
    report
}

/// The catalog's id and dictionary.
pub fn catalog_entry(core: &SessionCore) -> Result<(ObjId, Dict), TitleFault> {
    let id = core
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .ok_or(TitleFault::NoPageTreeRoot)?;
    match core.value(id) {
        Some(Object::Dict(d)) => Ok((id, d.clone())),
        _ => Err(TitleFault::NotADictionary {
            id,
            key: "ViewerPreferences",
        }),
    }
}

fn set_viewer_preference_true<H: TitleHost>(
    host: &mut H,
    key: &'static [u8],
) -> Result<(), TitleFault> {
    let (catalog_id, mut catalog) = catalog_entry(host.core())?;
    let held = catalog.get(b"ViewerPreferences").cloned();
    let (target, mut prefs) = match held {
        Some(Object::Reference(id)) => match host.core().value(id) {
            Some(Object::Dict(d)) => (id, d.clone()),
            _ => (catalog_id, Dict::new()),
        },
        Some(Object::Dict(d)) => (catalog_id, d),
        _ => (catalog_id, Dict::new()),
    };
    if matches!(prefs.get(key), Some(Object::Boolean(true))) {
        return Ok(());
    }
    prefs.insert(Name::from(key), Object::Boolean(true));
    let after = if target == catalog_id {
        catalog.insert(Name::from(b"ViewerPreferences"), Object::Dict(prefs));
        catalog
    } else {
        prefs
    };
    let write = write_of(host.core(), target, Object::Dict(after));
    commit_one(host, CommandKind::SetDisplayDocTitle, vec![write]);
    Ok(())
}

/// Set `props` in the XMP packet, creating it when absent; `(changed,
/// created)`.
fn write_xmp<H: TitleHost>(
    host: &mut H,
    kind: CommandKind,
    props: &[(Property, &str)],
) -> Result<(bool, bool), TitleFault> {
    let unwritable = |reason| TitleFault::XmpPacketUnwritable { reason };
    let (existing, bytes) = match metadata(host.core()) {
        Metadata::Malformed => {
            return Err(unwritable("the catalog's /Metadata is not a stream"));
        }
        Metadata::Absent => (None, EMPTY_PACKET.as_bytes().to_vec()),
        Metadata::Stream(id, stream) => {
            let decoded = host
                .core()
                .view()
                .slice(stream.data_span)
                .and_then(|raw| pdfcer_model::filters::decode_stream(&stream.dict, raw).ok())
                .ok_or(unwritable("its stream cannot be decoded"))?;
            (Some((id, stream)), decoded)
        }
    };
    let packet = Packet::read(&bytes).map_err(|_| unwritable("it is not UTF-8 XMP"))?;
    let policy = host.xmp_policy();
    let mut text = packet.text.to_owned();
    let mut changed = existing.is_none();
    for (prop, value) in props {
        match xmp_rewrite::rewrite(&text, prop, Some(value), policy) {
            Ok(Change::InStep) => {}
            Ok(Change::Rewritten(t)) => {
                text = t;
                changed = true;
            }
            Err(_) => {
                return Err(unwritable(
                    "it is not well-formed XMP, or the value is not XML",
                ));
            }
        }
    }
    if !changed {
        return Ok((false, false));
    }
    let data = packet.encode(&text);
    match existing {
        Some((id, stream)) => {
            commit_xmp_update(host, kind, id, stream, &data);
            Ok((true, false))
        }
        None => {
            commit_new_packet(host, kind, &data)?;
            Ok((true, true))
        }
    }
}

fn commit_one<H: SessionHost + ?Sized>(host: &mut H, kind: CommandKind, objects: Vec<ObjectWrite>) {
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

fn commit_xmp_update<H: SessionHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    id: ObjId,
    stream: Stream,
    data: &[u8],
) {
    let after = Object::Stream(unfiltered_stream(host.core_mut(), stream.dict, data));
    let write = write_of(host.core(), id, after);
    commit_one(host, kind, vec![write]);
}

fn commit_new_packet<H: SessionHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    data: &[u8],
) -> Result<(), TitleFault> {
    let suppressed = host.core().base.suppressed_object_count();
    if suppressed > 0 {
        return Err(TitleFault::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }
    let (catalog_id, mut catalog) = catalog_entry(host.core())?;
    let number = host
        .core_mut()
        .alloc_number()
        .ok_or(TitleFault::ObjectNumbersExhausted)?;
    let id = ObjId::new(number, 0);
    let mut dict = Dict::new();
    dict.insert(Name::from(b"Type"), Object::Name(Name::from(b"Metadata")));
    dict.insert(Name::from(b"Subtype"), Object::Name(Name::from(b"XML")));
    let stream = unfiltered_stream(host.core_mut(), dict, data);
    catalog.insert(Name::from(b"Metadata"), Object::Reference(id));
    let catalog_write = write_of(host.core(), catalog_id, Object::Dict(catalog));
    let new = ObjectWrite {
        id,
        before: None,
        after: Some(Object::Stream(stream)),
    };
    commit_one(host, kind, vec![new, catalog_write]);
    Ok(())
}

fn dc_title() -> Property {
    Property {
        ns: DC_NS,
        prefix: "dc",
        local: "title".to_owned(),
        shape: Shape::LangAlt,
    }
}

fn pdfuaid(local: &str) -> Property {
    Property {
        ns: PDFUAID_NS,
        prefix: "pdfuaid",
        local: local.to_owned(),
        shape: Shape::Simple,
    }
}
