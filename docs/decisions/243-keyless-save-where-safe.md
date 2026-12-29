# Decision 243 — A file opened without the password for its attachments can be saved keyless where that is safe

Date: 2026-12-29 (2054th filing). Pass `974.0` (IN FLIGHT, branch `p978`, base
`f032aa60244217808307555c799edd2835829f42`). **Operator ruling, READ by the engineer**, answering operator question
`(cm)` (raised by `Pass 971.0`). Nothing is built at filing time.

## Ruling

Question `(cm)`: may pdfcer save a document it opened without the password (attachments-only encryption, decision
241) as an incremental save that leaves the locked streams byte-identical? Operator, verbatim: "Re: no password saves.
How are these normally handled by other editors? Seems like a pointless limitation."

**The reading.** The operator did not say "yes". The engineer reads the words as a ruling to lift the keyless-save
refusal where saving is safe, and as a rejection of the flat refusal `Pass 971.0` built. This is a reading, labelled
as one; the operator can correct it.

**Unverified premise.** The engineer's answer to the operator, that Acrobat edits and saves such files freely, was
from general knowledge and was NOT checked against Acrobat or the Acrobat feature RAG. Do not cite it as fact.

## Decides (terms as briefed to the worker)

1. **Edit and save keyless are allowed** for a file whose encryption covers only attachments, opened without the
   password. Locked streams and strings, `/Encrypt`, the first `/ID` element, and the object number and generation of
   locked objects are never changed.
2. **Incremental save is allowed when no locked object is dirty.** A **full rewrite is allowed only if the writer can
   carry locked objects verbatim**; otherwise it stays refused.
3. **Still refused without the key:** modifying or replacing a locked attachment; changing or removing encryption.
   **Deleting** a locked attachment is allowed if sound, and disclosed.
4. **Adding a new attachment keyless is refused by default**, with an explicit opt-in that adds it unencrypted and says
   so, and only if the spec permits. (Two defensible answers: both ship, safe default; the choice is the engineer's.)
5. **Redaction stays refused keyless** unless the full rewrite is provably safe; it is never downgraded to an
   incremental save.
6. **The CLI prints how many attachments stayed locked and were carried untouched** (rule 4: fuzzy, never sneaky).

## Consequences

- Narrows decision 241 point 5 and its amendment ("no provably safe save exists"): the flat refusal is replaced by
  the terms above. Decision 241's open rule, locked-stream typing and disclosure are unchanged.
- `ObjectKind` cells driven: `doc.attachment` and `annot.file_attachment` for the save, delete and add verbs; the
  matrix columns are named in ROADMAP `Pass 974.0`.
- Safeguards 1, 2 and 5 are the engineer's, reviewable; the operator's ruling is the lift itself.
