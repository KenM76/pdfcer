//! The lossless attachment step of [`EditSession::convert_to_pdfa`]: file
//! specification keys PDF/A-2 and -3 require of an embedded file (spec RAG
//! `pdfa__req__embedded_oc_misc.md` rows EO-3, EO-5, EO-6, EO-7; ISO
//! 19005-2/-3 §6.8). Removing attachments (EO-1, EO-2, EO-4) is not done
//! here.

use super::{CommandKind, EditError, EditSession};
use crate::object::{Dict, Name, ObjId, Object};
use crate::preflight::{PdfaConversionReport, PdfaLevel};

/// MIME types by file extension, for an embedded file with no usable
/// `/Subtype`; anything else is `application/octet-stream`, the fallback
/// ISO 19005-3 §6.8 names.
const MIME_BY_EXTENSION: [(&str, &str); 16] = [
    ("pdf", "application/pdf"),
    ("xml", "application/xml"),
    ("json", "application/json"),
    ("zip", "application/zip"),
    ("txt", "text/plain"),
    ("csv", "text/csv"),
    ("htm", "text/html"),
    ("html", "text/html"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
];

#[derive(Default)]
struct Tally {
    names: usize,
    mimes: Vec<String>,
    relationships: usize,
    associated: Vec<ObjId>,
    unnamed: usize,
}

/// Deepest nesting searched for an inline file specification
/// (`ARCHITECTURE.md` §10); direct objects cannot cycle, so this only
/// bounds a hostile file.
const MAX_INLINE_DEPTH: usize = 64;

impl EditSession {
    /// Move every file specification held inline (a direct dictionary with
    /// `/EF`: an annotation's `/FS`, a name-tree value, an `/AF` entry) into
    /// its own object, so the removal and key steps, which see indirect
    /// specifications only, reach it and EO-7 can name it. Every level.
    pub(super) fn promote_inline_file_specs(
        &mut self,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        let mut writes = Vec::new();
        let mut moved = 0usize;
        for id in crate::prepress::live_ids(&self.view()) {
            let Some(mut value) = self.value(id).cloned() else {
                continue;
            };
            let children: Vec<&mut Object> = match &mut value {
                Object::Dict(d) if d.contains_key(b"EF") => continue,
                Object::Dict(d) => d.0.iter_mut().map(|(_, v)| v).collect(),
                Object::Stream(s) => s.dict.0.iter_mut().map(|(_, v)| v).collect(),
                Object::Array(a) => a.iter_mut().collect(),
                _ => continue,
            };
            let mut lifted = Vec::new();
            for child in children {
                self.lift_inline_specs(child, 0, &mut lifted)?;
            }
            if lifted.is_empty() {
                continue;
            }
            moved += lifted.len();
            writes.extend(
                lifted
                    .into_iter()
                    .map(|(spec_id, spec)| super::ObjectWrite {
                        id: spec_id,
                        before: None,
                        after: Some(Object::Dict(spec)),
                    }),
            );
            writes.push(self.write_of(id, value));
        }
        if moved > 0 {
            self.commit_writes(CommandKind::ConvertToPdfa, writes);
            report.steps.push(format!(
                "Moved {moved} attachment file specification(s) stored inline into objects of their own."
            ));
        }
        Ok(())
    }

    /// Replace each inline specification under `o` with a reference to a
    /// newly numbered object, pushed to `lifted`.
    fn lift_inline_specs(
        &mut self,
        o: &mut Object,
        depth: usize,
        lifted: &mut Vec<(ObjId, Dict)>,
    ) -> Result<(), EditError> {
        if depth >= MAX_INLINE_DEPTH {
            return Ok(());
        }
        match o {
            Object::Dict(d) if d.contains_key(b"EF") => {
                let id = ObjId::new(self.alloc_number()?, 0);
                lifted.push((id, std::mem::take(d)));
                *o = Object::Reference(id);
            }
            Object::Dict(d) => {
                for (_, v) in d.0.iter_mut() {
                    self.lift_inline_specs(v, depth + 1, lifted)?;
                }
            }
            Object::Array(a) => {
                for v in a.iter_mut() {
                    self.lift_inline_specs(v, depth + 1, lifted)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// EO-3 (2b, 3b): give each file specification with `/EF` both `/F`
    /// and `/UF`. EO-5, EO-6, EO-7 (3b): a MIME `/Subtype` on each embedded
    /// stream, `/AFRelationship /Unspecified`, and the specification named
    /// in the catalog's `/AF`. Every addition is disclosed.
    pub(super) fn settle_pdfa_files(
        &mut self,
        level: PdfaLevel,
        report: &mut PdfaConversionReport,
    ) -> Result<(), EditError> {
        if level.part() == 1 {
            return Ok(());
        }
        let specs = self.file_specs();
        let mut t = Tally::default();
        let mut writes = Vec::new();
        for (id, mut spec) in specs {
            let mut changed = settle_names(&mut spec, &mut t);
            if level.part() == 3 {
                writes.extend(self.settle_mime(&spec, &mut t));
                if !spec.contains_key(b"AFRelationship") {
                    spec.insert(
                        Name::from(b"AFRelationship"),
                        Object::Name(Name::from(b"Unspecified")),
                    );
                    t.relationships += 1;
                    changed = true;
                }
                t.associated.push(id);
            }
            if changed {
                writes.push(self.write_of(id, Object::Dict(spec)));
            }
        }
        if let Some(w) = self.associate(&mut t) {
            writes.push(w);
        }
        if !writes.is_empty() {
            self.commit_writes(CommandKind::ConvertToPdfa, writes);
        }
        t.report(report);
        Ok(())
    }

    /// EO-5: each embedded stream under `/EF` whose `/Subtype` is not a MIME
    /// type gets one from the file name's extension.
    fn settle_mime(&self, spec: &Dict, t: &mut Tally) -> Vec<super::ObjectWrite> {
        let Some(ef) = spec
            .get(b"EF")
            .and_then(|o| self.resolved(o))
            .and_then(Object::as_dict)
        else {
            return Vec::new();
        };
        let file_name = [b"UF".as_slice(), b"F"]
            .iter()
            .find_map(|k| match spec.get(k) {
                Some(Object::String(s)) => Some(text_of(s)),
                _ => None,
            })
            .unwrap_or_default();
        let mut out = Vec::new();
        for (_, entry) in ef.iter() {
            let Some(id) = entry.as_reference() else {
                continue;
            };
            let Some(Object::Stream(stream)) = self.value(id) else {
                continue;
            };
            let ok = stream
                .dict
                .get(b"Subtype")
                .and_then(Object::as_name)
                .is_some_and(|n| is_mime(n.as_bytes()));
            if ok {
                continue;
            }
            let mime = mime_for(&file_name);
            let mut stream = stream.clone();
            stream.dict.insert(
                Name::from(b"Subtype"),
                Object::Name(Name::from(mime.as_bytes())),
            );
            t.mimes.push(format!("{id} R as {mime}"));
            out.push(self.write_of(id, Object::Stream(stream)));
        }
        out
    }

    /// EO-7: add every file specification not yet named to the catalog's
    /// `/AF` (created when absent; an indirect `/AF` array is rewritten in
    /// place).
    fn associate(&self, t: &mut Tally) -> Option<super::ObjectWrite> {
        if t.associated.is_empty() {
            return None;
        }
        let root = self
            .core
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)?;
        let mut catalog = self.value(root)?.as_dict()?.clone();
        let (holder, mut af) = match catalog.get(b"AF") {
            Some(Object::Reference(r)) => match self.value(*r) {
                Some(Object::Array(a)) => (Some(*r), a.clone()),
                _ => (None, Vec::new()),
            },
            Some(Object::Array(a)) => (None, a.clone()),
            _ => (None, Vec::new()),
        };
        let named: Vec<ObjId> = crate::prepress::live_ids(&self.view())
            .into_iter()
            .filter_map(|id| self.value(id))
            .flat_map(|o| af_refs(o, self))
            .collect();
        t.associated.retain(|id| !named.contains(id));
        if t.associated.is_empty() {
            return None;
        }
        af.extend(t.associated.iter().map(|id| Object::Reference(*id)));
        Some(match holder {
            Some(id) => self.write_of(id, Object::Array(af)),
            None => {
                catalog.insert(Name::from(b"AF"), Object::Array(af));
                self.write_of(root, Object::Dict(catalog))
            }
        })
    }

    fn resolved<'a>(&'a self, o: &'a Object) -> Option<&'a Object> {
        match o {
            Object::Reference(r) => self.value(*r),
            other => Some(other),
        }
    }
}

/// The references in `o`'s own `/AF` array, if it has one.
fn af_refs(o: &Object, s: &EditSession) -> Vec<ObjId> {
    let dict = match o {
        Object::Dict(d) => d,
        Object::Stream(st) => &st.dict,
        _ => return Vec::new(),
    };
    match dict.get(b"AF").and_then(|a| s.resolved(a)) {
        Some(Object::Array(items)) => items.iter().filter_map(Object::as_reference).collect(),
        _ => Vec::new(),
    }
}

/// EO-3: copy `/F` into `/UF` or `/UF` into `/F` when one is missing.
fn settle_names(spec: &mut Dict, t: &mut Tally) -> bool {
    let string = |k: &[u8]| match spec.get(k) {
        Some(Object::String(s)) => Some(s.clone()),
        _ => None,
    };
    match (string(b"F"), string(b"UF")) {
        (Some(_), Some(_)) => false,
        (Some(f), None) => {
            spec.insert(Name::from(b"UF"), Object::String(f));
            t.names += 1;
            true
        }
        (None, Some(uf)) => {
            let ascii: Vec<u8> = text_of(&uf)
                .chars()
                .map(|c| {
                    if c.is_ascii() && !c.is_ascii_control() {
                        c as u8
                    } else {
                        b'_'
                    }
                })
                .collect();
            spec.insert(Name::from(b"F"), Object::String(ascii));
            t.names += 1;
            true
        }
        (None, None) => {
            t.unnamed += 1;
            false
        }
    }
}

/// A PDF text string as Rust text (§7.9.2.2).
fn text_of(s: &[u8]) -> String {
    crate::textstring::decode_text_string(s).text
}

/// `type/subtype`, both halves non-empty: the shape veraPDF checks.
fn is_mime(n: &[u8]) -> bool {
    let mut parts = n.split(|b| *b == b'/');
    matches!(
        (parts.next(), parts.next(), parts.next()),
        (Some(a), Some(b), None) if !a.is_empty() && !b.is_empty()
    )
}

fn mime_for(file_name: &str) -> String {
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    MIME_BY_EXTENSION
        .iter()
        .find(|(e, _)| *e == ext)
        .map_or("application/octet-stream", |(_, m)| m)
        .to_owned()
}

impl Tally {
    fn report(self, report: &mut PdfaConversionReport) {
        if self.names > 0 {
            report.steps.push(format!(
                "Gave {} attachment(s) both a /F and a /UF file name.",
                self.names
            ));
        }
        if !self.mimes.is_empty() {
            report.steps.push(format!(
                "Recorded a MIME type on {} embedded file(s).",
                self.mimes.len()
            ));
            report.disclosures.push(format!(
                "Embedded-file MIME types were inferred from the file name: {}.",
                self.mimes.join(", ")
            ));
        }
        if self.relationships > 0 {
            report.disclosures.push(format!(
                "{} attachment(s) had no stated relationship to the document; it is now \
                 recorded as Unspecified.",
                self.relationships
            ));
        }
        if !self.associated.is_empty() {
            report.steps.push(format!(
                "Listed {} attachment(s) as associated files of the document.",
                self.associated.len()
            ));
        }
        if self.unnamed > 0 {
            report.disclosures.push(format!(
                "{} attachment(s) have no file name, so /F and /UF could not be supplied.",
                self.unnamed
            ));
        }
    }
}
