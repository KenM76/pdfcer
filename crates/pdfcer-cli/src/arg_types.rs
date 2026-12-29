use super::*;

/// A named direction `3d-render` looks from, fitted to the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum ThreeDView {
    /// From above the front-right corner. Default.
    #[default]
    Iso,
    /// From the front, looking toward the back.
    Front,
    /// From the back.
    Back,
    /// From the left side.
    Left,
    /// From the right side.
    Right,
    /// From above, looking down.
    Top,
    /// From below, looking up.
    Bottom,
}

impl ThreeDView {
    /// The engine's named view (one table for every shell).
    #[cfg(feature = "3d")]
    pub(crate) fn named(self) -> pdfcer_3d::NamedView {
        use pdfcer_3d::NamedView;
        match self {
            ThreeDView::Iso => NamedView::Iso,
            ThreeDView::Front => NamedView::Front,
            ThreeDView::Back => NamedView::Back,
            ThreeDView::Left => NamedView::Left,
            ThreeDView::Right => NamedView::Right,
            ThreeDView::Top => NamedView::Top,
            ThreeDView::Bottom => NamedView::Bottom,
        }
    }

    /// The view direction and the image's up direction, for a model whose
    /// vertical axis is `up` ([`pdfcer_3d::NamedView::direction`]).
    #[cfg(feature = "3d")]
    pub(crate) fn direction(self, up: Axis3) -> ([f64; 3], [f64; 3]) {
        self.named().direction(up.axis())
    }
}

/// How `3d-render` combines a style's transparency with its material's
/// alpha (ISO 14739-1 §8.7.3 leaves the relation open, and gives an alpha
/// of 0 no "unset" meaning).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum StyleAlphaArg {
    /// As style, but a material alpha of 0 under a style stating no
    /// transparency is read as unset, so opaque. Default; CAD exports write
    /// alpha 0 on every material of parts meant to be seen.
    #[default]
    ZeroUnset,
    /// A style that states a transparency replaces the material's alpha;
    /// otherwise the material's alpha stands, 0 drawing the part invisible.
    Style,
    /// The style's transparency multiplies the material's alpha.
    Multiply,
}

/// Which placements an assembly's entity references recolour, hide or
/// move in `3d-render` (ISO 14739-1 says a reference overrides its target,
/// not where).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum EntityOverridesArg {
    /// Only where the occurrence holding the reference places the target.
    /// Default.
    #[default]
    Subtree,
    /// Every placement of the target in the model.
    Everywhere,
    /// None: every part keeps its own colour.
    Ignore,
}

/// How far `3d-render` goes to draw a compressed mesh the stored arrays do
/// not determine (ISO 14739-1 does not specify the decoder). Each step up
/// draws everything the one below does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum MeshFitArg {
    /// Draw a mesh only a best-fit search rebuilds, and say so. Default.
    #[default]
    Best,
    /// Leave it out: draw only meshes the stored arrays determine. Also
    /// refuse a damaged model instead of leaving its damaged parts out.
    Unique,
    /// Also draw, of a mesh no fit rebuilds, the triangles decoded before
    /// its arrays stopped fitting.
    Partial,
    /// As partial, and keep decoding past the first inconsistency until
    /// the points run out or the shape leaves the sound part's neighbourhood.
    Continue,
}

/// Where `3d-render` reads a texture picture's first row from (ISO
/// 14739-1 does not say which end of the picture v = 0 is).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum TextureOriginArg {
    /// v = 0 is the picture's bottom row, as in OpenGL. Default.
    #[default]
    Bottom,
    /// v = 0 is the picture's top row.
    Top,
}

/// How `3d-render` numbers texture wrap modes (ISO 14739-1's table counts
/// from 1, its revision draft's sibling lists from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum TextureWrapBaseArg {
    /// 0 unknown, 1 repeat, 2-4 clamp, 5 mirrored repeat. Default.
    #[default]
    Zero,
    /// The same modes numbered from 1.
    One,
}

/// Which uncompressed-file list `3d-render` counts a texture picture's
/// file number in first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum TexturePicturesArg {
    /// The picture's own file structure's list, then the file header's.
    /// Default.
    #[default]
    Structure,
    /// The file header's list, then the file structure's.
    Header,
}

/// The model axis that points up in `3d-render`'s named views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum Axis3 {
    /// X up.
    X,
    /// Y up (common in mechanical CAD).
    Y,
    /// Z up (common in architecture and PRC exports). Default.
    #[default]
    Z,
}

impl Axis3 {
    /// The engine's up axis.
    #[cfg(feature = "3d")]
    pub(crate) fn axis(self) -> pdfcer_3d::UpAxis {
        match self {
            Axis3::X => pdfcer_3d::UpAxis::X,
            Axis3::Y => pdfcer_3d::UpAxis::Y,
            Axis3::Z => pdfcer_3d::UpAxis::Z,
        }
    }

    /// The unit vector along this axis.
    #[cfg(feature = "3d")]
    pub(crate) fn vector(self) -> [f64; 3] {
        self.axis().vector()
    }
}

/// Clap parser for a point: three comma-separated finite numbers.
pub(crate) fn parse_point3(s: &str) -> Result<[f64; 3], String> {
    let parts: Vec<f64> = s
        .split(',')
        .map(|t| t.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<_>>()
        .ok_or_else(|| format!("`{s}` is not three numbers like 1,2.5,-3"))?;
    <[f64; 3]>::try_from(parts).map_err(|_| format!("`{s}` is not three numbers like 1,2.5,-3"))
}

/// Clap parser for a segment `X,Y,Z:X,Y,Z` (two points of three finite
/// numbers each).
pub(crate) fn parse_segment3(s: &str) -> Result<[[f64; 3]; 2], String> {
    let (a, b) = s
        .split_once(':')
        .ok_or_else(|| format!("`{s}` is not two points like 0,0,0:10,0,0"))?;
    Ok([parse_point3(a)?, parse_point3(b)?])
}

/// Clap parser for three model points `X,Y,Z:X,Y,Z:X,Y,Z`.
pub(crate) fn parse_triple3(s: &str) -> Result<[[f64; 3]; 3], String> {
    let bad = || format!("`{s}` is not three points like 0,0,0:10,0,0:0,10,0");
    let points: Vec<[f64; 3]> = s
        .split(':')
        .map(parse_point3)
        .collect::<Result<_, _>>()
        .map_err(|_| bad())?;
    <[[f64; 3]; 3]>::try_from(points).map_err(|_| bad())
}

/// Clap parser for a note on a model point, `X,Y,Z:TEXT`; the text may hold
/// colons.
pub(crate) fn parse_note3(s: &str) -> Result<([f64; 3], String), String> {
    let (at, text) = s
        .split_once(':')
        .ok_or_else(|| format!("`{s}` is not a point and a note like 0,0,0:check this"))?;
    Ok((parse_point3(at)?, text.to_owned()))
}

/// Clap parser for an image position `X,Y` (two finite numbers).
pub(crate) fn parse_point2(s: &str) -> Result<[f64; 2], String> {
    let bad = || format!("`{s}` is not two numbers like 80,45.5");
    let parts: Vec<f64> = s
        .split(',')
        .map(|t| t.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<_>>()
        .ok_or_else(bad)?;
    <[f64; 2]>::try_from(parts).map_err(|_| bad())
}

/// Clap parser for an sRGB colour as `RRGGBB` hex, with or without `#`.
pub(crate) fn parse_hex_rgb(s: &str) -> Result<[u8; 3], String> {
    let hex = s.trim().trim_start_matches('#');
    let byte = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
    };
    match (hex.len(), byte(0), byte(2), byte(4)) {
        (6, Some(r), Some(g), Some(b)) => Ok([r, g, b]),
        _ => Err(format!("`{s}` is not an RRGGBB hex colour like ff0000")),
    }
}

/// Clap parser for `--fov`: degrees, above 0 and at most 360.
pub(crate) fn parse_fov(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if v > 0.0 && v <= 360.0 => Ok(v),
        _ => Err(format!(
            "a field of view is degrees above 0 and at most 360, not {s}"
        )),
    }
}

/// The lens `3d-render --lens` draws through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum LensArg {
    /// An ordinary perspective lens: straight lines stay straight.
    #[default]
    Flat,
    /// A fisheye whose distance from the picture centre is proportional to
    /// the angle off the view axis; reaches 360 degrees, the picture circle
    /// shrinking inside the frame past 180.
    Equidistant,
    /// A fisheye that keeps small shapes their shape; below 360 degrees,
    /// always fills the frame.
    Stereographic,
    /// A 360-degree panorama (equirectangular): the whole sphere around
    /// the camera, left to right and top to bottom, the picture a photo
    /// viewer opens to look around in. Best at twice as wide as tall.
    Equirectangular,
}

/// The mesh file format `3d-mesh` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub(crate) enum MeshFormat {
    /// Binary STL: triangles with facet normals, one solid.
    #[default]
    Stl,
    /// Wavefront OBJ text: one object per mesh, one group per face.
    Obj,
}

impl MeshFormat {
    /// The format `path`'s extension names: OBJ for `.obj` in any case,
    /// otherwise STL.
    pub(crate) fn for_path(path: &std::path::Path) -> MeshFormat {
        match path.extension().and_then(|e| e.to_str()) {
            Some(e) if e.eq_ignore_ascii_case("obj") => MeshFormat::Obj,
            _ => MeshFormat::Stl,
        }
    }
}

/// Whether a structure dump includes stream data, and in what form.
///
/// The shell mirror of `pdfcer_structure::structure::StreamMode`. Deliberately a
/// separate type rather than a `ValueEnum` derive on the core enum: `clap` is a
/// GUI-adjacent concern and `pdfcer-core` does not depend on it, which is the
/// crate-separation invariant rather than a preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum StreamDump {
    /// Report each stream's dictionary and its length; omit the data. Default.
    Omit,
    /// The bytes as stored, still encoded — what you want when the filter
    /// itself is under suspicion.
    Raw,
    /// The bytes after every filter in /Filter has run.
    Decoded,
}

impl From<StreamDump> for pdfcer_structure::structure::StreamMode {
    fn from(v: StreamDump) -> Self {
        match v {
            StreamDump::Omit => Self::Omit,
            StreamDump::Raw => Self::Raw,
            StreamDump::Decoded => Self::Decoded,
        }
    }
}

/// The shell mirror of `pdfcer_ocr::layer::ExistingLayers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ExistingOcrArg {
    /// Take the earlier layer off and write the new one. The default.
    Replace,
    /// Leave the file alone and exit with an error.
    Refuse,
    /// Keep the earlier layer and add the new one beside it.
    Stack,
}

/// What `ocr` writes: `pdfcer_ocr::editable::OcrOutput`'s choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum OcrOutputArg {
    /// Invisible text over an unchanged scan. The default.
    Searchable,
    /// Visible text in place of the scanned words.
    Editable,
}

/// `ocr --image-codec`: `pdfcer_ocr::editable::EditableImageCodec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum EditableCodecArg {
    /// JPEG for a JPEG scan, Flate for anything else. The default.
    Match,
    /// Always Flate (lossless; larger for photographic scans).
    Flate,
}

impl From<EditableCodecArg> for pdfcer_ocr::editable::EditableImageCodec {
    fn from(v: EditableCodecArg) -> Self {
        match v {
            EditableCodecArg::Match => Self::MatchSource,
            EditableCodecArg::Flate => Self::Flate,
        }
    }
}

impl From<ExistingOcrArg> for pdfcer_ocr::layer::ExistingLayers {
    fn from(v: ExistingOcrArg) -> Self {
        match v {
            ExistingOcrArg::Replace => Self::Replace,
            ExistingOcrArg::Refuse => Self::Refuse,
            ExistingOcrArg::Stack => Self::Stack,
        }
    }
}

/// `ocr --ocr-engine`. Every variant exists in every build, so a build
/// without the `ocrcer` or `paddle` feature refuses the choice by name
/// instead of rejecting an unknown value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum OcrEngineArg {
    /// The ocrs engine. Its models are an add-on zip beside the portable package.
    Ocrs,
    /// The OCRcer engine. Needs a build with the ocrcer feature and the model file ocrcer.ocrw.
    Ocrcer,
    /// PaddleOCR PP-OCRv4 (Chinese and English), shipped in models/paddle. The default.
    Paddle,
    /// PaddleOCR-VL, a vision-language model that reads the page as one region. Its models
    /// are an add-on folder built by tools/build-paddle-vl-addon.py.
    PaddleVl,
    /// The Tesseract program in models/tesseract. Choose languages with --ocr-lang.
    Tesseract,
}

impl OcrEngineArg {
    /// The engine's name: its `models/<name>` folder and the layer marker.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Ocrs => "ocrs",
            Self::Ocrcer => "ocrcer",
            Self::Paddle => "paddle",
            Self::PaddleVl => "paddle-vl",
            Self::Tesseract => tesseract::ENGINE,
        }
    }
}

/// How deep `object-list --hit` looks. A mode rather than a second flag,
/// so there is one query path (standing rule `R206`); the default is the
/// GUI's, because this flag's job is to say what the GUI does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum HitScope {
    /// Descend into form XObjects; never name a form itself. The GUI's
    /// behaviour, and the default.
    Deep,
    /// The page's own object list only — a shallow query, in which a
    /// page-sized form wins every click.
    Page,
}

/// `object-list --image-alpha`: whether a transparent image sample takes a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ImageAlphaArg {
    /// A click on a fully transparent image sample falls through to what
    /// is underneath, as in the GUI. The default.
    Honour,
    /// Hit an image anywhere inside its placed outline, masks ignored.
    Ignore,
}

impl ImageAlphaArg {
    /// The flag spelling, echoed as `image_alpha=` on the `hit` line.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Honour => "honour",
            Self::Ignore => "ignore",
        }
    }
}

/// `--compression` for [`Command::AddImage`].
///
/// A `clap`-side mirror of [`pdfcer_import::image_import::ImageCompression`]
/// rather than a re-export, for the reason [`HandleArg`] gives: the core type
/// is not a `ValueEnum`, and making it one would put a CLI-parsing concern
/// into the GUI-free core crate. It also lets the CLI carry `--quality` as a
/// separate flag while the core type carries it inside the variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum CompressionArg {
    /// Embed the source's own compressed bytes unchanged. The default.
    Passthrough,
    /// Store the decoded samples with lossless compression.
    Lossless,
    /// Re-encode as JPEG at --quality — lossy, on purpose, and a SECOND
    /// lossy pass if the source was already a JPEG.
    Jpeg,
}

impl CompressionArg {
    /// The core policy this argument selects.
    pub(crate) fn policy(self, quality: u8) -> pdfcer_import::image_import::ImageCompression {
        use pdfcer_import::image_import::ImageCompression;
        match self {
            Self::Passthrough => ImageCompression::Passthrough,
            Self::Lossless => ImageCompression::Lossless,
            Self::Jpeg => ImageCompression::Jpeg { quality },
        }
    }
}

/// Which of a node's two Bézier handles [`Command::HandleMove`] moves.
///
/// A `clap`-side mirror of [`pdfcer_vector::Handle`] rather than a
/// re-export: the core type is not a `ValueEnum`, and making it one would put
/// a CLI-parsing concern into the GUI-free core crate.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum HandleArg {
    /// The handle shaping the curve as it ARRIVES at the node.
    Incoming,
    /// The handle shaping the curve as it LEAVES the node.
    Outgoing,
}

impl HandleArg {
    /// The core enum this stands for.
    pub(crate) const fn to_core(self) -> pdfcer_vector::Handle {
        match self {
            HandleArg::Incoming => pdfcer_vector::Handle::Incoming,
            HandleArg::Outgoing => pdfcer_vector::Handle::Outgoing,
        }
    }

    /// A stable token for CLI output.
    pub(crate) const fn token(self) -> &'static str {
        match self {
            HandleArg::Incoming => "incoming", // ui-text-exempt: stable output token
            HandleArg::Outgoing => "outgoing", // ui-text-exempt: stable output token
        }
    }
}

/// Which dimension kind [`Command::DimensionAdd`] authors. Radius and diameter
/// share one Taubin fit and differ only in DISPLAY.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum DimKindArg {
    /// A linear (distance) dimension between the first two points.
    Linear,
    /// A radius dimension over a best-fit circle.
    Radius,
    /// A diameter dimension over a best-fit circle (2×radius).
    Diameter,
    /// TWO LINES — pdfcer decides which dimension they call for.
    ///
    /// Takes FOUR points: the first two are one line's endpoints, the second
    /// two are the other's. What gets authored depends on the geometry, which
    /// is the whole point of the mode:
    ///
    /// - parallel (within the parallel_epsilon_degrees setting) → a
    ///   LINEAR ce dimension of the perpendicular distance between them.
    /// - at an angle → an ANGULAR ce dimension of the angle between them.
    /// - collinear → refused by name, because a zero-distance dimension
    ///   is not a drawing anyone wanted.
    ///
    /// --treat-as-parallel forces the first reading regardless of the
    /// measured angle — the CLI form of the checkbox the operator asked for,
    /// for a pair he knows is nominally parallel and that arrived a fraction
    /// off from an exporter's rounding.
    TwoLines,
    /// A closed perimeter over every supplied point: the sum of all its
    /// segments including the one from the last point back to the first,
    /// printed as one number.
    ///
    /// Needs at least three points. Use --offset/--text-along to displace
    /// the label from the shape's vertex centroid, in page axes.
    Perimeter,
    /// An open path length over every supplied point — the same
    /// measurement without the closing segment: a pipe run, a cable
    /// route, a kerb line that does not come back on itself.
    ///
    /// Needs at least two points. This is one kind with
    /// [DimKindArg::Perimeter], not a different one; they differ by exactly
    /// the closing segment, which is why they share every other option.
    Path,
    /// The ENCLOSED AREA of the closed outline through every supplied
    /// point, in the group's unit squared (m², in², ...), scaled by the
    /// group's scale squared. Written as a /Polygon with
    /// /IT /PolygonDimension, like perimeter; only the reported quantity
    /// differs.
    ///
    /// Needs at least three points; fewer is refused by name and nothing
    /// is written. dimension-area switches an existing perimeter to this
    /// reading and back.
    Area,
}

impl DimKindArg {
    /// A stable token for CLI output.
    pub(crate) const fn token(self) -> &'static str {
        match self {
            DimKindArg::Linear => "linear",
            DimKindArg::Radius => "radius",
            DimKindArg::Diameter => "diameter",
            // The token reports what was ASKED for. What was AUTHORED is
            // reported separately by the handler, because for this mode they
            // legitimately differ — that is the feature, not a discrepancy,
            // and a report that showed only one of them would hide the
            // decision pdfcer made.
            DimKindArg::TwoLines => "two-lines",
            DimKindArg::Perimeter => "perimeter",
            DimKindArg::Path => "path",
            DimKindArg::Area => "area",
        }
    }
}

/// Which reading [`Command::DimensionDisplay`] switches a placed circular ce
/// dimension to (Pass 34.2).
///
/// # Why this is a SECOND enum rather than a reuse of [`DimKindArg`]
///
/// [`DimKindArg`] answers "what kind of ce dimension am I authoring", and its
/// `Linear` variant is a legitimate answer to that question. Here `Linear` is
/// precisely the case being refused — the verb only applies to a circular ce
/// dimension. Reusing the wider enum would make `--show linear` parse cleanly
/// and then fail at runtime, which is a worse experience than clap refusing it
/// at the argument boundary with the two valid values listed.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum DisplayReading {
    /// Print the fitted radius.
    Radius,
    /// Print the diameter (2×radius) of the same fitted circle.
    Diameter,
}

impl DisplayReading {
    /// `true` when the label should print the diameter — the shape
    /// [`pdfcer_core::edit::DimensionsMut::set_dimension_display`] takes.
    pub(crate) const fn show_diameter(self) -> bool {
        matches!(self, DisplayReading::Diameter)
    }

    /// A stable token for CLI output.
    pub(crate) const fn token(self) -> &'static str {
        match self {
            DisplayReading::Radius => "radius",
            DisplayReading::Diameter => "diameter",
        }
    }
}

/// Which end of a linear ce dimension `dimension-extension-gap` sets.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum DimensionEndArg {
    /// The end at the first picked point.
    A,
    /// The end at the second picked point.
    B,
}

impl DimensionEndArg {
    /// The core end this names.
    pub(crate) const fn to_core(self) -> pdfcer_dimension::DimensionEnd {
        match self {
            DimensionEndArg::A => pdfcer_dimension::DimensionEnd::A,
            DimensionEndArg::B => pdfcer_dimension::DimensionEnd::B,
        }
    }

    /// A stable token for CLI output.
    pub(crate) const fn token(self) -> &'static str {
        match self {
            DimensionEndArg::A => "a", // ui-text-exempt: stable output token
            DimensionEndArg::B => "b", // ui-text-exempt: stable output token
        }
    }
}

/// The linear alignment constraint for [`Command::DimensionAdd`].
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum ConstraintArg {
    /// Free Euclidean direction.
    Aligned,
    /// Project onto the page X axis (measured length |Δx|).
    Horizontal,
    /// Project onto the page Y axis (measured length |Δy|).
    Vertical,
}

impl ConstraintArg {
    /// The `pdfcer_core` constraint this maps to.
    pub(crate) const fn to_core(self) -> pdfcer_vector::AxisConstraint {
        match self {
            ConstraintArg::Aligned => pdfcer_vector::AxisConstraint::Aligned,
            ConstraintArg::Horizontal => pdfcer_vector::AxisConstraint::Horizontal,
            ConstraintArg::Vertical => pdfcer_vector::AxisConstraint::Vertical,
        }
    }
}

/// Which save path `round-trip` exercises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum RoundTripMode {
    /// §7.5.6 incremental save with an empty dirty set. Promises
    /// whole-file byte identity: zero edits means zero bytes.
    Incremental,
    /// Full rewrite. Promises per-object-definition byte identity, a
    /// reloadable file, and an identical raster — never whole-file
    /// identity, because object offsets legitimately move.
    Full,
    /// §7.5.6 incremental save that re-emits every object of the
    /// base revision unchanged, exercising the real append writer.
    ///
    /// This is a verification mode, not an editing feature: no object's
    /// value changes, so the result is semantically identical to the
    /// input by construction. It exists because the incremental mode's
    /// empty-dirty-set path is a memcpy — without this, the §7.5.6
    /// append machinery (object re-emission, update-section
    /// construction, /Prev chaining, trailer copying) would ship with
    /// no corpus coverage at all.
    AppendIdentity,
}

/// Which image file `export-image` writes (`Pass 248.0`).
///
/// One transparency story: PNG and JPEG XL carry alpha and JPEG cannot,
/// so `--transparent` is refused for JPEG at the call site rather than
/// buried in an encoder that would happily flatten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ImageFormatArg {
    /// PNG — lossless RGBA8; keeps transparency with --transparent.
    Png,
    /// JPEG — lossy, always opaque. jpg is accepted as a spelling.
    #[value(alias = "jpg")]
    Jpeg,
    /// JPEG XL — lossless by default (verified by decoding it back),
    /// lossy with --jxl-distance; keeps transparency with --transparent.
    Jxl,
    /// EMF — a Windows Enhanced Metafile for LibreOffice 24.x and legacy
    /// Win32 consumers: vectors where EMF has them, alpha bitmaps where it
    /// does not, every substitution counted.
    Emf,
    /// SVG — vector, resolution-free, transparent unless --background is
    /// given. --dpi governs only what has to be embedded as raster inside
    /// it.
    Svg,
}

impl ImageFormatArg {
    /// The file extension a batch export names its files with.
    pub(crate) const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Jxl => "jxl",
            Self::Svg => "svg",
            Self::Emf => "emf",
        }
    }

    /// The token printed on the stable line (`format=<png|jpeg|jxl|svg|emf>`).
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Jxl => "jxl",
            Self::Svg => "svg",
            Self::Emf => "emf",
        }
    }
}

/// `export-image --svg-text` and `--emf-text`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SvgTextArg {
    /// Every glyph a filled path.
    Outlines,
    /// Real text in an embedded subset font where possible.
    Keep,
}

impl From<SvgTextArg> for pdfcer_emf::EmfText {
    fn from(arg: SvgTextArg) -> Self {
        match arg {
            SvgTextArg::Outlines => Self::Outlines,
            SvgTextArg::Keep => Self::KeepText,
        }
    }
}

impl From<SvgTextArg> for pdfcer_render::svg::SvgText {
    fn from(arg: SvgTextArg) -> Self {
        match arg {
            SvgTextArg::Outlines => Self::Outlines,
            SvgTextArg::Keep => Self::KeepText,
        }
    }
}

/// `--units` for `export-dxf`, mapped to the DXF header's `$INSUNITS`.
///
/// Short names because they are typed: `--units mm` reads better than
/// `--units millimetres` and is what a drawing office would say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum DxfUnitArg {
    /// Inches ($INSUNITS 1).
    In,
    /// Millimetres ($INSUNITS 4).
    Mm,
}

/// `--dxf-version` for `export-dxf`, mapped to the header's `$ACADVER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum DxfVersionArg {
    /// AutoCAD R12 (AC1009): POLYLINE entities, splines flattened, no
    /// declared units.
    R12,
    /// AutoCAD 2000 (AC1015), the widest-read modern version.
    R2000,
    /// AutoCAD 2004 (AC1018).
    R2004,
}

/// What `remove-metadata` does with the file identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum DocumentIdArg {
    /// Write a fresh random identifier pair.
    Regenerate,
    /// Delete /ID from the trailer.
    Remove,
}

/// `/Producer` policy, as a CLI value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ProducerArg {
    /// Write /Producer (pdfcer <version>) into an existing /Info.
    Set,
    /// Leave /Info byte-untouched (no fingerprint).
    Preserve,
}

/// How the CLI reads a comma in a stored field value.
///
/// Mirrors [`pdfcer_forms::form_script::calc::CommaPolicy`]. Kept as its own
/// clap enum rather than deriving `ValueEnum` on the core type, so the core
/// crate gains no CLI dependency — the GUI-core separation applies to
/// argument parsing too.
#[derive(Debug, Copy, Clone, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum CommaArg {
    /// A comma makes the value non-numeric, so it counts as a disclosed
    /// zero. The default: refusing to guess cannot turn 1,234 into 1.234.
    NotNumeric,
    /// A comma is the decimal separator (1,5 is 1.5).
    Decimal,
    /// A comma is the thousands separator (1,234 is 1234).
    Grouping,
}

impl From<CommaArg> for pdfcer_forms::form_script::calc::CommaPolicy {
    fn from(arg: CommaArg) -> Self {
        match arg {
            CommaArg::NotNumeric => Self::NotNumeric,
            CommaArg::Decimal => Self::DecimalSeparator,
            CommaArg::Grouping => Self::GroupingSeparator,
        }
    }
}

/// `--residual-scope` on `redact-apply` and `redact-offpage`.
///
/// Mirrors [`pdfcer_redact::ResidualScope`]. Its own clap enum rather
/// than a `ValueEnum` derive on the core type, so `pdfcer-core` gains no CLI
/// dependency — the GUI-core separation applies to argument parsing too.
#[derive(Debug, Copy, Clone, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ResidualScopeArg {
    /// Act only on the marked regions. The residual sweep reports what it
    /// finds elsewhere and changes none of it.
    MarkedOnly,
    /// The default. Also scrub carriers the operator cannot see: /Info, XMP
    /// packets and string entries in arbitrary dictionaries. Text drawn on
    /// pages outside the marks is reported, not edited.
    HiddenCarriers,
    /// Also blank matching text wherever it is drawn, including on pages the
    /// operator never marked. The strongest absence guarantee and the most
    /// destructive.
    WholeDocument,
}

impl From<ResidualScopeArg> for pdfcer_redact::ResidualScope {
    fn from(arg: ResidualScopeArg) -> Self {
        match arg {
            ResidualScopeArg::MarkedOnly => Self::MarkedOnly,
            ResidualScopeArg::HiddenCarriers => Self::HiddenCarriers,
            ResidualScopeArg::WholeDocument => Self::WholeDocument,
        }
    }
}

/// `--border` on `add-text-field` (§12.5.4 Table 166).
///
/// Its own clap enum rather than a `ValueEnum` derive on the core type, so
/// `pdfcer-core` gains no CLI dependency — the GUI-core separation applies to
/// argument parsing too.
#[derive(Debug, Copy, Clone, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum BorderArg {
    /// Solid rectangle. Table 166's default and pdfcer's.
    Solid,
    /// Dashed.
    Dashed,
    /// Beveled — solid with an embossed highlight.
    Beveled,
    /// Inset — solid with an engraved lowlight.
    Inset,
    /// Underline — a line along the bottom edge only.
    Underline,
}

impl From<BorderArg> for pdfcer_annot::style::BorderStyle {
    fn from(arg: BorderArg) -> Self {
        match arg {
            BorderArg::Solid => Self::Solid,
            BorderArg::Dashed => Self::Dashed,
            BorderArg::Beveled => Self::Beveled,
            BorderArg::Inset => Self::Inset,
            BorderArg::Underline => Self::Underline,
        }
    }
}

/// `--visibility` on `add-text-field` (§12.5.3 Table 165).
///
/// Four combinations, not eight bits. `hidden` and `print-only` are kept
/// distinct because Table 165 makes them different: `Hidden` suppresses
/// screen AND print "regardless of its annotation type", while `NoView`
/// suppresses only the screen and leaves printing to the `Print` flag.
/// Collapsing them would silently stop a field printing that the operator
/// asked to print.
#[derive(Debug, Copy, Clone, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum VisibilityArg {
    /// On screen and printed (/F 4). The default.
    Visible,
    /// On screen, never printed (/F 0).
    ScreenOnly,
    /// Printed, not shown on screen (/F 36).
    PrintOnly,
    /// Suppressed everywhere (/F 2).
    Hidden,
}

impl From<VisibilityArg> for pdfcer_annot::style::Visibility {
    fn from(arg: VisibilityArg) -> Self {
        match arg {
            VisibilityArg::Visible => Self::VisibleAndPrints,
            VisibilityArg::ScreenOnly => Self::ScreenOnly,
            VisibilityArg::PrintOnly => Self::PrintOnly,
            VisibilityArg::Hidden => Self::Hidden,
        }
    }
}

/// `--submit-format` on `set-button-action` (ISO 32000-1 Table 237 bits 3,
/// 6, 9).
///
/// The standard selects the format with a strict precedence chain rather than
/// independent bits — `SubmitPDF` ≻ `XFDF` ≻ `ExportFormat` — so this is one
/// choice, not three switches. `pdfcer-core`'s `SubmitFormat` carries the
/// format-specific flags with the format; the CLI's per-flag options are
/// folded into whichever variant this names, and options belonging to a
/// different format are **refused by name** rather than silently dropped.
#[derive(Debug, Copy, Clone, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SubmitFormatArg {
    /// Forms Data Format, by POST. The baseline, and what a zero flag word
    /// means. Carries this document's own path and identity fingerprint
    /// unless --exclude-document-path.
    Fdf,
    /// HTML form encoding. The only format that may use GET or send click
    /// coordinates.
    Html,
    /// XFDF — FDF expressed as XML.
    Xfdf,
    /// The ENTIRE document file. Ignores field selection completely; there is
    /// no partial-PDF submission.
    Pdf,
}

/// `--goto-view` on `set-button-action` (ISO 32000-1 Table 151).
///
/// Every coordinate is computed from the target page's own crop box, so none
/// of these takes a number: a caller who had to supply `top` in user space
/// would have to read the page box first, and would get it wrong on a
/// cropped page.
#[derive(Debug, Copy, Clone, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum GotoViewArg {
    /// Fit the whole page in the window (/Fit).
    WholePage,
    /// Fit the page's full width, top edge at the top (/FitH).
    FullWidth,
    /// The page's top-left corner, current zoom retained (/XYZ).
    TopLeft,
}

/// `--named` on `set-button-action` (ISO 32000-1 Table 211).
///
/// The registry is open — *"further names may be added"* — but exactly these
/// four are defined in both editions, and an unrecognised name is the one
/// place the standard tells a reader to *"take no action"*. Authoring a fifth
/// would author a button that does nothing.
// The shared `Page` postfix is not repetition to be factored out: these four
// spellings are the standard's own (Table 211 `/NextPage`, `/PrevPage`,
// `/FirstPage`, `/LastPage`), and clap derives the operator-facing values
// `next-page` … `last-page` from them. Shortening to `Next`/`Prev` would put
// names in `--help` that appear nowhere in the format.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Copy, Clone, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum NamedActionArg {
    /// Go to the next page.
    NextPage,
    /// Go to the previous page.
    PrevPage,
    /// Go to the first page.
    FirstPage,
    /// Go to the last page.
    LastPage,
}

impl From<NamedActionArg> for pdfcer_forms::field_action::NamedAction {
    fn from(arg: NamedActionArg) -> Self {
        match arg {
            NamedActionArg::NextPage => Self::NextPage,
            NamedActionArg::PrevPage => Self::PrevPage,
            NamedActionArg::FirstPage => Self::FirstPage,
            NamedActionArg::LastPage => Self::LastPage,
        }
    }
}

impl From<GotoViewArg> for pdfcer_forms::field_action::PageView {
    fn from(arg: GotoViewArg) -> Self {
        match arg {
            GotoViewArg::WholePage => Self::WholePage,
            GotoViewArg::FullWidth => Self::FullWidth,
            GotoViewArg::TopLeft => Self::TopLeft,
        }
    }
}

/// `scale-pages --mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ScaleModeArg {
    /// Fit inside the sheet; the spare margin is left blank, centred.
    Fit,
    /// Cover the sheet; content past its edges is outside the new page
    /// boxes (hidden, not deleted).
    Fill,
}

impl ScaleModeArg {
    /// The `scale_mode=` token on the stdout line.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Fit => "fit",
            Self::Fill => "fill",
        }
    }
}

/// `scale-pages --orientation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ScaleOrientationArg {
    /// Turn the target to each page's own orientation.
    Match,
    /// Use the size exactly as given.
    Exact,
}

/// Which save path an **editing** subcommand uses.
///
/// Deliberately a separate enum from [`RoundTripMode`], which carries a
/// verification-only `append-identity` variant that has no meaning for
/// an edit — merging them would put a mode in `--help` that cannot do
/// what its name suggests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SaveMode {
    /// Append a §7.5.6 revision, leaving every prior byte intact. The
    /// default, and the only mode that preserves existing digital
    /// signatures (§12.8.1 NOTE 1).
    Incremental,
    /// Rewrite the file as a single revision. Smaller output, and it
    /// drops superseded revisions — but it destroys every existing
    /// signature, and it is refused outright for a hybrid-reference
    /// file (§7.5.8.4).
    Full,
}

/// A layer-panel position: the `at=` `list-layers` prints, such as `1.0.2`,
/// or `root` for the top level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LayerPathArg(pub(crate) Vec<usize>);

impl std::str::FromStr for LayerPathArg {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "root" {
            return Ok(Self(Vec::new()));
        }
        s.split('.')
            .map(|part| {
                part.parse::<usize>()
                    .map_err(|_| format!("{s:?} is not a position like 1.0.2 or root"))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Self)
    }
}

/// `layer-delete`'s `--content`, the CLI face of
/// [`pdfcer_attach::layer_edit::LayerContentPolicy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum LayerContentArg {
    /// Keep what the layer drew, always visible and on no layer.
    Keep,
    /// Remove what the layer drew, so the page looks as it did with the
    /// layer hidden. Colour, position and clipping it set still apply.
    Remove,
}

impl LayerContentArg {
    /// The core policy this names.
    pub(crate) const fn to_core(self) -> pdfcer_attach::layer_edit::LayerContentPolicy {
        match self {
            Self::Keep => pdfcer_attach::layer_edit::LayerContentPolicy::KeepUnlayered,
            Self::Remove => pdfcer_attach::layer_edit::LayerContentPolicy::RemoveContent,
        }
    }

    /// The value as typed.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Remove => "remove",
        }
    }
}

/// `layer-flatten`'s `--hidden`, the CLI face of
/// [`pdfcer_attach::layer_edit::HiddenLayerPolicy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum HiddenLayerArg {
    /// Refuse while any layer is hidden when the document opens.
    Refuse,
    /// Remove what hidden layers draw. Destructive.
    Remove,
    /// Keep what hidden layers draw; it always shows afterwards.
    Show,
}

impl HiddenLayerArg {
    /// The core policy this names.
    pub(crate) const fn to_core(self) -> pdfcer_attach::layer_edit::HiddenLayerPolicy {
        match self {
            Self::Refuse => pdfcer_attach::layer_edit::HiddenLayerPolicy::Refuse,
            Self::Remove => pdfcer_attach::layer_edit::HiddenLayerPolicy::Remove,
            Self::Show => pdfcer_attach::layer_edit::HiddenLayerPolicy::Show,
        }
    }

    /// The value as typed.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Refuse => "refuse",
            Self::Remove => "remove",
            Self::Show => "show",
        }
    }
}

/// `text-object-split`'s `--granularity`, the CLI face of
/// [`pdfcer_vector::SplitGranularity`].
///
/// A separate enum rather than a re-export because clap needs `ValueEnum`, and
/// deriving it on the core type would put a shell concern in `pdfcer-core` —
/// the one thing `ARCHITECTURE.md` §3 does not allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SplitGranularityArg {
    /// One new text object per show operator.
    Run,
    /// A new text object wherever the baseline changes between consecutive
    /// show operators, or clear space separates them (a table row splits into
    /// its cells). An inference (ISO 32000-1 §14.8), disclosed on stderr.
    Line,
}

impl SplitGranularityArg {
    /// The core enum this names.
    pub(crate) const fn to_core(self) -> pdfcer_vector::SplitGranularity {
        match self {
            Self::Run => pdfcer_vector::SplitGranularity::Run,
            Self::Line => pdfcer_vector::SplitGranularity::Line,
        }
    }

    /// The `granularity=` token on the stdout line — part of the stable output
    /// contract.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Line => "line",
        }
    }
}

impl SaveMode {
    /// The `mode=` token on the stdout line. Part of the stable output
    /// contract, so it is pinned by a test.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Incremental => "incremental",
            Self::Full => "full",
        }
    }
}

/// The form-data interchange format for `export-data` / `import-data`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum DataFormat {
    /// Forms Data Format (ISO 32000-1 §12.7.7) — a PDF-like data file.
    Fdf,
    /// XML Forms Data Format — the XML companion format.
    Xfdf,
    /// Two-column name,value CSV — the format a spreadsheet opens.
    ///
    /// Not a PDF-world format: FDF and XFDF interchange between PDF
    /// programs, and this one leaves that world. Values a spreadsheet would
    /// read as formulae are prefixed with an apostrophe and the change is
    /// reported.
    Csv,
}

/// A document-information field, as a CLI value for `--clear`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum InfoFieldArg {
    /// /Title.
    Title,
    /// /Author.
    Author,
    /// /Subject.
    Subject,
    /// /Keywords.
    Keywords,
    /// /Creator.
    Creator,
}

impl From<InfoFieldArg> for pdfcer_core::edit::InfoField {
    fn from(arg: InfoFieldArg) -> Self {
        match arg {
            InfoFieldArg::Title => Self::Title,
            InfoFieldArg::Author => Self::Author,
            InfoFieldArg::Subject => Self::Subject,
            InfoFieldArg::Keywords => Self::Keywords,
            InfoFieldArg::Creator => Self::Creator,
        }
    }
}

/// The geometric-markup subtype selected by `pdfcer annotate --type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum AnnotKindArg {
    /// /Square — an axis-aligned rectangle (--rect).
    Square,
    /// /Circle — an ellipse inscribed in a rectangle (--rect).
    Circle,
    /// /Line — a single segment, arrow-headed by default (--line).
    Line,
    /// /Ink — freehand strokes (--strokes).
    Ink,
    /// /Polygon — a closed multi-segment shape (--points).
    Polygon,
    /// /PolyLine — an open multi-segment path (--points).
    Polyline,
    /// /Highlight — a translucent wash over quads (--quads/--rect).
    Highlight,
    /// /Underline — a baseline line over quads.
    Underline,
    /// /StrikeOut — a strike-through line over quads.
    Strikeout,
    /// /Squiggly — a wavy line over quads.
    Squiggly,
    /// /FreeText — text drawn on the page (--text, --rect).
    Freetext,
    /// /Text — a sticky note whose body opens in a popup (--text).
    Text,
    /// /Stamp — a rubber stamp with a framed label (--stamp-name).
    Stamp,
}

/// Justification for a FreeText annotation (`/Q`, §12.7.3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum QuadArg {
    /// /Q 0 — left-justified.
    Left,
    /// /Q 1 — centred.
    Center,
    /// /Q 2 — right-justified.
    Right,
}

impl QuadArg {
    /// The core quadding (text alignment) this word names.
    pub(crate) fn to_quadding(self) -> pdfcer_fonts::vartext::Quadding {
        use pdfcer_fonts::vartext::Quadding;
        match self {
            Self::Left => Quadding::Left,
            Self::Center => Quadding::Center,
            Self::Right => Quadding::Right,
        }
    }
}

/// Sticky-note icon name (§12.5.6.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum IconArg {
    /// /Comment.
    Comment,
    /// /Key.
    Key,
    /// /Note (default).
    Note,
    /// /Help.
    Help,
    /// /NewParagraph.
    NewParagraph,
    /// /Paragraph.
    Paragraph,
    /// /Insert.
    Insert,
}

impl IconArg {
    /// The core sticky-note icon this word names.
    pub(crate) fn to_icon(self) -> pdfcer_forms::annot_author::StickyIcon {
        use pdfcer_forms::annot_author::StickyIcon;
        match self {
            Self::Comment => StickyIcon::Comment,
            Self::Key => StickyIcon::Key,
            Self::Note => StickyIcon::Note,
            Self::Help => StickyIcon::Help,
            Self::NewParagraph => StickyIcon::NewParagraph,
            Self::Paragraph => StickyIcon::Paragraph,
            Self::Insert => StickyIcon::Insert,
        }
    }
}

/// File-attachment icon name (§12.5.6.15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum AttachIconArg {
    /// /PushPin (default).
    PushPin,
    /// /Paperclip.
    Paperclip,
    /// /Graph.
    Graph,
    /// /Tag.
    Tag,
}

impl AttachIconArg {
    /// The core attachment icon this word names.
    pub(crate) fn to_icon(self) -> pdfcer_forms::annot_author::AttachmentIcon {
        use pdfcer_forms::annot_author::AttachmentIcon;
        match self {
            Self::PushPin => AttachmentIcon::PushPin,
            Self::Paperclip => AttachmentIcon::Paperclip,
            Self::Graph => AttachmentIcon::Graph,
            Self::Tag => AttachmentIcon::Tag,
        }
    }
}

/// A page-label numbering style (ISO 32000-1 Table 159 `/S`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum LabelStyleArg {
    /// 1, 2, 3.
    Decimal,
    /// I, II, III.
    RomanUpper,
    /// i, ii, iii.
    RomanLower,
    /// A to Z, then AA to ZZ, then AAA.
    LettersUpper,
    /// a to z, then aa to zz, then aaa.
    LettersLower,
    /// No number: every page shows the prefix alone.
    None,
}

impl LabelStyleArg {
    /// The engine style this flag value names.
    pub(crate) const fn to_core(self) -> pdfcer_pagemarks::page_labels::LabelStyle {
        use pdfcer_pagemarks::page_labels::LabelStyle;
        match self {
            Self::Decimal => LabelStyle::Decimal,
            Self::RomanUpper => LabelStyle::UpperRoman,
            Self::RomanLower => LabelStyle::LowerRoman,
            Self::LettersUpper => LabelStyle::UpperLetters,
            Self::LettersLower => LabelStyle::LowerLetters,
            Self::None => LabelStyle::PrefixOnly,
        }
    }

    /// The `--style` spelling of `style`.
    pub(crate) const fn name(style: pdfcer_pagemarks::page_labels::LabelStyle) -> &'static str {
        use pdfcer_pagemarks::page_labels::LabelStyle;
        match style {
            LabelStyle::Decimal => "decimal",
            LabelStyle::UpperRoman => "roman-upper",
            LabelStyle::LowerRoman => "roman-lower",
            LabelStyle::UpperLetters => "letters-upper",
            LabelStyle::LowerLetters => "letters-lower",
            _ => "none",
        }
    }
}

/// The model format `3d-embed` writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ThreeDFormatArg {
    /// From the file's signature (default).
    Auto,
    /// ECMA-363 Universal 3D.
    U3d,
    /// ISO 14739-1 PRC.
    Prc,
    /// Khronos glTF 2.0, a .gltf or .glb file, converted to PRC.
    Gltf,
}

/// How glTF base colours are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum GltfColoursArg {
    /// Linear, as glTF defines them, encoded to sRGB (default).
    #[default]
    Linear,
    /// Used as stored, for files that store sRGB values.
    AsStored,
}

/// Which way is up in a converted glTF model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum GltfUpArg {
    /// glTF's +Y up turned to +Z up, as CAD and 3D PDF readers expect
    /// (default).
    #[default]
    Z,
    /// The file's axes unchanged.
    AsStored,
}

/// What becomes of a glTF material's occlusion map, which PRC cannot carry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum GltfOcclusionArg {
    /// Baked into the base-colour texture (default).
    #[default]
    Bake,
    /// Left out.
    Drop,
}

/// What becomes of the lights a glTF file carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum GltfLightsArg {
    /// Scaled by one factor so the median lit surface gets 80%, with a 20%
    /// ambient light added (default).
    #[default]
    Exposure,
    /// Scaled so together they light the model's centre to 80%, with a 20%
    /// ambient light added.
    Normalise,
    /// Their physical values as stored.
    Stored,
    /// Left out.
    Drop,
}

/// Whether a scaled glTF import adds an ambient light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum GltfAmbientArg {
    /// A 20% ambient light, 0 lux in an illuminance reading (default).
    #[default]
    Fill,
    /// No ambient light: the model's own lamps only.
    None,
}

/// The lighting scheme of the view a `3d-embed` model opens on (ISO
/// 32000-1 Table 309).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ThreeDLightingArg {
    /// CAD lighting for a model converted from glTF with no lights;
    /// otherwise no view is written and the model's own lights apply
    /// (default).
    #[default]
    Auto,
    /// The lights stored in the model.
    Artwork,
    /// No lights.
    None,
    /// Three white lights.
    White,
    /// Daylight.
    Day,
    /// Night.
    Night,
    /// Hard white lights.
    Hard,
    /// Red, green and blue lights.
    Primary,
    /// Blue lights.
    Blue,
    /// Red lights.
    Red,
    /// Six lights along the axes.
    Cube,
    /// Lights for CAD models.
    Cad,
    /// One light from the camera.
    Headlamp,
}

/// How `3d-render` lights the model (ISO 32000-1 Table 310).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum RenderLightingArg {
    /// The scheme of the view the model opens on, when it names one;
    /// otherwise artwork (default).
    #[default]
    Auto,
    /// The model's own lights, or those of the view it opens on; one
    /// light at the camera when it has none.
    Artwork,
    /// No lights: every surface in its own colour, unshaded.
    None,
    /// Three white lights.
    White,
    /// Daylight.
    Day,
    /// Night.
    Night,
    /// Hard white lights and an ambient term.
    Hard,
    /// Red, green and blue lights.
    Primary,
    /// Blue lights.
    Blue,
    /// Red lights.
    Red,
    /// Six lights along the axes.
    Cube,
    /// Lights for CAD models.
    Cad,
    /// One light from the camera and an ambient term.
    Headlamp,
}

impl RenderLightingArg {
    /// The chosen scheme; `None` for `auto`.
    #[cfg(feature = "3d")]
    pub(crate) fn scheme(self) -> Option<pdfcer_3d::LightingScheme> {
        use pdfcer_3d::LightingScheme as S;
        Some(match self {
            RenderLightingArg::Auto => return None,
            RenderLightingArg::Artwork => S::Artwork,
            RenderLightingArg::None => S::None,
            RenderLightingArg::White => S::White,
            RenderLightingArg::Day => S::Day,
            RenderLightingArg::Night => S::Night,
            RenderLightingArg::Hard => S::Hard,
            RenderLightingArg::Primary => S::Primary,
            RenderLightingArg::Blue => S::Blue,
            RenderLightingArg::Red => S::Red,
            RenderLightingArg::Cube => S::Cube,
            RenderLightingArg::Cad => S::Cad,
            RenderLightingArg::Headlamp => S::Headlamp,
        })
    }
}

/// Which frame `3d-render`'s scheme light directions are in; ISO 32000
/// does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum LightFrameArg {
    /// Fixed to the camera, so the lighting turns with the view (default).
    #[default]
    Camera,
    /// Fixed to the model.
    World,
}

/// Which way `3d-render`'s scheme light directions point, for shadows;
/// ISO 32000 does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum LightSenseArg {
    /// From the surface towards the light (default).
    #[default]
    Towards,
    /// The direction the light travels.
    Emitted,
}

/// Where `3d-render`'s shadow-casting light is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ShadowLightArg {
    /// One of the scheme's lights (default); it may turn with the view.
    #[default]
    Scheme,
    /// A sun fixed in the model, above it on the --up axis.
    Sun,
    /// A sun fixed in the model on the negative side of the --up axis,
    /// for a model whose up is minus that axis.
    SunNegative,
}

/// Which directional lights cast `3d-render`'s shadows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ShadowCastersArg {
    /// Every directional light, each shadow taking only its own light
    /// (default).
    #[default]
    Every,
    /// Only the key light: the one the shadow-light option names.
    Key,
}

/// How `3d-render`'s translucent and cut-out surfaces cast shadows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ShadowAlphaArg {
    /// A shadow as dark as the surface is opaque (default).
    #[default]
    Transmit,
    /// Solid where the alpha reaches the shadow cutoff, none elsewhere.
    Cutout,
    /// Only wholly opaque surfaces cast.
    Opaque,
}

/// `3d-render --lamp-cut`, held without the 3D crate so the flag parses in
/// every build; mapped onto `pdfcer_3d::LampCut`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LampCutArg {
    /// Each lamp stops where the rest of its light changes no pixel.
    #[default]
    Auto,
    /// Every lamp reaches everywhere.
    Off,
    /// At most this many hundredths of an 8-bit level left out of any point.
    Threshold(u16),
}

/// Clap parser for `--lamp-cut`: `auto`, `off`, or 8-bit levels from 0 to 255.
pub(crate) fn parse_lamp_cut(s: &str) -> Result<LampCutArg, String> {
    match s.trim() {
        "auto" => return Ok(LampCutArg::Auto),
        "off" => return Ok(LampCutArg::Off),
        _ => {}
    }
    let levels: f64 = s
        .trim()
        .parse()
        .map_err(|_| format!("`{s}` is not auto, off or a number of levels"))?;
    if !(0.0..=255.0).contains(&levels) {
        return Err(format!("{s} is outside 0 to 255"));
    }
    let hundredths = u16::try_from((levels * 100.0).round() as i64).map_err(|e| e.to_string())?;
    Ok(LampCutArg::Threshold(hundredths))
}

/// Clap parser for `--shadow-cutoff`: an alpha from 0 to 1.
pub(crate) fn parse_alpha_cutoff(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if (0.0..=1.0).contains(&v) => Ok(v),
        _ => Err(format!("a cutoff is an alpha from 0 to 1, not {s}")),
    }
}

/// How `3d-render` reads a material's stored shininess as a Blinn-Phong
/// exponent; the PRC standard does not give its scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ShininessScaleArg {
    /// 0-1 is a fraction of 128, above 1 the exponent itself (default).
    #[default]
    Auto,
    /// The stored number is the exponent.
    Exponent,
    /// The stored number is a fraction of 128.
    Fraction,
}

/// When a `3d-embed` model activates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ThreeDActivateArg {
    /// Clicking the region (default).
    Click,
    /// Opening the page.
    PageOpen,
    /// The page becoming visible.
    PageVisible,
}

/// What starts an `add-screen` clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ScreenTriggerArg {
    /// Clicking the region (default).
    Click,
    /// Opening the page.
    PageOpen,
}

/// The `/TF` temporary-file permission `add-screen` writes (§13.2.4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum MediaTempArg {
    /// TEMPNEVER, the standard's default; some players then refuse to play.
    Never,
    /// TEMPACCESS (default).
    Access,
    /// TEMPALWAYS.
    Always,
}

/// Sound annotation icon name (§12.5.6.16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SoundIconArg {
    /// /Speaker (default).
    Speaker,
    /// /Mic.
    Mic,
}

impl SoundIconArg {
    /// The core sound icon this word names.
    pub(crate) fn to_icon(self) -> pdfcer_forms::annot_author::SoundIcon {
        use pdfcer_forms::annot_author::SoundIcon;
        match self {
            Self::Speaker => SoundIcon::Speaker,
            Self::Mic => SoundIcon::Mic,
        }
    }
}

/// How `add-sound` treats a sample rate outside the §13.3 portable set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SoundRateArg {
    /// Keep the recorded rate (default); readers resample on playback.
    Native,
    /// Resample PCM to 11,025 or 22,050 Hz; refuse µ-law not at 8000 Hz mono.
    Spec,
}

/// Standard rubber-stamp name (§12.5.6.12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum StampArg {
    /// /Approved.
    Approved,
    /// /Experimental.
    Experimental,
    /// /NotApproved.
    NotApproved,
    /// /AsIs.
    AsIs,
    /// /Expired.
    Expired,
    /// /NotForPublicRelease.
    NotForPublicRelease,
    /// /Confidential.
    Confidential,
    /// /Final.
    Final,
    /// /Sold.
    Sold,
    /// /Departmental.
    Departmental,
    /// /ForComment.
    ForComment,
    /// /TopSecret.
    TopSecret,
    /// /Draft (default).
    Draft,
    /// /ForPublicRelease.
    ForPublicRelease,
}

/// `--stamp-fit`: what a stamp does when its label will not fit `--rect`
/// (`Pass 287.0`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum StampFitArg {
    /// Widen the stamp so the whole label fits. The default.
    Grow,
    /// Keep the drawn box and shrink the text into it.
    Shrink,
    /// Keep both and let the label be cut, so an existing document's look
    /// can be reproduced.
    Clip,
}

impl StampFitArg {
    /// The core fit policy this word names.
    pub(crate) fn to_fit(self) -> pdfcer_forms::annot_author::StampFit {
        use pdfcer_forms::annot_author::StampFit;
        match self {
            Self::Grow => StampFit::GrowToText,
            Self::Shrink => StampFit::ShrinkToBox,
            Self::Clip => StampFit::ClipToBox,
        }
    }
}

impl StampArg {
    /// The core standard stamp name this word names.
    pub(crate) fn to_stamp_name(self) -> pdfcer_forms::annot_author::StampName {
        use pdfcer_forms::annot_author::StampName as S;
        match self {
            Self::Approved => S::Approved,
            Self::Experimental => S::Experimental,
            Self::NotApproved => S::NotApproved,
            Self::AsIs => S::AsIs,
            Self::Expired => S::Expired,
            Self::NotForPublicRelease => S::NotForPublicRelease,
            Self::Confidential => S::Confidential,
            Self::Final => S::Final,
            Self::Sold => S::Sold,
            Self::Departmental => S::Departmental,
            Self::ForComment => S::ForComment,
            Self::TopSecret => S::TopSecret,
            Self::Draft => S::Draft,
            Self::ForPublicRelease => S::ForPublicRelease,
        }
    }
}
