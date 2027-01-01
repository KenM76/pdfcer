//! Derived queries on a read [`Annotation`](super::Annotation).

use super::*;
use std::collections::BTreeSet;

impl Annotation {
    /// Whether the annotation's `/OC` hides it with the groups in `off`
    /// switched off (§8.11.3.3: "visible ... only if ... the group or
    /// membership dictionary indicates it shall be visible"). Reads
    /// [`Self::oc`] and [`Self::oc_in_place`]; `false` with neither. The
    /// §12.5.3 flags are separate.
    #[must_use]
    pub fn oc_hidden<G: ObjectGraph + ?Sized>(&self, graph: &G, off: &BTreeSet<ObjId>) -> bool {
        match (self.oc, &self.oc_in_place) {
            (Some(oc), _) => oc_is_hidden(graph, oc, off),
            (None, Some(d)) => oc_object_is_hidden(graph, &Object::Dict(d.clone()), off),
            (None, None) => false,
        }
    }

    /// The annotation's **rotation in degrees anticlockwise**, decomposed
    /// from [`Self::appearance_matrix`] (`Pass 155.2`).
    ///
    /// This is the convenience half of that field, and it is a method
    /// rather than a second field on purpose: two stored values that must
    /// agree about one matrix is the `R243` shape, and the agreement
    /// belongs in the single function both readers call.
    ///
    /// # What counts as an angle, and what is refused
    ///
    /// A matrix `[a b c d e f]` is a rotation by θ, optionally with a
    /// **uniform** scale *s* and any translation, exactly when
    /// `a = d = s·cos θ` and `b = −c = s·sin θ`. Anything else — a
    /// non-uniform scale, a shear, a mirror (negative determinant) — is
    /// **not an angle**, and this returns `None` rather than reporting the
    /// nearest one.
    ///
    /// That refusal is the point. An appearance that is skewed still *looks*
    /// turned, so a decomposition that answered "about 30°" would be a
    /// confident wrong number in a properties field the operator is about
    /// to type into — and typing into it would commit the invention. A
    /// caller that wants to show something anyway has the raw matrix and
    /// can say what it really is.
    ///
    /// # This is the EFFECTIVE angle, where the field is the RAW fact
    ///
    /// The two differ in one case and the difference is deliberate. An
    /// annotation that has an appearance stream but **no `/Matrix` key**
    /// reports `None` from [`Self::appearance_matrix`] — the file really did
    /// say nothing — but **`Some(0.0)` here**, because Table 95 gives an
    /// absent `/Matrix` the identity as its default and that is what
    /// `pdfcer-render` will actually paint with.
    ///
    /// Returning `None` there instead would be technically defensible and
    /// practically wrong: it would make an ordinary unrotated annotation —
    /// which is *most* of them, since nothing writes an identity `/Matrix`
    /// it does not need — indistinguishable from one pdfcer declined to
    /// describe, and a properties field would show a blank where the honest
    /// answer is `0°`. The split gives a caller both readings: the field
    /// says what the document contains, the method says what it means.
    ///
    /// # Returns
    ///
    /// `Some(θ)` in `(−180, 180]`, anticlockwise, `0.0` for the identity and
    /// for an absent `/Matrix` on a real appearance.
    ///
    /// `None` when there is **no normal appearance stream at all** (there is
    /// then no orientation to report — see [`Self::appearance`], which says
    /// why there is none), or when the matrix is present but is not a
    /// rotation with an optional uniform scale.
    #[must_use]
    pub fn appearance_rotation_degrees(&self) -> Option<f64> {
        match self.appearance_matrix {
            Some(m) => rotation_degrees(m),
            // Table 95's documented default, and what the renderer uses.
            None => matches!(self.appearance, Appearance::Normal { .. }).then_some(0.0),
        }
    }

    /// Whether this annotation is a form-field widget (`/Subtype`
    /// `Widget`, §12.5.6.19). A widget *is* an annotation first (R49);
    /// this is a census convenience — 87.8 % of organic annotations are
    /// widgets, so the count is a load-bearing demand signal.
    #[must_use]
    pub fn is_widget(&self) -> bool {
        self.subtype == b"Widget"
    }

    /// Whether this annotation is a `/RT /Group` **subordinate** — it has
    /// an `/IRT` target and that link is a grouping link, not a reply link
    /// (§12.5.6.2).
    ///
    /// The distinction matters to anything that removes or moves the
    /// primary: a subordinate's own `Contents`/`T`/`M`/`C`/`Popup`/
    /// `CreationDate`/`Subj`/`Open` *"shall be ignored"* in favour of the
    /// primary's, so losing the primary costs a subordinate its readable
    /// identity in a way losing a reply's target does not.
    ///
    /// Note the `&&`: an `/RT /Group` with **no** `/IRT` is not a
    /// subordinate of anything. Table 170 makes `/RT` meaningful only
    /// alongside `/IRT`, so the pair is checked, never `/RT` alone.
    #[must_use]
    pub fn is_group_subordinate(&self) -> bool {
        self.in_reply_to.is_some() && self.effective_reply_type() == Some(ReplyType::Group)
    }

    /// [`Self::reply_type`] with Table 170's **default value `R`** applied
    /// when the key is absent but `/IRT` is present.
    ///
    /// Returns `None` only when there is no `/IRT` at all — because `/RT`
    /// is meaningful only alongside `/IRT`, so "what relationship is this"
    /// has no answer for an annotation that is in reply to nothing.
    ///
    /// This exists so callers stop re-deriving the default. Table 170's
    /// defaults are permissive (§12.8.2.2's `/P` is the same trap), and a
    /// call site that treats an absent `/RT` as "not a reply" is wrong in
    /// the ordinary case: the ordinary case is a threaded comment that
    /// simply relies on the default.
    #[must_use]
    pub fn effective_reply_type(&self) -> Option<ReplyType> {
        self.in_reply_to?;
        Some(self.reply_type.clone().unwrap_or(ReplyType::Reply))
    }

    /// A stable, human/diagnostic label for the subtype: the `/Subtype`
    /// name bytes decoded lossily, or `"(no Subtype)"` when absent. Used
    /// as the by-subtype key of the `annotations_without_ap` counter, so
    /// it must be deterministic (it is — a pure function of the bytes).
    #[must_use]
    pub fn subtype_label(&self) -> String {
        if self.subtype.is_empty() {
            "(no Subtype)".to_owned()
        } else {
            String::from_utf8_lossy(&self.subtype).into_owned()
        }
    }

    /// Where this annotation goes when it is activated — the fully
    /// resolved [`Destination`] behind its `/Dest` or `/A` (§12.5.6.5
    /// Table 173 for a `/Link`; Table 188's `/A` for a `/Widget`).
    ///
    /// ## Why this is not a field on [`Annotation`]
    ///
    /// [`Self::action_type`] carries the action's `/S` name and nothing
    /// else, deliberately — that is the whole disclosure a *listing*
    /// needs, and it costs nothing to read. Resolving where the action
    /// *points* is a different and far more expensive question: it needs
    /// the page-object map and both named-destination namespaces, each
    /// **O(document)** to build. Putting it in the model would make
    /// every [`page_annotations`] call on every page pay for a walk that
    /// almost no caller wants.
    ///
    /// So the cost is moved to a [`DestinationReader`] the caller builds
    /// **once per document** and hands in here. See that type for why it
    /// is a snapshot and when it must be rebuilt.
    ///
    /// ## It needs [`Self::id`], and one shape of file has none
    ///
    /// This re-reads the annotation's dictionary through `graph`, which
    /// requires the annotation to have been reached by an **indirect
    /// reference** from `/Annots`. Table 164's dictionaries are indirect
    /// objects, so that is the case in every well-formed file — but a
    /// dictionary written *directly* into the `/Annots` array is
    /// tolerated by [`page_annotations`] and arrives here with
    /// [`Self::id`] `None`, and this returns `None` for it.
    ///
    /// **That is a `None` meaning "could not read", sitting in the same
    /// slot as a `None` meaning "carries no destination".** The two are
    /// not distinguishable through this method, which is precisely why
    /// [`page_link_destinations`] exists: it walks `/Annots` and resolves
    /// each dictionary in place, never consulting `id`, and reports the
    /// unresolvable ones in
    /// [`PageLinks::links_without_destination`] rather than dropping
    /// them. Prefer it for anything that must be complete; use this one
    /// for the single annotation an operator just clicked, where the
    /// annotation demonstrably came from a real object.
    ///
    /// # Returns
    ///
    /// See [`DestinationReader::destination`] for the full variant list
    /// and what a viewer should do with each. In short: only
    /// [`Destination::Page`] is directly navigable; the other four are
    /// disclosures, not jumps, and must not be collapsed into "no link".
    #[must_use]
    pub fn destination<G: ObjectGraph + ?Sized>(
        &self,
        graph: &G,
        reader: &DestinationReader,
    ) -> Option<Destination> {
        let dict = graph.resolved(self.id?);
        reader.destination(graph, dict.as_dict()?)
    }
}
