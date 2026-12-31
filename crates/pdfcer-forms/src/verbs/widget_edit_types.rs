//! A widget edit request and its outcome (`WidgetEdit`, `WidgetEditOutcome`), with the
//! button-icon and foreign-appearance choices it carries.

use pdfcer_annot::style::{BorderSpec, Visibility};
use pdfcer_annot::verbs::ap_opacity::OpacityAppearance;
use pdfcer_import::image_import::ImportedImage;
use pdfcer_model::page_tree;

use super::outcome::LayoutDisclosure;
use super::resize_options::ResizeOptions;
use crate::annot_author::restyle::StyleEdit;
use crate::annot_author::{self, CaptionPosition};

/// A **partial update to one widget's** properties (`Pass 134.0`) — the
/// annotation half, independent per placement.
///
/// See `FieldEdit` for why the two halves are separate types. In one
/// sentence: a field with three widgets has one "required" and three
/// borders.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct WidgetEdit {
    /// `/Rect` — the widget's rectangle in default user space, **replacing**
    /// the existing one.
    ///
    /// # This is the RESIZE half, and it is why the appearance is rebuilt
    ///
    /// `EditSession::move_widget` translates and deliberately does **not**
    /// regenerate: §12.5.5's algorithm makes matrix **A** a pure translation
    /// for a pure translation, so the baked `/AP` stays exact. A resize is a
    /// different matter — the same algorithm SCALES the appearance to the new
    /// rectangle, so a text field made twice as wide would show text twice as
    /// wide rather than more room for text. So this verb rebuilds the
    /// appearance whenever the extent changes, and skips the rebuild when it
    /// has not (a pure translation), which keeps the cheap case cheap and the
    /// correct case correct.
    pub rect: Option<page_tree::Rect>,
    /// `/BS` — border style and width (§12.5.4 Table 166).
    pub border: Option<BorderSpec>,
    /// `/BS` `/D` — the dash pattern: `Set` writes it, `Clear` removes it
    /// (Table 166's `[3]` then applies), `None` leaves it. Drawn only when the
    /// border is `Dashed`. See [`Self::with_border_dash`].
    pub border_dash: Option<StyleEdit<annot_author::BorderDash>>,
    /// `/F` — where this widget is visible (§12.5.3 Table 165).
    pub visibility: Option<Visibility>,
    /// `/MK` `/CA` — the widget's normal caption (Table 189).
    ///
    /// On a push button this is not cosmetic: a push button has no `/V` at
    /// all (§12.7.4.2.2), so the caption is the only thing distinguishing
    /// *Submit* from *Reset* to anyone reading the field list. `Some("")`
    /// removes it.
    ///
    /// **Since `Pass 187.0` this also redraws the artwork.** A push button's
    /// caption is drawn into its plate, so writing `/MK` `/CA` alone left the
    /// button showing its previous word.
    pub caption: Option<String>,
    /// `/MK` `/BG` — the widget's **background (fill) colour** (Table 189).
    ///
    /// `Some(MkColor::None)` writes the empty array, which Table 189 defines
    /// as *"no colour"* and which is **not** the same as removing the key —
    /// the same three-state contract [`crate::forms::Widget::background`]
    /// reads back, so a value survives a round trip unchanged.
    ///
    /// On a check box or radio button this is the fill behind the tick, which
    /// is the property an operator reaches for most often after the box
    /// itself.
    ///
    /// `None` means *this edit does not touch the key*;
    /// [`MkColorEdit::Remove`] means *take it away* — see the enum for why
    /// those had to become three states rather than two (`Pass 308.3`).
    pub background: Option<MkColorEdit>,
    /// `/MK` `/BC` — the widget's **border colour** (Table 189).
    ///
    /// # Both of these existed on ONE side each until 2026-09-07
    ///
    /// pdfcer **wrote** `/BC` at field creation — hard-coded black — and never
    /// read it; it **read** `/BG` and never wrote it. Read and write sat on
    /// opposite keys of the same dictionary, so a shell could see a background
    /// colour it could not change and change a border colour it could not see.
    /// Neither key round-tripped. These two fields and
    /// [`crate::forms::Widget::border_color`] close it in both directions.
    ///
    /// **Not `/BS`.** [`Self::border`] is the border's *style and width*
    /// (Table 166); this is its *colour* (Table 189). Different dictionaries,
    /// independently present, and a caller that conflates them draws the wrong
    /// box.
    ///
    /// # The "honest limit" that stood here is RETIRED
    ///
    /// This paragraph said, at length, that **pdfcer's own renderer does not
    /// paint `/MK` colours** — R43's named-not-painted case — and that
    /// painting them would mean changing the shared appearance builder a fill
    /// also uses, or building a second generator against `R92`.
    ///
    /// `Pass 308.0` did the first of those and it was neither: the builders
    /// take the colour **per call site**, so a fill still passes
    /// [`crate::annot_author::WidgetChrome::default`] and is untouched. Both
    /// colours are baked into the `/AP` now, and a colour-only edit redraws.
    ///
    /// The struck reasoning is noted rather than deleted because it was
    /// *correct about the constraint and wrong about the conclusion* — the
    /// obstacle was real and was removable, and a reader who remembers the
    /// limit needs to see that it moved rather than wonder whether they
    /// misremembered it.
    pub border_color: Option<MkColorEdit>,
    /// **How the resize treats things that are not the box** — the same three
    /// answers [`ResizeOptions`] carries, for the same reasons, spelled
    /// identically (`Pass 187.0`).
    ///
    /// # Why this is a whole `ResizeOptions` and not three new fields
    ///
    /// `pdfcer-gui` shipped the operator's own drawing-program-style switches — *Scale
    /// line weight*, *Keep the inner margins the same size*, *Allow the
    /// artwork to distort* — on 2026-08-28, and they were **structurally
    /// unreachable from a form field**: the markup branch of its resize
    /// passes them to `EditSession::resize_annotation`, the form-field
    /// branch twenty lines later builds a `WidgetEdit`, and a `WidgetEdit` had
    /// nowhere to put them. `resize_annotation` refuses a `/Widget` by name,
    /// so there was no route round it either.
    ///
    /// Reusing the type rather than copying its three fields is deliberate and
    /// they asked for it in as many words — *"field names copied from
    /// `ResizeOptions` verbatim, including the opt-**out** spelling of
    /// `keep_rect_differences`, so a shell cannot mirror them wrongly."* Two
    /// structures with the same meaning and different spellings is how a front
    /// end comes to invert a flag.
    ///
    /// # What each one reaches on a widget
    ///
    /// - [`ResizeOptions::scale_stroke_width`] — scales `/BS` `/W`. Widgets
    ///   carry `/BS` routinely, so this is the one that bites most often.
    /// - [`ResizeOptions::keep_rect_differences`] — `/RD`. A widget rarely has
    ///   one (it is a markup-annotation key), so this is usually inert. It is
    ///   accepted anyway rather than rejected, because a shell that must
    ///   remember *which* of two identical-looking option sets omits a field
    ///   is a shell that will eventually pass the wrong one.
    /// - [`ResizeOptions::allow_appearance_distortion`] — proceed when the
    ///   appearance cannot be rebuilt. **Default `false`, and that is a
    ///   behaviour change**: this verb used to proceed and disclose. See
    ///   `EditSession::edit_widget`'s own documentation for the argument.
    pub resize: ResizeOptions,
    /// Whether this edit may replace a button's appearance that another
    /// producer drew. Default [`ForeignAppearance::ReplaceOnIconEdit`]: an
    /// icon or caption-position edit redraws a foreign push button, any other
    /// edit keeps foreign artwork. See [`ForeignAppearance`].
    pub foreign_appearance: ForeignAppearance,
    /// A push button's icon, `/MK /I` (ISO 32000-1 §12.5.6.19 Table 189):
    /// set from an image, or cleared. `None` leaves whatever icon the
    /// widget has, including another producer's. See
    /// [`Self::with_button_icon`].
    pub button_icon: Option<ButtonIconEdit>,
    /// A push button's caption position, `/MK /TP` (Table 189). See
    /// [`Self::with_caption_position`].
    pub caption_position: Option<annot_author::CaptionPosition>,
    /// The widget's constant opacity `/CA` (ISO 32000-2 Table 166): set,
    /// or cleared to opaque. `None` leaves it. See [`Self::with_opacity`].
    pub opacity: Option<Option<f64>>,
}

/// What one [`WidgetEdit`] does to a single `/MK` colour entry (Table 189).
///
/// # Why a two-state `Option<MkColor>` could not say this
///
/// The key has **three** reachable states and the read model has always
/// distinguished all three: absent, the empty array (*"no colour"*), and a
/// colour. `WidgetEdit` wrapped its setters in one `Option` whose `None`
/// already meant *this edit does not mention the key*, so
/// `Some(MkColor::None)` was the empty array and **absent had no spelling at
/// all**. Every transition INTO absent was unreachable: the state a widget
/// starts in was a one-way door out of.
///
/// **That is a different RENDERING, not a different byte, wherever a
/// builder's default is not "nothing".** A push button with no `/BG` gets the
/// plate grey; with `/BG []` it gets no plate. An operator who chose *no
/// background* and changed their mind could not get the plate back, because
/// "the plate" is what *absent* means.
///
/// It is currently only a byte for `/BC`, whose absent and empty states both
/// resolve to black in [`crate::annot_author::WidgetChrome::stroke`] — and it
/// stops being only a byte the moment any future default there is not black.
/// Reported by `pdfcer-gui` as `G021`, which is also where that argument comes
/// from.
///
/// R33 is the other half: a widget pdfcer never logically touched should come
/// back byte-identical, and an operator undoing a colour **as an edit** — a
/// later session, a different document — was leaving an `/MK` entry behind in
/// a dictionary that had none.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum MkColorEdit {
    /// Write this colour. [`crate::forms::MkColor::None`] writes Table 189's
    /// **empty array**, which states *no colour* — still a present key.
    Set(crate::forms::MkColor),
    /// REMOVE the key, returning the widget to *the file states nothing about
    /// this* and the builder to its own default.
    ///
    /// When it empties `/MK`, the dictionary goes with it: `edit_widget`
    /// already removes an `/MK` with nothing left in it, so a widget that
    /// never had one is restored rather than left carrying an empty dict.
    Remove,
}

impl MkColorEdit {
    /// The colour this edit leaves the widget with: `None` for a removal —
    /// the key is absent, and the builder's own default stands.
    ///
    /// Named rather than matched at each call site so the regenerator and the
    /// dictionary writer cannot drift into reading it differently, which is
    /// the argument `EditSession::widget_chrome` makes for the pair of keys.
    #[must_use]
    pub const fn resolved(self) -> Option<crate::forms::MkColor> {
        match self {
            Self::Set(c) => Some(c),
            Self::Remove => None,
        }
    }
}

impl WidgetEdit {
    /// An edit that changes nothing. Chain `with_*` calls onto it.
    /// Same `#[non_exhaustive]` reasoning as [`FieldEdit::new`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace `/Rect`. A changed EXTENT rebuilds the appearance; a pure
    /// translation does not.
    #[must_use]
    pub const fn with_rect(mut self, rect: page_tree::Rect) -> Self {
        self.rect = Some(rect);
        self
    }

    /// Set `/BS` — border style and width.
    #[must_use]
    pub const fn with_border(mut self, border: BorderSpec) -> Self {
        self.border = Some(border);
        self
    }

    /// Set (`Some`) or remove (`None`) `/BS` `/D`, the dash pattern a
    /// `Dashed` border is drawn with, and redraw the appearance. The pattern
    /// is kept on any other style, and drawn once the border becomes `Dashed`.
    #[must_use]
    pub fn with_border_dash(mut self, dash: Option<annot_author::BorderDash>) -> Self {
        self.border_dash = Some(dash.map_or(StyleEdit::Clear, StyleEdit::Set));
        self
    }

    /// Set `/F` — where this widget is visible.
    #[must_use]
    pub const fn with_visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = Some(visibility);
        self
    }

    /// Set `/MK` `/CA` — the widget's caption. An empty string removes it.
    #[must_use]
    pub fn with_caption(mut self, caption: impl Into<String>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    /// Set `/MK` `/BG` — the widget's background (fill) colour.
    ///
    /// Pass [`crate::forms::MkColor::None`] to write Table 189's empty array,
    /// which states *no colour* and is not the same as the key being absent.
    #[must_use]
    pub const fn with_background(mut self, colour: crate::forms::MkColor) -> Self {
        self.background = Some(MkColorEdit::Set(colour));
        self
    }

    /// REMOVE `/MK` `/BG`, so the file states nothing about the background and
    /// the builder's own default stands again.
    ///
    /// Not the same as [`Self::with_background`]`(MkColor::None)`, and on a
    /// push button the difference is visible: the empty array means *no
    /// plate*, an absent key means *the plate grey*. See [`MkColorEdit`].
    #[must_use]
    pub const fn without_background(mut self) -> Self {
        self.background = Some(MkColorEdit::Remove);
        self
    }

    /// Set `/MK` `/BC` — the widget's border colour.
    ///
    /// Not the border's *style or width*, which is [`Self::with_border`]
    /// (`/BS`, Table 166). The two are independent dictionaries and a widget
    /// may carry either without the other.
    #[must_use]
    pub const fn with_border_color(mut self, colour: crate::forms::MkColor) -> Self {
        self.border_color = Some(MkColorEdit::Set(colour));
        self
    }

    /// REMOVE `/MK` `/BC`, so the file states nothing about the border colour.
    ///
    /// Absent and empty both stroke black TODAY
    /// ([`crate::annot_author::WidgetChrome::stroke`]), so this is currently a
    /// byte-level difference rather than a visible one — and it is the byte
    /// R33 is about, plus the one that stops being cosmetic the moment any
    /// default here is not black.
    #[must_use]
    pub const fn without_border_color(mut self) -> Self {
        self.border_color = Some(MkColorEdit::Remove);
        self
    }

    /// How the resize treats stroke width, `/RD` and an appearance pdfcer
    /// cannot rebuild (`Pass 187.0`).
    ///
    /// Pass the operator's answer through unchanged. **Do not derive it** —
    /// inferring `scale_stroke_width` from whether the drag was proportional
    /// silently overrides the operator on exactly the resizes where they are
    /// most likely to have had an opinion, which is a workaround `pdfcer-gui`
    /// shipped once and deleted.
    ///
    /// ```
    /// use pdfcer_forms::verbs::resize_options::ResizeOptions;
    /// use pdfcer_forms::verbs::widget_edit_types::WidgetEdit;
    /// let edit = WidgetEdit::new().with_resize(ResizeOptions::new().with_scale_stroke_width(true));
    /// assert!(edit.resize.scale_stroke_width);
    /// assert!(!edit.resize.allow_appearance_distortion, "the other answers are untouched");
    /// ```
    #[must_use]
    pub const fn with_resize(mut self, resize: ResizeOptions) -> Self {
        self.resize = resize;
        self
    }

    /// Set when this edit may replace a button's foreign artwork. See
    /// [`Self::foreign_appearance`].
    ///
    /// ```
    /// use pdfcer_forms::verbs::widget_edit_types::{ForeignAppearance, WidgetEdit};
    /// let edit = WidgetEdit::new().with_foreign_appearance(ForeignAppearance::Replace);
    /// assert_eq!(edit.foreign_appearance, ForeignAppearance::Replace);
    /// assert_eq!(WidgetEdit::new().foreign_appearance, ForeignAppearance::ReplaceOnIconEdit);
    /// ```
    #[must_use]
    pub const fn with_foreign_appearance(mut self, policy: ForeignAppearance) -> Self {
        self.foreign_appearance = policy;
        self
    }

    /// Whether this edit, under its [`ForeignAppearance`], replaces foreign
    /// button artwork it needs redrawn.
    pub(super) const fn replaces_foreign(&self) -> bool {
        self.foreign_appearance.replaces(self.touches_button_icon())
    }
}

/// What happened to a widget's **appearance stream** during an
/// `edit_widget` — the three outcomes, as one
/// value (`Pass 308.1`, request `G020`).
///
/// # Why this exists when two fields already carried it
///
/// [`WidgetEditOutcome::appearance_regenerated`] and
/// [`WidgetEditOutcome::appearance_stale`] together encode the same three
/// states, and a caller that combines them correctly gets the same answer.
/// The trouble is the combination: **`false` + `None` meant two things** —
/// *nothing needed redrawing* and *something did and pdfcer could not*. The
/// second reading was the reality for a colour change for the whole of the
/// time `WidgetEdit::with_background` existed, because the colour never
/// reached `needs_regen` at all.
///
/// `Pass 308.0` fixed that particular case, and this type is the guard
/// against the next one. A shell that matches on an enum cannot silently
/// acquire a fourth meaning for an existing value; a shell that reads a
/// `bool` and a `None` can, and did.
///
/// Both original fields are kept and keep their meanings. This is an
/// addition, not a replacement — `pdfcer-gui` and the CLI both read them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum AppearanceOutcome {
    /// Nothing about this edit could change what is drawn, so nothing was
    /// redrawn. A pure move, a flag change, a `/TU` tooltip.
    ///
    /// **The artwork is correct as it stands** — this is not a limitation
    /// and does not want an operator message.
    ///
    /// The default, so a `WidgetEditOutcome` built by a test or a future
    /// caller that forgets this field claims nothing rather than claiming a
    /// redraw that did not happen.
    #[default]
    NotNeeded,
    /// The appearance stream was rebuilt and now reflects the edit.
    Regenerated,
    /// The edit changed something the artwork depends on, and pdfcer
    /// **could not redraw it**. The value is written to the file and what
    /// the operator sees has not changed.
    ///
    /// **This is the state that owes a disclosure**, and the one the two
    /// older fields could not name. The string is the same sentence
    /// [`WidgetEditOutcome::appearance_stale`] carries — it says which of
    /// the three reasons applies (a signature field, artwork another
    /// producer drew, or a field type pdfcer cannot author) and, where the
    /// geometry also moved, what a viewer will do with the old stream.
    RecordedNotPainted(String),
}

impl AppearanceOutcome {
    /// Whether an operator needs to be told something.
    ///
    /// True only for [`Self::RecordedNotPainted`]. Both other states are
    /// outcomes a form behaves correctly under.
    #[must_use]
    pub const fn needs_disclosure(&self) -> bool {
        matches!(self, Self::RecordedNotPainted(_))
    }
}

/// What `EditSession::edit_widget` changed.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct WidgetEditOutcome {
    /// The field's fully-qualified name, echoed.
    pub name: String,
    /// Which widget of that field, as an index into `forms::Field::widgets`.
    pub index: usize,
    /// The `/Rect` before and after, when the edit moved or resized it.
    pub rect_before: Option<page_tree::Rect>,
    /// The `/Rect` after. `None` when the edit did not touch geometry.
    pub rect_after: Option<page_tree::Rect>,
    /// Whether the extent (not merely the position) changed — the condition
    /// under which the appearance must be rebuilt rather than carried.
    pub resized: bool,
    /// Which of the three things happened to the appearance stream
    /// ([`AppearanceOutcome`]) — **prefer this** to combining the two fields
    /// below, which encode the same answer less safely.
    pub appearance: AppearanceOutcome,
    /// Whether the appearance stream was rebuilt.
    ///
    /// **Key your "the contents were redrawn" message off THIS, never off
    /// [`Self::resized`].** They answered different questions the whole time
    /// and `pdfcer-gui` shipped the wrong one — telling the operator the artwork
    /// had been rebuilt when the outcome said it had not. Since `Pass 187.0`
    /// they agree far more often (a `/Btn` pdfcer drew is now rebuilt), which
    /// makes the remaining disagreement rarer and therefore *more* likely to
    /// be missed.
    pub appearance_regenerated: bool,
    /// `Some((before, after))` when `/BS` `/W` was scaled with the geometry,
    /// `None` when it was left alone (`Pass 187.0`).
    ///
    /// `None` is the default and is a fact worth saying: an operator who
    /// dragged a box 3× larger and expected a heavier border needs telling it
    /// stayed at 1.0 pt. Same field, same meaning and same name as
    /// `AnnotationResize::stroke_width`, because the two verbs now take the
    /// same [`ResizeOptions`].
    ///
    /// Under a **non-uniform** scale there is no exact answer — PDF has one
    /// `w`, not one per axis — so the area-preserving geometric mean is used
    /// and this pair is how that choice is disclosed rather than hidden.
    pub stroke_width: Option<(f64, f64)>,
    /// Whether `/RD` was present, and whether it was scaled (`Pass 187.0`).
    ///
    /// `None` = the widget has no `/RD`, which is the ordinary case (it is a
    /// markup-annotation key). `Some(false)` = present and deliberately left
    /// alone, per [`ResizeOptions::keep_rect_differences`].
    pub rect_differences_scaled: Option<bool>,
    /// **A disclosure, not a statistic.** How many other widgets this field
    /// has that this edit did NOT touch.
    ///
    /// Same reasoning as `WidgetMove::siblings_left_behind`: a field with
    /// widgets on three pages looks like one thing to the operator, and
    /// changing one border while leaving two is a partial result that reads
    /// as a bug later unless it is said out loud.
    pub siblings_untouched: usize,
    /// The widget was resized and its appearance could NOT be rebuilt, so
    /// the old stream is still there and §12.5.5 will STRETCH it to the new
    /// rectangle.
    ///
    /// Non-empty means the widget now renders distorted, and says why. A
    /// push button's baked caption artwork is the ordinary case: pdfcer has
    /// one text-appearance builder (R49) and a button's appearance is not
    /// text laid out by it.
    pub appearance_stale: Option<String>,
    /// What the redrawn appearance decided (rule 4).
    pub layout: LayoutDisclosure,
    /// The redraw **replaced artwork another producer drew** with pdfcer's
    /// own, under [`WidgetEdit::foreign_appearance`]. Only ever true
    /// alongside [`AppearanceOutcome::Regenerated`]; owed a disclosure,
    /// because the widget no longer looks the way its producer drew it.
    pub foreign_appearance_replaced: bool,
    /// Where the widget's opacity shows, when the edit set or cleared it;
    /// `None` when it did not touch `/CA`.
    ///
    /// A reader does not apply `/CA` over an appearance stream (ISO 32000-1
    /// Table 170), so the edit draws it into every stream the widget's `/AP`
    /// names — `/N`, `/R`, `/D`, and each state of a check box or radio
    /// button — and [`OpacityAppearance::Drawn`] says it shows in every
    /// render. `NotDrawn` names why a stream kept as another producer drew
    /// it, or one shared through an `/AP` object, still looks opaque;
    /// clearing the opacity reports `Drawn` once every stream is back to its
    /// look.
    pub opacity_appearance: Option<OpacityAppearance>,
    /// Set when the widget is left translucent (`/CA` below 1) but the
    /// opacity is not drawn into every appearance stream: says which, and
    /// that a reader following the standard shows those opaque.
    pub opacity_disclosure: Option<String>,
}

impl WidgetEdit {
    /// Set the widget's constant opacity `/CA` (ISO 32000-2 Table 166),
    /// `0.0` transparent to `1.0` opaque. Refused outside that range.
    #[must_use]
    pub const fn with_opacity(mut self, opacity: f64) -> Self {
        self.opacity = Some(Some(opacity));
        self
    }

    /// Remove `/CA`, so the widget draws opaque (the default).
    #[must_use]
    pub const fn clearing_opacity(mut self) -> Self {
        self.opacity = Some(None);
        self
    }
}

/// What a [`WidgetEdit`] does to a push button's icon, `/MK /I`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ButtonIconEdit {
    /// Draw this image as the icon: a new form XObject becomes `/MK /I`.
    Set(Box<ImportedImage>),
    /// Remove `/MK /I`, so the button draws its caption alone.
    Clear,
}

impl WidgetEdit {
    /// Give a push button an icon drawn from `image` (`/MK /I`, ISO 32000-1
    /// §12.5.6.19 Table 189).
    ///
    /// The image becomes a form XObject the size of the image in points,
    /// written by the same image writer as `ImportMut::add_image`, so
    /// alpha becomes an `/SMask`. The appearance is redrawn with the icon
    /// placed by `/MK /IF`; a button without `/IF` gets Table 247's default
    /// (always scale, proportionally, centred), which pdfcer writes.
    ///
    /// Without [`Self::with_caption_position`], a button whose `/TP` shows no
    /// icon gets [`CaptionPosition::IconOnly`] when its caption is empty and
    /// [`CaptionPosition::CaptionBelow`] otherwise; a button already laid out
    /// with an icon keeps its `/TP`.
    ///
    /// A field that is not a push button is refused with
    /// `EditError::NotAPushButton`.
    ///
    /// On a push button another producer drew, this replaces its whole `/AP`
    /// (foreign down and rollover states are dropped) unless
    /// [`Self::foreign_appearance`] is [`ForeignAppearance::Keep`].
    ///
    /// ```
    /// # use pdfcer_forms::verbs::widget_edit_types::WidgetEdit;
    /// # use pdfcer_import::image_import;
    /// # fn demo(png: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    /// let edit = WidgetEdit::new().with_button_icon(&image_import::import(png)?);
    /// assert!(edit.button_icon.is_some());
    /// # Ok(())
    /// # }
    /// ```
    #[must_use]
    pub fn with_button_icon(mut self, image: &ImportedImage) -> Self {
        self.button_icon = Some(ButtonIconEdit::Set(Box::new(image.clone())));
        self
    }

    /// Remove a push button's icon (`/MK /I`) and its `/TP`, unless
    /// [`Self::with_caption_position`] also sets one. `/IF` and the rollover
    /// and down icons are left as they are.
    ///
    /// On a push button another producer drew, this replaces its whole `/AP`
    /// (foreign down and rollover states are dropped) unless
    /// [`Self::foreign_appearance`] is [`ForeignAppearance::Keep`].
    ///
    /// ```
    /// use pdfcer_forms::verbs::widget_edit_types::{ButtonIconEdit, WidgetEdit};
    /// let edit = WidgetEdit::new().without_button_icon();
    /// assert_eq!(edit.button_icon, Some(ButtonIconEdit::Clear));
    /// ```
    #[must_use]
    pub fn without_button_icon(mut self) -> Self {
        self.button_icon = Some(ButtonIconEdit::Clear);
        self
    }

    /// Set a push button's caption position, `/MK /TP` (Table 189), and
    /// redraw it. With no icon the button draws its caption alone whatever
    /// the position says.
    ///
    /// On a push button another producer drew, this replaces its whole `/AP`
    /// (foreign down and rollover states are dropped) unless
    /// [`Self::foreign_appearance`] is [`ForeignAppearance::Keep`].
    ///
    /// ```
    /// use pdfcer_forms::{annot_author::CaptionPosition, verbs::widget_edit_types::WidgetEdit};
    /// let edit = WidgetEdit::new().with_caption_position(CaptionPosition::IconOnly);
    /// assert_eq!(edit.caption_position, Some(CaptionPosition::IconOnly));
    /// ```
    #[must_use]
    pub const fn with_caption_position(mut self, position: CaptionPosition) -> Self {
        self.caption_position = Some(position);
        self
    }

    /// Whether this edit touches the icon layout at all.
    pub(super) const fn touches_button_icon(&self) -> bool {
        self.button_icon.is_some() || self.caption_position.is_some()
    }
}

/// When a widget edit may replace button artwork another producer drew
/// ([`WidgetEdit::foreign_appearance`]).
///
/// pdfcer always redraws artwork it drew itself. Foreign artwork is replaced
/// whole: a check box or radio button gets pdfcer's own on and off states
/// from its `/MK` and `/BS`, a push button one new `/AP /N`, and foreign `/D`
/// (down) and `/R` (rollover) states are dropped.
/// [`WidgetEditOutcome::foreign_appearance_replaced`]
/// reports it. A check box whose `/AP /N` names more than one on state is
/// never replaced. Kept artwork is reported as
/// [`AppearanceOutcome::RecordedNotPainted`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ForeignAppearance {
    /// Never replace foreign artwork; the edit is recorded in `/MK` only.
    Keep,
    /// Replace a foreign push button when the edit sets or clears its icon
    /// or sets its caption position: viewers paint `/AP`, not `/MK /I`, so
    /// an icon kept out of the appearance never shows. Other edits keep
    /// foreign artwork, which pdfcer's plain style would otherwise discard.
    #[default]
    ReplaceOnIconEdit,
    /// Replace foreign artwork whenever the edit needs a redraw.
    Replace,
}

impl ForeignAppearance {
    /// Whether an edit that does (`touches_icon`) or does not touch the
    /// icon layout replaces foreign artwork.
    pub(super) const fn replaces(self, touches_icon: bool) -> bool {
        match self {
            Self::Keep => false,
            Self::ReplaceOnIconEdit => touches_icon,
            Self::Replace => true,
        }
    }
}
