//! The per-stream lines of `pdfcer optimize`'s report: each change, with
//! its downsample detail, and each skip.

use std::fmt::Write as _;

use pdfcer_core::optimize::{
    ContentChange, Conversion, ImageChange, ImageConvert, ImageEncode, OptimizePlan, RebuildReport,
    SettingSource,
};

/// The changed and skipped streams, as text.
pub(crate) fn changes_text(plan: &OptimizePlan) -> String {
    let mut out = String::new();
    for c in &plan.changes {
        let _ = writeln!(
            out,
            "  {:<8} {:<20} [{}] -> {}  {} -> {} B{}",
            c.id.to_string(),
            c.category.as_str(),
            if c.filters_before.is_empty() {
                "none".to_owned()
            } else {
                c.filters_before.join(" ")
            },
            c.action,
            c.before_bytes,
            c.after_bytes,
            if c.lossy { "  (lossy)" } else { "" }
        );
        if let Some(img) = &c.image {
            out.push_str(&image_text(img));
            out.push_str(&format_text(img, &c.filters_before));
        }
        if let Some(cc) = &c.content {
            out.push_str(&content_text(cc));
        }
    }
    if !plan.skipped.is_empty() {
        let _ = writeln!(out, "skipped: {}", plan.skipped.len());
        for s in &plan.skipped {
            let _ = writeln!(out, "  {:<8} {}: {}", s.id.to_string(), s.action, s.reason);
        }
    }
    out.push_str(&crate::optimize_image_table::images_table(plan));
    out
}

/// The image line under a change: sizes, the placement that limited a
/// downsample, where the method and target came from, and the encoding,
/// JPEG quality and bit depth written.
fn image_text(img: &ImageChange) -> String {
    let (bw, bh) = img.size_before;
    let (aw, ah) = img.size_after;
    let s = &img.settings;
    let mut line = format!("           {bw}x{bh} -> {aw}x{ah} px");
    if img.size_before != img.size_after {
        line.push_str(&format!(", {} ({})", s.method.value, s.method.source));
    }
    if let Some(p) = img.resampled_with {
        line.push_str(&format!(
            ", /Matte soft mask sized with its image {} {} R",
            p.num, p.generation
        ));
    }
    if !img.copies.is_empty() {
        let ids: Vec<String> = img
            .copies
            .iter()
            .map(|c| format!("{} {} R", c.num, c.generation))
            .collect();
        line.push_str(&format!(
            ", identical to {} (planned as one)",
            ids.join(", ")
        ));
    }
    if let Some(p) = s.ppi {
        line.push_str(&format!(", target {} ppi ({})", p.value, p.source));
    }
    if let (Some(b), Some(after)) = (&img.binding, img.binding_ppi_after) {
        line.push_str(&format!(
            "; binding use page {}, {:.0}x{:.0} pt, {:.0} -> {after:.0} ppi",
            b.page,
            b.width_pt,
            b.height_pt,
            b.effective_ppi()
        ));
    }
    line.push_str(&format!("; written as {}", img.encoded_as));
    if !img.candidates.is_empty() {
        let sizes: Vec<String> = img
            .candidates
            .iter()
            .map(|(e, n)| format!("{e} {n} B"))
            .collect();
        line.push_str(&format!(" (auto, smallest of {})", sizes.join(", ")));
    }
    if let Some(v) = img.raises_version {
        line.push_str(&format!(", needs PDF {v}"));
    }
    if let Some(q) = img.jpeg {
        line.push_str(&format!(" quality {} (asked {}", q.used, q.asked));
        if let Some(e) = q.source_estimate {
            line.push_str(&format!(", source about {e}"));
        }
        if let Some(s) = q.ssim {
            let verdict = if s.met { "meets" } else { "misses" };
            line.push_str(&format!(
                ", ssim {} {verdict} {} in {} trials",
                s.achieved, s.target, s.trials
            ));
        }
        line.push(')');
    }
    if img.predicted {
        line.push_str(" with PNG prediction");
    }
    if let Some(n) = img.flate_bytes {
        line.push_str(&format!(" (Flate would be {n} bytes)"));
    }
    if img.bpc.0 != img.bpc.1 {
        line.push_str(&format!(", {} -> {} bit", img.bpc.0, img.bpc.1));
    }
    line.push('\n');
    line
}

/// The format line: filter, colour space and bit depth before and after,
/// and what a colour conversion did.
/// `Flate/DeviceRGB 8 bit -> DCT/DeviceGray 8 bit`: the last filter (or
/// `raw`), colour space and depth, before and after.
pub(crate) fn format_pair(img: &ImageChange, filters: &[String]) -> String {
    let before = filters
        .last()
        .map_or("raw", |f| f.trim_end_matches("Decode"));
    let after = match img.encoded_as {
        ImageEncode::Jpeg => "DCT",
        ImageEncode::RunLength => "RunLength",
        ImageEncode::Lzw => "LZW",
        ImageEncode::Brotli { .. } => "Brotli",
        ImageEncode::Ccitt => "CCITT G4",
        ImageEncode::Jbig2 => "JBIG2",
        _ => "Flate",
    };
    let (cb, ca) = &img.color_space;
    format!(
        "{before}/{cb} {} bit -> {after}/{ca} {} bit",
        img.bpc.0, img.bpc.1
    )
}

fn format_text(img: &ImageChange, filters: &[String]) -> String {
    let mut line = format!("           format {}", format_pair(img, filters));
    if let Some(c) = &img.conversion {
        line.push_str(&conversion_text(c));
    }
    line.push('\n');
    line
}

fn conversion_text(c: &Conversion) -> String {
    let mut out = match c.formula {
        Some(f) => format!("; converted from {} by {f}", c.from),
        None => format!("; converted from {}", c.from),
    };
    if c.not_colour_managed {
        out.push_str(" (not colour-managed)");
    }
    if c.to == ImageConvert::Bilevel {
        match c.threshold {
            Some(t) => out.push_str(&format!(", threshold {t}")),
            None => out.push_str(", Floyd-Steinberg dither"),
        }
    }
    if let Some(n) = c.colors {
        let how = if c.exact {
            "every colour kept"
        } else {
            "median cut, lossy"
        };
        out.push_str(&format!(", {n} colours ({how})"));
    }
    out
}

fn conversion_json(img: &ImageChange) -> String {
    let Some(c) = &img.conversion else {
        return "null".to_owned();
    };
    let opt = |v: Option<String>| v.unwrap_or_else(|| "null".to_owned());
    format!(
        "{{\"to\":\"{}\",\"from\":\"{}\",\"formula\":{},\"not_colour_managed\":{},\"threshold\":{},\"colors\":{},\"exact\":{}}}",
        c.to,
        c.from,
        opt(c.formula.map(|f| format!("\"{f}\""))),
        c.not_colour_managed,
        opt(c.threshold.map(|t| t.to_string())),
        opt(c.colors.map(|n| n.to_string())),
        c.exact
    )
}

/// One image change for `--json`: sizes, the binding placement, the
/// encoding, bit depth and JPEG quality written, and each setting as
/// `{"value", "source"}`.
pub(crate) fn image_json(img: &ImageChange) -> String {
    let s = &img.settings;
    let src = |v: String, from: SettingSource| format!("{{\"value\":{v},\"source\":\"{from}\"}}");
    let opt = |v: Option<(u32, SettingSource)>| {
        v.map_or_else(|| "null".to_owned(), |(v, from)| src(v.to_string(), from))
    };
    let binding = binding_json(img);
    let jpeg = jpeg_json(img);
    format!(
        "{{\"size_before\":[{},{}],\"size_after\":[{},{}],\"binding\":{binding},\"encoded_as\":\"{}\",\"candidates\":[{}],\"raises_version\":{},\"bpc\":[{},{}],\"jpeg\":{jpeg},\"method\":{},\"ppi\":{},\"above\":{},\"encode\":{},\"quality\":{},\"chroma\":{},\"progressive\":{},\"min_saving_pct\":{},\"color_space\":[\"{}\",\"{}\"],\"conversion\":{},\"convert\":{},\"threshold\":{},\"colors\":{},\"keyed\":{},\"version_raise\":{},\"max_pixels\":{},\"ssim\":{},\"predictor\":{},\"predicted\":{},\"flate_bytes\":{},\"resampled_with\":{},\"copies\":[{}]}}",
        img.size_before.0,
        img.size_before.1,
        img.size_after.0,
        img.size_after.1,
        img.encoded_as,
        img.candidates
            .iter()
            .map(|(e, n)| format!("{{\"encode\":\"{e}\",\"bytes\":{n}}}"))
            .collect::<Vec<_>>()
            .join(","),
        img.raises_version
            .map_or("null".to_owned(), |v| format!("\"{v}\"")),
        img.bpc.0,
        img.bpc.1,
        src(format!("\"{}\"", s.method.value), s.method.source),
        opt(s.ppi.map(|v| (u32::from(v.value), v.source))),
        opt(s.above.map(|v| (u32::from(v.value), v.source))),
        src(format!("\"{}\"", s.encode.value), s.encode.source),
        src(s.quality.value.to_string(), s.quality.source),
        src(format!("\"{}\"", s.chroma.value), s.chroma.source),
        src(s.progressive.value.to_string(), s.progressive.source),
        src(s.min_saving_pct.value.to_string(), s.min_saving_pct.source),
        img.color_space.0,
        img.color_space.1,
        conversion_json(img),
        src(format!("\"{}\"", s.convert.value), s.convert.source),
        src(format!("\"{}\"", s.threshold.value), s.threshold.source),
        src(s.colors.value.to_string(), s.colors.source),
        src(format!("\"{}\"", s.keyed.value), s.keyed.source),
        src(
            format!("\"{}\"", s.version_raise.value),
            s.version_raise.source,
        ),
        opt(s.max_pixels.map(|v| (v.value, v.source))),
        s.ssim.map_or("null".to_owned(), |v| src(
            v.value.to_f64().to_string(),
            v.source
        )),
        src(format!("\"{}\"", s.predictor.value), s.predictor.source),
        img.predicted,
        img.flate_bytes.map_or("null".to_owned(), |n| n.to_string()),
        img.resampled_with.map_or("null".to_owned(), |p| format!(
            "[{},{}]",
            p.num, p.generation
        )),
        img.copies
            .iter()
            .map(|c| format!("[{},{}]", c.num, c.generation))
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// The JSON `binding` member: where the image is drawn, or `null`.
fn binding_json(img: &ImageChange) -> String {
    img.binding.as_ref().map_or_else(
        || "null".to_owned(),
        |b| {
            format!(
                "{{\"page\":{},\"width_pt\":{:.2},\"height_pt\":{:.2},\"ppi_before\":{:.2},\"ppi_after\":{:.2}}}",
                b.page,
                b.width_pt,
                b.height_pt,
                b.effective_ppi(),
                img.binding_ppi_after.unwrap_or(0.0)
            )
        },
    )
}

/// The JSON `jpeg` member: the quality asked for and used, or `null`.
fn jpeg_json(img: &ImageChange) -> String {
    img.jpeg.map_or_else(
        || "null".to_owned(),
        |q| {
            let est = q
                .source_estimate
                .map_or("null".to_owned(), |e| e.to_string());
            let ssim = q.ssim.map_or("null".to_owned(), |s| {
                format!(
                    "{{\"target\":{},\"achieved\":{},\"met\":{},\"trials\":{}}}",
                    s.target.to_f64(),
                    s.achieved.to_f64(),
                    s.met,
                    s.trials
                )
            });
            format!(
                "{{\"asked\":{},\"used\":{},\"source_estimate\":{est},\"ssim\":{ssim}}}",
                q.asked, q.used
            )
        },
    )
}

/// The content line under a change: decoded sizes and what was rewritten.
fn content_text(c: &ContentChange) -> String {
    let mut line = format!(
        "           content {} -> {} B decoded, {} operator(s) removed, {} number(s) shortened",
        c.decoded_before, c.decoded_after, c.operators_removed, c.numbers_shortened
    );
    if c.numbers_rounded > 0 {
        line += &format!(
            ", {} coordinate(s) rounded, no point moved more than {} unit(s)",
            c.numbers_rounded,
            round_units(c.max_displacement)
        );
    }
    line += &format!(", stored as {}\n", c.encoded_as);
    if let Some(why) = c.unrounded {
        line += &format!("           {why}\n");
    }
    line
}

/// A displacement to six decimals, without trailing zeros.
fn round_units(d: f64) -> String {
    let s = format!("{d:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The JSON spelling of why rounding stopped or never started.
fn unrounded_json(u: Option<pdfcer_core::optimize::Unrounded>) -> &'static str {
    use pdfcer_core::optimize::Unrounded;
    match u {
        None => "null",
        Some(Unrounded::UnknownStart) => "\"unknown-start\"",
        Some(Unrounded::UnknownMatrix) => "\"unknown-matrix\"",
        Some(_) => "\"other\"",
    }
}

/// One content change as JSON.
pub(crate) fn content_json(c: &ContentChange) -> String {
    format!(
        "{{\"decoded_before\":{},\"decoded_after\":{},\"operators_removed\":{},\"numbers_shortened\":{},\"numbers_rounded\":{},\"max_displacement\":{},\"unrounded\":{},\"encoded_as\":\"{}\"}}",
        c.decoded_before,
        c.decoded_after,
        c.operators_removed,
        c.numbers_shortened,
        c.numbers_rounded,
        round_units(c.max_displacement),
        unrounded_json(c.unrounded),
        c.encoded_as
    )
}

/// The structure rebuild's summary, as text.
pub(crate) fn structure_text(r: &RebuildReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "structure: {} -> {} objects; {} unreferenced removed, {} duplicates merged, {} object stream(s)",
        r.objects_in,
        r.objects_out,
        r.unreferenced.len(),
        r.merged.len(),
        r.object_streams
    );
    for (dropped, kept) in &r.merged {
        let _ = writeln!(out, "  merged   {dropped} into {kept}");
    }
    if r.linearized {
        out.push_str("linearized (Fast Web View): page 1 first, with a hint stream\n");
        out.push_str("note: object streams are not packed in a linearized file\n");
    }
    if let Some(v) = r.version_raised {
        let why = if r.linearized {
            "linearization"
        } else {
            "object streams"
        };
        let _ = writeln!(out, "note: header raised to PDF {v} for {why}");
    }
    if r.dangling > 0 {
        let _ = writeln!(
            out,
            "note: {} reference(s) to missing objects written as null",
            r.dangling
        );
    }
    out
}

/// The structure rebuild's summary, as JSON.
pub(crate) fn structure_json(r: &RebuildReport) -> String {
    let id = |id: &pdfcer_model::object::ObjId| format!("\"{id}\"");
    let unreferenced: Vec<String> = r.unreferenced.iter().map(id).collect();
    let merged: Vec<String> = r
        .merged
        .iter()
        .map(|(d, k)| format!("{{\"dropped\":{},\"kept\":{}}}", id(d), id(k)))
        .collect();
    format!(
        "{{\"objects_in\":{},\"objects_out\":{},\"unreferenced\":[{}],\"merged\":[{}],\"object_streams\":{},\"version_raised\":{},\"dangling\":{},\"linearized\":{}}}",
        r.objects_in,
        r.objects_out,
        unreferenced.join(","),
        merged.join(","),
        r.object_streams,
        r.version_raised
            .map_or_else(|| "null".to_owned(), |v| format!("\"{v}\"")),
        r.dangling,
        r.linearized
    )
}
