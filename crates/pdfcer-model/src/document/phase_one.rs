//! Phase 1 of [`Document::assemble`]: parsing each table entry once per
//! offset.

use super::*;
use crate::parser::ParseMeter;

/// One entry's parse: the object and the repairs it needed.
pub(super) type Parsed = Result<(IndirectObject, ParseRepairs), ParseError>;

/// What a parse at one offset produced, minus the value.
type Outcome = Result<(ObjId, Provenance, ParseRepairs), ParseError>;

/// The parses of one load's phase 1.
///
/// Parsing is a pure function of the offset within one load, so an offset
/// that several entries name is parsed once. Without this a table whose
/// 300,000 entries all point at one 400 KB array reparses that array for
/// every entry. A repeat gets the first parse's error, or, for an entry
/// naming a different object than the one there, that object's identity
/// with a null value: the caller reports the same mismatch either way.
///
/// The [`ParseMeter`] is shared so recovered streams search for `endstream`
/// in linear total time.
pub(super) struct PhaseOne {
    meter: ParseMeter,
    /// Offsets more than one in-use entry names, sorted.
    shared: Vec<u64>,
    seen: HashMap<u64, Outcome>,
}

impl PhaseOne {
    /// Ready for `table`'s entries, knowing which offsets are shared.
    pub(super) fn new(table: &XrefTable) -> Self {
        let mut offsets: Vec<u64> = table
            .iter()
            .filter_map(|(_, entry)| match entry {
                XrefEntry::InUse { offset, .. } => Some(offset),
                _ => None,
            })
            .collect();
        offsets.sort_unstable();
        let mut shared: Vec<u64> = offsets
            .windows(2)
            .filter_map(|pair| match pair {
                [a, b] if a == b => Some(*a),
                _ => None,
            })
            .collect();
        shared.dedup();
        Self {
            meter: ParseMeter::default(),
            shared,
            seen: HashMap::new(),
        }
    }

    /// Parse entry `id` at `offset` with `parse`, or answer from an earlier
    /// parse of the same offset.
    pub(super) fn parse(
        &mut self,
        id: ObjId,
        offset: u64,
        parse: impl FnOnce(&ParseMeter) -> Parsed,
    ) -> Parsed {
        if self.shared.binary_search(&offset).is_err() {
            return parse(&self.meter);
        }
        match self.seen.get(&offset) {
            Some(Err(e)) => return Err(e.clone()),
            Some(Ok((found, provenance, repairs))) if *found != id => {
                let io = IndirectObject {
                    id: *found,
                    value: Object::Null,
                    provenance: *provenance,
                };
                return Ok((io, repairs.clone()));
            }
            _ => {}
        }
        let parsed = parse(&self.meter);
        let outcome = match &parsed {
            Ok((io, repairs)) => Ok((io.id, io.provenance, repairs.clone())),
            Err(e) => Err(e.clone()),
        };
        self.seen.entry(offset).or_insert(outcome);
        parsed
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)] // a wrong length panics, which fails the test
mod tests {
    use super::*;
    use crate::parser::DuplicateKeyPolicy;

    /// Entries 1..=4 all name offset 0, where object 1 lives; entry 9 names
    /// offset 30, which does not parse.
    #[test]
    fn an_offset_named_by_many_entries_is_parsed_once_with_the_same_answers() {
        let buf = b"1 0 obj [1 2 3] endobj\n\n\n\n\n\n\n\n(".to_vec();
        let mut entries = HashMap::new();
        for num in [1, 2, 3, 4, 9, 10] {
            let offset = if num >= 9 { 30 } else { 0 };
            entries.insert(
                num,
                XrefEntry::InUse {
                    offset,
                    generation: 0,
                },
            );
        }
        let table = XrefTable::from_entries(entries);
        let mut phase = PhaseOne::new(&table);
        let mut calls = 0;
        let mut answers = Vec::new();
        for num in [1, 2, 3, 4, 9, 10] {
            let (id, offset) = (ObjId::new(num, 0), if num >= 9 { 30 } else { 0 });
            let parsed = phase.parse(id, offset, |meter| {
                calls += 1;
                parse_object_at(
                    &buf,
                    &table,
                    offset,
                    StreamLengthPolicy::Strict,
                    TerminatorPolicy::Strict,
                    DuplicateKeyPolicy::Refuse,
                    meter,
                )
            });
            answers.push(parsed.map(|(io, _)| io.id).map_err(|e| e.offset));
        }
        assert_eq!(calls, 2);
        let one = ObjId::new(1, 0);
        assert_eq!(answers[..4], [Ok(one), Ok(one), Ok(one), Ok(one)]);
        assert!(answers[4].is_err() && answers[4] == answers[5]);
    }
}
