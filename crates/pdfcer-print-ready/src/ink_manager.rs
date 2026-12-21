//! The Ink Manager's two document edits: alias one ink to another, and
//! convert spot inks to process. Acrobat applies both only at output time;
//! here each is an undoable edit with a report of what it changed.

use std::collections::BTreeMap;

use pdfcer_model::object::{Name, ObjId, Object, Stream};
use pdfcer_preflight::verbs::Claims;
use pdfcer_prepress::{InkEditReport, InkPlan, InkSelection, Planned};
use pdfcer_session::apply::SessionHost;
use pdfcer_session::history::ObjectWrite;
use pdfcer_session::kind::CommandKind;

/// The longest name a reader has to accept, in bytes after `#XX` decoding
/// (ISO 32000-1 Annex C, Table C.1).
const MAX_INK_NAME: usize = 127;

/// Why an ink edit was refused, one for one with the
/// `pdfcer_core::edit::EditError` variants of the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InkFault {
    /// A name that cannot take part in an alias.
    NameRefused {
        /// The name refused; empty for an empty name.
        name: String,
        /// One clause.
        reason: &'static str,
    },
    /// The alias could not be made safely and nothing changed: the search
    /// was cut short, or a rename would change an object a refused `DeviceN`
    /// space shares.
    AliasRefused {
        /// One sentence.
        reason: String,
    },
}

/// A session the Ink Manager's edits run on.
pub trait InkHost: SessionHost + Sized {
    /// The host's error; [`InkFault`] converts into it.
    type Error: From<InkFault>;

    /// Refuse an ink edit on a file whose permissions forbid modifying
    /// contents or whose certification forbids a change.
    ///
    /// # Errors
    ///
    /// The host's encryption and certification refusals.
    fn check_ink_edit(&self) -> Result<(), Self::Error>;
}

/// The two names' bytes, or why one cannot take part in an alias. Names
/// are spelled as `InkUse::name` is: `#XX` is one byte (ISO 32000-1
/// §7.3.5).
fn alias_names(from: &str, to: &str) -> Result<(Vec<u8>, Vec<u8>), InkFault> {
    let refused = |name: &str, reason| InkFault::NameRefused {
        name: name.to_owned(),
        reason,
    };
    let decode = |n: &str| {
        pdfcer_prepress::ink_name_bytes(n).ok_or_else(|| {
            refused(
                n,
                "a # must be followed by two hex digits; write # itself as #23",
            )
        })
    };
    let (f, t) = (decode(from)?, decode(to)?);
    if f.is_empty() || t.is_empty() {
        return Err(refused("", "an ink name cannot be empty"));
    }
    for (name, bytes) in [(from, &f), (to, &t)] {
        if bytes.len() > MAX_INK_NAME {
            return Err(refused(name, "an ink name can be at most 127 bytes"));
        }
        if bytes.contains(&0) {
            return Err(refused(name, "a name cannot hold a zero byte"));
        }
        if bytes.as_slice() == b"All" || bytes.as_slice() == b"None" {
            return Err(refused(name, "All and None are not inks"));
        }
    }
    if !pdfcer_prepress::walk::is_spot_colorant(&f) {
        return Err(refused(from, "a process ink cannot be aliased away"));
    }
    if f == t {
        return Err(refused(from, "an ink cannot be aliased to itself"));
    }
    Ok((f, t))
}

/// Print spot ink `from` as `to`: rename the colorant in every `Separation`
/// and `DeviceN` space that names it (ISO 32000-2 §8.6.6.4, §8.6.6.5), the
/// `DeviceN` attributes keyed by it and any `/SeparationInfo
/// /DeviceColorant`, as one undo entry.
///
/// # Errors
///
/// [`InkFault::NameRefused`] for a name that cannot take part,
/// [`InkFault::AliasRefused`] when the rename cannot be made safely, and
/// [`InkHost::check_ink_edit`]'s refusals. Nothing is changed on an error.
pub fn alias_ink<H: InkHost>(
    host: &mut H,
    from: &str,
    to: &str,
) -> Result<InkEditReport, H::Error> {
    let (from, to) = alias_names(from, to)?;
    host.check_ink_edit()?;
    let plan = pdfcer_prepress::plan_alias(&host.core().view(), &from, &to)
        .map_err(|reason| InkFault::AliasRefused { reason })?;
    Ok(commit_ink_plan(host, plan, CommandKind::AliasInk))
}

/// Convert the selected spot inks to process: every colour drawn in a
/// `Separation` or `DeviceN` space naming only selected spots becomes
/// `DeviceCMYK` through the space's own tint transform (ISO 32000-2
/// §8.6.6.4, §8.6.6.5). One undo entry; nothing is committed when nothing
/// changes.
///
/// # Errors
///
/// [`InkHost::check_ink_edit`]'s refusals.
pub fn spot_to_process<H: InkHost>(
    host: &mut H,
    selection: &InkSelection,
) -> Result<InkEditReport, H::Error> {
    host.check_ink_edit()?;
    let plan = pdfcer_prepress::plan_spot_to_process(&host.core().view(), selection);
    Ok(commit_ink_plan(host, plan, CommandKind::SpotToProcess))
}

/// Commit `plan`'s writes as one command; the report names them.
fn commit_ink_plan<H: SessionHost>(
    host: &mut H,
    plan: InkPlan,
    kind: CommandKind,
) -> InkEditReport {
    let InkPlan { writes, mut report } = plan;
    let objects = planned_writes(host, writes);
    report.changed.extend(objects.iter().map(|w| w.id));
    Claims::new(host).commit_writes(kind, objects);
    report
}

/// Stage planned writes: each new stream's data, with its `/Length`.
pub fn planned_writes<H: SessionHost + ?Sized>(
    host: &mut H,
    writes: BTreeMap<ObjId, Planned>,
) -> Vec<ObjectWrite> {
    let mut objects = Vec::with_capacity(writes.len());
    for (id, planned) in writes {
        let after = match planned {
            Planned::Object(o) => o,
            Planned::Stream { mut dict, data } => {
                let len = i64::try_from(data.len()).unwrap_or(i64::MAX);
                dict.insert(Name::from(b"Length"), Object::Integer(len));
                let data_span = host.core_mut().stage_bytes(&data);
                Object::Stream(Stream { dict, data_span })
            }
        };
        objects.push(ObjectWrite {
            id,
            before: host.core().state.get(&id).cloned(),
            after: Some(after),
        });
    }
    objects
}
