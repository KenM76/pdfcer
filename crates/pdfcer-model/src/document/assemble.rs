//! Assembling the object table from the xref chain, decrypting it, and reading compressed objects.

use super::*;

impl Document {
    /// Assemble a [`Document`] from a cross-reference view (table plus
    /// trailer plus physical facts), running the §7.5.7 two-phase eager
    /// parse. Shared by the strict load path and the recovery path so the
    /// object-parse, object-stream resolution, and linearization detection
    /// are written exactly once.
    ///
    /// `recovery` is `Some` only on the rebuild-by-scan path; the writer
    /// and front ends read it (decision 013).
    #[allow(clippy::too_many_arguments)] // a private assembly seam; the
    // alternative (a builder struct) buys nothing for two call sites.
    pub(super) fn assemble(
        mut buf: Vec<u8>,
        header_version: PdfVersion,
        table: XrefTable,
        trailer: Dict,
        base_startxref: u64,
        section_shape: SectionShape,
        highest_object_number: u32,
        suppressed_by_size: usize,
        hybrid: crate::xref::HybridPartition,
        recovery: Option<RecoveryReport>,
        credential: Credential<'_>,
        options: LoadOptions,
    ) -> Result<Self, DocError> {
        // Phase 1. Eagerly parse every file-level in-use object. Strict on
        // the clean path; on the recovery path the SAME `/Length`-vs-
        // `endstream` leniency `crate::recover`'s confirmation step used
        // must apply here too, or an object recovery accepted would be
        // rejected on re-parse and cost the whole document (the exact
        // failure this policy exists to close). Free entries resolve to
        // null, not to bytes; type-2 entries wait for phase 2 (module docs).
        //
        // `RecoverFromEndstream` re-derives an extent ONLY when the stored
        // `/Length` cannot be used — absent, non-integer, unresolvable, past
        // the end of the buffer, or not landing on `endstream`. A usable
        // `/Length` is still believed, so this changes behaviour for exactly
        // one class of file: the ones that previously FAILED.
        //
        // The operator's ruling: *"we should be making pdfcer so that it opens
        // pdfs that have errors, and have a way that it manages those errors
        // such that they aren't fatal."* Losing a 46 KB drawing over a
        // `/Metadata` stream that omits `/Length` — which is what happened, on
        // the very next object after the duplicate key that motivated this
        // Pass — is the failure that ruling names.
        //
        // Every recovery is recorded as a `LoadAnomaly` and disclosed. A
        // caller that wants the old refusal has `LoadOptions`.
        let length_policy = if recovery.is_some() {
            StreamLengthPolicy::RecoverFromEndstream
        } else {
            options.stream_lengths
        };
        // The missing-`endobj` leniency travels with the length leniency,
        // and for exactly the same stated reason: an object `recover`'s
        // confirmation step accepted must not be rejected on re-parse
        // here, or the recovery costs the whole document.
        let terminator_policy = if recovery.is_some() {
            TerminatorPolicy::RecoverAtNextHeader
        } else {
            options.terminators
        };
        let mut anomalies: Vec<LoadAnomaly> = Vec::new();
        let mut objects: HashMap<ObjId, IndirectObject> = HashMap::new();
        let mut compressed: Vec<(u32, u32, u32)> = Vec::new();
        let mut phase_one = phase_one::PhaseOne::new(&table);
        for (num, entry) in table.iter() {
            match entry {
                XrefEntry::InUse { offset, generation } => {
                    let id = ObjId::new(num, generation);
                    let parsed = phase_one.parse(id, offset, |meter| {
                        parse_object_at(
                            &buf,
                            &table,
                            offset,
                            length_policy,
                            terminator_policy,
                            // THE LOADER OPTS IN; the parser's own default
                            // stays strict. A duplicate key is a malformed
                            // ENTRY in an otherwise sound file; which value
                            // wins is the caller's (`LoadOptions`), and
                            // either way it is recorded.
                            options.duplicate_keys,
                            meter,
                        )
                    });
                    // §7.3.10 already says what a reference to an object that
                    // is not there means: it "shall be treated as a reference
                    // to the null object", and "shall not be considered an
                    // error". An object whose bytes will not parse IS
                    // undefined as far as every consumer is concerned, so
                    // omitting it produces a document the standard describes
                    // rather than one pdfcer invented.
                    //
                    // Under `strict` this is still the refusal it always was.
                    let (io, repairs) = match parsed {
                        Ok(pair) => pair,
                        Err(source) => {
                            if options.unreadable_objects == UnreadableObjectPolicy::Refuse {
                                return Err(DocError::BadObject { id, offset, source });
                            }
                            anomalies.push(LoadAnomaly::ObjectUnreadable {
                                object: id,
                                reason: source.to_string(),
                            });
                            continue;
                        }
                    };
                    push_repairs(&mut anomalies, id, repairs);
                    if io.id != id {
                        // The table and the body disagree about which object
                        // lives here. Neither is more authoritative than the
                        // other, so pdfcer does not pick: the object the table
                        // promised is treated as undefined (§7.3.10), which is
                        // the same answer as "the table pointed at nothing".
                        if options.unreadable_objects == UnreadableObjectPolicy::Refuse {
                            return Err(DocError::ObjectIdMismatch {
                                expected: id,
                                found: io.id,
                                offset,
                            });
                        }
                        anomalies.push(LoadAnomaly::ObjectUnreadable {
                            object: id,
                            reason: format!(
                                "the cross-reference table points at offset {offset}, where the file declares {} instead",
                                io.id
                            ),
                        });
                        continue;
                    }
                    objects.insert(id, io);
                }
                XrefEntry::InStream { stream_num, index } => {
                    compressed.push((num, stream_num, index));
                }
                // `XrefEntry` is #[non_exhaustive] (§7.5.8.3 reserves
                // future types); an entry kind this build does not know
                // resolves to null, which is exactly what the spec
                // prescribes for unknown types.
                _ => {}
            }
        }

        // Phase 1.5. Decrypt (7.6), if the trailer says so.
        //
        // The position of this step is load-bearing, not stylistic. It runs
        // AFTER phase 1 -- which needs only spans and `/Length`, both of which
        // are plaintext integers -- and BEFORE phase 2, which inflates object
        // streams. Decrypting here makes every object stream's data plaintext
        // by the time phase 2 reads it, and the objects phase 2 parses out of
        // that data are then correctly left alone: strings inside an object
        // stream are NOT separately encrypted (TRAP T4). Moving this after
        // phase 2 would re-apply Algorithm 1 per contained object and corrupt
        // every string in every modern file.
        let encryption = Self::decrypt_in_place(&mut buf, &trailer, &mut objects, credential)?;

        // Phase 2. Resolve compressed objects through their containers,
        // decoding each container at most once. Deterministic order so
        // that a file with several broken containers always reports the
        // same one (`iter()` over a HashMap is not ordered).
        compressed.sort_unstable();
        Self::load_compressed(
            &buf,
            &compressed,
            &mut objects,
            options.unreadable_objects,
            &mut anomalies,
        )?;

        // Annex F detection runs on the raw buffer and needs no xref
        // (F.3.3: the parameter dictionary's values are all direct and
        // it is unreferenced from the document graph), but it is done
        // here rather than in `load_xref_chain` because it is a
        // property of the *file*, not of its cross-reference machinery.
        let linearization = linearization::detect(&buf);

        Ok(Self {
            buf,
            header_version,
            xref: table,
            trailer,
            objects,
            base_startxref,
            section_shape,
            linearization,
            highest_object_number,
            suppressed_by_size,
            hybrid,
            unreadable: unreadable_objects(&anomalies),
            anomalies,
            recovery,
            encryption,
        })
    }

    /// Authenticate and decrypt the loaded objects in place (7.6).
    ///
    /// Returns `Ok(None)` for an unencrypted document -- the overwhelmingly
    /// common case, and a single `contains_key` away.
    ///
    /// # What "in place" means, and its consequence for saving
    ///
    /// **Stream data is decrypted in the retained buffer.** RC4 is a stream
    /// cipher and preserves length exactly, so the plaintext fits precisely
    /// where the ciphertext was and every span, `/Length` and provenance
    /// record stays true. That is what lets this increment land without
    /// touching [`Stream`](crate::object::Stream), which holds a span rather
    /// than owning bytes. AES will not have that property -- its plaintext is
    /// shorter than its ciphertext -- so the AES increment has to solve a
    /// problem this one did not.
    ///
    /// **Strings are decrypted in the parsed objects**, because
    /// [`Object::String`] owns its bytes and a decrypted string cannot
    /// generally be re-escaped into the same number of source bytes.
    ///
    /// So after this runs, the buffer and the parsed objects **disagree**:
    /// streams are plaintext in both, strings are plaintext only in the
    /// objects. That is why a full rewrite refuses a decrypted document (its
    /// verbatim copies would put plaintext under `/Encrypt`), and why the
    /// pre-decryption bytes are kept: an incremental save appends to them,
    /// encrypting only what it writes.
    ///
    /// # Errors
    ///
    /// [`DocError::Encryption`] for a configuration pdfcer will not decrypt;
    /// [`DocError::PasswordRequired`] when nothing authenticated.
    fn decrypt_in_place(
        buf: &mut [u8],
        trailer: &Dict,
        objects: &mut HashMap<ObjId, IndirectObject>,
        credential: Credential<'_>,
    ) -> Result<Option<DocumentEncryption>, DocError> {
        use crate::crypto::{EncryptionConfig, EncryptionUnsupported, apply};

        let Some(entry) = trailer.get(b"Encrypt") else {
            return Ok(None);
        };

        // The `/Encrypt` dictionary is usually direct in the trailer, but may
        // be indirect. If it is, its object number must be remembered: its
        // `/O` and `/U` are the INPUTS to the key derivation, so decrypting
        // them with a key derived from themselves would authenticate
        // successfully and then produce a document of noise (E2/E3).
        let (encrypt_dict, encrypt_dict_id) = match entry {
            Object::Dict(d) => (d.clone(), None),
            Object::Reference(id) => match objects.get(id).map(|o| &o.value) {
                Some(Object::Dict(d)) => (d.clone(), Some(id.num)),
                _ => {
                    return Err(DocError::Encryption(EncryptionUnsupported::Malformed(
                        "/Encrypt names an object that is not a dictionary",
                    )));
                }
            },
            _ => {
                return Err(DocError::Encryption(EncryptionUnsupported::Malformed(
                    "/Encrypt is neither a dictionary nor a reference",
                )));
            }
        };

        // Resolution for indirect `/O`, `/U` and `/CF` entries. Snapshotting
        // the values a closure needs is simpler than fighting the borrow
        // checker over `objects`, which is about to be mutated.
        let snapshot: HashMap<ObjId, Object> = objects
            .iter()
            .map(|(id, io)| (*id, io.value.clone()))
            .collect();
        let resolve = move |id: ObjId| snapshot.get(&id).cloned();

        let config = EncryptionConfig::parse(&encrypt_dict, &resolve)?;

        // Algorithm 2 step (e) and Algorithm 5 step (c) hash `/ID[0]`.
        // 7.6.1 E1: trailer `/ID` strings are never encrypted and are direct
        // objects, so this reads them as-is. A file with no `/ID` hashes
        // nothing there, which an empty slice expresses exactly -- the
        // algorithm has no branch for "no ID" (SPEC AMBIGUITY A4).
        let id0: Vec<u8> = match trailer.get(b"ID") {
            Some(Object::Array(items)) => match items.first() {
                Some(Object::String(s)) => s.clone(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };

        let authenticated = match credential {
            Credential::Password(password) => config.authenticate(password, &id0),
            Credential::Reuse(e) => Some((e.key.clone(), e.auth)),
        };
        let Some((key, auth)) = authenticated else {
            // A failed authentication is normally just a wrong password. At
            // `/R` 5 with a non-ASCII password it is ambiguous, because the
            // SASLprep step pdfcer does not implement may have been the thing
            // that mattered -- and telling the operator "wrong password" for a
            // password that was right sends them to re-check the one thing
            // that is not the problem.
            return Err(match credential {
                Credential::Password(Some(pw)) if config.password_may_need_normalisation(pw) => {
                    DocError::PasswordRequiresNormalisation
                }
                // At /R 6 a failure is not unambiguously "wrong password": the
                // A13 loop-exit ambiguity can reject a correct password for a
                // file written under the other reading. Name it (Pass 5.4).
                _ if config.revision == 6 => DocError::PasswordRequiredR6,
                _ => DocError::PasswordRequired,
            });
        };

        // Algorithm 3.13, run once, immediately after the key is recovered and
        // before a single object is decrypted -- the check needs nothing but
        // the key, and running it here means the verdict is available to the
        // shells for the whole life of the document rather than being
        // recomputed on demand from state they would have to keep.
        let perms = config.check_perms(&key);
        let ciphertext: std::sync::Arc<[u8]> = std::sync::Arc::from(&*buf);

        // Decrypt every file-level object. Order within the map does not
        // matter: each object's key depends only on its own identity
        // (Algorithm 1), never on another object's contents.
        for (id, obj) in objects.iter_mut() {
            if apply::skip(obj, encrypt_dict_id, config.encrypt_metadata).is_some() {
                continue;
            }
            if key.streams_encrypted()
                && let Object::Stream(stream) = &mut obj.value
            {
                let span = stream.data_span;
                let end = span.start.saturating_add(span.len);
                // Checked access, not an in-bounds proof: `data_span` comes
                // from a `/Length` in an untrusted file, and a stream whose
                // declared length runs past the buffer is a real thing a
                // malformed (or deliberately hostile) document contains. A
                // span that does not fit is left alone -- the object then
                // fails to decode later, with an error about the object, which
                // is the honest place for it.
                if let Some(cipher_text) = buf.get(span.start..end) {
                    let plain = key.decrypt_stream(*id, cipher_text);
                    // ** The plaintext may be SHORTER than the ciphertext. **
                    //
                    // Increment 1 asserted the opposite here -- `RC4 must
                    // preserve length` -- and guarded the copy on
                    // `plain.len() == span.len`. That was true and correct for
                    // RC4, and it is the R186 shape: a guard keyed on a
                    // property that quietly stopped holding. Under `/AESV2`
                    // the ciphertext carries a 16-byte IV plus padding (T5), so
                    // the equality is ALWAYS false, the copy would ALWAYS be
                    // skipped, and every stream in an AES document would stay
                    // ciphertext -- with no test red and no error raised.
                    //
                    // Shorter is the easy direction: the plaintext still fits
                    // at `span.start`, so only the recorded length changes.
                    // Nothing re-reads the dictionary's `/Length` after parse
                    // (it is consumed once, at parser.rs's stream read), and
                    // `data_span` is what every downstream reader actually
                    // slices -- content.rs, attachments.rs, the object-stream
                    // path, edit.rs. So shortening the span is sufficient and
                    // `Stream` needs no new field.
                    if plain.len() <= span.len
                        && let Some(slot) = buf.get_mut(span.start..span.start + plain.len())
                    {
                        slot.copy_from_slice(&plain);
                        stream.data_span.len = plain.len();
                    }
                    // A plaintext LONGER than its ciphertext is impossible for
                    // both implemented ciphers, so there is no branch for it:
                    // it would have to overwrite the following object, and
                    // silently declining is the only safe response.
                }
            }
            if key.strings_encrypted() {
                apply::decrypt_strings(&mut obj.value, *id, &key);
            }
        }

        Ok(Some(DocumentEncryption {
            config,
            auth,
            perms,
            key,
            encrypt_dict_id,
            ciphertext,
            rc4_append: crate::writer::Rc4Append::Refuse,
        }))
    }
}

impl Document {
    /// Assemble a [`Document`] from a [`recover::RecoveredXref`].
    ///
    /// The recovered document is fixed into the shape a save must take
    /// (decision 013 §3.3.4, the recovered-base rule): its section shape is
    /// a plain classic table (`xref_stm: None`) so a full rewrite emits a
    /// fresh valid classic cross-reference, and `base_startxref` is 0
    /// because incremental append onto a broken base is refused by the
    /// writer. `/Size` suppression is 0 — recovery's synthesized `/Size`
    /// already covers every recovered object.
    ///
    /// `header_override` is the header-probe version when the header parsed
    /// (the xref-failure path); `None` on the header-failure path, where
    /// the recovery's own whole-buffer version scan is authoritative.
    pub(super) fn assemble_recovered(
        buf: Vec<u8>,
        header_override: Option<PdfVersion>,
        rec: recover::RecoveredXref,
    ) -> Result<Self, DocError> {
        let version = header_override.unwrap_or(rec.version);
        Self::assemble(
            buf,
            version,
            rec.table,
            rec.trailer,
            0,
            SectionShape::Classic { xref_stm: None },
            rec.highest_object_number,
            0,
            // A recovered base is rebuilt by scanning object headers, and the
            // scan sees every object equally — the §7.5.8.4 partition is not
            // recoverable from it, and `SectionShape::Classic { xref_stm: None }`
            // above already says the output is not hybrid. Default, not a
            // guess.
            crate::xref::HybridPartition::default(),
            Some(rec.report),
            // The recovery path never carries a password: `recover` refuses an
            // encrypted file outright (`RecoverError::Encrypted`), because
            // rebuild-by-scan looks for `N G obj` headers in bytes that would
            // be ciphertext. So a recovered document is never encrypted, and
            // threading a password here would be dead weight that read as
            // support.
            Credential::Password(None),
            LoadOptions::default(),
        )
    }

    /// Load phase 2: resolve every type-2 (`InStream`) cross-reference
    /// entry through its object stream, inserting the parsed objects
    /// into `objects`.
    ///
    /// `compressed` is `(object number, container object number, index
    /// within container)`, sorted. Containers are looked up in
    /// `objects` — which is why this runs strictly after phase 1 (module
    /// docs) — decoded once, and cached for the rest of the load. A
    /// container that fails is remembered too: its later members are
    /// recorded with the first failure's reason, without another decode.
    ///
    /// Every compressed object is inserted with generation **0**:
    /// §7.5.7 fixes the generation of a compressed object at zero, and a
    /// type-2 entry carries no generation field to disagree with.
    fn load_compressed(
        buf: &[u8],
        compressed: &[(u32, u32, u32)],
        objects: &mut HashMap<ObjId, IndirectObject>,
        policy: UnreadableObjectPolicy,
        anomalies: &mut Vec<LoadAnomaly>,
    ) -> Result<(), DocError> {
        let mut cache: HashMap<u32, ObjectStream> = HashMap::new();
        // Containers that could not be decoded, with the reason, so a bad
        // stream costs one decode per load rather than one per member.
        let mut failed: HashMap<u32, String> = HashMap::new();

        // A COMPRESSED OBJECT THAT CANNOT BE READ IS UNDEFINED, NOT FATAL
        // — the same §7.3.10 reading the file-level loop applies, and for the
        // same reason: five of this function's refusals were "one object is
        // broken, so you get no document."
        //
        // Each is recorded with the object it cost and why. Under `strict`
        // every one is still the error it was.
        macro_rules! give_up_on {
            ($num:expr, $reason:expr, $err:expr) => {{
                if policy == UnreadableObjectPolicy::Refuse {
                    return Err($err);
                }
                anomalies.push(LoadAnomaly::ObjectUnreadable {
                    object: ObjId::new($num, 0),
                    reason: $reason,
                });
                continue;
            }};
        }

        for &(num, stream_num, index) in compressed {
            // §7.5.7: "The generation number of an object stream and of
            // any compressed object shall be zero."
            let container = ObjId::new(stream_num, 0);

            // A container that already failed is not decoded again: its
            // members get the first failure's reason. Only reachable under
            // the lenient policy (strict returned on that first failure).
            if let Some(reason) = failed.get(&stream_num) {
                anomalies.push(LoadAnomaly::ObjectUnreadable {
                    object: ObjId::new(num, 0),
                    reason: reason.clone(),
                });
                continue;
            }
            let objstm = match cache.entry(stream_num) {
                Entry::Occupied(slot) => slot.into_mut(),
                Entry::Vacant(slot) => match decode_container(buf, objects, container, num) {
                    Ok(parsed) => slot.insert(parsed),
                    Err((reason, err)) => {
                        failed.insert(stream_num, reason.clone());
                        give_up_on!(num, reason, err)
                    }
                },
            };

            let value = match member_at(objstm, container, num, index) {
                Ok(value) => value,
                Err((reason, err)) => give_up_on!(num, reason, err),
            };

            let id = ObjId::new(num, 0);
            objects.insert(
                id,
                IndirectObject {
                    id,
                    value,
                    provenance: Provenance::ObjectStream { container, index },
                },
            );
        }
        Ok(())
    }
}

/// Record the repairs one phase-1 parse of `id` needed.
fn push_repairs(anomalies: &mut Vec<LoadAnomaly>, id: ObjId, repairs: ParseRepairs) {
    if repairs.stream_lengths > 0 {
        anomalies.push(LoadAnomaly::StreamLengthRecovered { object: id });
    }
    if repairs.missing_endobj > 0 {
        anomalies.push(LoadAnomaly::MissingEndobjRecovered { object: id });
    }
    anomalies.extend(
        repairs
            .duplicate_keys
            .into_iter()
            .map(|rec| LoadAnomaly::DuplicateDictKey {
                object: Some(id),
                key: rec.key,
                kept: rec.kept,
                discarded: rec.discarded,
            }),
    );
}

/// Parse the indirect object at `offset`, resolving indirect `/Length`
/// values through the xref table (the §7.3.10 EXAMPLE 3 pattern: the
/// length object is itself fetched and parsed on demand — it is always
/// a plain integer object, so this nested parse cannot recurse).
///
/// `pub(crate)` so the cross-reference recovery path (`crate::recover`) can
/// reuse the exact same object-parse + indirect-`/Length` resolution the
/// normal loader uses (rule 13: no new tokenizer) when confirming scanned
/// `N G obj` candidates.
///
/// `policy` selects the `/Length`-vs-`endstream` strictness
/// ([`StreamLengthPolicy`]). It is [`StreamLengthPolicy::Strict`] on every
/// clean-load call site and [`StreamLengthPolicy::RecoverFromEndstream`]
/// only under rebuild-by-scan recovery. Returns the parsed object together
/// with the number of stream extents that had to be re-derived (always `0`
/// under `Strict`), so the caller can fold it into the counted disclosure.
///
/// Note the nested `resolve_length` parse stays **strict** regardless: a
/// `/Length` object is a plain integer (§7.3.10 EXAMPLE 3), never a stream,
/// so the policy has nothing to act on there and holding it strict keeps
/// the nested parse from recursing into extent recovery.
pub(crate) fn parse_object_at(
    buf: &[u8],
    table: &XrefTable,
    offset: u64,
    policy: StreamLengthPolicy,
    terminator: TerminatorPolicy,
    duplicates: crate::parser::DuplicateKeyPolicy,
    meter: &crate::parser::ParseMeter,
) -> Result<(IndirectObject, ParseRepairs), ParseError> {
    let offset = usize::try_from(offset).unwrap_or(usize::MAX);
    let mut resolve_length = |id: ObjId| -> Option<i64> {
        let XrefEntry::InUse {
            offset: len_offset,
            generation,
        } = table.get(id.num)?
        else {
            return None;
        };
        if generation != id.generation {
            return None;
        }
        let len_offset = usize::try_from(len_offset).ok()?;
        let mut length = Parser::at(buf, len_offset);
        let parsed = length.parse_indirect_object(&mut |_| None);
        meter.add_work(length.scanned_to().saturating_sub(len_offset));
        let io = parsed.ok()?;
        (io.id == id).then_some(())?;
        io.value.as_int()
    };
    let mut parser = Parser::at(buf, offset)
        .with_stream_length_policy(policy)
        .with_terminator_policy(terminator)
        .with_duplicate_key_policy(duplicates)
        .with_meter(meter);
    let parsed = parser.parse_indirect_object(&mut resolve_length);
    meter.add_work(parser.scanned_to().saturating_sub(offset));
    let io = parsed?;
    Ok((
        io,
        ParseRepairs {
            duplicate_keys: parser.duplicate_keys().to_vec(),
            stream_lengths: parser.stream_lengths_recovered(),
            missing_endobj: parser.missing_endobj_recovered(),
        },
    ))
}

/// Member `num` at `index` of a decoded object stream, or the anomaly
/// reason and the strict-policy error.
pub(super) fn member_at(
    objstm: &ObjectStream,
    container: ObjId,
    num: u32,
    index: u32,
) -> Result<Object, (String, DocError)> {
    let idx = usize::try_from(index).unwrap_or(usize::MAX);
    let (found, value) = objstm.object_at(idx).map_err(|source| {
        (
            format!("index {index} of object stream {container} could not be read: {source}"),
            DocError::ObjectStream { container, source },
        )
    })?;
    if found != num {
        return Err((
            format!(
                "object stream {container} stores object {found} at index {index}, where the cross-reference table promised {num}"
            ),
            DocError::ObjectStreamIdMismatch {
                container,
                index,
                expected: num,
                found,
            },
        ));
    }
    Ok(value)
}

/// Decode the object stream `container` for member `num`, or return the
/// anomaly reason and the strict-policy error. §7.5.7.
pub(super) fn decode_container(
    buf: &[u8],
    objects: &HashMap<ObjId, IndirectObject>,
    container: ObjId,
    num: u32,
) -> Result<ObjectStream, (String, DocError)> {
    let Some(io) = objects.get(&container) else {
        return Err((
            format!("its object stream {container} is not in the file"),
            DocError::ObjectStreamMissing { container, num },
        ));
    };
    let Object::Stream(stream) = &io.value else {
        return Err((
            format!("object {container} is named as its container but is not a stream"),
            DocError::ObjectStream {
                container,
                source: ObjStmError::NotAStream,
            },
        ));
    };
    let Some(raw) = stream.data_span.slice(buf) else {
        return Err((
            format!("its object stream {container} declares data outside the file"),
            DocError::ObjectStream {
                container,
                source: ObjStmError::DataOutOfRange,
            },
        ));
    };
    #[cfg(test)]
    tests::OBJSTM_DECODES.with(|n| n.set(n.get() + 1));
    ObjectStream::parse(&stream.dict, raw).map_err(|source| {
        (
            format!("its object stream {container} could not be decoded: {source}"),
            DocError::ObjectStream { container, source },
        )
    })
}
