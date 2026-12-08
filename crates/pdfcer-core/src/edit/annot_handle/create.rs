//! Adding markup, note, caret and file-attachment annotations.

use crate::edit::*;

impl AnnotationsMut<'_> {
    /// Author a geometric-markup annotation onto a page (Pass 6.1).
    ///
    /// Generates a full `/AP` `/N` appearance (R44 — never a private
    /// pdfcer-only rendering) with [`crate::annot_author::build_appearance`],
    /// creates the appearance stream and the annotation dictionary as new
    /// indirect objects, and patches the page's `/Annots` array — **without
    /// touching the page's content stream** (R47, the minimal-diff best
    /// case). The whole thing is **one** undoable command (§11.3, R49): the
    /// appearance, the annotation, and the `/Annots` patch undo together.
    ///
    /// Returns the new annotation object's id.
    ///
    /// ## Guards, in order
    ///
    /// 1. **Encrypted document ⇒ refused by name** ([`EditError::DocumentEncrypted`],
    ///    X10). Authoring strings into an encrypted file needs per-object
    ///    encryption, which is Pass 5; the R37 encoder seam already exists,
    ///    so the future fix is a plug-in.
    /// 2. **Enforced certification signature ⇒ refused**
    ///    ([`EditError::CertificationForbidsChange`], X11). This reuses the
    ///    Pass 3.2 [`EditSession::check_certification`] machinery unchanged
    ///    rather than re-deriving §12.8.2.2's per-`/P` gradation. It is
    ///    **deliberately conservative and may over-refuse**: DocMDP Table
    ///    254 permits annotation *addition* at `P = 3`, but the existing
    ///    check treats every enforced certification as forbidding. Over-
    ///    refusal is fail-clean-safe (worst case pdfcer declines an edit
    ///    DocMDP would allow, never the reverse); a per-`/P` annotation-
    ///    permission refinement is a named residual for a spec-verified
    ///    follow-up.
    /// 3. **Object creation that would expose `/Size`-hidden objects ⇒
    ///    refused** ([`EditError::ObjectCreationWouldExposeHiddenObjects`]),
    ///    the same guard [`EditSession::set_info_field`] applies.
    /// 4. **Geometry with no points ⇒ refused** ([`EditError::EmptyGeometry`]).
    ///
    /// # Errors
    ///
    /// Any of the guards above, plus [`EditError::PageOutOfRange`],
    /// [`EditError::PageTree`], [`EditError::ObjectNumbersExhausted`],
    /// [`EditError::AnnotsNotAnArray`], or [`EditError::NotADictionary`]
    /// (a page that is not a dictionary).
    pub fn add_markup(&mut self, page_index: usize, spec: &MarkupSpec) -> Result<ObjId, EditError> {
        self.add_markup_with(page_index, spec, &MarkupOptions::default())
    }

    /// Author a geometric-markup annotation **at a whole-annotation
    /// opacity**, in one act and one undo entry (`Pass 81.1`).
    ///
    /// Identical to [`Self::add_markup`] in every respect except that
    /// [`MarkupOptions`] is applied to the annotation dictionary as it is
    /// built. `add_markup` is exactly this call with
    /// [`MarkupOptions::default`].
    ///
    /// # The bug this verb exists to remove, which is an UNDO bug
    ///
    /// `/CA` was reachable only through
    /// [`Self::set_markup_style`] — a *restyle* verb, which by definition
    /// operates on an annotation that already exists. So a shell placing a
    /// 40 %-opaque highlight had to author it opaque and then restyle it:
    ///
    /// ```text
    /// let id = session.annotations_mut().add_markup(page, &spec)?;         // opaque
    /// session.annotations_mut().set_markup_style(id, &MarkupStyle {        // now translucent
    ///     opacity: Some(StyleEdit::Set(0.4)),
    ///     ..Default::default()
    /// })?;
    /// ```
    ///
    /// Two verbs, and — the part that is a defect rather than an
    /// inconvenience — **two undo entries**. An operator who draws a
    /// translucent highlight and presses Ctrl+Z once gets an **opaque
    /// highlight**: a state they never asked for and could not have
    /// created any other way. That reads as a bug in undo, and it is one.
    ///
    /// The consuming shell reported it under decision 058 rather than
    /// coalescing the pair on its side, which is what let it be fixed
    /// where it belongs. A shell-side coalesce would have worked and would
    /// have left every other consumer with the same defect.
    ///
    /// # Why an options struct rather than a field on [`MarkupSpec`]
    ///
    /// The request asked for `opacity: Option<f64>` on `MarkupSpec`.
    /// `MarkupSpec` is an **enum of eight geometric variants**, so that
    /// would be eight copies of one field and eight construction sites to
    /// update — and, worse, it would put a whole-annotation property
    /// alongside `rect`, `border_width` and `endings`, which describe what
    /// the appearance **draws**.
    ///
    /// `/CA` does not affect what the appearance draws. §12.5.2 Table 164
    /// makes it the constant alpha with which the **annotation is
    /// composited onto the page**, and pdfcer's generated appearances
    /// deliberately leave their own graphics-state alpha at 1.0 so the two
    /// cannot compound. That is a property of the annotation, not of its
    /// geometry — the same category as `/T`, `/Contents`, `/NM` and `/M`,
    /// which is what this struct is shaped to carry as they land.
    ///
    /// # Errors
    ///
    /// Exactly [`Self::add_markup`]'s, plus
    /// [`EditError::MarkupOpacityOutOfRange`] when
    /// [`MarkupOptions::opacity`] is outside `0.0..=1.0` or is not finite.
    /// **Refused by name rather than clamped**, unlike
    /// [`Self::set_markup_style`], which clamps: a restyle is correcting a
    /// value that already exists and clamping keeps the annotation
    /// renderable, whereas an *author* call with an out-of-range alpha is a
    /// caller bug, and silently authoring 1.0 for a requested 4.0 would put
    /// an opaque annotation on the page while reporting success.
    pub fn add_markup_with(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        // Validated BEFORE any guard that costs work and before any object
        // is allocated, so a rejected opacity leaves the session
        // byte-identical rather than partway through a command.
        options.validate()?;
        self.session.on_layer_if(page_index, options.layer, |s| {
            s.add_markup_inner(page_index, spec, options)
        })
    }

    /// Draw a markup shape as **ordinary page content** rather than as an
    /// annotation: the same bytes [`Self::add_markup_with`] would put in the
    /// annotation's `/AP` `/N`, appended to the page's `/Contents` (§7.8.2)
    /// inside `q`…`Q`, with the resources they use (the Highlight Multiply
    /// `/ExtGState`) bound under fresh page-resource names.
    ///
    /// The result is a vector object like any the page already has: the
    /// move, transform and delete verbs handle it, and no comment panel lists
    /// it. One undo entry.
    ///
    /// [`MarkupOptions::opacity`] becomes an `/ExtGState` with `/CA` and
    /// `/ca` (§8.4.5 Table 57) selected before the shape, since page content
    /// has no annotation to carry `/CA`. [`MarkupOptions::dash`] draws as it
    /// does on the annotation. [`MarkupOptions::note`] has nowhere to go in
    /// page content; it is not written, and the outcome discloses that.
    /// [`MarkupOptions::hand_signature`] wraps the drawn content in a
    /// hand-signature sequence ([`crate::hand_sig`]), inside the layer's
    /// section when both are set.
    ///
    /// ```
    /// use pdfcer_core::annot_author::{Color, MarkupSpec};
    /// use pdfcer_core::document::Document;
    /// use pdfcer_core::edit::{EditSession, MarkupOptions};
    /// use pdfcer_core::page_tree::Rect;
    ///
    /// let bytes = std::fs::read(concat!(
    ///     env!("CARGO_MANIFEST_DIR"),
    ///     "/../../fixtures/synthetic/hello.pdf"
    /// ))?;
    /// let mut s = EditSession::new(Document::from_bytes(bytes)?);
    /// let spec = MarkupSpec::Square {
    ///     rect: Rect { llx: 100.0, lly: 100.0, urx: 200.0, ury: 150.0 },
    ///     border: Some(Color::Rgb(1.0, 0.0, 0.0)),
    ///     interior: None,
    ///     border_width: 2.0,
    ///     border_effect: None,
    /// };
    /// let drawn = s.annotations_mut().add_markup_as_content(0, &spec, &MarkupOptions::default())?;
    /// assert!(!drawn.objects.is_empty());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`EditError::MarkupOpacityOutOfRange`], [`EditError::HandSignature`]
    /// for an empty field name, and the geometry refusals of
    /// [`Self::add_markup_with`], before anything is written; then
    /// [`EditSession::paste_objects`]'s: encryption, certification (this modifies
    /// page content, so the strict gate applies, not the annotation one),
    /// and [`EditError::PageOutOfRange`].
    pub fn add_markup_as_content(
        &mut self,
        page_index: usize,
        spec: &MarkupSpec,
        options: &MarkupOptions,
    ) -> Result<MarkupContentOutcome, EditError> {
        options.validate_values()?;
        validate_geometry(spec)?;
        let authored = annot_author::build_appearance_opts(
            spec,
            &annot_author::AppearanceOptions {
                quad_order: self.session.quad_point_order,
                dash: options.dash.clone(),
                highlighter: options.highlighter,
            },
        );
        let clip = markup_content_clip(&authored, options.opacity);
        let before = match self.session.objects_mut().page_objects(page_index) {
            Ok(objects) => objects.objects.len(),
            Err(EditError::VectorEditNoContents { .. }) => 0,
            Err(e) => return Err(e),
        };
        let marks = content_mark::ContentMarks {
            layer: options.layer,
            hand_signature: options.hand_signature.as_deref(),
            ocr_layer: None,
        };
        let (mut paste, _) = self.session.marked_if(page_index, marks, |s| {
            s.paste_objects_unlayered(page_index, &clip, crate::vector::Matrix::IDENTITY)
        })?;
        if options.note.is_some() {
            paste
                .disclosures
                .push("the note was not written: page content carries no comment text".to_owned());
        }
        let after = self
            .session
            .objects_mut()
            .page_objects(page_index)?
            .objects
            .len();
        Ok(MarkupContentOutcome {
            objects: before..after,
            paste,
        })
    }

    /// Author a page-level **file attachment annotation** (ISO 32000-1
    /// §12.5.6.15, Table 184): an icon on page `page_index` whose `/FS`
    /// embeds `spec.bytes` as `spec.file_name`. One undo entry.
    ///
    /// - `/Name` is `AttachmentIcon`'s name; the icon is pdfcer's own
    ///   drawing (the standard names icons but defines no artwork).
    /// - `options.note` supplies `/Contents` (the description a reader shows,
    ///   used in preference to the filespec's `/Desc`), `/T` (the author,
    ///   not the file name) and `/M`. Its text is also written as the
    ///   filespec's `/Desc`, so both routes agree.
    /// - The file specification is indirect and carries `/EF`, which PDF 2.0
    ///   requires of this annotation. It is **not** added to the
    ///   `/EmbeddedFiles` name tree: an annotation's file is private to it
    ///   and deleting the annotation removes it. It is still listed and
    ///   extractable through [`crate::attachments`] as a page-level
    ///   attachment.
    ///
    /// # Errors
    ///
    /// The guards every annotation-authoring verb applies, in the same
    /// order: [`EditError::MarkupOpacityOutOfRange`],
    /// [`EditError::LayerNotFound`], [`EditError::DocumentEncrypted`], the
    /// certification refusal, [`EditError::PageOutOfRange`] and
    /// [`EditError::ObjectCreationWouldExposeHiddenObjects`].
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::{EditSession, MarkupOptions}};
    /// # use pdfcer_core::annot_author::FileAttachmentSpec;
    /// # use pdfcer_core::page_tree::Rect;
    /// # fn demo(doc: Document) -> Result<(), pdfcer_core::edit::EditError> {
    /// let mut session = EditSession::new(doc);
    /// let rect = Rect { llx: 72.0, lly: 700.0, urx: 92.0, ury: 724.0 };
    /// let spec = FileAttachmentSpec::new(rect, "notes.txt", b"hello".to_vec());
    /// let annot = session.annotations_mut().add_file_attachment_annotation(0, &spec, &MarkupOptions::default())?;
    /// # let _ = annot;
    /// # Ok(())
    /// # }
    /// ```
    pub fn add_file_attachment_annotation(
        &mut self,
        page_index: usize,
        spec: &FileAttachmentSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        options.validate()?;
        self.session.on_layer_if(page_index, options.layer, |s| {
            s.add_file_attachment_annotation_inner(page_index, spec, options)
        })
    }

    /// Author a **caret annotation** (ISO 32000-1 §12.5.6.11, Table 180):
    /// a proofreading mark on page `page_index` showing where text is to be
    /// inserted. One undo entry.
    ///
    /// - `options.note` carries the text to insert (`/Contents`), the author
    ///   (`/T`) and `/M`; `opacity` and `layer` apply as on every markup verb.
    /// - `/Sy /P` is written for [`annot_author::CaretSymbol::Paragraph`];
    ///   the default `None` omits `/Sy`. `/RD` is not written. The caret and
    ///   pilcrow are pdfcer's own drawing — the standard defines no artwork.
    /// - Advisory only, as in every reader: page content is not changed.
    ///
    /// To propose replacing existing text, use [`EditSession::add_replace_text`].
    ///
    /// # Errors
    ///
    /// As [`Self::add_file_attachment_annotation`].
    ///
    /// # Examples
    ///
    /// ```
    /// # use pdfcer_core::{document::Document, edit::{EditSession, MarkupNote, MarkupOptions}};
    /// # use pdfcer_core::annot_author::CaretSpec;
    /// # use pdfcer_core::page_tree::Rect;
    /// # fn demo(doc: Document) -> Result<(), pdfcer_core::edit::EditError> {
    /// let mut session = EditSession::new(doc);
    /// let spec = CaretSpec::new(Rect { llx: 100.0, lly: 500.0, urx: 108.0, ury: 510.0 });
    /// let options = MarkupOptions { note: Some(MarkupNote::new("not ")), ..Default::default() };
    /// session.annotations_mut().add_caret_annotation(0, &spec, &options)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn add_caret_annotation(
        &mut self,
        page_index: usize,
        spec: &CaretSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        options.validate()?;
        self.session.on_layer_if(page_index, options.layer, |s| {
            let (slots, page_id) = s.annotation_author_target(page_index)?;
            let (annot_id, annot, ap_write) =
                s.stage_authored_icon(annot_author::caret(spec), page_id, options)?;
            let mut objects = vec![
                ap_write,
                ObjectWrite {
                    id: annot_id,
                    before: None,
                    after: Some(Object::Dict(annot)),
                },
            ];
            objects.append(&mut s.annots_append(page_id, &[annot_id], &slots)?);
            s.commit(Command {
                kind: CommandKind::AddAnnotation {
                    kind: AnnotKind::Caret,
                },
                objects,
                removals: Vec::new(),
                trailer: None,
            });
            Ok(annot_id)
        })
    }

    /// Author a text-bearing annotation onto a page (Pass 6.2): FreeText,
    /// Text (sticky note) + its `/Popup`, or Stamp.
    ///
    /// The text-family sibling of [`EditSession::add_markup`]. It shares
    /// every guard (X10 encryption, X11 conservative certification, the
    /// `/Size`-suppression refusal), the R45 staging buffer, and the X7
    /// `/Annots` copy-on-write path, and is likewise **one** undoable
    /// command (§11.3, R49) — for a sticky note, the appearance stream, the
    /// annotation, the `/Popup` companion, and the `/Annots` patch all undo
    /// together. It never touches a page content stream (R47).
    ///
    /// Returns the new annotation object's id (the note itself, not its
    /// popup).
    ///
    /// # Errors
    ///
    /// The same guards as [`EditSession::add_markup`], plus
    /// [`EditError::VariableText`] when the §12.7.3.3 appearance generation
    /// fails (e.g. a symbolic font chosen for a Latin text body).
    pub fn add_text_annotation(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
    ) -> Result<ObjId, EditError> {
        self.add_text_annotation_with(page_index, spec, &MarkupOptions::default())
    }

    /// Author a text-bearing annotation **at a whole-annotation opacity**,
    /// in one act and one undo entry (`Pass 81.1`).
    ///
    /// The [`Self::add_markup_with`] twin, and it exists in the same Pass
    /// deliberately rather than being left for a follow-up.
    ///
    /// # Why both routes, in one Pass
    ///
    /// §12.5.2 Table 164 puts `/CA` on the **markup annotation** entries,
    /// and `FreeText`, `Text` (sticky note) and `Stamp` are markup
    /// annotations exactly as `Square` and `Highlight` are. Shipping the
    /// opacity option on only one of pdfcer's two authoring verbs would
    /// have produced the failure this project has now hit three times in
    /// three days: **fixing one route makes the others look broken**, and
    /// the shell discovers the asymmetry by pressing a control that works
    /// on a rectangle and not on a sticky note.
    ///
    /// The requesting shell asked about geometric markup only. That is not
    /// the same question as *which annotations does `/CA` apply to*, and
    /// the standard answers the second one.
    ///
    /// # Errors
    ///
    /// Exactly [`Self::add_text_annotation`]'s, plus
    /// [`EditError::MarkupOpacityOutOfRange`] — refused, not clamped, for
    /// the reason given on [`MarkupOptions::opacity`].
    pub fn add_text_annotation_with(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
        options: &MarkupOptions,
    ) -> Result<ObjId, EditError> {
        options.validate()?;
        self.session
            .on_layer_if(page_index, options.layer, |s| {
                s.add_text_annotation_inner(page_index, spec, options, None, &[])
            })
            .map(|o| o.annot_id)
    }

    /// Author a text-bearing annotation and **report what the generator
    /// decided** (`Pass 291.0`).
    ///
    /// Identical work, identical guards, identical single undo entry as
    /// [`Self::add_text_annotation_with`] — it returns a
    /// [`TextAnnotOutcome`] instead of only the new object's id.
    ///
    /// # Why a third entry point rather than changing the other two
    ///
    /// `add_text_annotation` returning an `ObjId` is the shape forty call
    /// sites already use, and widening it would be a breaking change for
    /// every one of them to serve callers that want the disclosure. The
    /// project has an existing answer to that trade — `add_image` returns an
    /// outcome because it always had one — and this is the same answer,
    /// added rather than substituted.
    ///
    /// # What only this route can tell you
    ///
    /// A stamp's label size is fitted before anything is painted
    /// (`Pass 287.0`), and the fitted size is written to `/DA` as an
    /// **explicit** size — which makes `applied_autosize` `None` on every
    /// stamp, including the ones where a size was chosen for the operator.
    /// [`TextAnnotOutcome::stamp_label_fit`] is the field that says so, and
    /// a caller that intends to offer [`crate::annot_author::StampFit`]'s
    /// shrink or clip policies needs it: those policies decide something the
    /// operator did not ask for, and project rule 4 forbids doing that
    /// silently.
    ///
    /// # Errors
    ///
    /// Exactly [`Self::add_text_annotation_with`]'s.
    pub fn add_text_annotation_reporting(
        &mut self,
        page_index: usize,
        spec: &TextAnnotSpec,
        options: &MarkupOptions,
    ) -> Result<TextAnnotOutcome, EditError> {
        options.validate()?;
        self.session.on_layer_if(page_index, options.layer, |s| {
            s.add_text_annotation_inner(page_index, spec, options, None, &[])
        })
    }
}
