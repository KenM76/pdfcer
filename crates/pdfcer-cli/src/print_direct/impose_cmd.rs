//! `pdfcer impose`: write an N-up, booklet or poster PDF without printing,
//! composed by [`pdfcer_print::compose`] exactly as `print` composes it.

use std::path::{Path, PathBuf};

use pdfcer_print::compose::{ImposeError, Imposition, Shape};

use super::booklet_bands_arg::BookletBandsArg;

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
    #[arg(long, requires = "n_up", conflicts_with_all = ["booklet", "poster"])]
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
    #[command(flatten)]
    pub booklet_bands: BookletBandsArg,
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
    #[arg(long, requires = "poster", conflicts_with_all = ["n_up", "booklet"])]
    pub poster_cut_marks: bool,
    /// A label on each poster sheet naming the file, row and column.
    #[arg(long, requires = "poster", conflicts_with_all = ["n_up", "booklet"])]
    pub poster_labels: bool,
    /// Sheet size: a standard name (letter, legal, tabloid, ansi-c to
    /// ansi-e, a0 to a6, b0 to b6, arch-a to arch-e1) or WIDTHxHEIGHT in
    /// points. Default: the first imposed page's size.
    #[arg(long, value_name = "SIZE", value_parser = pdfcer_print::compose::parse_sheet_size)]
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
        .with_booklet_bands(self.booklet_bands.to_bands())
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
    let label = args
        .input
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let imposition = Imposition {
        sheet: args.paper,
        margin_pt: args.margin,
        shape: args.shape(),
        orientation: args.orientation.to_orientation(),
        label: &label,
    };
    let (composed, paper) = match pdfcer_print::compose::impose(&mut session, &order, &imposition) {
        Ok(c) => c,
        Err(e @ ImposeError::Compose(_)) => return fail(&e, exit::EDIT_REFUSED),
        Err(e) => return fail(&e, exit::RUNTIME_ERROR),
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

    #[test]
    fn impose_puts_two_booklet_faces_on_each_sheet() {
        #[derive(clap::Parser)]
        struct T {
            #[command(flatten)]
            a: ImposeArgs,
        }
        let parse = |extra: &[&str]| {
            let base = ["t", "a.pdf", "-o", "b.pdf", "--booklet"];
            <T as clap::Parser>::try_parse_from(base.iter().chain(extra))
        };
        let args = parse(&["--booklets-per-sheet", "2", "--booklet-order", "repeat"])
            .expect("parses")
            .a;
        let Shape::Booklet(spec) = args.shape() else {
            panic!("a booklet shape");
        };
        assert_eq!(spec.bands.per_sheet, 2);
        assert_eq!(
            spec.bands.order,
            pdfcer_print::imposition::BandOrder::Repeat
        );
        assert!(parse(&["--booklets-per-sheet", "0"]).is_err());
        assert!(parse(&["--booklets-per-sheet", "17"]).is_err());
        assert!(
            <T as clap::Parser>::try_parse_from([
                "t",
                "a.pdf",
                "-o",
                "b.pdf",
                "--n-up",
                "2",
                "--booklets-per-sheet",
                "2"
            ])
            .is_err()
        );

        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/synthetic/pageops/four-pages.pdf");
        let out = std::env::temp_dir().join(format!("pdfcer-p824-{}.pdf", std::process::id()));
        let argv = [
            "t",
            src.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
            "--booklet",
            "--booklets-per-sheet",
            "2",
            "--paper",
            "letter",
        ];
        let args = <T as clap::Parser>::try_parse_from(argv).expect("parses").a;
        assert_eq!(cmd_impose(&args), exit::SUCCESS);
        let doc =
            crate::cli::open_document_bytes(std::fs::read(&out).expect("written")).expect("opens");
        let _ = std::fs::remove_file(&out);
        let session = pdfcer_core::edit::EditSession::new(doc);
        assert_eq!(
            session.pages().expect("pages").len(),
            2,
            "one sheet, two faces"
        );
    }
    /// A flag that only means something to one shape is refused with any
    /// other shape rather than parsed and ignored.
    #[test]
    fn impose_refuses_a_flag_for_another_shape() {
        #[derive(clap::Parser)]
        struct T {
            #[command(flatten)]
            a: ImposeArgs,
        }
        let parse = |extra: &[&str]| {
            <T as clap::Parser>::try_parse_from(["t", "a.pdf", "-o", "b.pdf"].iter().chain(extra))
                .map(|_| ())
        };
        assert!(parse(&["--n-up", "2", "--poster-cut-marks"]).is_err());
        assert!(parse(&["--n-up", "2", "--poster-labels"]).is_err());
        assert!(parse(&["--booklet", "--poster-labels"]).is_err());
        assert!(parse(&["--poster", "--n-up-border"]).is_err());
        assert!(parse(&["--booklet", "--n-up-border"]).is_err());
        assert!(parse(&["--n-up", "2", "--booklet-sides", "single-pasted"]).is_err());
        assert!(parse(&["--booklet-instructions", "page"]).is_err());
        assert!(parse(&["--booklet", "--booklet-instructions", "page"]).is_ok());
        assert!(parse(&["--booklet", "--booklet-instructions", "back"]).is_err());
        assert!(parse(&["--booklet", "--booklet-sides", "single"]).is_err());
        assert!(parse(&["--n-up", "2", "--n-up-border"]).is_ok());
        assert!(parse(&["--poster", "--poster-cut-marks", "--poster-labels"]).is_ok());
    }

    /// Pages written by `impose` on the four-page fixture with `extra`.
    fn impose_four(extra: &[&str]) -> usize {
        #[derive(clap::Parser)]
        struct T {
            #[command(flatten)]
            a: ImposeArgs,
        }
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/synthetic/pageops/four-pages.pdf");
        let out = std::env::temp_dir().join(format!(
            "pdfcer-p824-{}-{}.pdf",
            extra.join(""),
            std::process::id()
        ));
        let argv = ["t", src.to_str().unwrap(), "-o", out.to_str().unwrap()];
        let argv = argv.iter().chain(extra).chain(&["--paper", "letter"]);
        let args = <T as clap::Parser>::try_parse_from(argv).expect("parses").a;
        assert_eq!(cmd_impose(&args), exit::SUCCESS);
        let doc =
            crate::cli::open_document_bytes(std::fs::read(&out).expect("written")).expect("opens");
        let _ = std::fs::remove_file(&out);
        let session = pdfcer_core::edit::EditSession::new(doc);
        session.pages().expect("pages").len()
    }

    /// Four pages, two bands per page, single-sided either way: one printed
    /// page carrying both faces or both leaves.
    #[test]
    fn impose_single_sided_booklet_bands_fit_one_page() {
        for sides in ["single-pasted", "single-folded"] {
            let bands = ["--booklet", "--booklets-per-sheet", "2", "--booklet-sides"];
            let argv: Vec<&str> = bands.iter().copied().chain([sides]).collect();
            assert_eq!(impose_four(&argv), 1, "{sides}");
        }
    }

    /// A printed instruction page is one extra page; the default adds none.
    #[test]
    fn impose_appends_the_instruction_page_only_when_asked() {
        assert_eq!(impose_four(&["--booklet"]), 2);
        assert_eq!(
            impose_four(&["--booklet", "--booklet-instructions", "page"]),
            3
        );
        assert_eq!(
            impose_four(&["--booklet", "--booklet-instructions", "margin"]),
            2
        );
    }
}
