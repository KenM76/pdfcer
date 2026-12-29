# Decision 241 — A file encrypted only for its attachments shows its pages; the attachments stay locked

Date: 2026-12-29 (2050th filing). Pass `971.0` (IN FLIGHT). **Operator ruling**, answering operator question `(cl)`
(raised by `Pass 970.7`). Nothing is built at filing time.

## Ruling

Question `(cl)`: a file whose encryption covers only its attachments (crypt filters, `/StmF` and `/StrF` Identity,
only `/EFF` a real filter) was refused whole without the password. Should pdfcer show the pages and lock only the
attachments? Operator, verbatim: "Yes it should show its pages."

## Decides

1. **Attachment-only encryption opens without the password.** Pages, text and rendering work.
2. **Embedded files stay locked.** Reading or extracting one fails with a typed "password needed" error.
3. **The lock is disclosed off-canvas, with its count** (status line / results panel), and **the CLI prints it**
   (rule 4: fuzzy, never sneaky; no mark on the page).
4. **A file whose pages (streams or strings) are encrypted is still refused**, as today.
5. **Saving such a session without the password is refused unless provably safe** (the saved file would still carry
   every embedded file byte-identical). This safeguard is the **engineer's**, not the operator's; reviewable.

## Consequences

- An authentication-policy change (what a password is required for), settled by the operator, not the engineer.
- Supersedes the `(cl)` default ("keep refusing whole"). Related Planned capability: `Pass 703.5` (`X067`,
  documents encrypted only on embedded files opening without a password): this decision settles its policy half.
- `ObjectKind` cells driven: `Attachment` (and `FileAttachment` where it points at a locked stream) for read and
  extract (refused when locked) and for save (refused unless provably safe).

## Amendment 2026-12-29 (2051st filing): built

`Pass 971.0` SHIPPED (merge `6a8ce35c0a10ec0df2b1758bcbf691d9eb62a659`). Point 5 was built as a flat refusal: every
save and every edit verb of a keyless open is refused (`WriteError::EncryptionKeyUnavailable`,
`EncryptedRefusal::KeyUnavailable`); no "provably safe" save exists. Whether a keyless incremental save could be
allowed is operator question `(cm)`, default keep refusing. See ROADMAP Shipped, `Pass 971.0`.

## Amendment 2026-12-29 (2054th filing): point 5 is lifted where safe

Operator question `(cm)` ANSWERED; see `243-keyless-save-where-safe.md`. The flat refusal described above is replaced
by decision 243's terms (`Pass 974.0` IN FLIGHT). Points 1-4 stand.
