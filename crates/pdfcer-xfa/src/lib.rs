//! XFA forms for pdfcer (decision 204): which kind a document carries
//! (ISO 32000-1 §12.7.8, Table 28), and the XDP packets, template, data merge,
//! layout and page painting behind a dynamic form.
//!
//! `pdfcer-core` re-exports this crate as `pdfcer_core::xfa` and fills and
//! materialises fields through it; `pdfcer-render` paints XFA pages with it.
//! No GUI or network dependency; builds for wasm32.
//!
//! [`pdfcer_forms::forms::XfaPresence`] says an `/AcroForm /XFA` layer exists, which
//! is equally true of a static form (real PDF pages beside the XML) and a
//! dynamic one (one placeholder page; the real pages exist only once an XFA
//! engine lays the template out). [`form_kind`] tells the two apart.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented
)]

mod fillable;
mod fonts;
mod images;
mod layout;
mod merge;
mod packets;
mod paint;
mod picture;
mod relevant;
mod som_name;
mod template;
#[doc(hidden)]
pub mod verbs;
mod widget;

pub use layout::{
    Fragment, LayoutError, LayoutItem, LayoutOptions, LayoutPage, LayoutRect, LayoutWarning,
    MAX_LAYOUT_ITEMS, MAX_LAYOUT_PAGES, NegativeCoordinates, NestedOverflow, OddRotate,
    PageAreaKeep, TableCellHeight, TiledSplit, XfaLayout, layout_template, layout_template_with,
    layout_template_with_images,
};

#[doc(hidden)] // workspace-internal: pdfcer-core's XFA fill verbs
pub use fillable::{FillField, FillKind, FillValue, plan as plan_fields};
pub use fillable::{XfaFieldNote, XfaFieldNoteKind};
pub use fonts::{FontProgramKind, XfaFace, XfaFaceSource, XfaFontProgram, XfaFonts, winansi_chars};
pub use images::{MAX_XFA_IMAGE_BYTES, XfaImages};
#[doc(hidden)] // workspace-internal: pdfcer-core's XFA fill verbs
pub use merge::fill::plan_fill;
pub use merge::fill::{XfaFieldRef, XfaFillError, XfaFillOutcome};
pub use merge::{
    BareRef, BindItemsMissing, BindItemsRepeat, BindItemsUnbound, BoundValue, ChoiceInstances,
    DataAttributes, DataCreation, GlobalExclGroup, GlobalScope, MergeOptions, MergeWarning,
    MergeWarningKind, MergedForm, PageBackgroundData, PageValue, ScopeSearch, merge_data,
};
pub use packets::{MAX_XDP_LEN, MAX_XML_DEPTH, XdpDocument, XdpPacket, XfaError, read_xdp};
#[doc(hidden)] // workspace-internal: pdfcer-core's XFA fill verbs
pub use packets::{parse_xdp, read_xdp_sources};
pub use paint::{
    ArcCircle, ArcFill, CaptionFont, CheckCaption, CheckEdge, DashCaps, DashLengths, EdgePlacement,
    FieldOutput, FontEmbedding, FontWeight, ImageOverflow, ImagePlacement, ImageStreams, Medium,
    MissingFill, PaintNote, PaintNoteKind, PaintOptions, PaintedFont, PaintedImage, PaintedPage,
    PaintedWidget, PictureRounding, Stipple, ThreeDStroke, paint_page, paint_page_with,
    paint_page_with_images,
};
pub use relevant::{ViewMatch, Views};
pub use som_name::template_path_for_field;
pub use template::{
    AnchorType, ContainerKind, LayoutStrategy, Measurement, Occur, Presence, Template, XfaNode,
    read_template,
};
pub use verbs::sync::XfaSync;
pub use widget::{ChoiceOpen, FieldWidget, field_widget};

pub use pdfcer_model::xfa_kind::{XfaFormKind, form_kind};
