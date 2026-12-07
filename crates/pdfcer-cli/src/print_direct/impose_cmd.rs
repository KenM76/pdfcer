//! `pdfcer impose`: write an N-up, booklet or poster PDF without printing,
//! composed by [`pdfcer_print::compose`] exactly as `print` composes it.

use std::path::{Path, PathBuf};

use pdfcer_print::compose::{Paper, Request, Shape};

use super::*;

/// `pdfcer impose`'s arguments.
#[derive(Debug, clap::Args)]
#[command(group(clap::ArgGroup::new("shape").required(true).args(["n_up", "booklet", "poster"])))]
pub(crate) struct ImposeArgs {
    /// Input PDF. It is read, never changed.
    pub input: PathBuf,
    /// Where to write the imposed PDF. Must not be the input.
    #[arg(short, long, value_name = "PATH")]
    pub output: PathBuf,
    /// Pages to impose: `all`, or numbers and ranges such as `1-4,7`.
    #[arg(long, default_value = "all")]
    pub pages: String,
    /// Several pages per sheet (2, 4, 6, 9, 16, …), the grid chosen to
    /// place the pages as large as possible.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(2..=1024))]
    pub n_up: Option<u32>,
    /// Draw a border around each page's cell with `--n-up`.
    #[arg(long, requires = "n_up")]
    pub n_up_border: bool,
    /// A folded booklet: two pages per sheet face, ordered so the fold
    /// reads in order; padded to a multiple of four with blank pages.
    #[arg(long)]
    pub booklet: bool,
    /// Which edge the booklet is bound on.
    #[arg(long, value_enum, default_value_t = BindingArg::Left)]
    pub binding: BindingArg,
    /// Write one face of each booklet sheet, for a printer without duplex.
    #[arg(long, value_enum, default_value_t = BookletSubsetArg::BothSides)]
    pub booklet_subset: BookletSubsetArg,
    /// Tile each page across several sheets, to be taped together.
    #[arg(long)]
    pub poster: bool,
    /// Poster magnification, where 1.0 is 100%.
    #[arg(long, default_value_t = 1.0)]
    pub poster_scale: f64,
    /// Border shared by adjacent poster tiles, in points.
    #[arg(long, default_value_t = 0.0)]
    pub poster_overlap: f64,
    /// Tile only pages larger than the sheet; the rest are placed whole.
    #[arg(long)]
    pub poster_large_only: bool,
    /// Refuse a poster needing more sheets than this.
    #[arg(long, default_value_t = pdfcer_print::imposition::DEFAULT_MAX_TILES)]
    pub poster_max_tiles: u32,
    /// Cut marks along the top and left edges of each poster sheet.
    #[arg(long, requires = "poster")]
    pub poster_cut_marks: bool,
    /// A label on each poster sheet naming the file, row and column.
    #[arg(long, requires = "poster")]
    pub poster_labels: bool,
    /// Sheet size: letter, legal, tabloid, a3, a4, a5, or `WIDTHxHEIGHT`
    /// in points. Default: the first imposed page's size.
    #[arg(long, value_name = "SIZE", value_parser = parse_sheet)]
    pub paper: Option<(f64, f64)>,
    /// Blank margin on every edge of the sheet, in points.
    #[arg(long, value_name = "PT", default_value_t = 0.0)]
    pub margin: f64,
    /// Sheet orientation: decided from the pages, or forced.
    #[arg(long, value_enum, default_value_t = OrientationArg::Auto)]
    pub orientation: OrientationArg,
    /// Which annotations are drawn onto the sheets.
    #[arg(long, value_enum, default_value_t = CommentsArg::Document)]
    pub comments: CommentsArg,
}

/// A sheet size by name or as `WIDTHxHEIGHT` points, portrait.
fn parse_sheet(s: &str) -> Result<(f64, f64), String> {
    let named = match s.to_ascii_lowercase().as_str() {
        "letter" => Some((612.0, 792.0)),
        "legal" => Some((612.0, 1008.0)),
        "tabloid" => Some((792.0, 1224.0)),
        "a3" => Some((841.89, 1190.55)),
        "a4" => Some((595.28, 841.89)),
        "a5" => Some((419.53, 595.28)),
        _ => None,
    };
    if let Some(size) = named {
        return Ok(size);
    }
    let (w, h) = s
        .split_once(['x', 'X'])
        .ok_or_else(|| format!("{s:?} is not a paper name or WIDTHxHEIGHT"))?;
    let num = |v: &str| {
        v.trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    match (num(w), num(h)) {
        (Some(w), Some(h)) => Ok((w, h)),
        _ => Err(format!(
            "{s:?}: width and height must be positive numbers of points"
        )),
    }
}

/// The paper for `sheet` points with `margin` blank on every edge.
fn sheet_paper(sheet: (f64, f64), margin: f64) -> Result<Paper, String> {
    let printable = (sheet.0 - 2.0 * margin, sheet.1 - 2.0 * margin);
    if !(margin >= 0.0 && printable.0 > 0.0 && printable.1 > 0.0) {
        return Err(format!(
            "a {margin} pt margin leaves nothing of a {} x {} pt sheet",
            sheet.0, sheet.1
        ));
    }
    Ok(Paper::portrait(sheet, printable, (margin, margin)))
}

impl ImposeArgs {
    fn shape(&self) -> Shape {
        crate::print_direct::shape(
            self.n_up.map(|n| (n, self.n_up_border)),
            self.booklet.then_some((self.binding, self.booklet_subset)),
            self.poster.then_some(pdfcer_print::imposition::PosterSpec {
                tile_scale: self.poster_scale,
                overlap_pt: self.poster_overlap,
                cut_marks: self.poster_cut_marks,
                labels: self.poster_labels,
                tile_only_large_pages: self.poster_large_only,
                max_tiles: self.poster_max_tiles,
            }),
        )
    }
}

/// `pdfcer impose`. The exit code.
pub(crate) fn cmd_impose(args: &ImposeArgs) -> u8 {
    let fail = |msg: &dyn std::fmt::Display, code: u8| {
        eprintln!("pdfcer: {}: {msg}", args.input.display());
        code
    };
    if same_file(&args.input, &args.output) {
        return fail(&"the output must be a different file", exit::EDIT_REFUSED);
    }
    let doc = match open_document(&args.input) {
        Ok(d) => d,
        Err(e) => return fail(&e, exit_code_for_doc(&e)),
    };
    let mut session = pdfcer_core::edit::EditSession::new(doc);
    if let Err(e) = super::impose::drop_unprinted_comments(&mut session, args.comments) {
        return fail(&e, exit::EDIT_REFUSED);
    }
    let pages = match session.pages() {
        Ok(p) => p,
        Err(e) => return fail(&e, exit::RUNTIME_ERROR),
    };
    let order = match parse_pages(&args.pages, pages.len()) {
        Ok(o) => o,
        Err(m) => return fail(&m, exit::RUNTIME_ERROR),
    };
    let sheet = args.paper.unwrap_or_else(|| {
        let first = order.first().and_then(|&i| pages.get(i));
        first.map_or((612.0, 792.0), |p| {
            (p.crop_box.width(), p.crop_box.height())
        })
    });
    let paper = match sheet_paper(sheet, args.margin) {
        Ok(p) => p,
        Err(m) => return fail(&m, exit::RUNTIME_ERROR),
    };
    let label = args
        .input
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let req = Request {
        paper,
        shape: args.shape(),
        mode: pdfcer_print::ScaleMode::Fit,
        orientation: args.orientation.to_orientation(),
        label: &label,
    };
    let composed = match pdfcer_print::compose::compose(&mut session, &order, &req) {
        Ok(c) => c,
        Err(e) => return fail(&e, exit::EDIT_REFUSED),
    };
    composed.notes.iter().for_each(|n| eprintln!("pdfcer: {n}"));
    if let Err(e) = crate::edit_common::write_output(&args.output, &composed.pdf) {
        eprintln!("pdfcer: {}: {e}", args.output.display());
        return exit::IO_ERROR;
    }
    let (w, h) = paper.physical_pt;
    println!(
        "impose {} pages={} sheets={} paper={w:.0}x{h:.0} output={}",
        args.input.display(),
        order.len(),
        composed.pages,
        args.output.display()
    );
    exit::SUCCESS
}

/// Whether `a` and `b` name one file (the same path, or one existing file).
fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(x), Ok(y)) if x == y
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheets_parse_by_name_and_by_size() {
        assert_eq!(parse_sheet("Letter"), Ok((612.0, 792.0)));
        assert_eq!(parse_sheet("300x400"), Ok((300.0, 400.0)));
        assert!(parse_sheet("0x400").is_err());
        assert!(parse_sheet("folio").is_err());
    }

    #[test]
    fn a_margin_insets_the_printable_area() {
        let p = sheet_paper((612.0, 792.0), 18.0).expect("fits");
        assert_eq!(p.printable_pt, (576.0, 756.0));
        assert_eq!(p.offset_pt, (18.0, 18.0));
        assert!(sheet_paper((100.0, 100.0), 50.0).is_err());
    }

    #[test]
    fn impose_writes_vector_sheets_and_leaves_the_source_alone() {
        #[derive(clap::Parser)]
        struct T {
            #[command(flatten)]
            a: ImposeArgs,
        }
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/synthetic/pageops/four-pages.pdf");
        let before = std::fs::read(&src).expect("fixture");
        let out = std::env::temp_dir().join(format!("pdfcer-p822-{}.pdf", std::process::id()));
        let parse = |shape: &str| {
            let argv = [
                "t",
                src.to_str().unwrap(),
                "-o",
                out.to_str().unwrap(),
                shape,
            ];
            <T as clap::Parser>::try_parse_from(
                argv.iter()
                    .chain(["2"].iter().filter(|_| shape == "--n-up")),
            )
        };
        assert_eq!(
            cmd_impose(&parse("--n-up").expect("parses").a),
            exit::SUCCESS
        );
        let bytes = std::fs::read(&out).expect("written");
        let doc = crate::cli::open_document_bytes(bytes.clone()).expect("opens");
        let session = pdfcer_core::edit::EditSession::new(doc);
        assert_eq!(session.pages().expect("pages").len(), 2);
        assert!(!String::from_utf8_lossy(&bytes).contains("/Image"));
        assert_eq!(std::fs::read(&src).expect("fixture"), before);
        assert_eq!(
            cmd_impose(&parse("--booklet").expect("parses").a),
            exit::SUCCESS
        );
        let _ = std::fs::remove_file(&out);
        assert!(<T as clap::Parser>::try_parse_from(["t", "a.pdf", "-o", "b.pdf"]).is_err());
    }
}
