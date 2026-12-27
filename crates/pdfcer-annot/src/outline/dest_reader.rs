//! Destination resolution through names, `/Dests` and `/D` wrappers.

use super::*;

/// A reusable resolver that turns **any** destination *carrier*
/// dictionary into a fully resolved [`Destination`].
///
/// ## What a "carrier" is, and why one type covers three of them
///
/// A destination is never written on its own. It is written *on*
/// something, and ISO 32000-1 gives that something exactly two keys:
///
/// - **`/Dest`** — a destination value directly (§12.3.2.2 array,
///   §12.3.2.3 name or byte string), and
/// - **`/A`** — an action dictionary (§12.6) which, *if* its `/S` is
///   `/GoTo` or `/GoToR`, carries a destination in its own `/D`.
///
/// Three unrelated-looking objects carry that identical pair:
///
/// | Carrier | Clause | Table (1.7) |
/// |---|---|---|
/// | Outline item (a bookmark) | §12.3.3 | 153 |
/// | **`/Link` annotation** | **§12.5.6.5** | **173** |
/// | `/Widget` annotation (a pushbutton) | §12.5.6.19 | 188 (`/A`) |
///
/// Table 173 is explicit that a link's `/Dest` *"shall not be present if
/// an `A` entry is present"*, which is the same mutual exclusion Table
/// 153 states for a bookmark — so the precedence rule, the malformed
/// both-present case, the name-tree walk, the `<< /D … >>` wrapper
/// tolerance and the `/GoToR` refusal are **the same rules on all
/// three**. One resolver is therefore not a convenience; two would be a
/// drift hazard of exactly the kind this module's header warns about
/// between itself and `crate::pageops::references`.
///
/// ## Why this exists as a type rather than a free function
///
/// Resolving a destination needs two document-wide tables:
///
/// 1. the page-object → 0-based-index map, from
///    [`pdfcer_model::page_tree::page_slots`], and
/// 2. both §12.3.2.3 named-destination namespaces, flattened.
///
/// Both are **O(document)** to build and neither depends on the carrier.
/// A free `link_destination(graph, annot)` would rebuild both on every
/// call, so a page of 200 links would walk the page tree 200 times. The
/// type makes the cost explicit and paid once. Build it when a document
/// is opened; keep it as long as the document is unmodified.
///
/// **It is a snapshot.** It reads the catalog at construction, so a
/// reader built before an edit that adds a named destination, deletes a
/// page, or reorders the page tree will resolve against the *old*
/// structure. Rebuild after any structural edit — this is why it is not
/// cached inside `EditSession`.
///
/// ## Resolved, never raw
///
/// [`Self::destination`] hands back a [`Destination`], not an
/// [`Object`]. That is deliberate and is the whole point of the type: a
/// `/Dest` may be an array, a name into the PDF 1.1 `/Dests` dictionary,
/// or a byte string into the PDF 1.2 `/Names → /Dests` name tree, and a
/// `/GoTo` action's `/D` is the same three-way again. Handing a consumer
/// the unresolved object would put the name-tree walk — with its
/// collision rule, its cycle guard and its `MAX_DEST_HOPS` bound — into
/// every consumer that wanted to follow a link, and those copies would
/// diverge from this one.
///
/// # Examples
///
/// ```no_run
/// use pdfcer_annot::annot::page_annotations;
/// use pdfcer_model::document::Document;
/// use pdfcer_annot::outline::{Destination, DestinationReader};
/// use pdfcer_model::page_tree::pages;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let doc = Document::load(std::path::Path::new("input.pdf"))?;
/// // Built ONCE for the document, not once per link.
/// let reader = DestinationReader::new(&doc);
///
/// for page in pages(&doc)? {
///     for annot in page_annotations(&doc, page.id) {
///         if annot.subtype != b"Link" {
///             continue;
///         }
///         match annot.destination(&doc, &reader) {
///             Some(Destination::Page { page_index, view }) => {
///                 println!("link at {:?} goes to page {} as {view:?}", annot.rect, page_index + 1);
///             }
///             Some(other) => println!("link is not a local page jump: {other:?}"),
///             None => println!("link carries no destination at all"),
///         }
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct DestinationReader {
    /// Page object id to 0-based document-order index. Empty when the
    /// page tree could not be walked; see [`Self::page_tree_error`].
    page_index: HashMap<ObjId, usize>,
    /// Both catalog named-destination namespaces, pre-flattened.
    named: NamedDestinations,
    /// Why [`Self::page_index`] is empty, when it is empty because the
    /// walk failed rather than because the document has no pages.
    page_tree_error: Option<PageTreeError>,
}

impl DestinationReader {
    /// Build a reader for `graph`'s catalog.
    ///
    /// Infallible by design, exactly as [`read_outline`] is. A document
    /// whose page tree is damaged still has readable links — they simply
    /// resolve to [`Destination::UnmappedPage`] instead of
    /// [`Destination::Page`], and [`Self::page_tree_error`] says why.
    /// Returning a `Result` here would force every caller to choose
    /// between refusing to show links at all and unwrapping, and the
    /// first is worse for the operator than a link that reports it
    /// cannot find its page.
    ///
    /// [`page_slots`] is used rather than [`pdfcer_model::page_tree::pages`]
    /// for the same reason [`read_outline`] gives: `pages` also resolves
    /// `/Resources` and `/MediaBox` and fails the whole walk for a page
    /// missing either, and a link should still know which page it points
    /// at when that page has no `/MediaBox`.
    #[must_use]
    pub fn new<G: ObjectGraph + ?Sized>(graph: &G) -> Self {
        let (page_index, page_tree_error) = match page_slots(graph) {
            Ok(slots) => (
                slots
                    .iter()
                    .enumerate()
                    .map(|(index, slot)| (slot.id, index))
                    .collect(),
                None,
            ),
            Err(error) => (HashMap::new(), Some(error)),
        };
        Self {
            page_index,
            named: NamedDestinations::new(graph),
            page_tree_error,
        }
    }

    /// Why the page-object map is empty, when the page-tree walk failed.
    ///
    /// `None` is the ordinary case. `Some` means **every**
    /// [`Destination`] this reader produces from an explicit array will
    /// be [`Destination::UnmappedPage`] regardless of whether the target
    /// page exists — the reader could not build the map to check
    /// against. A consumer that reports "this link is broken" without
    /// checking this would blame the document for the reader's own
    /// failure, which is the exact instrument-blindness this project
    /// keeps finding.
    #[must_use]
    pub fn page_tree_error(&self) -> Option<&PageTreeError> {
        self.page_tree_error.as_ref()
    }

    /// How many named destinations the document defines, across **both**
    /// §12.3.2.3 namespaces after collision merging.
    ///
    /// `0` with links present is a useful signal: every by-name link in
    /// the document will resolve to [`Destination::Named`], which usually
    /// means the `/Names` tree was lost by a producer or a page-range
    /// extraction.
    #[must_use]
    pub fn named_destination_count(&self) -> usize {
        self.named.len()
    }

    /// Every named destination the document defines, across **both**
    /// §12.3.2.3 namespaces after the collision merging the resolver
    /// applies (the name tree wins a key both define), sorted byte-wise by
    /// name. There are [`Self::named_destination_count`] entries.
    ///
    /// Each name is resolved as a link naming it would be, so a name whose
    /// value is another name is followed. The destination is `None` when
    /// the defined value is nothing a destination can be (a number, a
    /// dangling reference); such a name is still listed, because the file
    /// defines it and `LinkTarget::Named` accepts it.
    #[must_use]
    pub fn named_destinations<G: ObjectGraph + ?Sized>(
        &self,
        graph: &G,
    ) -> Vec<(Vec<u8>, Option<Destination>)> {
        let mut names: Vec<&Vec<u8>> = self.named.map.keys().collect();
        names.sort();
        names
            .into_iter()
            .map(|name| {
                let mut context = self.context();
                let value = Object::String(name.clone());
                let resolved = resolve_destination_value(graph, &value, &mut context);
                (name.clone(), resolved)
            })
            .collect()
    }

    /// The destination `name` names, resolved exactly as
    /// [`Self::named_destinations`] resolves its entry for it: the name tree
    /// wins a key both §12.3.2.3 namespaces define, and a value that is
    /// another name is followed. For a target known only by name, such as a
    /// `/GoToR` action's `/D` string resolved in the file it opens
    /// (§12.6.4.3).
    ///
    /// `None` when neither namespace defines `name`, or when its value is
    /// nothing a destination can be (a number, a dangling reference).
    #[must_use]
    pub fn named<G: ObjectGraph + ?Sized>(&self, graph: &G, name: &[u8]) -> Option<Destination> {
        if !self.named.map.contains_key(name) {
            return None;
        }
        let value = Object::String(name.to_vec());
        resolve_destination_value(graph, &value, &mut self.context())
    }

    /// A fresh single-read context over this reader's maps.
    ///
    /// The budget and visited set are inert for a destination read: they
    /// bound the outline's sibling/child traversal, which a destination
    /// read does not perform. They get their ordinary values rather than
    /// zero, so a future change that consults them is bounded instead of
    /// refusing every read.
    fn context(&self) -> ReadContext<'_> {
        ReadContext {
            budget: MAX_OUTLINE_ITEMS,
            visited: HashSet::new(),
            page_index: &self.page_index,
            named: &self.named,
            diagnostics: OutlineDiagnostics {
                page_tree_error: self.page_tree_error.clone(),
                named_destinations_defined: self.named.len(),
                ..OutlineDiagnostics::default()
            },
        }
    }

    /// Resolve the destination carried by `carrier`, if it carries one.
    ///
    /// `carrier` is the *dictionary of the thing that was clicked* — a
    /// `/Link` annotation, a `/Widget`, or an outline item. It is read
    /// for `/Dest` first and `/A` second, per Table 153 and Table 173's
    /// identical precedence.
    ///
    /// # Returns
    ///
    /// - `None` — the carrier has **neither** `/Dest` nor `/A`. For a
    ///   `/Link` that is a malformed annotation (Table 173 requires one
    ///   of them for the annotation to do anything); for a `/Widget` it
    ///   is entirely ordinary — most widgets are not buttons.
    /// - `Some(`[`Destination::Page`]`)` — a page in **this** document,
    ///   with the Table 151 view to establish on arrival. The only
    ///   variant a viewer can navigate directly.
    /// - `Some(`[`Destination::UnmappedPage`]`)` — the destination named
    ///   an object that is not a page in this document's tree. A link
    ///   left behind by a page delete looks exactly like this.
    /// - `Some(`[`Destination::Named`]`)` — a name neither namespace
    ///   defines.
    /// - `Some(`[`Destination::Remote`]`)` — `/GoToR`, a page of another
    ///   file. **Never resolved against this document's names**, by
    ///   design; see `read_remote`.
    /// - `Some(`[`Destination::NonNavigation`]`)` — an action that is not
    ///   a page jump: `/URI`, `/Launch`, `/JavaScript`, `/SubmitForm`,
    ///   `/Named`, `/GoToE`, anything else. **Recognised and disclosed,
    ///   never executed.**
    ///
    /// The last four are the reason this returns the enum rather than an
    /// `Option<usize>` page index: a viewer that collapses them into
    /// "no link here" tells the operator nothing, and a viewer that
    /// collapses them into a page jump lies.
    ///
    /// Diagnostics accumulated during the read are discarded. Use
    /// [`Self::destination_with_diagnostics`] to keep them.
    #[must_use]
    pub fn destination<G: ObjectGraph + ?Sized>(
        &self,
        graph: &G,
        carrier: &Dict,
    ) -> Option<Destination> {
        self.destination_with_diagnostics(graph, carrier).0
    }

    /// [`Self::destination`], keeping the diagnostics the read produced.
    ///
    /// Only the destination-related counters can be non-zero — this does
    /// no tree traversal, so `items`, `max_depth`, `cycles_broken` and
    /// the title counters are always at their defaults. What can fire is
    /// [`OutlineDiagnostics::dest_and_action_both_present`] (Table 173
    /// forbids it and pdfcer takes `/Dest`),
    /// [`OutlineDiagnostics::unmapped_pages`],
    /// [`OutlineDiagnostics::unresolved_names`],
    /// [`OutlineDiagnostics::cross_namespace_resolutions`],
    /// [`OutlineDiagnostics::unknown_views`],
    /// [`OutlineDiagnostics::malformed_views`] and
    /// [`OutlineDiagnostics::unreadable_actions`].
    ///
    /// `page_tree_error` and `named_destinations_defined` are copied in
    /// from the reader rather than measured per call, so they report the
    /// document, not this carrier.
    #[must_use]
    pub fn destination_with_diagnostics<G: ObjectGraph + ?Sized>(
        &self,
        graph: &G,
        carrier: &Dict,
    ) -> (Option<Destination>, OutlineDiagnostics) {
        let mut context = self.context();
        let resolved = resolve_item_destination(graph, carrier, &mut context);
        (resolved, context.diagnostics)
    }
}

// ---------------------------------------------------------------------
// Traversal
// ---------------------------------------------------------------------

/// Resolve a **same-document** destination value (§12.3.2) — any of its
/// four shapes — to a [`Destination`].
///
/// Returns `None` only when the value is nothing a destination can be
/// (a number, a boolean, `null`, a dangling reference). Every other
/// outcome, including complete failure to reach a page, is a `Some` with
/// a variant that says what went wrong — brief requirements (1) and (2).
///
/// The loop is bounded by [`MAX_DEST_HOPS`] because §12.3.2.3 does not
/// forbid a named destination whose value is another name, and a
/// two-name cycle is as easy to author as a `/Next` cycle.
pub(super) fn resolve_destination_value<G: ObjectGraph + ?Sized>(
    graph: &G,
    dest: &Object,
    context: &mut ReadContext<'_>,
) -> Option<Destination> {
    // Owned, because a hop through the named-destination map lands on a
    // value the map owns and a borrow would tie the loop's lifetime to
    // the first iteration.
    let mut current = graph.resolve(dest).clone();
    // Names already followed, so `/A -> /B -> /A` terminates at the
    // cycle rather than at the hop budget. Almost always empty.
    let mut seen: Vec<Vec<u8>> = Vec::new();

    for _ in 0..MAX_DEST_HOPS {
        match current {
            // Shape 1: the explicit array. §12.3.2.2 requires element 0
            // to be an indirect reference to a page object.
            Object::Array(ref items) => return Some(explicit_destination(graph, items, context)),
            // Shapes 3 and 4: a NAME object keys the PDF 1.1 `/Dests`
            // dictionary; a STRING keys the PDF 1.2 `/Names -> /Dests`
            // tree. §12.3.2.3 offers that type as its only discriminator
            // and states no fallback, so pdfcer searches both and
            // discloses when the type pointed the other way — spec
            // ambiguity `DEST-A1`. See `NamedDestinations::new`.
            Object::Name(ref name) => {
                let key = name.as_bytes().to_vec();
                current = match next_named(context, &key, Namespace::LegacyDict, &mut seen) {
                    Step::Value(value) => value,
                    Step::Unresolved => {
                        context.diagnostics.unresolved_names += 1;
                        return Some(Destination::Named { name: key });
                    }
                };
            }
            Object::String(ref bytes) => {
                let key = bytes.clone();
                current = match next_named(context, &key, Namespace::NameTree, &mut seen) {
                    Step::Value(value) => value,
                    Step::Unresolved => {
                        context.diagnostics.unresolved_names += 1;
                        return Some(Destination::Named { name: key });
                    }
                };
            }
            // §12.3.2.3: a named destination's VALUE may be a dictionary
            // rather than the array itself. NOTE 2 gives that wrapper
            // two forms — a `/D` holding the destination array, or a
            // go-to **action** — and both are followed here.
            //
            // Note this is the value's shape, not `/Dest`'s: Table 153
            // types an outline item's `/Dest` as "name, byte string, or
            // array", so a dictionary written directly there is
            // malformed. Following it anyway is deliberate tolerance,
            // costs nothing, and matches the rest of the crate.
            Object::Dict(ref dict) => current = unwrap_destination_dict(graph, dict)?,
            _ => return None,
        }
    }
    None
}

/// Shape 1 (§12.3.2.2): an explicit destination array, element 0 a page reference.
fn explicit_destination<G: ObjectGraph + ?Sized>(
    graph: &G,
    items: &[Object],
    context: &mut ReadContext<'_>,
) -> Destination {
    let view = read_view(graph, items, context);
    let page = items.first().and_then(Object::as_reference);
    match page.and_then(|id| context.page_index.get(&id)) {
        Some(&page_index) => Destination::Page { page_index, view },
        None => {
            context.diagnostics.unmapped_pages += 1;
            Destination::UnmappedPage { page, view }
        }
    }
}

/// The value inside a §12.3.2.3 destination dictionary: its `/D`, or a go-to
/// action's `/D`; `None` for anything else.
fn unwrap_destination_dict<G: ObjectGraph + ?Sized>(graph: &G, dict: &Dict) -> Option<Object> {
    match dict.get(b"D") {
        Some(inner) => Some(graph.resolve(inner).clone()),
        None => {
            let action = graph.resolve(dict.get(b"A")?).as_dict()?;
            let is_goto = action
                .get(b"S")
                .map(|value| graph.resolve(value))
                .and_then(Object::as_name)
                .map(Name::as_bytes)
                .is_some_and(|subtype| subtype == b"GoTo");
            if !is_goto {
                return None;
            }
            Some(graph.resolve(action.get(b"D")?).clone())
        }
    }
}

/// One step of the named-destination walk.
pub(super) enum Step {
    /// The name resolved; here is what it resolved to.
    Value(Object),
    /// Neither namespace defines it, or following it would loop.
    Unresolved,
}

/// Look up one destination name, refusing to revisit one already
/// followed, and disclosing a namespace mismatch.
///
/// `expected` is the namespace the *reference's type* pointed at — the
/// only discriminator §12.3.2.3 provides. Resolving in the other one
/// still succeeds (pdfcer is lenient here so that files other readers
/// open do not break), but it increments
/// [`OutlineDiagnostics::cross_namespace_resolutions`] so the leniency
/// is visible rather than assumed. Spec ambiguity `DEST-A1`.
///
/// The `seen` list is a `Vec` rather than a `HashSet` on purpose: it is
/// empty for every destination in every well-formed document and holds
/// one entry for almost every remaining one, so a linear scan over at
/// most [`MAX_DEST_HOPS`] entries beats hashing a byte string.
pub(super) fn next_named(
    context: &mut ReadContext<'_>,
    key: &[u8],
    expected: Namespace,
    seen: &mut Vec<Vec<u8>>,
) -> Step {
    if seen.iter().any(|previous| previous == key) {
        return Step::Unresolved;
    }
    seen.push(key.to_vec());
    match context.named.lookup(key) {
        Some((value, found)) => {
            if *found != expected {
                context.diagnostics.cross_namespace_resolutions += 1;
            }
            Step::Value(value.clone())
        }
        None => Step::Unresolved,
    }
}

/// Read the fit style and parameters from a destination array
/// (§12.3.2, Table 151).
///
/// Element 0 is the page (handled by the caller, which needs it in a
/// different form for the local and remote cases); element 1 is the fit
/// name; elements 2 onward are its parameters, **positional**.
///
/// A `null` parameter and a *missing* parameter both become `None`, and
/// that conflation is deliberate: §12.3.2 gives `null` the meaning
/// "retain the current value" for `/XYZ`, and a viewer handed a short
/// `/XYZ` array has no better option than the same behaviour. For the
/// styles whose parameters are required, `None` is malformation and is
/// counted — the difference between the two readings is recorded in
/// [`OutlineDiagnostics::malformed_views`] rather than in the value.
pub(super) fn read_view<G: ObjectGraph + ?Sized>(
    graph: &G,
    items: &[Object],
    context: &mut ReadContext<'_>,
) -> DestView {
    /// Positional parameter `index` (0-based *after* the fit name), as a
    /// number, or `None` for absent / `null` / non-numeric.
    fn param<G: ObjectGraph + ?Sized>(graph: &G, items: &[Object], index: usize) -> Option<f64> {
        graph.resolve(items.get(index + 2)?).as_number()
    }

    let Some(fit) = items
        .get(1)
        .map(|value| graph.resolve(value))
        .and_then(Object::as_name)
    else {
        context.diagnostics.malformed_views += 1;
        return DestView::Absent;
    };

    let mut required_missing = 0usize;
    /// Count a required parameter that was absent, so the caller can
    /// report the array as malformed without duplicating the test.
    macro_rules! required {
        ($value:expr) => {{
            let value = $value;
            if value.is_none() {
                required_missing += 1;
            }
            value
        }};
    }

    let view = match fit.as_bytes() {
        // `/XYZ`'s three parameters are the ONLY ones the spec gives a
        // null meaning to, so they are read without the `required!`
        // wrapper — an absent one is a documented state, not damage.
        b"XYZ" => DestView::Xyz {
            left: param(graph, items, 0),
            top: param(graph, items, 1),
            zoom: param(graph, items, 2),
        },
        b"Fit" => DestView::Fit,
        b"FitH" => DestView::FitH {
            top: required!(param(graph, items, 0)),
        },
        b"FitV" => DestView::FitV {
            left: required!(param(graph, items, 0)),
        },
        b"FitR" => DestView::FitR {
            left: required!(param(graph, items, 0)),
            bottom: required!(param(graph, items, 1)),
            right: required!(param(graph, items, 2)),
            top: required!(param(graph, items, 3)),
        },
        b"FitB" => DestView::FitB,
        b"FitBH" => DestView::FitBH {
            top: required!(param(graph, items, 0)),
        },
        b"FitBV" => DestView::FitBV {
            left: required!(param(graph, items, 0)),
        },
        _ => {
            context.diagnostics.unknown_views += 1;
            DestView::Unknown { fit: fit.clone() }
        }
    };

    if required_missing > 0 {
        context.diagnostics.malformed_views += 1;
    }
    view
}

// ---------------------------------------------------------------------
// Named destinations (§12.3.2.3, §7.9.6)
// ---------------------------------------------------------------------

/// Both catalog named-destination namespaces, flattened once.
///
/// Flattening eagerly is what keeps the outline read linear: resolving a
/// name means walking a name tree, and doing that per bookmark on a
/// 5,000-entry outline is quadratic. Same argument, same shape, as
/// [`crate::pageops::references::DestinationResolver`] — see this
/// module's docs for why the two exist separately and what should be
/// done about it.
#[derive(Debug, Default)]
pub(super) struct NamedDestinations {
    /// Name bytes to (destination value, the namespace it came from).
    ///
    /// The value is an array, or a `<< /D … >>` / `<< /A … >>` wrapper
    /// dictionary, or — in a malformed file — another name. The
    /// namespace is carried so [`next_named`] can disclose a lookup that
    /// crossed from one to the other; see `DEST-A1` in the module docs.
    map: HashMap<Vec<u8>, (Object, Namespace)>,
}

/// Which of §12.3.2.3's two named-destination namespaces a key came
/// from.
///
/// Recorded rather than discarded because the *type* of a `/Dest`
/// reference is the only discriminator the standard offers between them
/// (name object ⇒ [`Namespace::LegacyDict`], string ⇒
/// [`Namespace::NameTree`]), and pdfcer deliberately ignores that
/// discriminator when resolving. Keeping the provenance is what turns
/// that leniency from a silent policy into a reported one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Namespace {
    /// The PDF 1.1 catalog `/Dests` **dictionary**, keyed by name
    /// objects.
    LegacyDict,
    /// The PDF 1.2 catalog `/Names → /Dests` **name tree**, keyed by
    /// strings.
    NameTree,
}

impl NamedDestinations {
    /// Flatten `graph`'s catalog `/Dests` dictionary and
    /// `/Names → /Dests` name tree into one lookup table.
    ///
    /// ## The two namespaces
    ///
    /// §12.3.2.3 defines two, from different PDF versions:
    ///
    /// - **PDF 1.1** — catalog `/Dests`, a plain dictionary whose keys
    ///   are *name objects*, referenced as `/Dest /SomeName`.
    /// - **PDF 1.2** — catalog `/Names → /Dests`, a §7.9.6 *name tree*
    ///   whose keys are *strings*, referenced as `/Dest (SomeName)`.
    ///
    /// ## Why they are merged, and who wins a collision
    ///
    /// They are merged into one table, keyed by raw bytes, because a
    /// `/Dest` value gives no hint which namespace its author meant and
    /// real files are not consistent about the name-vs-string spelling.
    /// A resolver that searched only the matching namespace would fail
    /// on documents that other readers open fine.
    ///
    /// The legacy dictionary is loaded **first** and the name tree
    /// second, so **the name tree wins** a colliding key. That ordering
    /// is not a considered ruling on which namespace is more
    /// authoritative — the spec says nothing about collisions, and no
    /// observed file populates both with the same key. It is copied
    /// verbatim from
    /// [`crate::pageops::references::DestinationResolver::new`] so the
    /// bookmarks panel and the page-delete census cannot resolve the
    /// same name two different ways. If that ordering is ever revisited,
    /// **both** must change together.
    pub(super) fn new<G: ObjectGraph + ?Sized>(graph: &G) -> Self {
        let mut map = HashMap::new();
        let Some(catalog) = graph.catalog_dict() else {
            return Self { map };
        };

        // §12.3.2.3, PDF 1.1: a plain dictionary keyed by name objects.
        if let Some(dests) = catalog
            .get(b"Dests")
            .map(|value| graph.resolve(value))
            .and_then(Object::as_dict)
        {
            for (key, value) in dests.iter() {
                map.insert(
                    key.as_bytes().to_vec(),
                    (value.clone(), Namespace::LegacyDict),
                );
            }
        }

        // §12.3.2.3 + §7.9.6, PDF 1.2: a name tree.
        if let Some(tree) = catalog
            .get(b"Names")
            .map(|value| graph.resolve(value))
            .and_then(Object::as_dict)
            .and_then(|names| names.get(b"Dests").map(|value| graph.resolve(value)))
            .and_then(Object::as_dict)
        {
            let mut budget = MAX_NAME_TREE_NODES;
            let mut visited = HashSet::new();
            flatten_name_tree(graph, tree, 0, &mut budget, &mut visited, &mut map);
        }

        Self { map }
    }

    /// How many names are defined across both namespaces.
    pub(super) fn len(&self) -> usize {
        self.map.len()
    }

    /// The value `key` names and the namespace that defined it, if
    /// either does.
    fn lookup(&self, key: &[u8]) -> Option<&(Object, Namespace)> {
        self.map.get(key)
    }
}

/// Flatten a §7.9.6 name tree into `out`.
///
/// `/Names` alternates key, value, key, value — *"an array of the form
/// `[key₁ value₁ key₂ value₂ … keyₙ valueₙ]`"* — and `/Kids` holds
/// interior nodes. A malformed file can carry both at one node, so both
/// are read wherever present rather than dispatched on; `/Limits` is
/// deliberately **ignored**, because this is a full flatten rather than
/// a binary search and trusting a `/Limits` range that disagrees with
/// its node's contents would drop real entries.
///
/// Bounded three ways — depth, node budget, and a visited set — for the
/// same reason the outline walk is: a `/Kids` array pointing back at an
/// ancestor is trivial to author, and without the visited set every
/// branch would re-walk the whole subtree until the depth guard fired,
/// which is exponential rather than merely bounded.
pub(super) fn flatten_name_tree<G: ObjectGraph + ?Sized>(
    graph: &G,
    node: &Dict,
    depth: usize,
    budget: &mut usize,
    visited: &mut HashSet<ObjId>,
    out: &mut HashMap<Vec<u8>, (Object, Namespace)>,
) {
    if depth > MAX_NAME_TREE_DEPTH || *budget == 0 {
        return;
    }
    *budget -= 1;

    if let Some(pairs) = node
        .get(b"Names")
        .map(|value| graph.resolve(value))
        .and_then(Object::as_array)
    {
        for pair in pairs.as_chunks::<2>().0 {
            let (Some(key), Some(value)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            // §7.9.6 says keys "shall be strings", and that they are
            // compared "on a simple byte-by-byte basis" with any
            // self-consistent encoding — which is exactly why the map is
            // keyed by raw bytes and never by decoded text. A file using
            // name objects here is malformed but readable, and both are
            // accepted for the same reason the two namespaces are merged
            // at all.
            let key_bytes = match graph.resolve(key) {
                Object::String(bytes) => bytes.clone(),
                Object::Name(name) => name.as_bytes().to_vec(),
                _ => continue,
            };
            out.insert(key_bytes, (value.clone(), Namespace::NameTree));
        }
    }

    if let Some(kids) = node
        .get(b"Kids")
        .map(|value| graph.resolve(value))
        .and_then(Object::as_array)
    {
        for kid in kids {
            if let Some(id) = kid.as_reference()
                && !visited.insert(id)
            {
                continue;
            }
            if let Some(dict) = graph.resolve(kid).as_dict() {
                flatten_name_tree(graph, dict, depth + 1, budget, visited, out);
            }
        }
    }
}
