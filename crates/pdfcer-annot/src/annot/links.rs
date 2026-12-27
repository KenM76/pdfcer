//! Link-annotation destinations on a page.

use super::*;

/// One `/Link` annotation that has somewhere to go: its clickable box
/// and its fully resolved destination, together.
///
/// The pair is the point. Hit-testing needs the [`rect`](Self::rect) and
/// navigating needs the [`destination`](Self::destination), and a viewer
/// that had to correlate two separately-ordered lists to get both would
/// have an off-by-one waiting in it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LinkDestination {
    /// This link's 0-based position in the page's `/Annots` array — the
    /// same `index=` the CLI's `list-annotations` prints, and the same
    /// numbering `delete-annotation` takes.
    ///
    /// **Not** an index into the [`Vec`] this arrives in: entries with no
    /// destination are omitted, so the two disagree on any page that has
    /// a malformed link. Address the annotation by this, never by its
    /// position in the result.
    pub annots_index: usize,
    /// The annotation object's identity, when it was reached by an
    /// indirect reference (§7.3.10 — it always is in a well-formed
    /// file). `None` for a dictionary written directly into `/Annots`,
    /// which this function resolves anyway; see
    /// [`Annotation::destination`] for why that case is the reason this
    /// function exists.
    pub id: Option<ObjId>,
    /// The clickable box in default user space, normalised per §7.9.5.
    ///
    /// `None` is a real and reportable state, not a filter: §12.5.2
    /// makes `/Rect` **required**, so a link without one has a
    /// destination it can never be clicked to reach. It is kept rather
    /// than dropped so a repair tool can see it — a viewer should skip
    /// it for hit-testing and is free to say why.
    pub rect: Option<Rect>,
    /// Where activating it goes, fully resolved through both
    /// §12.3.2.3 namespaces and any `<< /D … >>` wrappers.
    ///
    /// Only [`Destination::Page`] is directly navigable. The other
    /// variants are disclosures — an unresolvable name, a page that is
    /// not in this document's tree, another file, or an action that is
    /// not a navigation at all — and collapsing them into "nothing here"
    /// is the failure mode this enum exists to prevent.
    pub destination: Destination,
}

/// Every navigable `/Link` on one page, plus what could not be read.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct PageLinks {
    /// The links that resolved, in `/Annots` order.
    pub links: Vec<LinkDestination>,
    /// How many `/Link` annotations on the page carried **neither**
    /// `/Dest` nor `/A`.
    ///
    /// Table 173 gives a link no other way to do anything, so each of
    /// these is a link the operator can see a border around and can
    /// never follow — a malformed annotation, usually the residue of an
    /// action stripped by a sanitiser.
    ///
    /// It is counted rather than silently skipped because **a caller
    /// that only sees [`Self::links`] cannot distinguish a page with no
    /// links from a page whose links are all broken**, and those call
    /// for opposite operator messages.
    pub links_without_destination: usize,
}

/// Read every `/Link` annotation on one page and resolve where each one
/// goes (§12.5.6.5, Table 173).
///
/// This is the *complete* answer to "what is clickable on this page and
/// where does it lead", and the one to build a clickable table of
/// contents on. It walks `/Annots` and resolves each link's dictionary
/// **in place**, so unlike [`Annotation::destination`] it does not depend
/// on the annotation having an object id, and unlike a filter over
/// [`page_annotations`] it reports the links it could not resolve
/// instead of dropping them.
///
/// ## `/Link` only, deliberately
///
/// A `/Widget` pushbutton may also carry a `/GoTo` in its `/A` (Table
/// 188) and is genuinely navigable. It is **not** included here, because
/// this function's name is a promise about what it returns and a widget
/// is a form control first — activating one has form-side consequences
/// (`/AA` triggers, field focus) that a link does not, and a viewer
/// should not treat the two the same by accident. Resolve a widget
/// through [`Annotation::destination`], with the same
/// [`DestinationReader`].
///
/// ## Cost
///
/// `reader` is taken by reference rather than built here so that the two
/// **O(document)** tables behind it are built once and reused across
/// every page. Building one per call would make paging through a
/// 900-page document walk the page tree 900 times.
///
/// Bounded by [`MAX_ANNOTS_PER_PAGE`], like [`page_annotations`].
///
/// # Examples
///
/// ```no_run
/// use pdfcer_annot::annot::page_link_destinations;
/// use pdfcer_model::document::Document;
/// use pdfcer_annot::outline::{Destination, DestinationReader};
/// use pdfcer_model::page_tree::pages;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let doc = Document::load(std::path::Path::new("input.pdf"))?;
/// let reader = DestinationReader::new(&doc);
///
/// for page in pages(&doc)? {
///     let found = page_link_destinations(&doc, page.id, &reader);
///     if found.links_without_destination > 0 {
///         eprintln!("{} link(s) on this page lead nowhere", found.links_without_destination);
///     }
///     for link in found.links {
///         if let Destination::Page { page_index, .. } = link.destination {
///             println!("{:?} -> page {}", link.rect, page_index + 1);
///         }
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[must_use]
pub fn page_link_destinations<G: ObjectGraph + ?Sized>(
    graph: &G,
    page_id: ObjId,
    reader: &DestinationReader,
) -> PageLinks {
    let mut out = PageLinks::default();

    let page = graph.resolved(page_id);
    // §7.7.3.4: `/Annots` is NOT inheritable, so there is no page-tree
    // walk here — a page without the key has no annotations, full stop.
    let Some(array) = page
        .as_dict()
        .and_then(|dict| dict.get(b"Annots"))
        .map(|value| graph.resolve(value))
        .and_then(Object::as_array)
    else {
        return out;
    };

    for (annots_index, entry) in array.iter().enumerate() {
        if annots_index >= MAX_ANNOTS_PER_PAGE {
            break;
        }
        let id = entry.as_reference();
        // A dangling reference resolves to null (§7.3.10) and a stray
        // number is not an annotation; both are skipped rather than
        // counted, because neither is a *link* that failed — they are
        // not links at all.
        let Some(dict) = graph.resolve(entry).as_dict() else {
            continue;
        };
        let is_link = graph
            .resolve(dict.get(b"Subtype").unwrap_or(&Object::Null))
            .as_name()
            .is_some_and(|name| name.as_bytes() == b"Link");
        if !is_link {
            continue;
        }
        match reader.destination(graph, dict) {
            Some(destination) => out.links.push(LinkDestination {
                annots_index,
                id,
                rect: dict.get(b"Rect").and_then(|value| read_rect(graph, value)),
                destination,
            }),
            None => out.links_without_destination += 1,
        }
    }
    out
}
