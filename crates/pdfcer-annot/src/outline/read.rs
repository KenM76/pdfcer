//! Reading the outline tree (§12.3.3) and its items' actions.

use super::*;

/// Read `graph`'s document outline (§12.3.3) with the diagnostics the read
/// produced.
///
/// **The entry point of this module**, and the one a UI should call. Its
/// sibling [`parse_outline`] is the same read with the diagnostics thrown
/// away, which is a convenience and a hazard: only this one can tell you
/// the tree was TRUNCATED.
///
/// # Contract
///
/// **Infallible.** Returns an [`Outline`], never a `Result`. Malformed
/// input yields a *partial* tree plus a populated [`OutlineDiagnostics`] --
/// there is no input that makes it panic, abort, recurse without bound or
/// loop. That is the crate-wide panic-free policy applied to a structure
/// that is unusually easy to weaponise: a `/Next` chain is an
/// attacker-controlled linked list.
///
/// **Bounded**, three ways, each of which sets a diagnostic flag when it
/// bites: at most [`MAX_OUTLINE_ITEMS`] items, at most
/// [`MAX_OUTLINE_DEPTH`] levels, and no object visited twice.
///
/// **Nothing is dropped silently.** An item whose destination will not
/// resolve keeps its place in the tree carrying the most specific
/// [`Destination`] variant the file supports -- see that enum.
///
/// # Why it walks the page tree with [`page_slots`] and not `pages`
///
/// `pages` also resolves `/Resources` and `/MediaBox` and fails the whole
/// walk for a page missing either. A bookmark should still know which page
/// it points at when that page has no `/MediaBox`, so the structural walk
/// is the right one -- the same choice [`DestinationReader::new`] makes,
/// for the same reason.
///
/// # A truncated tree must be PRESENTED as truncated
///
/// [`OutlineDiagnostics::is_faithful`] is the single question a caller
/// should ask before drawing a bookmarks panel. Showing a guard-rail-
/// truncated tree as if it were the document's own is `CLAUDE.md` rule 4
/// (*fuzzy, never sneaky*) applied to a structural inference, and the
/// diagnostics exist so that it can be avoided without the caller
/// re-deriving what happened.
///
/// # This function had NO doc comment until `Pass 224.0`
///
/// It is cited by name in `docs/core-api/`, it is the module's headline
/// entry point, and its explanation lived only in the module header where
/// nothing tied the two together. Recorded rather than quietly fixed
/// because the shape recurs: the *most* documented modules are where an
/// individual item's docs go missing, since the module header makes the
/// absence invisible to a reader who already knows the subject.
pub fn read_outline<G: ObjectGraph + ?Sized>(graph: &G) -> Outline {
    let mut diagnostics = OutlineDiagnostics::default();

    let page_index = page_index_map(graph, &mut diagnostics);

    let named = NamedDestinations::new(graph);
    diagnostics.named_destinations_defined = named.len();

    // §12.3.3: the outline is reached from the catalog's `/Outlines`.
    // Absent is the common case, and `Outline::default()` — an empty
    // tree with clean diagnostics — is the honest answer for it.
    let Some(root) = graph
        .catalog_dict()
        .and_then(|catalog| catalog.get(b"Outlines").map(|value| graph.resolve(value)))
        .and_then(Object::as_dict)
    else {
        return Outline {
            items: Vec::new(),
            diagnostics,
        };
    };

    // Table 152's root `/Count` is the VISIBLE-ITEM TOTAL, a different
    // quantity from an item's `/Count`, and it *"cannot be negative"* —
    // the root has no collapsed state of its own. It is recorded and
    // cross-checked, never used to build the tree: the tree comes from
    // the linked list, which is the only structure the spec says
    // display order follows.
    diagnostics.declared_root_count = graph
        .resolve(root.get(b"Count").unwrap_or(&Object::Null))
        .as_int();

    let mut context = ReadContext {
        budget: MAX_OUTLINE_ITEMS,
        visited: HashSet::new(),
        page_index: &page_index,
        named: &named,
        diagnostics,
    };

    let first = link(graph, root, b"First", &mut context);
    let items = read_siblings(graph, first, 0, &mut context);
    let mut diagnostics = context.diagnostics;

    cross_check_counts(&items, &mut diagnostics);
    Outline { items, diagnostics }
}

/// The page-object -> 0-based-index map for [`read_outline`].
fn page_index_map<G: ObjectGraph + ?Sized>(
    graph: &G,
    diagnostics: &mut OutlineDiagnostics,
) -> HashMap<ObjId, usize> {
    // The page-object -> 0-based-index map, built once. `page_slots` is
    // used rather than `pages` deliberately: `pages` also resolves
    // `/Resources` and `/MediaBox` and can fail with `MissingRequired`
    // for a damaged file, and a bookmark should still know which page it
    // points at when that page has no MediaBox. `page_slots`'s own docs
    // make the same argument for structural operations.
    match page_slots(graph) {
        Ok(slots) => slots
            .iter()
            .enumerate()
            .map(|(index, slot)| (slot.id, index))
            .collect(),
        Err(error) => {
            diagnostics.page_tree_error = Some(error);
            HashMap::new()
        }
    }
}

/// Cross-check every `/Count` against the tree [`read_outline`] read.
fn cross_check_counts(items: &[OutlineItem], diagnostics: &mut OutlineDiagnostics) {
    // The `/Count`-magnitude cross-check, but ONLY over a tree that was
    // read whole. A traversal stopped by the item budget, the depth cap,
    // a cycle or an unreadable link has fewer descendants than the file
    // describes *by construction*, so every count would "disagree" and
    // the diagnostic would report the reader's own guard rails as
    // document corruption — noise precisely when the operator most needs
    // signal.
    let truncated = diagnostics.item_budget_exhausted
        || diagnostics.depth_truncations > 0
        || diagnostics.cycles_broken > 0
        || diagnostics.unreadable_items > 0
        || diagnostics.non_reference_links > 0;
    if !truncated {
        let mut disagreements = 0usize;
        let visible = check_counts(items, &mut disagreements);
        diagnostics.count_disagreements = disagreements;
        // Table 152's total INCLUDES the top-level items themselves,
        // which `check_counts` already returns for the top-level list.
        diagnostics.root_count_disagreement =
            diagnostics.declared_root_count.is_some_and(|declared| {
                u64::try_from(visible).unwrap_or(u64::MAX) != declared.unsigned_abs()
            });
    }
}

/// Read `graph`'s document outline, discarding the diagnostics.
///
/// The shape named in this module's brief, and a genuine convenience for
/// the many callers that only need the tree — but note what it throws
/// away: [`read_outline`] is the entry point that can tell you the tree
/// was **truncated**, and any UI that presents an outline to an operator
/// should use that one instead. This is for tests, for scripted dumps,
/// and for callers that have already checked.
#[must_use]
pub fn parse_outline<G: ObjectGraph + ?Sized>(graph: &G) -> Vec<OutlineItem> {
    read_outline(graph).items
}

// ---------------------------------------------------------------------
// Destinations reached from carriers OTHER than an outline item
// ---------------------------------------------------------------------

/// Mutable state threaded through the whole read.
///
/// A struct rather than eight arguments because every one of these
/// crosses every frame of the traversal, and because the budget and the
/// visited set are only correct if they are *shared* — a per-level copy
/// of either would bound each branch separately and leave the total
/// unbounded, which is the exact bug the guards exist to prevent.
pub(super) struct ReadContext<'a> {
    /// Items still permitted. Decremented once per item accepted.
    pub(super) budget: usize,
    /// Every outline object already visited, anywhere in the tree.
    ///
    /// Global, not per-branch. An item reachable twice is malformed
    /// however it is reached, and a per-branch set would let a diamond
    /// expand exponentially while every individual path stayed short.
    pub(super) visited: HashSet<ObjId>,
    /// Page object id to 0-based document-order index.
    pub(super) page_index: &'a HashMap<ObjId, usize>,
    /// Both catalog named-destination namespaces, pre-flattened.
    pub(super) named: &'a NamedDestinations,
    /// Accumulating record of what could not be read exactly.
    pub(super) diagnostics: OutlineDiagnostics,
}

/// Read a `/Next` chain and everything below it.
///
/// **Iterative across siblings, recursive across levels**, which is the
/// same split [`crate::pageops::references::walk_outline`] makes and for
/// the same reason: the sibling chain is the unbounded direction in real
/// files — a flat 10,000-entry outline is ordinary — while nesting is
/// shallow and hard-capped at [`MAX_OUTLINE_DEPTH`]. Recursing on
/// siblings would overflow the stack on exactly the documents this needs
/// to work for, and no `#[deny(panic)]` catches a stack overflow.
///
/// Every early exit records *why*. A chain that stops because the budget
/// ran out and a chain that stops because it genuinely ended must not be
/// indistinguishable in the output — see [`OutlineDiagnostics`].
pub(super) fn read_siblings<G: ObjectGraph + ?Sized>(
    graph: &G,
    first: Option<ObjId>,
    level: usize,
    context: &mut ReadContext<'_>,
) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let mut current = first;

    while let Some(id) = current {
        if context.budget == 0 {
            context.diagnostics.item_budget_exhausted = true;
            break;
        }
        // The cycle guard. Note it fires on the *link*, before any work:
        // a `/Next` pointing back at an earlier sibling ends the chain
        // here rather than re-reading a subtree that is already in the
        // output.
        if !context.visited.insert(id) {
            context.diagnostics.cycles_broken += 1;
            break;
        }
        context.budget -= 1;

        // §7.3.10: a dangling reference is `null`, not an error. There
        // is no way to continue a chain through an object that is not a
        // dictionary — the `/Next` would have to come from it — so the
        // chain ends, and the truncation is recorded.
        let Some(dict) = graph.resolved(id).as_dict() else {
            context.diagnostics.unreadable_items += 1;
            break;
        };

        let item = read_item(graph, id, dict, level, context);
        items.push(item);

        current = link(graph, dict, b"Next", context);
    }

    items
}

/// Build one [`OutlineItem`] from its dictionary, then descend.
///
/// Split out from [`read_siblings`] so the sibling loop stays readable
/// as a loop: the per-item work is a dozen independent field reads and
/// interleaving them with the chain-walking control flow is how a
/// `continue` eventually skips the wrong thing.
pub(super) fn read_item<G: ObjectGraph + ?Sized>(
    graph: &G,
    id: ObjId,
    dict: &Dict,
    level: usize,
    context: &mut ReadContext<'_>,
) -> OutlineItem {
    context.diagnostics.items += 1;
    context.diagnostics.max_depth = context.diagnostics.max_depth.max(level);

    // --- /Title (Table 153, required; §7.9.2 text string) ------------
    let (title, title_exact) = match graph.resolve(dict.get(b"Title").unwrap_or(&Object::Null)) {
        Object::String(bytes) => {
            let decoded = decode_text_string(bytes);
            if !decoded.exact {
                context.diagnostics.titles_inexact += 1;
            }
            (decoded.text, decoded.exact)
        }
        _ => {
            context.diagnostics.titles_unreadable += 1;
            (String::new(), true)
        }
    };

    // --- /Count (Table 153) — SIGN only; see the module docs ---------
    let declared_count = graph
        .resolve(dict.get(b"Count").unwrap_or(&Object::Null))
        .as_int();
    let has_children_link = dict.contains_key(b"First");
    let open = match declared_count {
        Some(count) => count > 0,
        None => {
            // Only a defect when there is something to expand. A leaf
            // with no `/Count` is entirely ordinary and must not inflate
            // the diagnostic.
            if has_children_link {
                context.diagnostics.open_state_defaulted += 1;
            }
            false
        }
    };

    // --- /C and /F (Table 153, PDF 1.4) ------------------------------
    let color = read_color(graph, dict);
    let style_flags = graph
        .resolve(dict.get(b"F").unwrap_or(&Object::Null))
        .as_int();

    // --- /Dest and /A (Table 153; §12.3.2, §12.6) --------------------
    let destination = resolve_item_destination(graph, dict, context);

    // --- children ----------------------------------------------------
    // The depth cap is checked *before* descending, so an item at the
    // limit keeps everything already read about itself and loses only
    // its subtree.
    let children = if level + 1 >= MAX_OUTLINE_DEPTH {
        if has_children_link {
            context.diagnostics.depth_truncations += 1;
        }
        Vec::new()
    } else {
        let first = link(graph, dict, b"First", context);
        read_siblings(graph, first, level + 1, context)
    };

    OutlineItem {
        id,
        title,
        title_exact,
        destination,
        children,
        open,
        level,
        declared_count,
        color,
        style_flags,
    }
}

/// Read a structural link (`/First` or `/Next`) as an object id.
///
/// Absent is normal — it is how both chains terminate — but *present and
/// not a reference* is a defect worth counting: §12.3.3's links are
/// indirect references, and a direct dictionary there means a producer
/// inlined a node that the `/Prev`/`/Parent` back-links can no longer
/// name. The chain has to stop either way; the counter is what stops
/// that stop from looking like a normal end.
pub(super) fn link<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
    key: &[u8],
    context: &mut ReadContext<'_>,
) -> Option<ObjId> {
    let value = dict.get(key)?;
    match value.as_reference() {
        Some(id) => Some(id),
        None => {
            // A reference that resolves to null is a *dangling* link,
            // already covered by `as_reference` returning the id and the
            // caller finding no dictionary. Reaching here means the
            // value was never a reference at all.
            if !matches!(graph.resolve(value), Object::Null) {
                context.diagnostics.non_reference_links += 1;
            }
            None
        }
    }
}

/// `/C` — a DeviceRGB triple (Table 153, PDF 1.4).
///
/// Returns `None` for anything that is not exactly three numbers.
/// Silently tolerating a two- or four-element array would mean guessing
/// which component was missing, and a bookmark drawn in the wrong colour
/// is a defect that never announces itself.
pub(super) fn read_color<G: ObjectGraph + ?Sized>(graph: &G, dict: &Dict) -> Option<[f64; 3]> {
    let array = graph
        .resolve(dict.get(b"C")?)
        .as_array()
        .filter(|items| items.len() == 3)?;
    let mut out = [0.0f64; 3];
    for (slot, value) in out.iter_mut().zip(array.iter()) {
        *slot = graph.resolve(value).as_number()?;
    }
    Some(out)
}

// ---------------------------------------------------------------------
// Destination resolution
// ---------------------------------------------------------------------

/// Resolve an item's `/Dest` and/or `/A` to a [`Destination`].
///
/// ## Precedence, and why it is `/Dest` — spec ambiguity `OL-A1`
///
/// Table 153 marks `/Dest` and `/A` **mutually exclusive in both of
/// their rows** — an item carrying both is malformed — and then the
/// standard says nothing whatever about how to read one that does. This
/// is therefore a product decision, and it is made as follows.
///
/// 1. **The standard states a preference between the two forms, even
///    though it states no precedence.** §12.6.4.2's NOTE says a `/GoTo`
///    action and a direct `/Dest` *"have the same effect"*, but that the
///    action *"is less compact and is not compatible with PDF 1.0;
///    therefore, using a direct destination is preferable."* Where a
///    file contradicts itself, honouring the form the spec calls
///    preferable is the least surprising reading available.
/// 2. **[`crate::pageops::references::DestinationResolver::resolve_target`]
///    already does exactly this**, and it is the function that decides
///    whether deleting a page reports this bookmark as broken. If the
///    bookmarks panel and the delete census disagreed about where a
///    bookmark points, the operator would be told a bookmark is fine and
///    then watch it break. Crate-internal consistency outranks any
///    independent judgement about which key is "better" here.
///
/// The fall-through matches that function too: `/A` is consulted when
/// `/Dest` is **absent or wholly unreadable**, not when `/Dest` merely
/// failed to reach a live page. A `/Dest` naming a missing page is an
/// *answer* — the bookmark is broken, and saying so is the point — and
/// quietly substituting the `/A` would hide the corruption behind a
/// working link.
pub(super) fn resolve_item_destination<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
    context: &mut ReadContext<'_>,
) -> Option<Destination> {
    let has_dest = dict.contains_key(b"Dest");
    let has_action = dict.contains_key(b"A");
    if has_dest && has_action {
        context.diagnostics.dest_and_action_both_present += 1;
    }

    if let Some(dest) = dict.get(b"Dest")
        && let Some(resolved) = resolve_destination_value(graph, dest, context)
    {
        return Some(resolved);
    }

    if has_action {
        return Some(read_action(graph, dict, context));
    }
    None
}

/// Read an item's `/A` action dictionary (§12.6) as a [`Destination`].
///
/// **Any** of Table 198's twenty action types may appear on a bookmark;
/// only `/GoTo` (Table 199) and `/GoToR` (Table 200) are page
/// navigations. Everything else — `/URI`, `/Launch`, `/JavaScript`,
/// `/Named`, `/Thread`, and any future extension — becomes
/// [`Destination::NonNavigation`] carrying its `/S`, which is the
/// *recognise and disclose, never execute* posture the Acrobat-parity
/// RAG recommends for bookmark actions.
///
/// `/GoToE` (embedded go-to, Table 201) is deliberately in the second
/// group rather than the first. It targets a page inside an *embedded
/// file*, reached through a `/T` target chain, and pdfcer has no
/// embedded-file navigation to resolve it against. Reporting it as a
/// disclosed action is honest; giving it a page index of this document
/// would not be.
///
/// `/Next` on an action dictionary (§12.6.1's action chaining) is
/// deliberately **not** followed: a bookmark whose first action is a
/// navigation navigates, and one whose first action is a script is
/// disclosed as a script regardless of what it chains to. Following the
/// chain would let a `/JavaScript` action be reported as a page jump
/// because something further down the chain was a `/GoTo`.
pub(super) fn read_action<G: ObjectGraph + ?Sized>(
    graph: &G,
    dict: &Dict,
    context: &mut ReadContext<'_>,
) -> Destination {
    let Some(action) = dict
        .get(b"A")
        .map(|value| graph.resolve(value))
        .and_then(Object::as_dict)
    else {
        context.diagnostics.unreadable_actions += 1;
        return Destination::NonNavigation {
            action: None,
            file: None,
        };
    };
    let subtype = graph
        .resolve(action.get(b"S").unwrap_or(&Object::Null))
        .as_name()
        .cloned();
    let Some(subtype) = subtype else {
        context.diagnostics.unreadable_actions += 1;
        return Destination::NonNavigation {
            action: None,
            file: None,
        };
    };

    match subtype.as_bytes() {
        // §12.6.4.2 — same document. `/D` is a destination in any of
        // §12.3.2's forms, so it goes through the same resolver the
        // item-level `/Dest` uses.
        b"GoTo" => action
            .get(b"D")
            .and_then(|dest| resolve_destination_value(graph, dest, context))
            .unwrap_or(Destination::NonNavigation {
                action: Some(subtype),
                file: None,
            }),
        // §12.6.4.3 — another file.
        b"GoToR" => read_remote(graph, action, context),
        // §12.6.4.5 — launch an application, usually to open a file. Not
        // navigation, so it stays a non-navigation action; but the file it
        // names is readable and worth reading. See the variant's `file`.
        b"Launch" => Destination::NonNavigation {
            file: read_launch_file(graph, action),
            action: Some(subtype),
        },
        _ => Destination::NonNavigation {
            action: Some(subtype),
            file: None,
        },
    }
}

/// The file a `/Launch` action names (§12.6.4.5, Table 203; 2.0 Table 207).
///
/// `/F` first — the entry Table 203 makes *required unless* a platform
/// dictionary is present, and the only one PDF 2.0 still endorses. Then the
/// `/Win` sub-dictionary's own `/F`, which is a **bare path string** rather
/// than a file specification, for files old enough to use it.
///
/// `/Mac` and `/Unix` are not read: both are deprecated alongside `/Win` in
/// PDF 2.0, neither has a documented internal structure in either edition
/// (Table 204/205 describe `/Win` alone), and inventing one would be
/// guessing at bytes rather than reading them.
///
/// `/Win` `/P` — the parameter string *"passed to the application"* — is
/// deliberately **not** returned. It is an argv, not a filename, and this
/// function answers *"which file does this bookmark open"*.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn read_launch_file<G: ObjectGraph + ?Sized>(graph: &G, action: &Dict) -> Option<Vec<u8>> {
    if let Some(file) = action
        .get(b"F")
        .and_then(|spec| file_spec_bytes(graph, spec))
    {
        return Some(file);
    }
    let win = graph
        .resolve(action.get(b"Win").unwrap_or(&Object::Null))
        .as_dict()?;
    match graph.resolve(win.get(b"F")?) {
        Object::String(bytes) => Some(bytes.clone()),
        _ => None,
    }
}

/// Read a `/GoToR` action (§12.6.4.3) as [`Destination::Remote`].
///
/// The remote destination's `/D` is resolved **without** consulting this
/// document's name trees, which is the whole reason `/GoToR` cannot
/// share [`resolve_destination_value`]. A name in a remote destination
/// belongs to the *target* file's namespace; looking it up here would,
/// on a document that happens to define the same name, silently
/// navigate to a page of the wrong file — a wrong answer that looks
/// entirely convincing.
pub(super) fn read_remote<G: ObjectGraph + ?Sized>(
    graph: &G,
    action: &Dict,
    context: &mut ReadContext<'_>,
) -> Destination {
    let file = action
        .get(b"F")
        .and_then(|spec| file_spec_bytes(graph, spec));
    let new_window = match graph.resolve(action.get(b"NewWindow").unwrap_or(&Object::Null)) {
        Object::Boolean(value) => Some(*value),
        _ => None,
    };

    // Chase `/D` through any `<< /D … >>` wrappers, bounded, but never
    // through this document's named-destination map.
    let mut current = action
        .get(b"D")
        .map_or(Object::Null, |value| graph.resolve(value).clone());
    let mut target = RemoteTarget::Unknown;
    let mut view = DestView::Absent;
    for _ in 0..MAX_DEST_HOPS {
        match current {
            Object::Array(ref items) => {
                view = read_view(graph, items, context);
                target = match items.first().map(|first| graph.resolve(first)) {
                    Some(Object::Integer(number)) => RemoteTarget::PageNumber(*number),
                    _ => RemoteTarget::Unknown,
                };
                break;
            }
            Object::String(ref bytes) => {
                target = RemoteTarget::Named(bytes.clone());
                break;
            }
            Object::Name(ref name) => {
                target = RemoteTarget::Named(name.as_bytes().to_vec());
                break;
            }
            Object::Dict(ref dict) => match dict.get(b"D") {
                Some(inner) => current = graph.resolve(inner).clone(),
                None => break,
            },
            _ => break,
        }
    }

    Destination::Remote {
        file,
        target,
        view,
        new_window,
    }
}

/// Reduce a file specification (§7.11) to display bytes.
///
/// Handles the two shapes that actually occur on `/GoToR`: a bare
/// string (§7.11.2), and a file-specification dictionary (Table 44).
///
/// ## `/UF` before `/F` — spec ambiguity `EF-A3`, resolved by policy
///
/// **ISO 32000-1 states no precedence between `/UF` and `/F`.**
/// Everything it says is a `should` and none of it orders the two:
/// `/UF` *"should be used **in addition to** the `F` entry"*, is
/// *"recommended if the `F` entry exists"*, and supplies
/// *"cross-platform and cross-language compatibility"* where `/F`
/// supplies *"backwards compatibility"*.
///
/// pdfcer prefers `/UF` here because this value is used **textually** —
/// it is shown to an operator as "this bookmark opens *that* file" —
/// and `/UF` is the only one of the two with a defined character
/// encoding (PDFDocEncoding or UTF-16BE with a BOM, §7.9.2.2). `/F` is
/// a byte string that §7.11.2.1 says must be handed to the operating
/// system *"without interpretation or conversion of any sort"*, which
/// makes it the right value to **open** a file with and the wrong one
/// to **display**.
///
/// The PDF_Spec RAG recommends this be a setting
/// (`filename_source = uf_then_f | f_then_uf | f_only`, default
/// `uf_then_f`) rather than hard-coded, which matches the project's
/// standing rule that a choice the standard leaves open becomes a
/// setting. It is hard-coded to the recommended default here only
/// because this module could not reach `crate::settings`; see the Pass
/// report.
///
/// ## Stated gap
///
/// §7.11's full model — `/DOS`, `/Mac`, `/Unix`, `/FS /URL`,
/// relative-path resolution, embedded-file streams — is not implemented.
/// Anything not covered returns `None` rather than a guess, so a caller
/// sees "pdfcer could not read this file reference" instead of a
/// plausible wrong path.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn file_spec_bytes<G: ObjectGraph + ?Sized>(graph: &G, spec: &Object) -> Option<Vec<u8>> {
    match graph.resolve(spec) {
        Object::String(bytes) => Some(bytes.clone()),
        Object::Dict(dict) => {
            for key in [b"UF".as_slice(), b"F".as_slice()] {
                if let Some(Object::String(bytes)) = dict.get(key).map(|v| graph.resolve(v)) {
                    return Some(bytes.clone());
                }
            }
            None
        }
        _ => None,
    }
}
