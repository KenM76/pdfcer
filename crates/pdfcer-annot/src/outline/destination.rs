//! Destinations (§12.3.2): the resolved target model and its array form.

use super::*;

/// Where a bookmark — or a `/Link`, or a `/Widget` pushbutton — points
/// (§12.3.2, §12.6.4.2, §12.6.4.3).
///
/// The variants are ordered by how much pdfcer could determine, from
/// "fully resolved" to "recognised but not a navigation at all". Every
/// variant except [`Destination::Page`] represents something the
/// operator may need told about, which is why none of them is folded
/// into a `None`.
///
/// # ADDING A VARIANT IS A CONSUMER-VISIBLE EVENT — announce it
///
/// This is `#[non_exhaustive]`, so a downstream `match` **must** carry a
/// catch-all, and that catch-all is a sentence describing whatever lands
/// in it. A new variant therefore does not break a consumer's build — it
/// silently acquires that consumer's existing wording, which was written
/// about a different thing.
///
/// This is not hypothetical. `pdfcer-gui` reported it on 2026-09-01, in its
/// own words, after wiring [`crate::annot::page_link_destinations`]:
///
/// > *"our `match` needs a catch-all, and a catch-all is exactly the shape
/// > that produces the defect your reply warns about. Ours says 'this link
/// > has no destination at all' rather than navigating — but the next
/// > variant you add will silently land there and be described wrongly.
/// > Not a request; a note that the wildcard exists and that we would
/// > rather be told when a sixth variant ships than discover it as a
/// > mis-worded sentence."*
///
/// ⇒ **If you add a variant, say so on the feature-request channel**
/// (`D:\Dev\FeatureRequests\pdfce_FeatureRequests\`) in the same Pass.
/// `variant_count_is_pinned_so_a_new_one_cannot_ship_unannounced` in this
/// module's tests will fail first and repeat the instruction; it exists
/// only to make sure the obligation is *reached*, since nothing else in
/// this workspace can observe a downstream `match` arm.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Destination {
    /// Fully resolved: a 0-based page index in **this** document, plus
    /// the view to establish on arrival.
    Page {
        /// 0-based index into the page tree's document-order page list,
        /// as produced by [`pdfcer_model::page_tree::page_slots`].
        page_index: usize,
        /// The Table 151 fit style and its parameters.
        view: DestView,
    },
    /// An explicit destination array that pdfcer could **not** map to a
    /// page index.
    ///
    /// This is requirement (1) of this module's brief made visible. It
    /// covers three genuinely different corruptions, which are
    /// distinguished by `page` and by
    /// [`OutlineDiagnostics::page_tree_error`]:
    ///
    /// - `page: Some(id)` and no page-tree error — the array named a
    ///   real object that is **not a page in the page tree**. A
    ///   destination left behind by a page delete looks exactly like
    ///   this.
    /// - `page: Some(id)` with a page-tree error — the object might well
    ///   be a page; pdfcer could not walk the tree to find out.
    /// - `page: None` — element 0 was absent, `null`, or not an indirect
    ///   reference, contrary to §12.3.2.2's *"the page shall be
    ///   specified by an indirect reference"*.
    UnmappedPage {
        /// The object the array named, when it named one at all.
        page: Option<ObjId>,
        /// The fit style, which is readable even when the page is not.
        view: DestView,
    },
    /// A named destination (§12.3.2.3) that neither catalog namespace
    /// defines.
    ///
    /// Kept rather than discarded — brief requirement (2) — because the
    /// name is the only evidence of what the bookmark was for, and
    /// because a name that resolves in the producing workflow but not in
    /// this file is a repair case, not a non-entry.
    Named {
        /// The raw key bytes, exactly as the file spelled them.
        ///
        /// Bytes rather than a `String` because §7.9.6 name-tree keys
        /// are *strings* with no declared encoding — they are compared
        /// byte-wise, not textually, and round-tripping them through
        /// UTF-8 would corrupt the ones that are not text. Use
        /// [`Destination::name_lossy`] for display.
        name: Vec<u8>,
    },
    /// A `/GoToR` action (§12.6.4.3): a destination in **another** file.
    ///
    /// Never resolved to a page index of this document, by design — see
    /// [`OutlineItem::page_index`].
    Remote {
        /// The `/F` file specification, reduced to bytes for display.
        /// `None` when absent or in a shape this module does not read
        /// (see [`file_spec_bytes`]).
        file: Option<Vec<u8>>,
        /// How the remote destination names its page.
        target: RemoteTarget,
        /// The fit style to establish in the remote file.
        view: DestView,
        /// `/NewWindow`, when stated. `None` is meaningful: §12.6.4.3
        /// makes the entry optional and leaves the choice to the viewer,
        /// so absent is *not* the same as `false`.
        new_window: Option<bool>,
    },
    /// An action that is not a page navigation: `/URI`, `/Launch`,
    /// `/JavaScript`, `/Named`, `/Thread`, and anything else §12.6 or a
    /// later extension defines.
    ///
    /// **Recognised and disclosed, never executed.** That posture is the
    /// one `Acrobat_Features/bookmarks__destinations_and_navigation.md`
    /// recommends for bookmark actions by analogy with pdfcer's existing
    /// form-field JavaScript handling, and this variant is what makes
    /// disclosure possible: a UI can say *"this bookmark runs a script"*
    /// instead of appearing to be a broken bookmark.
    NonNavigation {
        /// The action's `/S` subtype. `None` when the `/A` value was not
        /// a dictionary, or carried no readable `/S` — malformed either
        /// way, and counted in
        /// [`OutlineDiagnostics::unreadable_actions`].
        action: Option<Name>,
        /// The external file the action names, when it names one — today
        /// that means a `/Launch` (§12.6.4.5).
        ///
        /// # Why a non-navigation action carries a filename at all
        ///
        /// A operator asked, 2026-09-06, for the obvious thing: a
        /// table-of-contents PDF whose bookmarks open the other PDFs in a
        /// folder, and a listing of *bookmark title → file it opens*.
        /// `cpdf` gave them `<</F 251 0 R/S/Launch>>` and `pdftk` gave
        /// them a page number of 0; neither would resolve the file
        /// specification. pdfcer already resolved one for `/GoToR` and
        /// **threw it away for `/Launch`**, which is the same question
        /// asked of the same key.
        ///
        /// `/Launch` is not navigation — it starts an application — so it
        /// stays in this variant rather than becoming a `Remote`. But
        /// *"which file"* is answerable, and refusing to answer it was an
        /// omission rather than a position.
        ///
        /// # Where it is read from
        ///
        /// Table 203 (2.0: 207) makes `/F` *required unless* `/Win`,
        /// `/Mac` or `/Unix` is present, so `/F` is tried first and the
        /// `/Win` sub-dictionary's own bare-path `/F` second. Those three
        /// platform entries are **deprecated in PDF 2.0** — §12.6.4.6:
        /// *"The `F` entry determines the file specification platform to
        /// be launched"* — so the fallback exists for older files and is
        /// not the preferred shape.
        ///
        /// `None` for every other action type, for a `/Launch` with no
        /// usable entry (Table 203's own *"it shall do nothing"* case),
        /// and for a file specification in a shape this module does not
        /// read — see [`file_spec_bytes`].
        ///
        /// **Recognised and disclosed, never executed** (R13). This is
        /// a filename to SHOW an operator, not a path to open.
        file: Option<Vec<u8>>,
    },
}

impl Destination {
    /// A named destination's key rendered for display, with invalid
    /// UTF-8 replaced.
    ///
    /// Lossy on purpose and named so: the exact bytes stay available in
    /// [`Destination::Named::name`] for anything that must match or
    /// rewrite them, and a panel that cannot show a slightly-mangled
    /// name is worse than one that shows it with U+FFFD in it — the same
    /// judgement [`pdfcer_fonts::textstring::decode_text_string`] makes for
    /// titles.
    #[must_use]
    pub fn name_lossy(&self) -> Option<String> {
        match self {
            Self::Named { name } => Some(String::from_utf8_lossy(name).into_owned()),
            _ => None,
        }
    }
}

/// How a `/GoToR` destination names its page in the remote file
/// (§12.6.4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RemoteTarget {
    /// An integer page number in the remote file, **0-based**, carried
    /// verbatim.
    ///
    /// A remote destination cannot use an indirect reference — the
    /// target file's objects are not available to the producer — so
    /// §12.3.2.2 permits an integer here instead, and *only* here:
    /// *"No page object can be specified for a destination associated
    /// with a remote go-to action … the `page` parameter specifies an
    /// integer page number within the remote document."*
    ///
    /// **The basing is stated in an unexpected place.** *"The first page
    /// shall be numbered 0"* appears in **Table 200's `/D` row in
    /// §12.6.4.3** — not in §12.3.2.2, which describes the integer form
    /// and never says which end it counts from. A reader built from
    /// clause 12.3 alone therefore has no answer, and the standard is
    /// not even self-consistent across sites: `/PrintPageRange` (Table
    /// 150) is **1-based**. This is why the type carries the raw `i64`
    /// and an explicitly-named [`RemoteTarget::page_index`] accessor,
    /// rather than a bare `usize` that would silently absorb the
    /// question.
    PageNumber(i64),
    /// A named destination in the remote file.
    ///
    /// Unresolvable from here by construction: the names live in the
    /// other file's catalog.
    Named(Vec<u8>),
    /// `/D` was absent, or in no shape this module recognises.
    Unknown,
}

impl RemoteTarget {
    /// The 0-based page index in the **remote** file, when this target
    /// is a page number that can be one.
    ///
    /// Returns `None` for a negative page number as well as for the
    /// non-numeric variants. A negative value is malformed — Table 200
    /// numbers from 0 — and clamping it to 0 would silently turn a
    /// corrupt bookmark into one that convincingly opens the wrong
    /// file's first page.
    ///
    /// The name says *remote*, and that is load-bearing: nothing here
    /// indexes into the current document. See
    /// [`OutlineItem::page_index`], which deliberately returns `None`
    /// for every remote destination.
    #[must_use]
    pub const fn page_index(&self) -> Option<usize> {
        match *self {
            Self::PageNumber(number) if number >= 0 => Some(number as usize),
            _ => None,
        }
    }
}

/// A Table 151 destination fit style and its parameters (§12.3.2).
///
/// Coordinates are in the target page's **user space**, unmodified.
/// pdfcer does not apply `/CropBox`, `/Rotate` or any viewer-side
/// clamping here — that is the display layer's job, and doing it during
/// parsing would make the parsed value disagree with the file.
///
/// Every numeric parameter is an `Option<f64>`, including `/FitR`'s
/// four. For `/XYZ` that models the spec directly: a `null` parameter
/// means *retain the current value*, which is a real, distinct state
/// from "zero". For the others it models **malformation** — §12.3.2
/// requires their parameters, so a `None` there means the array was
/// short or carried a non-number, and
/// [`OutlineDiagnostics::malformed_views`] counts it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DestView {
    /// `[page /XYZ left top zoom]` — position the given point at the
    /// upper-left of the window at the given zoom. Any parameter may be
    /// `null`, meaning "leave that aspect of the current view alone".
    Xyz {
        /// Horizontal coordinate of the point to place at the window's
        /// left edge.
        left: Option<f64>,
        /// Vertical coordinate of the point to place at the window's
        /// top edge.
        top: Option<f64>,
        /// Magnification factor. See the gap note on
        /// [`DestView::zoom_is_retain`] for the zero case.
        zoom: Option<f64>,
    },
    /// `[page /Fit]` — fit the whole page in the window.
    Fit,
    /// `[page /FitH top]` — fit the page **width**, with `top` at the
    /// window's top edge.
    FitH {
        /// Vertical coordinate of the window's top edge.
        top: Option<f64>,
    },
    /// `[page /FitV left]` — fit the page **height**, with `left` at the
    /// window's left edge.
    FitV {
        /// Horizontal coordinate of the window's left edge.
        left: Option<f64>,
    },
    /// `[page /FitR left bottom right top]` — fit the given rectangle
    /// entirely in the window. If the horizontal and vertical fit
    /// factors differ, the **smaller** is used and the rectangle is
    /// centred in the other dimension.
    ///
    /// **This is not a `/Rect`, and must not be parsed as one.** The
    /// PDF_Spec RAG files that trap as `DEST-T1`. The permutation
    /// happens to match `[llx lly urx ury]`, so a `/Rect` parser looks
    /// like it fits — but §7.9.5 says a `/Rect` *"shall be normalised"*
    /// while Table 151 imposes **no** normalisation on `/FitR`.
    /// Reusing a normalising rectangle parser here would silently
    /// reorder a destination the producer wrote deliberately, so do not
    /// assume `left < right` or `bottom < top`.
    ///
    /// The four parameters are read **positionally in the order the
    /// array gives them**, confirmed verbatim against Table 151's
    /// `/FitR` row (and unchanged in ISO 32000-2's Table 149). See
    /// [`DestView::rect`] for the assembled form.
    FitR {
        /// Left edge of the rectangle to fit.
        left: Option<f64>,
        /// Bottom edge.
        bottom: Option<f64>,
        /// Right edge.
        right: Option<f64>,
        /// Top edge.
        top: Option<f64>,
    },
    /// `[page /FitB]` — fit the page's **bounding box** in the window.
    FitB,
    /// `[page /FitBH top]` — fit the bounding box's width.
    FitBH {
        /// Vertical coordinate of the window's top edge.
        top: Option<f64>,
    },
    /// `[page /FitBV left]` — fit the bounding box's height.
    FitBV {
        /// Horizontal coordinate of the window's left edge.
        left: Option<f64>,
    },
    /// The array named a fit style pdfcer does not know.
    ///
    /// Preserved by name rather than collapsed to [`DestView::Absent`]
    /// so that an extension's destination type shows up as *"pdfcer does
    /// not implement `/FitSomething`"* rather than as damage. Counted in
    /// [`OutlineDiagnostics::unknown_views`].
    Unknown {
        /// The unrecognised fit name, verbatim.
        fit: Name,
    },
    /// The array carried no fit-style name at all — it was empty, held
    /// only a page, or its second element was not a name.
    ///
    /// Malformed: §12.3.2 requires the style. Counted in
    /// [`OutlineDiagnostics::malformed_views`].
    Absent,
}

impl DestView {
    /// `/FitR`'s rectangle as `[left, bottom, right, top]`, when all four
    /// parameters were present and numeric.
    ///
    /// Returns `None` for every other variant *and* for a `/FitR` whose
    /// array was short — the caller that wants to draw or scroll to the
    /// rectangle needs all four or none of them, and forcing that
    /// through one accessor is what stops a partial rectangle being
    /// completed with plausible defaults.
    #[must_use]
    pub const fn rect(&self) -> Option<[f64; 4]> {
        match *self {
            Self::FitR {
                left: Some(l),
                bottom: Some(b),
                right: Some(r),
                top: Some(t),
            } => Some([l, b, r, t]),
            _ => None,
        }
    }

    /// Whether an `/XYZ` destination asks the viewer to **retain** the
    /// current zoom.
    ///
    /// True when `zoom` is `null`, and equally true when it is literal
    /// `0` — Table 151 states that equivalence verbatim, so this is a
    /// spec rule rather than a viewer convention.
    ///
    /// **The zero-means-null rule is `zoom`-only.** It does *not* extend
    /// to `left` or `top`, where `0` is a genuine coordinate: the
    /// standard's own worked example uses `/XYZ 0 792 0` to mean "top of
    /// the page, retain zoom", with a literal `left` of 0 and a
    /// retain-zoom of 0 side by side in the same array. A reader that
    /// generalised the rule to all three parameters would break exactly
    /// that example. Returns `false` for every non-`/XYZ` variant, which
    /// have no zoom to retain.
    #[must_use]
    pub fn zoom_is_retain(&self) -> bool {
        match *self {
            Self::Xyz { zoom, .. } => match zoom {
                None => true,
                Some(value) => value == 0.0,
            },
            _ => false,
        }
    }
}

impl Destination {
    /// A short log token naming this destination's kind.
    #[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
    #[must_use]
    pub const fn kind_token(&self) -> &'static str {
        match self {
            Self::Page { .. } => "explicit",
            Self::Named { .. } => "named",
            Self::Remote { .. } => "remote",
            Self::UnmappedPage { .. } => "unmapped-page",
            Self::NonNavigation { .. } => "non-navigation",
        }
    }
}

/// Build an **explicit** destination array (§12.3.2.2 Table 151) from a page
/// and a parsed view.
///
/// The inverse of the reader in [`crate::outline`], and deliberately written
/// as its mirror: each arm emits exactly the array the corresponding arm
/// parses, so a read-modify-write round trip through pdfcer is lossless for
/// every view type.
///
/// Returns the refusal word for `EditError::UnsupportedDestination` on the
/// two shapes the reader produces but the writer must not emit — see the
/// comment on those arms.
///
/// `None` parameters are written as `null` rather than omitted. Table 151's
/// arrays are **positional** — `[page /FitR left bottom right top]` — so
/// dropping a `None` would shift every later parameter into the wrong slot,
/// turning "fit this rectangle, leave the top alone" into a different
/// rectangle entirely.
#[doc(hidden)] // workspace-internal: called by pdfcer-core, not API
pub fn dest_array(page: ObjId, view: &DestView) -> Result<Vec<Object>, &'static str> {
    fn num(v: Option<f64>) -> Object {
        v.map_or(Object::Null, Object::Real)
    }
    let mut out = vec![Object::Reference(page)];
    match view {
        DestView::Xyz { left, top, zoom } => {
            out.push(Object::Name(Name::from(b"XYZ")));
            out.push(num(*left));
            out.push(num(*top));
            out.push(num(*zoom));
        }
        DestView::Fit => out.push(Object::Name(Name::from(b"Fit"))),
        DestView::FitH { top } => {
            out.push(Object::Name(Name::from(b"FitH")));
            out.push(num(*top));
        }
        DestView::FitV { left } => {
            out.push(Object::Name(Name::from(b"FitV")));
            out.push(num(*left));
        }
        DestView::FitR {
            left,
            bottom,
            right,
            top,
        } => {
            out.push(Object::Name(Name::from(b"FitR")));
            out.push(num(*left));
            out.push(num(*bottom));
            out.push(num(*right));
            out.push(num(*top));
        }
        DestView::FitB => out.push(Object::Name(Name::from(b"FitB"))),
        DestView::FitBH { top } => {
            out.push(Object::Name(Name::from(b"FitBH")));
            out.push(num(*top));
        }
        DestView::FitBV { left } => {
            out.push(Object::Name(Name::from(b"FitBV")));
            out.push(num(*left));
        }
        // The two reader-only shapes, refused rather than written.
        //
        // `Unknown` is the one that looks writable and is not: the reader
        // keeps the extension's fit NAME but discards its parameters, so
        // re-emitting it would produce `[page /FitSomething]` with the
        // arguments silently gone. A destination that jumps to the right
        // page with the wrong view is worse than a refusal, because nothing
        // about it looks broken.
        DestView::Unknown { .. } => return Err("unknown-fit"),
        DestView::Absent => return Err("no-fit-style"),
    }
    Ok(out)
}
