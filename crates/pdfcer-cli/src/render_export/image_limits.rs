//! The image-decode budget for render verbs (decision 227): resolved from
//! `--max-image-memory`/`--max-image-pixels`, the settings of the same
//! names, and the machine (`pdfcer-host`), and disclosed when it refuses.

use pdfcer_host::{BudgetSource, DecodeLimits, DerivedLimits};
use pdfcer_image_codec::SizeLimit;
use pdfcer_settings::{Settings, format_image_memory, parse_image_memory, parse_pixel_cap};

use crate::exit;

/// `--max-image-memory` and `--max-image-pixels` as typed.
#[derive(Clone, Copy, Default)]
pub(crate) struct ImageLimitFlags<'a> {
    /// `--max-image-memory`.
    pub(crate) max_image_memory: Option<&'a str>,
    /// `--max-image-pixels`.
    pub(crate) max_image_pixels: Option<&'a str>,
}

/// The limits for this run: a flag beats its setting, a setting beats the
/// machine. The derived budget and its source are reported on stderr when
/// the flag is given (`--max-image-memory auto` prints the machine
/// default) or a setting supplies it; a refusal is always reported
/// ([`report_refusals`]).
///
/// # Errors
///
/// `RUNTIME_ERROR`, after naming the flag, when a flag value cannot be
/// read: a mistyped budget that ran under the default would look like the
/// flag working.
pub(crate) fn resolve(
    verb: &str,
    settings: &Settings,
    flags: ImageLimitFlags<'_>,
) -> Result<DecodeLimits, u8> {
    let memory = match flags.max_image_memory {
        Some(text) => parse_image_memory(text).map_err(|e| refuse(verb, "memory", &e))?,
        None => settings.max_image_memory,
    };
    let pixels = match flags.max_image_pixels {
        Some(text) => parse_pixel_cap(text).map_err(|e| refuse(verb, "pixels", &e))?,
        None => settings.max_image_pixels,
    };
    let derived = pdfcer_host::decode_limits(memory, pixels);
    // `--max-image-memory auto` is how an operator asks what the machine
    // default came to.
    if flags.max_image_memory.is_some() || derived.source == BudgetSource::Operator {
        eprintln!("pdfcer: note: {}", describe(&derived));
    } else if let Some(cap) = derived.limits.max_pixels {
        eprintln!("pdfcer: note: image pixel cap {cap} (`max_image_pixels`)");
    }
    Ok(derived.limits)
}

fn refuse(verb: &str, what: &str, err: &dyn std::fmt::Display) -> u8 {
    eprintln!("pdfcer: {verb}: --max-image-{what}: {err}");
    exit::RUNTIME_ERROR
}

/// `image memory budget 8gib (set by the operator), pixel cap off`.
fn describe(derived: &DerivedLimits) -> String {
    let cap = derived
        .limits
        .max_pixels
        .map_or_else(|| "off".to_owned(), |p| p.to_string());
    format!(
        "image memory budget {} ({}), pixel cap {cap}",
        format_image_memory(Some(derived.limits.memory_budget)),
        derived.source.describe()
    )
}

/// `2 image(s) drawn at reduced size to fit the memory budget; largest
/// 400x400 decoded at 100x100`, or `None` when every image was drawn from
/// its full decode. The count is of draws
/// (`pdfcer_render::Diagnostics::images_reduced`).
pub(crate) fn reduced_line(d: &pdfcer_render::Diagnostics) -> Option<String> {
    let largest = d.largest_reduction?;
    let ((w, h), (dw, dh)) = (largest.declared, largest.decoded);
    Some(format!(
        "{} image(s) drawn at reduced size to fit the memory budget; largest {w}x{h} decoded at {dw}x{dh}",
        d.images_reduced
    ))
}

/// The count of images drawn from a reduced decode with the largest
/// reduction and how to override it, then one note per limit that refused
/// an image this render, naming the largest refusal's needed and allowed
/// figures and how to override it.
pub(crate) fn report_refusals(d: &pdfcer_render::Diagnostics) {
    if let Some(line) = reduced_line(d) {
        eprintln!("pdfcer: note: {line}");
        eprintln!(
            "pdfcer: note: raise --max-image-memory or the `max_image_memory` setting to draw reduced images in full"
        );
    }
    if d.images_over_limit == 0 {
        return;
    }
    eprintln!(
        "pdfcer: note: {} image(s) left out: predicted to exceed an image limit",
        d.images_over_limit
    );
    for r in &d.largest_over_limit {
        let (flag, setting) = match r.limit {
            SizeLimit::OperatorPixelCap => ("--max-image-pixels", "max_image_pixels"),
            _ => ("--max-image-memory", "max_image_memory"),
        };
        eprintln!(
            "pdfcer: note: the largest needs {} {} against an allowed {} ({}); raise {flag} or the `{setting}` setting to draw it",
            r.needed,
            r.limit.unit(),
            r.allowed,
            r.limit.refusal_key(),
        );
    }
}
