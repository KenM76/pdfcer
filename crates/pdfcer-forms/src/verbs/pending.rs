//! The widget values a command has staged but not yet committed.

use pdfcer_model::object::ObjId;
use pdfcer_model::page_tree;

use crate::annot_author;

/// **What a command has STAGED for one widget but has not yet committed**
/// (`Pass 187.0`, generalising `Pass 177.0`'s `pending_rotation`).
///
/// # Why the regenerator cannot just read the widget
///
/// Every appearance rebuild goes through one function (`R92`), and every
/// caller of it reaches that function holding a `forms::Field` snapshot taken
/// **before** the caller staged its own writes. `edit_widget` reads the field,
/// builds a new `/Rect` / `/MK` dictionary, pushes it onto `objects`, and only
/// then asks for a redraw — at which point `field.widgets[i]` still describes
/// the widget as it was a moment ago.
///
/// Passing the staged values explicitly is honest. The two alternatives are
/// worse in specific ways:
///
/// - **Re-reading `self.core.state`** would make a half-applied session a second
///   source of truth for one fact, which `Pass 177.0` rejected by name.
/// - **Re-parsing the `objects` vector** would work, but it makes the
///   regenerator depend on the shape of a command under construction, and
///   nothing would fail if a caller later staged its `/Rect` through a
///   different write.
///
/// # Why it grew from a tuple to a struct
///
/// It carried the rotation alone and needed the rect and the caption too, and
/// three parallel `Option<(ObjId, T)>` parameters on a function that already
/// takes ten is how a caller comes to pass the right value in the wrong slot.
/// One `id` for the widget, one field per staged value.
///
/// `id` is `None` for a caller with nothing staged — `edit_field` and
/// `set_field_value` change no widget geometry — and the accessors then
/// return `None` for every widget, so the snapshot is used unchanged.
#[derive(Debug, Clone, Default)]
#[allow(missing_docs)] // each field is explained on the struct
pub struct PendingWidgetEdit {
    /// The widget these staged values belong to. `None` = nothing staged.
    pub id: Option<ObjId>,
    /// `/MK` `/R`, counterclockwise degrees.
    pub rotation: Option<i64>,
    /// `/Rect`, already normalised.
    pub rect: Option<page_tree::Rect>,
    /// `/MK` `/CA`, the normal caption. `Some("")` means it was REMOVED —
    /// which for a push button is a real state, not an absence, because the
    /// caption is baked into the artwork and an emptied one must be redrawn
    /// away rather than left on the plate.
    pub caption: Option<String>,
    /// `/MK` `/BG` and `/BC` **as this command is about to write them** —
    /// already merged over whatever the widget carried, so the regenerator
    /// gets one resolved answer rather than a patch it has to apply itself.
    ///
    /// `None` = this command is not touching either colour, and the redraw
    /// reads the widget's own. `Pass 308.0`.
    pub chrome: Option<annot_author::WidgetChrome>,
    /// `WidgetEdit::foreign_appearance`: a foreign check box or radio
    /// button's artwork may be replaced with pdfcer's.
    pub replace_foreign: bool,
    /// A push button's icon as this command leaves it; `Some(None)` = no
    /// icon. `None` = not touched, and the redraw reads the widget's own.
    pub icon: Option<Option<(annot_author::ButtonIcon, ObjId)>>,
    /// A list box's selection and `/TI` as this command writes them. FIELD
    /// level, so not scoped by `id`. `None` = read from the field.
    pub list_selection: Option<crate::field_display::ListSelection>,
    /// The `/RV` this command writes; `Some(None)` = it removes `/RV`.
    /// FIELD level. `None` = read from the field.
    pub rich_value: Option<Option<Vec<u8>>>,
}

impl PendingWidgetEdit {
    /// The staged rotation for `id`, or `None` if this pending edit is about a
    /// different widget (or about nothing).
    pub fn rotation_for(&self, id: ObjId) -> Option<i64> {
        self.id.filter(|p| *p == id).and(self.rotation)
    }

    /// The staged `/Rect` for `id`. Same scoping rule as
    /// [`Self::rotation_for`] — a field's OTHER widgets keep their own
    /// geometry, which is what makes a radio group survive one button being
    /// resized.
    pub fn rect_for(&self, id: ObjId) -> Option<page_tree::Rect> {
        self.id.filter(|p| *p == id).and(self.rect)
    }

    /// The staged `/MK` colours for `id`, scoped to that widget like every
    /// other field here — a radio group's other buttons keep their own.
    pub fn chrome_for(&self, id: ObjId) -> Option<annot_author::WidgetChrome> {
        self.id.filter(|p| *p == id).and(self.chrome.clone())
    }

    /// Whether foreign button artwork on `id` may be replaced.
    pub fn replace_foreign_for(&self, id: ObjId) -> bool {
        self.replace_foreign && self.id == Some(id)
    }

    /// The staged icon for `id`; `None` = not staged.
    pub fn icon_for(&self, id: ObjId) -> Option<Option<(annot_author::ButtonIcon, ObjId)>> {
        self.id.filter(|p| *p == id).and(self.icon)
    }

    /// The staged caption for `id`.
    pub fn caption_for(&self, id: ObjId) -> Option<&str> {
        if self.id == Some(id) {
            self.caption.as_deref()
        } else {
            None
        }
    }
}
