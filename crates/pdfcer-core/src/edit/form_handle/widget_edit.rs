//! Editing a widget's appearance properties on [`FormsMut`].

use super::FormsMut;
use crate::edit::*;

impl FormsMut<'_> {
    /// Change one widget's **widget-scope** properties — geometry, border,
    /// visibility, caption (`Pass 134.0`).
    ///
    /// The field half is [`Self::edit_field`]. `index` is into
    /// [`forms::Field::widgets`], the order `list-fields` prints, so the
    /// operator can see what they are choosing between before choosing —
    /// the same addressing [`Self::delete_widget`] and [`Self::move_widget`]
    /// use.
    ///
    /// # WHY THIS EXISTS BESIDE `move_widget` RATHER THAN REPLACING IT
    ///
    /// [`Self::move_widget`] takes a **delta** and deliberately regenerates
    /// nothing: §12.5.5 step b derives its matrix **A** from the appearance
    /// box's corners and the `/Rect` corners, so a translation that does not
    /// change the extent makes **A** a pure translation and the baked artwork
    /// moves with it, exact and free.
    ///
    /// **A resize is a different operation wearing the same clothes.** The
    /// same algorithm SCALES the appearance into the new rectangle — so a
    /// text field dragged twice as wide would render its text twice as wide
    /// rather than gaining room for more text, and a comb field's cells would
    /// stretch instead of widening. That is not a bug in §12.5.5; it is what
    /// the clause is for, and it is the wrong answer for a form field.
    ///
    /// So this verb compares the EXTENT, not the corners: unchanged width and
    /// height take `move_widget`'s cheap exact path, and a changed extent
    /// rebuilds the appearance through the one §12.7.3.3 engine (R49).
    /// [`WidgetEditOutcome::resized`] reports which happened.
    ///
    /// # A widget is not a field, and the sibling count says so
    ///
    /// A field may own widgets on several pages — every radio group does, and
    /// so does any field placed twice. Changing this one's border leaves the
    /// others alone, which is correct (Acrobat's own scripting model makes
    /// border, background, position and visibility per-widget) and is exactly
    /// the partial result that reads as a bug later unless it is said out
    /// loud. [`WidgetEditOutcome::siblings_untouched`] is that disclosure.
    ///
    /// # Errors
    ///
    /// [`EditError::FieldNotFound`]; [`EditError::WidgetIndexOutOfRange`];
    /// [`EditError::WidgetRectMissing`] when a geometry edit is asked of a
    /// widget that has no usable `/Rect` to change (§12.5.2 requires one, and
    /// inventing coordinates for a broken annotation would be fabricating
    /// geometry the file never had); [`EditError::FieldRectDegenerate`] for a
    /// zero-or-negative-area rectangle; plus the encryption and **strict**
    /// certification guards.
    pub fn edit_widget(
        &mut self,
        fqn: &str,
        index: usize,
        edit: &WidgetEdit,
    ) -> Result<WidgetEditOutcome, EditError> {
        edit_widget(self.session, fqn, index, edit)
    }
}

fn edit_widget(
    this: &mut EditSession,
    fqn: &str,
    index: usize,
    edit: &WidgetEdit,
) -> Result<WidgetEditOutcome, EditError> {
    let (field, ()) = this.deletion_preflight(fqn)?;
    let Some(widget) = field.widgets.get(index).cloned() else {
        return Err(EditError::WidgetIndexOutOfRange {
            name: fqn.to_owned(),
            index,
            widgets: field.widgets.len(),
        });
    };

    // Geometry preflight, before anything is written.
    let (rect_before, rect_after, resized) = match edit.rect {
        None => (None, None, false),
        Some(target) => {
            let Some(current) = widget.rect else {
                return Err(EditError::WidgetRectMissing {
                    name: fqn.to_owned(),
                    index,
                });
            };
            let target =
                page_tree::Rect::from_corners(target.llx, target.lly, target.urx, target.ury);
            let (w, h) = (target.width(), target.height());
            if w <= 0.0 || h <= 0.0 {
                // The SAME refusal creation uses. A field resized to
                // nothing is exactly the field creation declines to
                // author: it exists, accepts a value, and can never be
                // seen or clicked.
                return Err(EditError::FieldRectDegenerate { w, h });
            }
            // THE EXTENT, not the corners. A pure translation keeps the
            // baked artwork exact; a changed extent would have §12.5.5
            // stretch it. Compared with a tolerance because these are
            // floats that have been through a text serialisation: an
            // operator dragging a box sideways must not be told it was
            // resized because the width came back 1e-13 different.
            let same_extent =
                (w - current.width()).abs() < 1e-6 && (h - current.height()).abs() < 1e-6;
            (Some(current), Some(target), !same_extent)
        }
    };
    if resized {
        this.refuse_if_turned(fqn, index, &widget, "a resize")?;
    }
    if let Some(Some(v)) = edit.opacity
        && !(v.is_finite() && (0.0..=1.0).contains(&v))
    {
        return Err(EditError::WidgetOpacityOutOfRange { value: v });
    }

    let Some(Object::Dict(widget_dict)) = this.value(widget.id) else {
        return Err(EditError::NotADictionary {
            id: widget.id,
            key: "Rect",
        });
    };
    let mut updated = widget_dict.clone();
    let opacity_disclosure = EditSession::write_widget_opacity(&mut updated, edit.opacity);
    if let Some(r) = rect_after {
        updated.insert(
            Name::from(b"Rect"),
            Object::Array(vec![
                Object::Real(r.llx),
                Object::Real(r.lly),
                Object::Real(r.urx),
                Object::Real(r.ury),
            ]),
        );
    }
    // PATCHED, not replaced: `/BS` may carry a `/D` dash pattern that
    // [`BorderSpec`] does not model, and rewriting the dictionary would
    // silently reset a custom dash to Table 166's `[3]`.
    if let Some(border) = edit.border {
        let mut bs = this.deref_dict(updated.get(b"BS")).unwrap_or_default();
        let fresh = border_dict(border, None);
        for key in [b"S", b"W"] {
            if let Some(v) = fresh.get(key) {
                bs.insert(Name::from(key), v.clone());
            }
        }
        updated.insert(Name::from(b"BS"), Object::Dict(bs));
    }
    if let Some(dash_edit) = &edit.border_dash {
        let mut bs = this.deref_dict(updated.get(b"BS")).unwrap_or_default();
        match dash_edit {
            StyleEdit::Set(dash) => {
                bs.insert(Name::from(b"D"), dash_array(dash));
            }
            StyleEdit::Clear => {
                bs.remove(b"D");
            }
        }
        updated.insert(Name::from(b"BS"), Object::Dict(bs));
    }

    // ---- the operator's three resize answers (`Pass 187.0`), applied
    // through the SAME reasoning `resize_annotation` documents at length.
    // The comments there are the argument; these are the two lines that
    // enact it for a widget.
    let scale = rect_before
        .zip(rect_after)
        .filter(|_| resized)
        .map(|(b, a)| (a.width() / b.width(), a.height() / b.height()));
    let mut stroke_width = None;
    let mut rect_differences_scaled = None;
    if let Some((sx, sy)) = scale {
        // `/RD` — four DISTANCES in Table 175's [left, top, right, bottom]
        // order, so they scale by the factor alone and are not mapped
        // about an anchor. A widget rarely carries one; the branch is
        // here so that the one that does behaves the way the identically
        // named option behaves on a markup annotation.
        let rd = updated.get(b"RD").map(|o| this.graph().resolve(o).clone());
        if let Some(Object::Array(items)) = rd
            && !items.is_empty()
        {
            if edit.resize.keep_rect_differences {
                rect_differences_scaled = Some(false);
            } else {
                let out: Vec<Object> = items
                    .iter()
                    .enumerate()
                    .map(|(i, o)| match o.as_number() {
                        Some(v) => Object::Real(v * if i % 2 == 0 { sx.abs() } else { sy.abs() }),
                        None => o.clone(),
                    })
                    .collect();
                updated.insert(Name::from(b"RD"), Object::Array(out));
                rect_differences_scaled = Some(true);
            }
        }

        // `/BS` `/W` — one scalar, so a non-uniform scale has no exact
        // answer and the area-preserving geometric mean is DISCLOSED
        // rather than picked silently. `edit.border` wins if both were
        // given: an explicit width is an instruction, a scale factor is a
        // policy.
        if edit.resize.scale_stroke_width && edit.border.is_none() {
            let uniform = (sx.abs() - sy.abs()).abs() < f64::EPSILON;
            let factor = if uniform {
                sx.abs()
            } else {
                (sx.abs() * sy.abs()).sqrt()
            };
            let before = annot_author::read_border_width(&this.graph(), &updated);
            let after = before * factor;
            let mut bs = match updated.get(b"BS").map(|o| this.graph().resolve(o).clone()) {
                Some(Object::Dict(d)) => d,
                _ => Dict::new(),
            };
            bs.insert(Name::from(b"W"), Object::Real(after));
            updated.insert(Name::from(b"BS"), Object::Dict(bs));
            stroke_width = Some((before, after));
        }
    }

    if let Some(visibility) = edit.visibility {
        // Only the visibility bits change; `Locked`, `ReadOnly`, `NoZoom`
        // and the rest are the widget's own and survive the edit.
        let old = match updated.get(b"F").map(|o| this.graph().resolve(o).clone()) {
            Some(Object::Integer(f)) => f,
            _ => 0,
        };
        updated.insert(Name::from(b"F"), Object::Integer(visibility.apply_to(old)));
    }
    // `/MK` is ONE dictionary of appearance characteristics (Table 189)
    // and this verb can now touch three of its entries. They are applied
    // in a single preserve-and-patch block rather than three, which is
    // the `R243` shape: three blocks each reading `/MK`, each deciding
    // independently whether the result is empty enough to remove, is
    // three chances to disagree about one dictionary — and the one that
    // ran last would win silently.
    //
    // PRESERVED-AND-PATCHED, not replaced: `/MK` also carries `/R` and
    // six entries pdfcer does not model (R43), and writing a fresh
    // dictionary would silently delete an operator's rotation or their
    // alternate caption.
    // The colours this command LEAVES the widget with: what the edit
    // states, else what the widget already carried. Computed here rather
    // than inside the `if` below because the regenerator needs it whether
    // or not `/MK` is being written at all — a resize must redraw in the
    // widget's existing colours, not in the builder's defaults.
    //
    // `Pass 308.3`: an edit that REMOVES a key resolves to `None`, which
    // is the widget stating nothing — so the builder falls back to its own
    // default and a push button gets its plate back. `map_or_else` rather
    // than `or`, because `MkColorEdit::Remove` must beat the widget's
    // stored colour instead of being absorbed by it.
    let chrome_after = annot_author::WidgetChrome::new(
        edit.background
            .map_or(widget.background, MkColorEdit::resolved),
        edit.border_color
            .map_or(widget.border_color, MkColorEdit::resolved),
    );
    // The `/BS` this command leaves, drawn by the redraw below: the edit's
    // border, else the widget's own, at the scaled width when the resize
    // scaled it.
    let border_after = match (edit.border.or(widget.border), stroke_width) {
        (border, Some((_, width))) => Some(BorderSpec {
            width,
            ..border.unwrap_or_default()
        }),
        (border, None) => border,
    };
    let chrome_after = match border_after {
        Some(border) => chrome_after.with_border(border),
        None => chrome_after,
    };
    // The `/D` survives a border edit (the `/BS` is patched, not
    // replaced), so a dashed border keeps drawing the widget's pattern
    // unless this edit sets or clears it.
    let dash_after = match &edit.border_dash {
        Some(StyleEdit::Set(dash)) => Some(dash.clone()),
        Some(StyleEdit::Clear) => None,
        None => this.border_dash_of(widget.id),
    };
    let chrome_after = match dash_after {
        Some(dash) => chrome_after.with_border_dash(dash),
        None => chrome_after,
    };
    let mut icon_objects = Vec::new();
    let mut staged_icon = None;
    if edit.caption.is_some()
        || edit.background.is_some()
        || edit.border_color.is_some()
        || edit.touches_button_icon()
    {
        let mut mk = this.deref_dict(updated.get(b"MK")).unwrap_or_default();
        if let Some(caption) = &edit.caption {
            if caption.is_empty() {
                mk.remove(b"CA");
            } else {
                mk.insert(
                    Name::from(b"CA"),
                    Object::String(encode_text_string(caption)),
                );
            }
        }
        // `MkColor::None` writes the EMPTY ARRAY -- Table 189's own
        // spelling of "no colour" -- and is deliberately not the same as
        // removing the key. `to_array` is the exact inverse of the
        // `from_array` the read model uses, so a value round-trips.
        //
        // `Pass 308.3`: `MkColorEdit::Remove` takes the key out instead,
        // which is the third state and the one that had no spelling.
        let apply = |mk: &mut Dict, key: &[u8], e: Option<MkColorEdit>| match e {
            Some(MkColorEdit::Set(c)) => {
                mk.insert(Name::from(key), c.to_array());
            }
            Some(MkColorEdit::Remove) => {
                mk.remove(key);
            }
            None => {}
        };
        apply(&mut mk, b"BG", edit.background);
        apply(&mut mk, b"BC", edit.border_color);
        if edit.touches_button_icon() {
            let caption_after = edit.caption.clone().unwrap_or_else(|| {
                widget
                    .caption
                    .as_deref()
                    .map(|b| decode_text_string(b).text)
                    .unwrap_or_default()
            });
            staged_icon = Some(this.apply_button_icon_edit(
                &field,
                &mut mk,
                edit,
                &caption_after,
                &mut icon_objects,
            )?);
        }
        if mk.is_empty() {
            updated.remove(b"MK");
        } else {
            updated.insert(Name::from(b"MK"), Object::Dict(mk));
        }
    }

    let mut objects = vec![ObjectWrite {
        id: widget.id,
        before: this.core.state.get(&widget.id).cloned(),
        after: Some(Object::Dict(updated)),
    }];
    objects.append(&mut icon_objects);

    // What this command has staged for this widget, so the one shared
    // regenerator draws at the NEW geometry rather than at the snapshot's.
    // See [`PendingWidgetEdit`].
    let pending = PendingWidgetEdit {
        id: Some(widget.id),
        rotation: None,
        rect: rect_after,
        caption: edit.caption.clone(),
        chrome: Some(chrome_after),
        replace_foreign: edit.replaces_foreign(),
        icon: staged_icon,
        list_selection: None,
        rich_value: None,
    };

    // THREE THINGS INVALIDATE THE BAKED APPEARANCE, and the third was
    // missing until `Pass 187.0`:
    //
    //   * a RESIZE — §12.5.5 would scale the old artwork into the new box;
    //   * a BORDER change — the border is drawn INTO the stream rather
    //     than synthesised from `/BS` at display time (R43: pdfcer paints
    //     the baked `/AP`, it does not reconstruct appearance from `/MK`);
    //   * a CAPTION change — a push button's caption is drawn into its
    //     plate by `build_push_button_appearance`. Writing `/MK` `/CA`
    //     alone changed the field list and left the button still reading
    //     its old word. Same class of silent staleness as the other two,
    //     and found by enumerating this verb's routes rather than by a
    //     report.
    //   * a BACKGROUND or BORDER-COLOUR change (`Pass 308.0`, request
    //     `G020`) — the fourth and fifth cases of the same class as the
    //     border and the caption, and they were missing for the whole of
    //     the time `with_background` and `with_border_color` have
    //     existed. `/MK` `/BG` is a record of what the artwork should
    //     look like, not an instruction a reader follows, so writing it
    //     and stopping changed the dictionary and nothing a person could
    //     see. Note that the two halves of this fix are inseparable:
    //     adding the flag here WITHOUT the builders reading the colour
    //     would be strictly worse than the defect, because the redraw
    //     would repaint in the hard-coded default and DISCARD what the
    //     operator chose.
    let mut appearance_stale = None;
    // Every button draws `/MK` `/CA`: a push button's label, a check
    // box's or radio button's mark. Table 189 defines it for buttons alone.
    let caption_drawn =
        field.button_kind.is_some() && field.field_type == Some(forms::FieldType::Button);
    let needs_regen = resized
        || edit.border.is_some()
        || edit.border_dash.is_some()
        || (edit.caption.is_some() && caption_drawn)
        || edit.background.is_some()
        || edit.border_color.is_some()
        || edit.touches_button_icon();
    let caption_not_drawn = || {
        edit.caption.as_ref().filter(|_| !caption_drawn).map(|_| {
            "pdfcer wrote this widget's /MK /CA caption but did NOT redraw its appearance -- \
             pdfcer draws a caption only on a button (a push button's label, a check box's \
             or radio button's mark), so the widget looks exactly as before; a processor \
             that regenerates appearances from /MK may show it"
                .to_owned()
        })
    };
    let mut layout = LayoutDisclosure::default();
    let mut foreign_appearance_replaced = false;
    let appearance_regenerated = if needs_regen {
        let redraw = this.regen_after_property_change(
            &EditSession::only_widget(&field, widget.id),
            field.flags,
            &mut objects,
            &pending,
            None,
            &mut layout,
        )?;
        if redraw == Redraw::Unchanged {
            appearance_stale = caption_not_drawn();
        }
        foreign_appearance_replaced = redraw == Redraw::Replaced;
        let done = matches!(redraw, Redraw::Rebuilt | Redraw::Replaced);
        if redraw == Redraw::NotRebuilt {
            // Nothing here is pdfcer's to rebuild: a signature field, or a
            // button carrying another producer's artwork. Whether that is
            // a refusal or a disclosure depends on whether the geometry
            // actually changed — see the helper.
            appearance_stale =
                EditSession::widget_appearance_not_rebuilt(&field, rect_before, rect_after, edit)?;
        }
        done
    } else {
        appearance_stale = caption_not_drawn();
        false
    };

    let siblings_untouched = field.widgets.len().saturating_sub(1);
    this.commit(Command {
        kind: CommandKind::EditWidget,
        objects,
        removals: Vec::new(),
        trailer: None,
    });

    Ok(WidgetEditOutcome {
        name: fqn.to_owned(),
        index,
        rect_before,
        rect_after,
        resized,
        // The three states, from the two facts that produce them. Built
        // here, once, so a caller never has to know that `false` plus
        // `None` is two different answers.
        appearance: match (appearance_regenerated, &appearance_stale) {
            (true, _) => AppearanceOutcome::Regenerated,
            (false, Some(why)) => AppearanceOutcome::RecordedNotPainted(why.clone()),
            (false, None) => AppearanceOutcome::NotNeeded,
        },
        appearance_regenerated,
        stroke_width,
        rect_differences_scaled,
        siblings_untouched,
        layout,
        appearance_stale,
        foreign_appearance_replaced,
        opacity_disclosure,
    })
}
