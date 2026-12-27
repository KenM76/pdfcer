//! Reading a page's annotations, and the AcroForm `/NeedAppearances` flag.

use super::*;

/// Walk one page's `/Annots` array and model every annotation on it
/// (ISO 32000-1 §12.5.2).
///
/// `page_id` is the page object's identity (from
/// [`pdfcer_model::page_tree::Page::id`]). `/Annots` is read off the page
/// dictionary directly — it is **not inheritable** (§7.7.3.4), so there is
/// no page-tree walk: a page with no `/Annots` has no annotations, full
/// stop.
///
/// Generic over [`ObjectGraph`] so it works over both the loaded
/// [`Document`](pdfcer_model::document::Document) and an
/// `EditSession` overlay, exactly like
/// [`pdfcer_model::page_tree::pages_in`]. Every malformed shape is tolerated by
/// skipping and modelling what is there — never a panic, never an abort
/// (the crate's adversarial-input policy):
///
/// - `/Annots` absent, null, or not an array → no annotations.
/// - An array entry that is not a dictionary (a null from a dangling
///   reference, a stray number) → skipped.
/// - `/Annots` may be a **shared indirect array** referenced by more than
///   one page (malformed per *"referenced from only one page"*, but seen
///   in the wild). This read-only walk simply reads it for each page; it
///   never mutates, so sharing is harmless here (the copy-on-write concern
///   is a Pass 6.1 authoring problem, risk X7).
///
/// The result is bounded by [`MAX_ANNOTS_PER_PAGE`].
#[must_use]
pub fn page_annotations<G: ObjectGraph + ?Sized>(graph: &G, page_id: ObjId) -> Vec<Annotation> {
    page_annotations_with(graph, page_id, MissingAppearanceState::default())
}

/// [`page_annotations`] with an explicit `AS-A1` policy (R169).
///
/// ## What `missing_as` decides, and what it does not
///
/// **Only** the malformed configuration §12.5.5 leaves undefined: an
/// `/AP` `/N` subdictionary of **two or more** entries with **no `/AS`**.
/// Table 164 makes `/AS` *required* there, and NOTE 3 covers only the
/// neighbouring case (`/AS` present, naming an absent state), so the
/// standard states no recovery at all. Every other path through
/// `select_normal_appearance` is spec-determined and this parameter
/// cannot reach it — a `/N` stream still wins outright, a present `/AS`
/// still selects, an absent named state is still
/// [`Appearance::StateUnresolved`], and a **single**-entry subdictionary
/// with no `/AS` is still painted (there are no alternatives to choose
/// between, so painting it is not a guess).
///
/// The default is [`MissingAppearanceState::PaintNothing`] — the shipped
/// behaviour, **evidence tier (d)**, a reasoned guess and deliberately the
/// conservative one. The spec RAG's row is explicit that "paint the first"
/// and "paint `/Off`" are *empirical* guesses belonging to
/// `C:\personal_rag\pdf\`, and installing one as the default would put a
/// plausible appearance on screen with nothing to say pdfcer chose it.
///
/// ## A separate function rather than a changed signature
///
/// [`page_annotations`] has callers in `pdfce-gui`, `pdfcer` and four
/// test crates, none of which have an opinion about this. Following the
/// crate's existing `*_with` convention (`pageops::extract_with`,
/// `EditSession::delete_pages_with`) keeps the policy explicit at the one
/// call site that carries the operator's setting — the renderer — and
/// keeps it out of the way everywhere else.
#[must_use]
pub fn page_annotations_with<G: ObjectGraph + ?Sized>(
    graph: &G,
    page_id: ObjId,
    missing_as: MissingAppearanceState,
) -> Vec<Annotation> {
    let mut out = Vec::new();
    pdfcer_model::page_annots::for_each_annot_dict(graph, page_id, |id, dict| {
        out.push(model_annotation(graph, id, dict, missing_as));
    });
    out
}

/// Whether the document's interactive form asserts its field appearances
/// are stale (`/AcroForm` `/NeedAppearances` true, ISO 32000-1 §12.7.2).
///
/// This is **document-scoped**, not per-page or per-annotation, so it is a
/// separate query rather than a field of [`Annotation`]. Pass 6.0 only
/// **counts** the documents that set it (R51): a document setting
/// `/NeedAppearances` true is asserting its widget appearances need
/// regenerating, and pdfcer reports that condition but **never** silently
/// regenerates on load — doing so would rewrite objects the operator
/// never touched (a §5 minimal-diff violation dressed as helpfulness) and
/// pick appearances for them (fuzzy-never-sneaky). Regeneration is a
/// Pass 7 operator-requested action.
///
/// At display time `pdfcer-render` honours it by default: a text or choice
/// widget is drawn from its value instead of its stored `/AP /N`, buttons and
/// signatures keep theirs, and nothing is written (`NeedAppearances` in
/// `pdfcer-render`).
#[must_use]
pub fn need_appearances<G: ObjectGraph + ?Sized>(graph: &G) -> bool {
    let Some(catalog) = graph.catalog_dict() else {
        return false;
    };
    matches!(
        catalog
            .get(b"AcroForm")
            .map(|o| graph.resolve(o))
            .and_then(Object::as_dict)
            .and_then(|af| af.get(b"NeedAppearances"))
            .map(|o| graph.resolve(o)),
        Some(Object::Boolean(true))
    )
}
