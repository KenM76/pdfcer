//! The saved raster choices: applying them to a run's `RenderOptions`, the
//! note that says which are in force, and the `raster-choices` command that
//! shows and saves them.
//!
//! Precedence, lowest first: the renderer's defaults, the saved settings
//! file, then the run's own flag (`crate::raster_flags`). They reach every
//! raster the CLI draws from a PDF page with operator-chosen render
//! settings: `render-page`, `export-image`, `copy-page`, and on Windows
//! `print` where it rasterises. Vector output does not rasterise and is not
//! affected; the rasters a command makes only to measure a page (`ocr`,
//! `inspect-ink`) and XFA layout pages use the renderer's defaults.

use clap::{Args, Subcommand};
use pdfcer_render::RenderOptions;
use pdfcer_settings::{RASTER_CHOICE_KEYS, RasterChoiceSettings, Settings, raster_choice_values};

use crate::exit;
use crate::raster_flags::RasterFlags;

/// `options` under the saved choices, then under `flags`. Prints one note
/// naming each saved choice that is in force and is not the renderer's
/// default.
pub(crate) fn apply(
    options: RenderOptions,
    settings: &Settings,
    flags: RasterFlags,
) -> RenderOptions {
    let saved = &settings.raster_choices;
    if let Some(line) = describe(saved, flags) {
        eprintln!("pdfcer: note: {line}");
    }
    let mut options = options.with_raster_choices(saved);
    flags.apply(&mut options);
    options
}

/// `options` under the choices saved in the settings file, for a command
/// with no raster flags of its own.
#[cfg(windows)]
pub(crate) fn apply_saved(options: RenderOptions) -> RenderOptions {
    let (settings, _) = Settings::load(pdfcer_settings::resolve_store());
    apply(options, &settings, RasterFlags::default())
}

/// `saved raster choices in force: KEY VALUE, ...`, naming each saved
/// choice no flag overrides and that differs from the renderer's default;
/// `None` when there is none.
fn describe(saved: &RasterChoiceSettings, flags: RasterFlags) -> Option<String> {
    let defaults = default_tokens();
    let in_force: Vec<String> = saved
        .iter()
        .zip(defaults)
        .filter_map(|((key, value), default)| {
            let value = value?;
            (value != default && !flags.overrides(key)).then(|| format!("{key} {value}"))
        })
        .collect();
    (!in_force.is_empty()).then(|| {
        format!(
            "saved raster choices in force: {} (see `pdfcer raster-choices`)",
            in_force.join(", ")
        )
    })
}

/// The renderer's default for each of [`RASTER_CHOICE_KEYS`], as the token
/// the settings file writes for it.
fn default_tokens() -> [&'static str; 5] {
    RASTER_CHOICE_KEYS.map(|key| {
        let defaults = RenderOptions::default();
        raster_choice_values(key)
            .unwrap_or_default()
            .iter()
            .copied()
            .find(|token| {
                let mut one = RasterChoiceSettings::default();
                one.set(key, token).is_ok()
                    && same_choices(&defaults, &defaults.clone().with_raster_choices(&one))
            })
            .unwrap_or("default")
    })
}

fn same_choices(a: &RenderOptions, b: &RenderOptions) -> bool {
    a.image_edges == b.image_edges
        && a.text_stroke_width == b.text_stroke_width
        && a.sub_pixel_fill == b.sub_pixel_fill
        && a.glyph_raster == b.glyph_raster
        && a.unregistered_group == b.unregistered_group
}

/// Show or save the raster choices.
#[derive(Args, Debug, Clone)]
pub(crate) struct RasterChoicesArgs {
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand, Debug, Clone)]
enum Action {
    /// Print each raster choice, its saved setting and the value a run
    /// with no flags uses (the default when no action is given).
    Show,
    /// Save one raster choice to the settings file. KEY is image_edges,
    /// text_stroke_width, sub_pixel_fill, glyph_raster or
    /// unregistered_group; VALUE is one of
    /// the values `show` lists for it, or default to leave the choice to
    /// pdfcer. The saved value applies to render-page, export-image,
    /// copy-page, print and print-preview, and to any other program that
    /// reads the same settings file; a flag of the same name overrides it
    /// for one run.
    Set {
        /// The raster choice to save.
        key: String,
        /// The value to save.
        value: String,
    },
}

/// `pdfcer raster-choices [show | set KEY VALUE]`.
pub(crate) fn run(args: RasterChoicesArgs) -> u8 {
    let store = pdfcer_settings::resolve_store();
    let (mut settings, _) = Settings::load(store.clone());
    match args.action.unwrap_or(Action::Show) {
        Action::Show => {
            show(&settings.raster_choices);
            exit::SUCCESS
        }
        Action::Set { key, value } => {
            if let Err(e) = settings.raster_choices.set(&key, &value) {
                eprintln!("pdfcer: raster-choices: {e}");
                return exit::RUNTIME_ERROR;
            }
            if let Err(e) = settings.save(&store) {
                eprintln!("pdfcer: raster-choices: could not save the settings: {e}");
                return exit::RUNTIME_ERROR;
            }
            show(&settings.raster_choices);
            exit::SUCCESS
        }
    }
}

fn show(saved: &RasterChoiceSettings) {
    for ((key, value), default) in saved.iter().zip(default_tokens()) {
        println!(
            "{key} = {}    (this run: {}; values: {})",
            value.unwrap_or("default"),
            value.unwrap_or(default),
            raster_choice_values(key).unwrap_or_default().join(", ")
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::raster_flags::{GlyphRasterArg, ImageEdgesArg};

    #[test]
    fn the_default_tokens_are_the_renderers_defaults() {
        assert_eq!(
            default_tokens(),
            ["snapped", "true_width", "touched", "area", "evaluate"]
        );
    }

    #[test]
    fn a_saved_choice_applies_and_a_flag_overrides_it() {
        let mut saved = RasterChoiceSettings::default();
        saved.set("image_edges", "antialiased").unwrap();
        saved.set("glyph_raster", "fast").unwrap();

        let mut settings = Settings::default();
        settings.raster_choices = saved;
        let unflagged = apply(RenderOptions::default(), &settings, RasterFlags::default());
        assert_eq!(
            unflagged.image_edges,
            pdfcer_render::ImageEdges::Antialiased
        );
        assert_eq!(unflagged.glyph_raster, pdfcer_render::GlyphRaster::Fast);

        let flags = RasterFlags {
            image_edges: Some(ImageEdgesArg::Snapped),
            glyph_raster: Some(GlyphRasterArg::Exact),
            ..RasterFlags::default()
        };
        let flagged = apply(RenderOptions::default(), &settings, flags);
        assert_eq!(flagged.image_edges, pdfcer_render::ImageEdges::Snapped);
        assert_eq!(flagged.glyph_raster, pdfcer_render::GlyphRaster::Exact);
    }

    #[test]
    fn the_note_names_only_saved_choices_that_change_the_raster() {
        let mut saved = RasterChoiceSettings::default();
        assert_eq!(describe(&saved, RasterFlags::default()), None);
        saved.set("image_edges", "snapped").unwrap();
        assert_eq!(
            describe(&saved, RasterFlags::default()),
            None,
            "the default, saved"
        );
        saved.set("sub_pixel_fill", "coverage").unwrap();
        saved.set("glyph_raster", "exact").unwrap();
        assert_eq!(
            describe(&saved, RasterFlags::default()).as_deref(),
            Some(
                "saved raster choices in force: sub_pixel_fill coverage, glyph_raster exact (see `pdfcer raster-choices`)"
            )
        );
        let flags = RasterFlags {
            exact_glyphs: true,
            ..RasterFlags::default()
        };
        assert_eq!(
            describe(&saved, flags).as_deref(),
            Some(
                "saved raster choices in force: sub_pixel_fill coverage (see `pdfcer raster-choices`)"
            )
        );
    }
}
