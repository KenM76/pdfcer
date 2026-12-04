//! Moving and rotating widgets on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// **Rotate a form-field widget** — `/MK /R` plus a redrawn appearance,
    /// as one undoable command (`Pass 177.0`).
    ///
    /// The last unbuilt carrier of pdfcer's transform trio. Every other
    /// `/Rect`-carrying annotation rotates through
    /// [`EditSession::rotate_annotation`], which refuses widgets by name and points
    /// here; a ce dimension goes to [`crate::edit::DimensionsMut::rotate_dimension`].
    ///
    /// # COUNTERCLOCKWISE — the page's `/Rotate` is the clockwise one
    ///
    /// ISO 32000-1 §12.5.6.19 Table 189 (= ISO 32000-2 Table 192): *"The
    /// number of degrees by which the widget annotation shall be rotated
    /// **counterclockwise** relative to the page. The value shall be a
    /// multiple of 90. Default value: 0."*
    ///
    /// §7.7.3.3 Table 30, for the page: *"…rotated **clockwise** when
    /// displayed or printed. The value shall be a multiple of 90. Default
    /// value: 0."* **The direction word is the only difference between the two
    /// sentences**, and the standard flags the clash exactly once, on an
    /// unrelated row. `degrees` here is counterclockwise, matching `/R`,
    /// §8.3.4's rotation matrix and [`crate::vector::Matrix::rotate`] — so no
    /// sign flip happens anywhere in this path.
    ///
    /// # `/Rect` does not move; the CONTENT turns inside it
    ///
    /// That is what a rotated field is: the box stays where the operator put
    /// it and the text runs sideways in it. The appearance is therefore
    /// **redrawn in the rotated frame** — authored into a `w`/`h`-swapped
    /// `/BBox` and stood upright by a quarter-turn `/Matrix` — rather than
    /// drawn upright and spun.
    ///
    /// The difference is not cosmetic. §12.5.5 step (b) fits the transformed
    /// appearance box onto `/Rect` **anisotropically**, so spinning an
    /// already-drawn `w x h` appearance would present an `h x w` box to be
    /// squashed back into `w x h` — rotated *and* stretched. Swapping the
    /// authored box first makes that fit a 1:1 identity.
    ///
    /// # Why the appearance MUST be redrawn, and what happens when it can't
    ///
    /// Writing `/MK /R` alone is **not enough, and under PDF 2.0 it is a
    /// no-op.** PDF Association erratum #56 (closed, `ISO approved`; TWG
    /// 2021-07-08 *"OK to ignore MK for Widget"*) adds `MK` to §12.5.2's
    /// ignore-list: *"When rendering the appearance dictionary, a PDF reader
    /// shall ignore the values of the `C`, `IC`, `Border`, `BS`, `BE`, `CA`,
    /// `ca`, `H`, `DA`, `Q`, `DS`, `LE`, `LL`, `LLE`, **`MK`**, and `Sy`
    /// keys."* PDF 2.0 also makes `/AP` a `shall` on widgets and deprecates
    /// `/NeedAppearances`. So a conforming 2.0 reader shows a widget with a
    /// baked `/AP` **unrotated**, however `/R` reads.
    ///
    /// pdfcer can redraw a **text** or **choice** field's appearance, because
    /// it authored that kind of appearance in the first place. It cannot
    /// redraw a push button's caption artwork, a signature, or any stream a
    /// foreign producer baked — redrawing those would destroy work pdfcer did
    /// not do, which is the same line [`EditSession::resize_annotation`] holds.
    ///
    /// In that case `/MK /R` is still written — a processor that regenerates
    /// appearances will honour it — and
    /// [`WidgetRotation::appearance_stale`] carries a sentence saying, in as
    /// many words, that the declaration is set and the pixels did not change.
    /// **The rotation is not silently dropped and it is not silently
    /// pretended.**
    ///
    /// # Normalisation is pdfcer's rule, not the standard's
    ///
    /// The standard's entire constraint is *"a multiple of 90"* — unbounded,
    /// so `-90`, `270` and `450` are all conforming. This verb refuses a
    /// non-multiple and reduces what it writes into `[0, 360)`, and
    /// [`WidgetRotation::normalised`] reports when that changed the number, so
    /// a caller passing `-90` learns it stored `270`. The reader
    /// ([`crate::forms::Widget::rotation`]) deliberately does **not**
    /// normalise, so the model keeps agreeing with the file.
    ///
    /// # Rotating back to 0 removes the key
    ///
    /// `/R 0` is the default, so an explicit `0` is deleted rather than
    /// written, and `/MK` itself is removed if that empties it — the same
    /// shape [`Self::edit_widget`] uses for an emptied caption. A widget
    /// rotated and rotated back is byte-identical to one never rotated (R34),
    /// which is also what makes the undo test meaningful.
    ///
    /// # Errors
    ///
    /// - [`EditError::WidgetRotationNotQuarterTurn`] — not a multiple of 90.
    /// - [`EditError::FieldNotFound`] / [`EditError::WidgetIndexOutOfRange`].
    /// - The encryption and certification guards.
    ///
    /// Every refusal happens before any mutation (rule 4).
    pub fn rotate_widget(
        &mut self,
        fqn: &str,
        index: usize,
        degrees: i64,
    ) -> Result<WidgetRotation, EditError> {
        rotate_widget(self.session, fqn, index, degrees)
    }

    /// Translate one widget annotation's `/Rect` by `(dx, dy)` in default
    /// user space (§12.5.2).
    ///
    /// # Why a move needs no appearance regeneration, and a resize does
    ///
    /// §12.5.5's placement algorithm computes a matrix **A** that maps the
    /// transformed appearance box's lower-left and upper-right corners onto
    /// the corresponding corners of `/Rect`. **The scale factors are
    /// `Rect_extent / box_extent` per axis.** Translating `/Rect` leaves its
    /// extent unchanged, so both factors stay 1 and **A** degenerates to a
    /// pure translation — the existing artwork is carried to the new
    /// position at its original size, by the algorithm every conforming
    /// reader already runs.
    ///
    /// A **resize** is the opposite case and is deliberately not this
    /// method: changing the extent makes those factors ≠ 1, and §12.5.5's
    /// own table calls the aspect-ratio-mismatch result *"non-uniform
    /// (anisotropic) scale … stretched to fill `Rect` exactly … normative,
    /// not a bug."* A resized check box would get a distorted tick and a
    /// resized text field stretched glyphs. Resizing therefore has to
    /// **regenerate** through the shared generator (R92), which is a
    /// separate capability — see this method's `WIDGET RESIZE` note in
    /// `ROADMAP.md`.
    ///
    /// # A widget is not a field
    ///
    /// A field may own several widgets across several pages; this moves
    /// **one appearance**, leaving its siblings where they are. That is the
    /// same distinction [`Self::delete_widget`] draws against
    /// [`Self::delete_field`], and `index` is into
    /// [`forms::Field::widgets`] — the order `list-fields` prints, so the
    /// operator can see what they are choosing between before choosing.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldNotFound`] when nothing bears the name;
    /// [`EditError::WidgetIndexOutOfRange`] when the index does not name a
    /// widget; [`EditError::WidgetRectMissing`] when the widget has no
    /// usable `/Rect` to move (absent or malformed — §12.5.2 requires one,
    /// and inventing coordinates for a broken annotation would be
    /// fabricating geometry the file never had); plus the encryption and
    /// **strict** certification guards, for the same reason deletion takes
    /// them: moving a widget changes the form's structure, which is what a
    /// certification signature exists to freeze.
    pub fn move_widget(
        &mut self,
        fqn: &str,
        index: usize,
        dx: f64,
        dy: f64,
    ) -> Result<WidgetMove, EditError> {
        let (field, _) = self.session.deletion_preflight(fqn)?;
        let Some(widget) = field.widgets.get(index).cloned() else {
            return Err(EditError::WidgetIndexOutOfRange {
                name: fqn.to_owned(),
                index,
                widgets: field.widgets.len(),
            });
        };
        let Some(rect) = widget.rect else {
            return Err(EditError::WidgetRectMissing {
                name: fqn.to_owned(),
                index,
            });
        };

        let Some(Object::Dict(widget_dict)) = self.session.value(widget.id) else {
            return Err(EditError::NotADictionary {
                id: widget.id,
                key: "Rect",
            });
        };
        let mut updated = widget_dict.clone();
        let moved = page_tree::Rect::from_corners(
            rect.llx + dx,
            rect.lly + dy,
            rect.urx + dx,
            rect.ury + dy,
        );
        updated.insert(
            Name::from(b"Rect"),
            Object::Array(vec![
                Object::Real(moved.llx),
                Object::Real(moved.lly),
                Object::Real(moved.urx),
                Object::Real(moved.ury),
            ]),
        );

        self.session.commit(Command {
            kind: CommandKind::MoveWidget,
            objects: vec![ObjectWrite {
                id: widget.id,
                before: self.session.core.state.get(&widget.id).cloned(),
                after: Some(Object::Dict(updated)),
            }],
            removals: Vec::new(),
            trailer: None,
        });

        Ok(WidgetMove {
            from: rect,
            to: moved,
            siblings_left_behind: field.widgets.len().saturating_sub(1),
        })
    }
}

fn rotate_widget(
    this: &mut EditSession,
    fqn: &str,
    index: usize,
    degrees: i64,
) -> Result<WidgetRotation, EditError> {
    // The angle is checked FIRST, before the document is even consulted:
    // a bad argument is not a document problem, and refusing it here keeps
    // the "no mutation on refusal" promise trivially rather than by
    // inspection.
    if degrees % 90 != 0 {
        return Err(EditError::WidgetRotationNotQuarterTurn { degrees });
    }
    let quarter = degrees.rem_euclid(360);

    let (field, ()) = this.deletion_preflight(fqn)?;
    let Some(widget) = field.widgets.get(index).cloned() else {
        return Err(EditError::WidgetIndexOutOfRange {
            name: fqn.to_owned(),
            index,
            widgets: field.widgets.len(),
        });
    };
    this.refuse_if_turned(fqn, index, &widget, "rotate_widget")?;
    let was = widget.rotation;

    let Some(Object::Dict(dict)) = this.value(widget.id) else {
        return Err(EditError::NotADictionary {
            id: widget.id,
            key: "MK",
        });
    };
    let mut updated = dict.clone();

    // PRESERVED-AND-PATCHED, exactly as `edit_widget` does for `/CA`:
    // `/MK` also carries `/BC`, `/BG`, `/RC`, `/AC`, `/I`, `/RI`, `/IX`,
    // `/IF` and `/TP`, none of which pdfcer models, and writing a fresh
    // dictionary would silently delete an operator's border colour.
    let mut mk = this.deref_dict(updated.get(b"MK")).unwrap_or_default();
    if quarter == 0 {
        mk.remove(b"R");
    } else {
        mk.insert(Name::from(b"R"), Object::Integer(quarter));
    }
    if mk.is_empty() {
        updated.remove(b"MK");
    } else {
        updated.insert(Name::from(b"MK"), Object::Dict(mk));
    }

    let mut objects = vec![ObjectWrite {
        id: widget.id,
        before: this.core.state.get(&widget.id).cloned(),
        after: Some(Object::Dict(updated)),
    }];

    // The redraw, through the ONE regeneration path (R92). `pending`
    // carries the new angle for THIS widget only: `field.widgets` was
    // snapshotted before the `/MK` write above, so its `rotation` is
    // still the old one, and a field's other widgets keep their own.
    let mut appearance_stale = None;
    let mut layout = LayoutDisclosure::default();
    let redraw = this.regen_after_property_change(
        &EditSession::only_widget(&field, widget.id),
        field.flags,
        &mut objects,
        &PendingWidgetEdit {
            id: Some(widget.id),
            rotation: Some(quarter),
            ..PendingWidgetEdit::default()
        },
        // A rotation changes no /DA, so the field's own stays in force.
        None,
        &mut layout,
    )?;
    let appearance_regenerated = redraw == Redraw::Rebuilt;
    if redraw == Redraw::NotRebuilt {
        // THE SENTENCE USED TO ENUMERATE THE WRONG SET, IN BOTH
        // DIRECTIONS, AND `pdfcer-gui` BUILT AN INVENTORY OUT OF IT
        // (`G023`, `Pass 308.5`). It read:
        //
        //   ~~"the stream is a push button's caption artwork, a
        //     signature, or a form built elsewhere"~~
        //
        // A push button pdfcer DREW takes the regenerated path and never
        // sees this sentence — yet the sentence named it first. A foreign
        // CHECK BOX does reach it, and was told it was "a push button's
        // caption artwork". The consuming shell recorded "NO for
        // push-button caption artwork", which is wrong about check boxes
        // and radios in a way the code says plainly and the sentence hid.
        //
        // ⇒ *A refusal sentence is a disclosure, and a disclosure that
        // enumerates the wrong set is a defect in whoever believes it.*
        // The replacement names the PROPERTY that decides — whether the
        // artwork is pdfcer's own — rather than listing kinds, because the
        // list was what went stale and the property cannot.
        appearance_stale = Some(
            "pdfcer set this widget's /MK /R rotation but did NOT redraw its appearance -- \
             the existing stream is not artwork pdfcer recognises as its own (a signature, a \
             form built elsewhere, or a control whose /AP has since been edited by another \
             tool), and redrawing it would destroy work pdfcer did not do. A PDF 2.0 reader \
             ignores /MK when an appearance stream is present (erratum #56), so the field \
             will still LOOK upright there; a processor that regenerates appearances will \
             honour the rotation"
                .to_owned(),
        );
    }

    this.commit(Command {
        kind: CommandKind::RotateWidget { degrees: quarter },
        objects,
        removals: Vec::new(),
        trailer: None,
    });

    Ok(WidgetRotation {
        name: fqn.to_owned(),
        index,
        was,
        now: if quarter == 0 { None } else { Some(quarter) },
        normalised: quarter != degrees,
        appearance_regenerated,
        appearance_stale,
        siblings_untouched: field.widgets.len().saturating_sub(1),
        layout,
    })
}
