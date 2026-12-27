//! What a layout returns: pages, items, warnings, and the error type.

use super::*;

/// A rectangle in points, origin at the page's top-left, `y` downward (the
/// XFA coordinate system, Ch.2 p.36).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LayoutRect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
}

/// One placed container.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LayoutItem {
    /// What it is.
    pub kind: ContainerKind,
    /// Its `name`, if any.
    pub name: Option<String>,
    /// Child indices from [`Template::element`] to its template node.
    pub path: Vec<usize>,
    /// Its nominal extent on the page.
    pub rect: LayoutRect,
    /// Page background (direct content of the `pageArea`), drawn under the
    /// foreground.
    pub background: bool,
    /// `false` for `presence="invisible"`: it takes space but does not draw.
    pub visible: bool,
    /// Index into [`LayoutPage::content_areas`] for foreground content.
    pub content_area: Option<usize>,
    /// Set when a split cut this container: where `rect` lies in it.
    pub fragment: Option<Fragment>,
    /// Its `rotate`, counter-clockwise: 0, 90, 180 or 270. `rect` is then
    /// the rotated extent; the unrotated one has `w`/`h` swapped at 90/270.
    pub rotate: u16,
}

/// One laid-out page.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LayoutPage {
    /// Path from [`Template::element`] to the `pageArea` it instantiates.
    pub page_area: Vec<usize>,
    /// The `pageArea`'s `name`, if any.
    pub name: Option<String>,
    /// Page width in points, from `medium`.
    pub width: f64,
    /// Page height in points.
    pub height: f64,
    /// The `contentArea` rectangles, in document order.
    pub content_areas: Vec<LayoutRect>,
    /// Placed containers, background first, then in document order.
    pub items: Vec<LayoutItem>,
    /// This page's 1-based number in the layout.
    pub number: usize,
    /// How many pages the layout has.
    pub count: usize,
    /// Which instance of [`Self::page_area`] this page is, from 0, counted
    /// over the whole layout.
    pub instance: usize,
    /// The per-page values of its page-background fields
    /// ([`crate::PageBackgroundData::PerPage`]), which painting sets in
    /// place of the merged template's.
    pub values: Vec<crate::PageValue>,
}

/// Something layout did that the template did not say exactly. Each one is
/// disclosed to the operator by whatever renders or saves the layout.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LayoutWarning {
    /// A `row`/`rl-row` container outside a table, laid as positioned
    /// (Ch.8 p.282).
    InappropriateLayout {
        /// Its template path.
        path: Vec<usize>,
        /// Its strategy.
        strategy: LayoutStrategy,
    },
    /// `pageSet@relation` is a qualified pagination, laid as
    /// ordered-occurrence.
    QualifiedPagination,
    /// A page-background-only `pageArea` with unbounded `occur@max`, treated
    /// as one instance (Ch.8 p.301).
    UnboundedBoilerplate {
        /// Its template path.
        path: Vec<usize>,
    },
    /// A break target names no single `pageArea`/`contentArea`; layout went
    /// to the next one instead (Ch.9 p.361).
    InvalidBreakTarget {
        /// Path of the object carrying the break.
        path: Vec<usize>,
        /// The `target` as written.
        target: String,
    },
    /// An `overflow@leader`/`@trailer` item names no single `subform` or
    /// `subformSet`, or `overflow@target` no single `contentArea` or
    /// `pageArea`; it was skipped (Ch.8 p.323, Ch.17 p.791).
    InvalidOverflowTarget {
        /// Path of the object asserting the overflow.
        path: Vec<usize>,
        /// The list item as written.
        target: String,
    },
    /// A `bookend@leader`/`@trailer` names no single `subform` or
    /// `subformSet`, or one already being laid as a bookend of itself or
    /// a container (a cycle); it was skipped (Ch.17 p.625).
    InvalidBookendTarget {
        /// Path of the object asserting the bookend.
        path: Vec<usize>,
        /// The target as written.
        target: String,
    },
    /// A `min*` exceeded its `max*`; the two were swapped (Ch.8 p.276).
    MinGreaterThanMax {
        /// Its template path.
        path: Vec<usize>,
        /// The `min*` attribute.
        attribute: &'static str,
    },
    /// A resolved coordinate was negative (gap G-L1).
    NegativeCoordinate {
        /// Its template path.
        path: Vec<usize>,
    },
    /// A measurement whose unit this layout cannot resolve was ignored.
    UnresolvedMeasurement {
        /// Its template path.
        path: Vec<usize>,
        /// The attribute.
        attribute: &'static str,
    },
    /// The page areas ran out; this top-level object and everything after it
    /// was discarded (Ch.8 p.301, gap G-L6).
    ContentDiscarded {
        /// Its template path.
        path: Vec<usize>,
    },
    /// An object taller than an empty content area of a flowed root, and
    /// not splittable there, was placed past the area's bottom edge (Ch.8
    /// p.295).
    ContentOverflow {
        /// Its template path.
        path: Vec<usize>,
    },
    /// A `keep` asserts `pageArea`, which Adobe ignores; laid per
    /// [`LayoutOptions::page_area_keep`] (gap G-L12).
    PageAreaKeep {
        /// Its template path.
        path: Vec<usize>,
    },
    /// [`MAX_LAYOUT_PAGES`] was reached.
    PageLimit,
    /// [`MAX_LAYOUT_ITEMS`] was reached.
    ItemLimit,
}

/// The result of [`layout_template`].
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct XfaLayout {
    /// The pages, in order.
    pub pages: Vec<LayoutPage>,
    /// What to disclose, in the order it happened, without repeats.
    pub warnings: Vec<LayoutWarning>,
}

/// Why a template could not be laid out at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum LayoutError {
    /// The template has no root `subform`.
    #[error("the XFA template has no root subform")]
    NoRootSubform,
    /// The root subform has no `pageSet` with a usable `pageArea` (fatal,
    /// Ch.8 p.296).
    #[error("the XFA template has no page area to lay content into")]
    NoPageArea,
}
