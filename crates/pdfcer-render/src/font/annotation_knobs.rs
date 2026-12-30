//! Annotation-drawing knobs on [`RenderOptions`]: the consuming builders an
//! out-of-crate caller needs because the struct is `#[non_exhaustive]`.

use super::RenderOptions;

impl RenderOptions {
    /// Set what is painted for a multi-entry `/AP` `/N` with no `/AS`,
    /// returning `self` for chaining. See [`RenderOptions::missing_as`].
    #[must_use]
    pub fn with_missing_as(
        mut self,
        policy: pdfcer_annot::options::MissingAppearanceState,
    ) -> Self {
        self.missing_as = policy;
        self
    }

    /// Set how a markup annotation with no `/AP` is painted, returning
    /// `self` for chaining. See [`RenderOptions::markup_without_ap`].
    #[must_use]
    pub const fn with_markup_without_ap(mut self, mode: crate::MarkupWithoutAp) -> Self {
        self.markup_without_ap = mode;
        self
    }

    /// Set what a no-`/AP` `/FreeText`'s `/C` colours, returning `self` for
    /// chaining. See [`RenderOptions::free_text_c`].
    #[must_use]
    pub const fn with_free_text_c(mut self, mode: crate::FreeTextC) -> Self {
        self.free_text_c = mode;
        self
    }

    /// Set whether an annotation's `/CA` is applied over its appearance
    /// stream, returning `self` for chaining. See
    /// [`RenderOptions::annotation_opacity`].
    #[must_use]
    pub const fn with_annotation_opacity(mut self, mode: crate::AnnotationOpacity) -> Self {
        self.annotation_opacity = mode;
        self
    }
}
