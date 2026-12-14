//! The writes `EditSession::convert_to_pdfa` owns: the `/GTS_PDFA1`
//! output intent, the file identifier, and the claim in Info and XMP.

use super::pdfx_claim::{DC_NS, PDF_NS, SKELETON, XMP_NS, dates, name, text_object};
use super::{Claims, ObjectNumbersExhausted};
use crate::PdfaLevel;
use pdfcer_metadata::verbs::Metadata;
use pdfcer_metadata::xmp_rewrite::{self, Change, Failure, Packet, Policy, Property, Shape};
use pdfcer_metadata::{AltLanguages, AuthorItems};
use pdfcer_model::object::{Dict, Name, ObjId, Object, Stream};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::Command;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

/// What the PDF/A claim reads of `PdfaConversion`.
#[derive(Debug, Clone, Copy)]
pub struct Conversion<'a> {
    /// The destination ICC profile, when one was supplied.
    pub output_profile: Option<&'a [u8]>,
    /// The conversion time, Unix seconds; `None` leaves the dates alone.
    pub at: Option<i64>,
}

/// The report lists the claim writes into.
#[derive(Debug)]
pub struct Log<'a> {
    /// What was done.
    pub steps: &'a mut Vec<String>,
    /// What was not done, or done approximately.
    pub disclosures: &'a mut Vec<String>,
}

/// `pdfaid:` (ISO 19005-1 §6.7.11; spec RAG `pdfa__req__metadata_xmp.md`
/// MD-15 to MD-18).
const PDFAID_NS: &str = "http://www.aiim.org/pdfa/ns/id/";

/// The Info keys mirrored into XMP and their properties (MD-20 to MD-27).
const MIRROR: [(&[u8], &str, &str, &str, Shape); 8] = [
    (b"Title", DC_NS, "dc", "title", Shape::LangAlt),
    (b"Author", DC_NS, "dc", "creator", Shape::Seq),
    (b"Subject", DC_NS, "dc", "description", Shape::LangAlt),
    (b"Keywords", PDF_NS, "pdf", "Keywords", Shape::Simple),
    (b"Creator", XMP_NS, "xmp", "CreatorTool", Shape::Simple),
    (b"Producer", PDF_NS, "pdf", "Producer", Shape::Simple),
    (b"CreationDate", XMP_NS, "xmp", "CreateDate", Shape::Simple),
    (b"ModDate", XMP_NS, "xmp", "ModifyDate", Shape::Simple),
];

fn property(ns: &'static str, prefix: &'static str, local: &str, shape: Shape) -> Property {
    Property {
        ns,
        prefix,
        local: local.to_owned(),
        shape,
    }
}

impl<H: SessionHost + ?Sized> Claims<'_, H> {
    /// A `/GTS_PDFA1` output intent: kept when present, otherwise sharing
    /// another intent's profile (OI-5), otherwise `conversion`'s profile
    /// embedded when PDF/A accepts it (OI-3, OI-4).
    pub fn settle_pdfa_intent(
        &mut self,
        level: PdfaLevel,
        conversion: &Conversion<'_>,
        report: &mut Log<'_>,
    ) -> Result<(), ObjectNumbersExhausted> {
        let Some(catalog_id) = self
            .core()
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
        else {
            return Ok(());
        };
        let Some(Object::Dict(mut catalog)) = self.value(catalog_id).cloned() else {
            return Ok(());
        };
        let (holder, mut items) = match catalog.get(b"OutputIntents") {
            Some(Object::Reference(id)) => match self.value(*id) {
                Some(Object::Array(a)) => (Some(*id), a.clone()),
                _ => (None, Vec::new()),
            },
            Some(Object::Array(a)) => (None, a.clone()),
            _ => (None, Vec::new()),
        };
        if items
            .iter()
            .any(|i| self.intent_subtype(i) == Some(b"GTS_PDFA1"))
        {
            report
                .steps
                .push("Kept the document's GTS_PDFA1 output intent.".to_owned());
            return Ok(());
        }
        let mut objects = Vec::new();
        if let Some(entry) = self.intent_sharing(&items, b"GTS_PDFA1", |_| true) {
            items.push(Object::Dict(entry));
            report.disclosures.push(
                "Added a GTS_PDFA1 output intent sharing the existing output intent's profile."
                    .to_owned(),
            );
        } else {
            let Some(icc) = usable_profile(level, conversion, report) else {
                return Ok(());
            };
            let id = ObjId::new(self.alloc_number()?, 0);
            objects.push(self.profile_stream(id, icc, 3));
            items.push(Object::Dict(pdfa_intent(icc, id)));
            let label = pdfcer_prepress::describe_profile(icc).unwrap_or_else(|| "Custom".into());
            report.steps.push(format!(
                "Embedded \"{label}\" as the GTS_PDFA1 output intent."
            ));
        }
        match holder {
            Some(id) => objects.push(self.write_of(id, Object::Array(items))),
            None => {
                catalog.insert(Name::from(b"OutputIntents"), Object::Array(items));
                objects.push(self.write_of(catalog_id, Object::Dict(catalog)));
            }
        }
        self.commit_writes(CommandKind::ConvertToPdfa, objects);
        Ok(())
    }

    /// The `/S` of the output intent `item` resolves to.
    fn intent_subtype<'v>(&'v self, item: &'v Object) -> Option<&'v [u8]> {
        let dict = match item {
            Object::Reference(id) => self.value(*id).and_then(Object::as_dict),
            other => other.as_dict(),
        }?;
        dict.get(b"S").and_then(Object::as_name).map(Name::as_bytes)
    }

    /// A new profile object of `n` components, Flate-compressed.
    pub fn profile_stream(&mut self, id: ObjId, icc: &[u8], n: i64) -> ObjectWrite {
        let mut dict = Dict::new();
        dict.insert(Name::from(b"N"), Object::Integer(n));
        dict.insert(Name::from(b"Filter"), name(b"FlateDecode"));
        let data = pdfcer_model::filters::flate::encode(icc);
        dict.insert(
            Name::from(b"Length"),
            Object::Integer(i64::try_from(data.len()).unwrap_or(i64::MAX)),
        );
        let stream = Stream {
            dict,
            data_span: self.stage_bytes(&data),
        };
        ObjectWrite {
            id,
            before: None,
            after: Some(Object::Stream(stream)),
        }
    }

    /// A trailer `/ID` when there is none (ISO 19005-1 §6.1.3, FS-3).
    pub fn ensure_document_id(
        &mut self,
        report: &mut Log<'_>,
    ) -> Result<(), ObjectNumbersExhausted> {
        if self.core().trailer.get(b"ID").is_some() {
            return Ok(());
        }
        let pair = (
            pdfcer_model::crypto::rng::array::<16>(),
            pdfcer_model::crypto::rng::array::<16>(),
        );
        let (Ok(a), Ok(b)) = pair else {
            report.disclosures.push(
                "No file identifier was written: this platform has no random source.".to_owned(),
            );
            return Ok(());
        };
        let mut after = self.core().trailer.clone();
        let id = vec![Object::String(a.to_vec()), Object::String(b.to_vec())];
        after.insert(Name::from(b"ID"), Object::Array(id));
        self.commit(Command {
            kind: CommandKind::ConvertToPdfa,
            objects: Vec::new(),
            removals: Vec::new(),
            trailer: Some((self.core().trailer.clone(), after)),
        });
        report
            .steps
            .push("Wrote a file identifier, which PDF/A requires.".to_owned());
        Ok(())
    }

    /// The claim: Info dates as asked, then an unfiltered XMP packet with
    /// `pdfaid:part` and `pdfaid:conformance` `B` and every Info entry
    /// mirrored. One commit.
    pub fn write_pdfa_claim(
        &mut self,
        level: PdfaLevel,
        conversion: &Conversion<'_>,
        report: &mut Log<'_>,
    ) -> Result<(), ObjectNumbersExhausted> {
        let mut objects = Vec::new();
        let mut trailer = None;
        let info = self.dated_info(conversion, &mut objects, &mut trailer, report)?;
        let mut sets = vec![
            (
                property(PDFAID_NS, "pdfaid", "part", Shape::Simple),
                level.part().to_string(),
            ),
            (
                property(PDFAID_NS, "pdfaid", "conformance", Shape::Simple),
                "B".to_owned(),
            ),
        ];
        sets.extend(mirror_sets(info.as_ref(), report));
        if !self.pdfa_packet(&sets, &mut objects, report)? {
            return Ok(());
        }
        report.steps.push(format!(
            "Wrote the {} claim: pdfaid:part {}, pdfaid:conformance B, with the document \
             information mirrored into XMP.",
            level.claim(),
            level.part()
        ));
        self.commit(Command {
            kind: CommandKind::ConvertToPdfa,
            objects,
            removals: Vec::new(),
            trailer,
        });
        Ok(())
    }

    /// The Info dictionary with `/ModDate` (and a missing `/CreationDate`)
    /// set from [`Conversion::at`]; the write and trailer change go
    /// into `objects` and `trailer`. `None` when there is no Info and no
    /// date to give it.
    fn dated_info(
        &mut self,
        conversion: &Conversion<'_>,
        objects: &mut Vec<ObjectWrite>,
        trailer: &mut Option<(Dict, Dict)>,
        report: &mut Log<'_>,
    ) -> Result<Option<Dict>, ObjectNumbersExhausted> {
        let existing = self.info_id().map(|id| (id, self.value(id).cloned()));
        let Some(at) = conversion.at else {
            return Ok(match existing {
                Some((_, Some(Object::Dict(d)))) => Some(d),
                _ => None,
            });
        };
        let (id, mut info) = match existing {
            Some((id, Some(Object::Dict(d)))) => (id, d),
            Some(_) => {
                report.disclosures.push(
                    "The Info entry is not a dictionary; its dates were not written.".to_owned(),
                );
                return Ok(None);
            }
            None => {
                let id = ObjId::new(self.alloc_number()?, 0);
                let mut after = self.core().trailer.clone();
                after.insert(Name::from(b"Info"), Object::Reference(id));
                *trailer = Some((self.core().trailer.clone(), after));
                (id, Dict::new())
            }
        };
        let (pdf, _) = dates(at);
        if !matches!(info.get(b"CreationDate"), Some(Object::String(_))) {
            info.insert(Name::from(b"CreationDate"), text_object(&pdf));
            report.disclosures.push(
                "CreationDate was set to the conversion time: the document had none.".to_owned(),
            );
        }
        info.insert(Name::from(b"ModDate"), text_object(&pdf));
        objects.push(ObjectWrite {
            id,
            before: self.core().state.get(&id).cloned(),
            after: Some(Object::Dict(info.clone())),
        });
        Ok(Some(info))
    }

    /// Apply `sets` to the catalog's packet, creating one, and leave it
    /// unfiltered (MD-2). `false` when it cannot be written (disclosed).
    fn pdfa_packet(
        &mut self,
        sets: &[(Property, String)],
        objects: &mut Vec<ObjectWrite>,
        report: &mut Log<'_>,
    ) -> Result<bool, ObjectNumbersExhausted> {
        let (existing, bytes) = match self.metadata() {
            Metadata::Malformed => {
                report.disclosures.push(
                    "The catalog's Metadata is not a stream; the PDF/A claim was not written."
                        .to_owned(),
                );
                return Ok(false);
            }
            Metadata::Absent => (None, SKELETON.as_bytes().to_vec()),
            Metadata::Stream(id, stream) => {
                let decoded = self
                    .view()
                    .slice(stream.data_span)
                    .and_then(|raw| pdfcer_model::filters::decode_stream(&stream.dict, raw).ok());
                let Some(decoded) = decoded else {
                    report.disclosures.push(
                        "The XMP packet cannot be decoded; the PDF/A claim was not written."
                            .to_owned(),
                    );
                    return Ok(false);
                };
                (Some((id, stream.dict)), decoded)
            }
        };
        let Some(rewritten) = rewrite_sets(&bytes, sets, report) else {
            return Ok(false);
        };
        match existing {
            Some((id, dict)) => {
                if rewritten.is_some() || dict.contains_key(b"Filter") {
                    let data = rewritten.unwrap_or(bytes);
                    let stream = self.unfiltered_stream(dict, &data);
                    objects.push(self.write_of(id, Object::Stream(stream)));
                }
            }
            None => {
                let data = rewritten.unwrap_or(bytes);
                if !self.create_packet(&data, objects)? {
                    return Ok(false);
                }
                report
                    .steps
                    .push("Created an XMP metadata packet, which PDF/A requires.".to_owned());
            }
        }
        Ok(true)
    }
}

/// `conversion`'s profile when PDF/A `level` accepts it as an RGB output
/// intent; why not, disclosed, otherwise.
fn usable_profile<'c>(
    level: PdfaLevel,
    conversion: &'c Conversion<'c>,
    report: &mut Log<'_>,
) -> Option<&'c [u8]> {
    let Some(icc) = conversion.output_profile else {
        report.disclosures.push(
            "No output intent was added: no profile was supplied, so device colour on a page \
             fails validation."
                .to_owned(),
        );
        return None;
    };
    let class = icc.get(12..16);
    let space = icc.get(16..20);
    let major = icc.get(8).copied().unwrap_or(0);
    let ceiling = if level == PdfaLevel::A1b { 3 } else { 5 };
    let problem = if !matches!(class, Some(b"mntr" | b"prtr")) {
        Some("its device class is not monitor or printer".to_owned())
    } else if space != Some(b"RGB ") {
        Some("it is not an RGB profile".to_owned())
    } else if major >= ceiling {
        Some(format!(
            "it is ICC version {major}, which {} does not allow",
            level.claim()
        ))
    } else {
        None
    };
    if let Some(problem) = problem {
        report.disclosures.push(format!(
            "The supplied profile was not embedded: {problem} (OI-3, OI-4)."
        ));
        return None;
    }
    Some(icc)
}

/// `<< /Type /OutputIntent /S /GTS_PDFA1 .. /DestOutputProfile id >>`.
fn pdfa_intent(icc: &[u8], id: ObjId) -> Dict {
    let description = pdfcer_prepress::describe_profile(icc);
    let mut d = Dict::new();
    d.insert(Name::from(b"Type"), name(b"OutputIntent"));
    d.insert(Name::from(b"S"), name(b"GTS_PDFA1"));
    let label = description.as_deref().unwrap_or("Custom");
    d.insert(Name::from(b"OutputConditionIdentifier"), text_object(label));
    if let Some(info) = &description {
        d.insert(Name::from(b"Info"), text_object(info));
    }
    d.insert(Name::from(b"DestOutputProfile"), Object::Reference(id));
    d
}

/// The XMP value of every mirrored Info entry `info` holds as text.
fn mirror_sets(info: Option<&Dict>, report: &mut Log<'_>) -> Vec<(Property, String)> {
    let Some(info) = info else {
        return Vec::new();
    };
    let mut sets = Vec::new();
    for (key, ns, prefix, local, shape) in MIRROR {
        let Some(Object::String(raw)) = info.get(key) else {
            continue;
        };
        let text = pdfcer_fonts::textstring::decode_text_string(raw).text;
        let value = if local.ends_with("Date") {
            match xmp_date(&text) {
                Some(v) => v,
                None => {
                    report.disclosures.push(format!(
                        "Info /{} \"{text}\" is not a PDF date; it was not mirrored into XMP.",
                        String::from_utf8_lossy(key)
                    ));
                    continue;
                }
            }
        } else {
            text
        };
        sets.push((property(ns, prefix, local, shape), value));
    }
    if sets.iter().any(|(p, _)| p.local == "Producer") {
        report.disclosures.push(
            "A full-rewrite save that sets the producer changes /Producer after this mirror \
             was written; save incrementally, or preserve the producer, to keep the claim valid."
                .to_owned(),
        );
    }
    sets
}

/// `D:YYYYMMDDHHmmSS+hh'mm` (ISO 32000-1 §7.9.4) as
/// `YYYY-MM-DDTHH:MM:SS+hh:mm`, keeping the local time and the offset.
fn xmp_date(pdf: &str) -> Option<String> {
    let s = pdf.trim();
    let s = s.strip_prefix("D:").unwrap_or(s);
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if !(4..=14).contains(&n) || n % 2 != 0 {
        return None;
    }
    let mut f = ["0000", "01", "01", "00", "00", "00"];
    f[0] = s.get(..4)?;
    for (slot, at) in f.iter_mut().skip(1).zip((4..n).step_by(2)) {
        *slot = s.get(at..at.checked_add(2)?)?;
    }
    let rest = &s[n..];
    let zone = match rest.chars().next() {
        Some('Z') => "Z".to_owned(),
        Some(sign @ ('+' | '-')) => {
            let digits: String = rest[1..].chars().filter(char::is_ascii_digit).collect();
            let h = digits.get(0..2)?;
            let m = digits.get(2..4).unwrap_or("00");
            format!("{sign}{h}:{m}")
        }
        _ => String::new(),
    };
    let [y, mo, d, h, mi, sec] = f;
    Some(format!("{y}-{mo}-{d}T{h}:{mi}:{sec}{zone}"))
}

/// The packet with every set applied: `Some(None)` when it already said
/// all of it, `None` when it cannot be rewritten (disclosed).
fn rewrite_sets(
    bytes: &[u8],
    sets: &[(Property, String)],
    report: &mut Log<'_>,
) -> Option<Option<Vec<u8>>> {
    let unreadable = |report: &mut Log<'_>| {
        report
            .disclosures
            .push("The XMP packet cannot be read; the PDF/A claim was not written.".to_owned());
    };
    let Ok(packet) = Packet::read(bytes) else {
        unreadable(report);
        return None;
    };
    let policy = Policy {
        languages: AltLanguages::default(),
        authors: AuthorItems::Whole,
    };
    let mut text = packet.text.to_owned();
    let mut changed = false;
    for (prop, value) in sets {
        match xmp_rewrite::rewrite(&text, prop, Some(value), policy) {
            Ok(Change::InStep) => {}
            Ok(Change::Rewritten(t)) => {
                text = t;
                changed = true;
            }
            Err(Failure::Unrepresentable) => report.disclosures.push(format!(
                "{} was not written: its value holds a character XML cannot carry.",
                prop.qualified()
            )),
            Err(Failure::Unreadable) => {
                unreadable(report);
                return None;
            }
        }
    }
    Some(changed.then(|| packet.encode(&text)))
}

#[cfg(test)]
mod tests {
    use super::xmp_date;

    #[test]
    fn pdf_dates_become_xmp_dates_keeping_the_offset() {
        assert_eq!(
            xmp_date("D:20240102030405+01'30'").as_deref(),
            Some("2024-01-02T03:04:05+01:30")
        );
        assert_eq!(
            xmp_date("D:20240102030405Z").as_deref(),
            Some("2024-01-02T03:04:05Z")
        );
        assert_eq!(xmp_date("D:2024").as_deref(), Some("2024-01-01T00:00:00"));
        assert_eq!(xmp_date("yesterday"), None);
    }
}
