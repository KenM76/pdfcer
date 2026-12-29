//! Phase 1 of scan recovery: confirming each scanned candidate by parsing
//! it, keeping the **last valid** definition per object number.

use std::collections::HashMap;

use super::{Candidate, Confirmed, DropReason, DroppedObject, RecoverError};
use crate::document::parse_object_at;
use crate::object::IndirectObject;
use crate::parser::{DuplicateKeyPolicy, ParseMeter, StreamLengthPolicy, TerminatorPolicy};
use crate::xref::{MAX_XREF_ENTRIES, XrefEntry, XrefTable};

/// What phase 1 hands on.
pub(super) struct ConfirmedCandidates {
    /// The objects kept, by number.
    pub(super) confirmed: HashMap<u32, Confirmed>,
    /// How many later definitions superseded earlier ones.
    pub(super) collisions: usize,
    /// The candidates that could not be kept, with the reason for each.
    pub(super) dropped: Vec<DroppedObject>,
    /// Candidates left unparsed because the work bound was reached.
    pub(super) unexamined: usize,
}

/// Confirm each candidate by parsing it.
///
/// Confirmation is what makes the scan safe to hand to the strict loader:
/// a candidate that does not parse as `N G obj … endobj`, or whose parsed
/// identity disagrees with the header, is dropped (and named) rather than
/// poisoning the table. Indirect stream `/Length` values resolve against a
/// provisional table of all candidate offsets (§7.3.10 EXAMPLE 3).
///
/// Parsing is metered: once [`ParseMeter::exhausted`], the remaining
/// candidates are counted in `unexamined` and not parsed. A damaged file
/// can make every parse run to the end of the buffer (250,000 headers each
/// opening an unterminated string), which is quadratic in total.
pub(super) fn confirm_candidates(
    buf: &[u8],
    candidates: &[Candidate],
) -> Result<ConfirmedCandidates, RecoverError> {
    let length_table = provisional_table(candidates);
    let meter = ParseMeter::default();
    let mut out = ConfirmedCandidates {
        confirmed: HashMap::new(),
        collisions: 0,
        dropped: Vec::new(),
        unexamined: 0,
    };
    for (examined, c) in candidates.iter().enumerate() {
        if meter.exhausted(buf.len()) {
            out.unexamined = candidates.len() - examined;
            break;
        }
        let io = match confirm_one(buf, &length_table, c, &meter) {
            Ok(io) => io,
            Err(reason) => {
                out.dropped.push(DroppedObject {
                    number: c.id.num,
                    reason,
                });
                continue;
            }
        };
        // Last-valid-wins: a later valid definition supersedes an earlier
        // one (reader convention for appended incremental updates).
        if out.confirmed.insert(c.id.num, io).is_some() {
            out.collisions += 1;
        }
        if out.confirmed.len() > MAX_XREF_ENTRIES {
            return Err(RecoverError::TooManyEntries);
        }
    }
    Ok(out)
}

/// Last-wins offset table for indirect `/Length` resolution, built once
/// (per candidate would be quadratic). Candidates are in file order.
fn provisional_table(candidates: &[Candidate]) -> XrefTable {
    let mut provisional: HashMap<u32, XrefEntry> = HashMap::with_capacity(candidates.len());
    for c in candidates {
        provisional.insert(
            c.id.num,
            XrefEntry::InUse {
                offset: c.offset as u64,
                generation: c.id.generation,
            },
        );
    }
    XrefTable::from_entries(provisional)
}

/// Parse one candidate under recovery's lenient policies, or say why it
/// cannot be kept.
///
/// The three leniencies are deliberate and match the re-parse in
/// `document::assemble`: an object this step rejects is an object the
/// document loses. `RecoverFromEndstream` is the highest-yield one (a
/// census found 337 of 341 unopenable files had lost a content stream here
/// to `/Length` values computed before a CRLF conversion);
/// `RecoverAtNextHeader` keeps a body whose `endobj` is missing (qpdf's
/// `bad6.pdf` lost its `/Pages` node that way); `KeepLast` keeps an object
/// with a duplicate key.
fn confirm_one(
    buf: &[u8],
    length_table: &XrefTable,
    c: &Candidate,
    meter: &ParseMeter,
) -> Result<Confirmed, DropReason> {
    let (io, repairs): (IndirectObject, _) = parse_object_at(
        buf,
        length_table,
        c.offset as u64,
        StreamLengthPolicy::RecoverFromEndstream,
        TerminatorPolicy::RecoverAtNextHeader,
        DuplicateKeyPolicy::KeepLast,
        meter,
    )
    .map_err(|_| DropReason::Unparseable)?;
    if io.id != c.id {
        return Err(DropReason::IdMismatch);
    }
    Ok(Confirmed {
        id: c.id,
        offset: c.offset,
        value: io.value,
        lengths_recovered: repairs.stream_lengths,
        missing_endobj: repairs.missing_endobj,
    })
}
