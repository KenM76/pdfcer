//! Creating, placing and deleting ce dimensions and groups on [`DimensionsMut`].

use super::DimensionsMut;
use crate::edit::*;

impl DimensionsMut<'_> {
    /// Author a dimension onto a page: a `/Line` `/IT /LineDimension`
    /// annotation with a baked `/AP` (leader + value label), placed on its
    /// group's optional-content layer (`/OC` → the group `/OCG`, allocated on
    /// first use and registered in `/OCProperties`), its scale mirrored into
    /// a portable `/Measure` dict, and the authoritative `/PieceInfo` sidecar
    /// updated — ALL additive, ALL one undo entry (decision 011 §2.4).
    ///
    /// Returns the created annotation's [`ObjId`] and the model's
    /// [`DimensionId`]. If `group` is unknown, the dimension joins the
    /// always-present default group (ui-spec §5.3).
    ///
    /// # Errors
    ///
    /// The same guards as [`EditSession::add_markup`]: encryption,
    /// enforced certification, page range, and hidden-object exposure.
    pub fn add_dimension(
        &mut self,
        page_index: usize,
        group: GroupId,
        kind: DimensionKind,
    ) -> Result<(ObjId, DimensionId), EditError> {
        add_dimension(self.session, page_index, group, kind)
    }

    /// Create a new named dimension group with `unit`'s default number
    /// format (Pass 12.M2). The group starts scale-never-set and visible;
    /// its OCG is allocated lazily on the first dimension. Returns the new
    /// [`GroupId`]. One undo entry.
    ///
    /// # Errors
    ///
    /// Encryption / enforced-certification guards, as the other dimension
    /// operations.
    pub fn add_dimension_group(&mut self, name: &str, unit: Unit) -> Result<GroupId, EditError> {
        self.add_dimension_group_with_format(name, unit.default_format())
    }

    /// **Place a ce dimension** — set where its line stands off and where its
    /// number sits along that line — as one undoable command (Pass 27.1).
    ///
    /// # This, not `move_dimension`, is what dragging a dimension does
    ///
    /// The operator asked for SolidWorks behaviour, and SolidWorks stores a
    /// dimension's placement as a POINT (its API takes one:
    /// `AddDimension2(x, y, z)`, "the text-placement point"). Dragging a
    /// dimension there never moves what it measures — the attachment points
    /// stay on the geometry and the extension lines stretch. Only where the
    /// dimension is DRAWN changes.
    ///
    /// So this writes two fields the value function does not read, which makes
    /// it **value-preserving by construction** rather than by care: no
    /// placement, however far it is dragged, can change the number. That is a
    /// stronger guarantee than [`crate::edit::DimensionsMut::move_dimension`] offers — that one
    /// translates the measured points too, and while a rigid motion preserves
    /// the distance, it does take the dimension off the feature it was
    /// measuring.
    ///
    /// Both are kept. Placement is the drag; translation is for moving a
    /// dimension bodily with the thing it annotates.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`]; [`EditError::AnnotationLocked`]
    /// when its annotation is locked (Table 165 bit 8); plus the encryption
    /// and enforced-certification guards.
    ///
    /// # What the two arguments mean per kind (`Pass 68.0`)
    ///
    /// | kind | `offset` | `text_along` |
    /// |---|---|---|
    /// | [`DimensionKind::Linear`] | standoff perpendicular to the axis, points | position along the dimension line from its midpoint, points |
    /// | [`DimensionKind::Angular`] | **arc radius** from the apex, points, clamped to [`MIN_DIMENSION_ARC_RADIUS`] | position along the arc from its midpoint, **degrees** |
    /// | [`DimensionKind::Circular`] | text distance past the rim, points; negative is inside, clamped at the centre (radius) or the opposite rim (diameter); non-finite resets it to the default | **leader angle**, degrees counter-clockwise from page +x, normalised to `[0, 360)`; non-finite keeps the current angle |
    pub fn place_dimension(
        &mut self,
        dimension: DimensionId,
        offset: f64,
        text_along: f64,
    ) -> Result<(), EditError> {
        place_dimension(self.session, dimension, offset, text_along)
    }

    /// **Delete a ce dimension**, as one undoable command (Pass 25.6).
    ///
    /// Removes three things together, because leaving any one of them is a
    /// different kind of wrong:
    ///
    /// 1. the reference from its page's `/Annots` — otherwise the page points
    ///    at an object that is gone;
    /// 2. the annotation dictionary and its `/AP` `/N` appearance stream —
    ///    the stream is authored for this dimension alone and referenced by
    ///    nothing else, so leaving it orphans a stream in every later save;
    /// 3. the record from the `/PieceInfo` sidecar — otherwise pdfcer keeps
    ///    believing in a dimension the file no longer contains, and the next
    ///    group-wide re-format would try to regenerate it.
    ///
    /// The group is left alone even when this was its last member. A group is
    /// a named container with a scale the operator calibrated; deleting it as
    /// a side effect of removing the last dimension would throw that
    /// calibration away silently, and re-measuring is not free.
    ///
    /// # Errors
    ///
    /// [`EditError::DimensionNotFound`] for an unknown id or one never wired
    /// into a document, plus the encryption and enforced-certification guards.
    /// Every refusal happens before any mutation (rule 4).
    pub fn delete_dimension(&mut self, dimension: DimensionId) -> Result<(), EditError> {
        delete_dimension(self.session, dimension)
    }
}

fn add_dimension(
    this: &mut EditSession,
    page_index: usize,
    group: GroupId,
    kind: DimensionKind,
) -> Result<(ObjId, DimensionId), EditError> {
    check_area_kind(&kind)?;
    check_centre_kind(&kind)?;
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;

    let slots = this.page_slots()?;
    let count = slots.len();
    let page_id = slots
        .get(page_index)
        .ok_or(EditError::PageOutOfRange {
            index: page_index,
            count,
        })?
        .id;
    let suppressed = this.core.base.suppressed_object_count();
    if suppressed > 0 {
        return Err(EditError::ObjectCreationWouldExposeHiddenObjects { count: suppressed });
    }

    this.check_dimension_sidecar()?;
    let mut model = this.read_dimension_model();

    // THE NAMED GROUP MUST EXIST (`Pass 178.1`), refused before
    // anything is written.
    //
    // `DimensionModel::add_dimension` FALLS BACK to the default group for
    // an unknown id -- reasonable in the pure model, where a record whose
    // `group` resolved to nothing would be an orphan every reader would
    // then have to handle. But it is a model invariant expressed as a
    // SILENT SUBSTITUTION, and this verb passed it through.
    //
    // Measured on the release binary before the fix, on a document whose
    // only group is `0`:
    //
    //   dimension-add --group 99 ...
    //     -> "dimension-add ... group=99 ... dim=1"   (exit 0)
    //     -> dimension-list: dim 1 group=0
    //
    // So the success line NAMED A GROUP THE DIMENSION DID NOT GO INTO.
    // And the group is the authority for scale, unit, precision and
    // standard, so the ce dimension was measured against a scale the
    // caller did not choose -- a wrong number on a drawing, from a
    // mistyped id, with a green exit code.
    //
    // Third instance of the shape `Pass 176.0` and `Pass 178.0` fixed: a
    // rule or policy living in the pure model, which has no channel to
    // refuse, wrapped by a verb that did not add one.
    //
    // Safe to refuse: the only other caller is `paste_objects`, which
    // passes a group it has just matched or created.
    if model.group(group).is_none() {
        return Err(EditError::DimensionGroupNotFound { id: group.0 });
    }

    // `.clone()` because `DimensionKind` stopped being `Copy` at
    // `Pass 107.0` (a perimeter carries a vertex list) and `kind` is
    // needed again below, by `author_dimension`.
    let dim_id = model.add_dimension(group, kind.clone())?;
    let gid = model
        .dimension(dim_id)
        .map_or(DEFAULT_GROUP_ID, |d| d.group);

    // Ensure the group has an OCG (allocate one on first use).
    let mut ocg_writes: Vec<ObjectWrite> = Vec::new();
    let ocg_id = match model.group(gid).and_then(|g| g.ocg) {
        Some(id) => id,
        None => {
            let id = ObjId::new(this.alloc_number()?, 0);
            let name = model
                .group(gid)
                .map_or_else(|| "Dimensions".to_owned(), |g| g.name.clone());
            ocg_writes.push(ObjectWrite {
                id,
                before: None,
                after: Some(build_ocg(&name)),
            });
            if let Some(g) = model.group_mut(gid) {
                g.ocg = Some(id);
            }
            id
        }
    };
    // The group is the authority for every display property — scale,
    // format, (Pass 27.2) drafting standard and (Pass 69.0) the appearance
    // defaults — so the style is derived from it in one step rather than
    // assembled field by field.
    //
    // A ce dimension being authored for the FIRST time carries no
    // overrides yet (they are set afterwards, against its id), so the group
    // tier is the whole answer here and `From<&Group>` is exact rather than
    // lossy. Regeneration is the path that must consult the record's own
    // overrides — see `regenerate_dimension_writes`.
    let style = model.group(gid).map_or_else(
        || {
            DimensionStyle::new(
                ScaleState::NeverSet,
                Unit::Millimeter.default_format(),
                DimStandard::default(),
            )
        },
        DimensionStyle::from,
    );
    let style = style.on_user_unit(this.page_user_unit(page_id));

    // Author the /Line + baked /AP from the geometry and the group style.
    let authored = author_dimension(&kind, style);
    let ap_id = ObjId::new(this.alloc_number()?, 0);
    let annot_id = ObjId::new(this.alloc_number()?, 0);

    let mut ap_dict = authored.ap_dict;
    ap_dict.insert(
        Name::from(b"Length"),
        Object::Integer(i64::try_from(authored.ap_content.len()).unwrap_or(i64::MAX)),
    );
    let ap_span = this.stage_bytes(&authored.ap_content);
    let ap_stream = Object::Stream(Stream {
        dict: ap_dict,
        data_span: ap_span,
    });

    let mut annot = authored.annot;
    let mut ap = Dict::new();
    ap.insert(Name::from(b"N"), Object::Reference(ap_id));
    annot.insert(Name::from(b"AP"), Object::Dict(ap));
    annot.insert(Name::from(b"P"), Object::Reference(page_id));
    annot.insert(
        Name::from(b"F"),
        Object::Integer(i64::from(AnnotFlags::PRINT)),
    );
    // The authored-layer /OC entry (§8.11.3.3) — pdfcer's render honours
    // it, and any OCG-aware reader toggles the dimension by its layer.
    annot.insert(Name::from(b"OC"), Object::Reference(ocg_id));

    // Record the wiring handles so a later scale change can regenerate.
    if let Some(d) = model.dimension_mut(dim_id) {
        d.annot = Some(annot_id);
        d.ap = Some(ap_id);
    }

    let catalog_write = this.catalog_dimension_write(&model)?;
    let mut annots_writes = this.annots_writes(page_id, annot_id, &slots)?;

    let mut objects = ocg_writes;
    objects.push(ObjectWrite {
        id: ap_id,
        before: None,
        after: Some(ap_stream),
    });
    objects.push(ObjectWrite {
        id: annot_id,
        before: None,
        after: Some(Object::Dict(annot)),
    });
    objects.push(catalog_write);
    objects.append(&mut annots_writes);

    this.commit(Command {
        kind: CommandKind::AddDimension,
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok((annot_id, dim_id))
}

fn delete_dimension(this: &mut EditSession, dimension: DimensionId) -> Result<(), EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;

    this.check_dimension_sidecar()?;
    let mut model = this.read_dimension_model();
    let record = model
        .dimension(dimension)
        .ok_or(EditError::DimensionNotFound { id: dimension.0 })?;
    let annot_id = record
        .annot
        .ok_or(EditError::DimensionNotFound { id: dimension.0 })?;
    // THE SIDECAR IS ATTACKER-WRITABLE (`Pass 191.1`). `/PieceInfo` is
    // ordinary PDF content under the catalog, and `check_dimension_sidecar`
    // compares a VERSION INTEGER and nothing else -- so `/Ap` and `/Annot`
    // arrive here as unvalidated object ids that a hostile file chose.
    //
    // `/Ap` is COLLATERAL, so it is filtered rather than refused: the ce
    // dimension is what the operator asked to delete, and a poisoned
    // sidecar must not make it permanently undeletable.
    let ap_id = record.ap.filter(|id| this.resolves_to_stream(*id));

    // The TARGET's structural guard. `annot_id` is sidecar-supplied too,
    // and the only thing downstream implicitly requires of it is a `/P`
    // reference (used to find the page) -- which a hostile file adds to the
    // catalog in one line. This verb has two routes, as
    // `delete_redaction_mark` does: `delete_annotation` guards before
    // routing here, while the GUI and the CLI call it directly.
    this.refuse_if_in_page_tree("the ce dimension", &[annot_id])?;

    // The page it lives on, from the annotation's own `/P` (§12.5.2) —
    // the sidecar deliberately does not duplicate the page, so `/P` is the
    // only honest source.
    let page_id = this
        .value(annot_id)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"P").and_then(Object::as_reference))
        .ok_or(EditError::DimensionNotFound { id: dimension.0 })?;

    let Some(Object::Dict(page_dict)) = this.value(page_id) else {
        return Err(EditError::NotADictionary {
            id: page_id,
            key: "Annots",
        });
    };
    let mut updated = page_dict.clone();
    let mut objects: Vec<ObjectWrite> = Vec::new();
    // Same helper, same two `/Annots` shapes, as redaction-mark removal:
    // `Some` when `/Annots` is an indirect array (patch that object, leave
    // the page dict alone), `None` when inline (already composed into
    // `updated`). Writing the page dict in the indirect case would be a
    // no-op write that inflates the dirty set.
    match this.remove_from_annots(&mut updated, &[annot_id])? {
        Some(shared) => objects.push(shared),
        None => objects.push(this.core.dict_write(page_id, updated)),
    }

    let detached = this.detach_for_delete(&mut model, dimension);
    model.remove_dimension(dimension);
    objects.push(this.catalog_dimension_write(&model)?);

    let mut removals: Vec<Removal> = Vec::new();
    for id in std::iter::once(annot_id).chain(ap_id) {
        if this.core.base.get(id).is_some() || this.core.state.contains_key(&id) {
            removals.push(Removal {
                id,
                was_deleted: this.core.deleted.contains(&id),
                is_deleted: true,
            });
        }
    }

    this.commit(Command {
        kind: CommandKind::DeleteDimension,
        objects,
        removals,
        trailer: None,
    });
    this.anchor_report = detached;
    Ok(())
}

fn place_dimension(
    this: &mut EditSession,
    dimension: DimensionId,
    offset: f64,
    text_along: f64,
) -> Result<(), EditError> {
    if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
        return Err(EditError::DocumentEncrypted);
    }
    this.check_certification()?;

    this.check_dimension_sidecar()?;
    let mut model = this.read_dimension_model();
    let record = model
        .dimension(dimension)
        .ok_or(EditError::DimensionNotFound { id: dimension.0 })?;
    this.refuse_locked_dimension(record.annot)?;
    // Every placeable kind carries the same two placement components, in
    // its own geometry's terms: a standoff perpendicular to what is being
    // measured, and a position for the text along it. Only the circular
    // kind has neither — a circle has no axis for a caption to run along,
    // and its label sits on the rim by construction.
    //
    // `Pass 107.0` added a third placeable kind, and it reads the pair in
    // PAGE axes rather than in a frame of its own: see
    // `DimensionKind::Perimeter::offset` for why a polyline is anchored on
    // its vertex centroid instead of on its longest segment.
    if record.kind.is_centre_geometry() {
        return Err(EditError::CentreGeometryHasNoLabel { id: dimension.0 });
    }
    let placed = match record.kind {
        DimensionKind::CentreLine { .. } | DimensionKind::CentreMark { .. } => record.kind.clone(),
        DimensionKind::Linear {
            a,
            b,
            constraint,
            extension_gap,
            ..
        } => DimensionKind::Linear {
            a,
            b,
            constraint,
            offset,
            text_along,
            extension_gap,
        },
        DimensionKind::Angular {
            apex, dir_a, dir_b, ..
        } => DimensionKind::Angular {
            apex,
            dir_a,
            dir_b,
            // The arc radius is the angular analogue of the standoff, and
            // it is a RADIUS: a negative one has no meaning, and a zero
            // one collapses the arc onto the vertex where it can neither
            // be read nor grabbed again. Clamped rather than refused —
            // dragging past the apex is an ordinary slip of the hand, not
            // a request that deserves an error.
            radius: offset.abs().max(MIN_DIMENSION_ARC_RADIUS),
            text_along,
        },
        // Geometry untouched: only the two placement scalars move, and
        // `measured_points` does not read them. So dragging a perimeter's
        // label cannot re-measure it, which is the identical structural
        // guarantee the linear arm gets, by the identical means.
        DimensionKind::Perimeter {
            ref points,
            closed,
            area,
            ..
        } => DimensionKind::Perimeter {
            points: points.clone(),
            closed,
            area,
            offset,
            text_along,
        },
        // Polar placement: `offset` is the text distance past the rim and
        // `text_along` the leader angle in degrees (`Pass 370.0`). The
        // stored distance is clamped the same way the baker clamps it, so
        // what the sidecar records is what is drawn.
        DimensionKind::Circular {
            fit,
            show_diameter,
            show_circle,
            leader_angle,
            centre_mark,
            ..
        } => {
            let floor = if show_diameter {
                -2.0 * fit.radius
            } else {
                -fit.radius
            };
            DimensionKind::Circular {
                fit,
                show_diameter,
                show_circle,
                leader_angle: if text_along.is_finite() {
                    text_along.rem_euclid(360.0)
                } else {
                    leader_angle
                },
                text_distance: offset.is_finite().then(|| offset.max(floor)),
                centre_mark,
            }
        }
    };
    if let Some(d) = model.dimension_mut(dimension) {
        d.kind = placed;
    }

    let mut objects = this.regenerate_dimension_writes(&model, &[dimension])?;
    objects.push(this.catalog_dimension_write(&model)?);
    this.commit(Command {
        kind: CommandKind::PlaceDimension,
        objects,
        removals: Vec::new(),
        trailer: None,
    });
    Ok(())
}
