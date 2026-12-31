//! The render work limits as operator settings (decision 246): the global
//! `--max-*` flags, `--no-limits`, the `render-limits` command that shows
//! and saves them, and the note that names a limit when it cut a page short.
//!
//! Precedence, lowest first: the built-in defaults, the saved settings file
//! (`render_limits = off`, then each `max_*` key), `--no-limits`, then each
//! `--max-*` flag. Depth, nesting and cycle guards are not limits and stay
//! on under every switch.

use std::sync::OnceLock;

use clap::{Args, Subcommand};
use pdfcer_render::RenderLimits;
use pdfcer_settings::{LimitSetting, RENDER_LIMIT_KEYS, Settings, parse_limit_setting};

use crate::exit;

/// The render limit flags, global to every command that draws a page.
#[derive(Args, Debug, Clone, Default)]
#[command(next_help_heading = "Render limits")]
pub(crate) struct RenderLimitFlags {
    /// Lift every render work limit for this run. Depth, nesting and cycle
    /// guards stay on. A page that hits no limit draws the same either way.
    #[arg(long, global = true)]
    pub(crate) no_limits: bool,
    /// Steps one type 4 (PostScript calculator) function may run per call.
    /// A number, or default or unlimited.
    #[arg(long, global = true, value_name = "N", value_parser = count)]
    pub(crate) max_ps_steps: Option<LimitSetting>,
    /// Function evaluations one type 1 shading may spend before it is
    /// sampled coarser.
    #[arg(long, global = true, value_name = "N", value_parser = count)]
    pub(crate) max_function_work: Option<LimitSetting>,
    /// Records read from one mesh shading; a type 5 lattice past it is
    /// drawn coarser, other meshes stop there.
    #[arg(long, global = true, value_name = "N", value_parser = count)]
    pub(crate) max_mesh_records: Option<LimitSetting>,
    /// Triangles one mesh shading may be drawn with.
    #[arg(long, global = true, value_name = "N", value_parser = count)]
    pub(crate) max_mesh_triangles: Option<LimitSetting>,
    /// Forms, patterns and glyph procedures drawn inside one another on a
    /// page before the rest is left out.
    #[arg(long, global = true, value_name = "N", value_parser = count)]
    pub(crate) max_nested_paints: Option<LimitSetting>,
    /// Decoded content a page may hold at once, as a size such as 2gib.
    #[arg(long, global = true, value_name = "SIZE", value_parser = bytes)]
    pub(crate) max_page_content: Option<LimitSetting>,
    /// Times the page's area may be painted over before painting goes
    /// without anti-aliasing and then stops.
    #[arg(long, global = true, value_name = "N", value_parser = count)]
    pub(crate) max_coverage: Option<LimitSetting>,
    /// Memory for one tiling-pattern cell before it is drawn at reduced
    /// resolution, as a size such as 64mib.
    #[arg(long, global = true, value_name = "SIZE", value_parser = bytes)]
    pub(crate) max_tile_cell_bytes: Option<LimitSetting>,
    /// Copies of a tiling-pattern cell per step before the pattern is left
    /// out.
    #[arg(long, global = true, value_name = "N", value_parser = count)]
    pub(crate) max_tile_copies: Option<LimitSetting>,
}

impl RenderLimitFlags {
    fn by_key(&self) -> [Option<LimitSetting>; 9] {
        [
            self.max_ps_steps,
            self.max_function_work,
            self.max_mesh_records,
            self.max_mesh_triangles,
            self.max_nested_paints,
            self.max_page_content,
            self.max_coverage,
            self.max_tile_cell_bytes,
            self.max_tile_copies,
        ]
    }
}

fn count(text: &str) -> Result<LimitSetting, String> {
    parse_limit_setting("max_ps_steps", text).map_err(|e| e.to_string())
}

fn bytes(text: &str) -> Result<LimitSetting, String> {
    parse_limit_setting("max_page_content", text).map_err(|e| e.to_string())
}

static FLAGS: OnceLock<RenderLimitFlags> = OnceLock::new();
static RESOLVED: OnceLock<RenderLimits> = OnceLock::new();

/// Store this run's flags; called once from `dispatch::run`.
pub(crate) fn install(flags: RenderLimitFlags) {
    let _ = FLAGS.set(flags);
}

/// The limits for this run from `settings` and the installed flags. The
/// first call prints one note when they differ from the defaults.
pub(crate) fn resolve(settings: &Settings) -> RenderLimits {
    *RESOLVED.get_or_init(|| {
        let flags = FLAGS.get().cloned().unwrap_or_default();
        let limits = combine(settings, &flags);
        if let Some(line) = describe(&limits, flags.no_limits || settings.render_limits.off) {
            eprintln!("pdfcer: note: {line}");
        }
        limits
    })
}

fn combine(settings: &Settings, flags: &RenderLimitFlags) -> RenderLimits {
    let mut limits = if settings.render_limits.off {
        RenderLimits::off()
    } else {
        RenderLimits::default()
    };
    for (key, saved) in settings.render_limits.iter() {
        put(&mut limits, key, saved);
    }
    if flags.no_limits {
        limits = RenderLimits::off();
    }
    for (key, flag) in RENDER_LIMIT_KEYS.iter().zip(flags.by_key()) {
        if let Some(setting) = flag {
            put(&mut limits, key, setting);
        }
    }
    limits
}

fn put(limits: &mut RenderLimits, key: &str, setting: LimitSetting) {
    let cap = match setting {
        LimitSetting::Unlimited => None,
        LimitSetting::At(n) => Some(n),
        _ => RenderLimits::default().get(key).flatten(),
    };
    limits.set(key, cap);
}

/// `render limits off (depth, nesting and cycle guards stay on)`, or the
/// limits that differ from the defaults; `None` when none does.
fn describe(limits: &RenderLimits, off: bool) -> Option<String> {
    if limits.is_default() {
        return None;
    }
    let changed: Vec<String> = RENDER_LIMIT_KEYS
        .iter()
        .filter_map(|key| {
            let now = limits.get(key).flatten();
            (now != RenderLimits::default().get(key).flatten())
                .then(|| format!("{key} {}", shown(now)))
        })
        .collect();
    if off && limits.is_off() {
        return Some("render limits off; depth, nesting and cycle guards stay on".to_owned());
    }
    Some(format!("render limits changed: {}", changed.join(", ")))
}

fn shown(cap: Option<u64>) -> String {
    cap.map_or_else(|| "unlimited".to_owned(), |n| n.to_string())
}

/// What each limit's note says when it cut a page short.
const NEEDLES: [(&str, &str); 10] = [
    ("-step execution cap", "max_ps_steps"),
    ("MAX_FUNCTION_WORK", "max_function_work"),
    ("past the vertex ceiling", "max_mesh_records"),
    ("max_mesh_records limit", "max_mesh_records"),
    ("MAX_TRIANGLES", "max_mesh_triangles"),
    ("max_mesh_triangles limit", "max_mesh_triangles"),
    ("MAX_NESTED_PAINTS", "max_nested_paints"),
    ("MAX_PAGE_CONTENT", "max_page_content"),
    ("COVERAGE_PER_CANVAS", "max_coverage"),
    ("copies per step exceed the ceiling", "max_tile_copies"),
];

/// One note per render limit that cut this page short or drew part of it
/// coarser, naming its value and how to raise it.
pub(crate) fn report(d: &pdfcer_render::Diagnostics) {
    let limits = RESOLVED.get().copied().unwrap_or_default();
    let notes: Vec<&str> = d
        .sample_ops
        .iter()
        .chain(&d.shading.notes)
        .map(String::as_str)
        .collect();
    let mut named: Vec<&str> = Vec::new();
    for (needle, key) in NEEDLES {
        if !named.contains(&key) && notes.iter().any(|n| n.contains(needle)) {
            named.push(key);
        }
    }
    for key in named {
        let flag = key.replace('_', "-");
        eprintln!(
            "pdfcer: note: the {key} limit ({}) shaped this page; raise it with --{flag} or the `{key}` setting, or lift every limit with --no-limits",
            shown(limits.get(key).flatten())
        );
    }
}

/// Show or save the render limits.
#[derive(Args, Debug, Clone)]
pub(crate) struct RenderLimitsArgs {
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand, Debug, Clone)]
enum Action {
    /// Print each limit, its saved setting and the value this run uses
    /// (the default when no action is given).
    Show,
    /// Save one limit to the settings file. KEY is a limit name such as
    /// max_ps_steps, or render_limits to turn every limit on or off; VALUE
    /// is a number (a size for the byte limits), default, unlimited, or on
    /// or off for render_limits.
    Set {
        /// The limit name, or render_limits.
        key: String,
        /// The value to save.
        value: String,
    },
}

/// `pdfcer render-limits [show | set KEY VALUE]`.
pub(crate) fn run(args: RenderLimitsArgs) -> u8 {
    let store = pdfcer_settings::resolve_store();
    let (mut settings, _) = Settings::load(store.clone());
    match args.action.unwrap_or(Action::Show) {
        Action::Show => {
            show(&settings);
            exit::SUCCESS
        }
        Action::Set { key, value } => {
            if let Err(msg) = set(&mut settings, &key, &value) {
                eprintln!("pdfcer: render-limits: {msg}");
                return exit::RUNTIME_ERROR;
            }
            if let Err(e) = settings.save(&store) {
                eprintln!("pdfcer: render-limits: could not save the settings: {e}");
                return exit::RUNTIME_ERROR;
            }
            show(&settings);
            exit::SUCCESS
        }
    }
}

fn set(settings: &mut Settings, key: &str, value: &str) -> Result<(), String> {
    if key == "render_limits" {
        settings.render_limits.off = match value {
            "on" | "default" => false,
            "off" => true,
            _ => return Err(format!("render_limits takes on or off, not {value:?}")),
        };
        return Ok(());
    }
    if !RENDER_LIMIT_KEYS.contains(&key) {
        return Err(format!(
            "{key:?} is not a render limit; the limits are render_limits, {}",
            RENDER_LIMIT_KEYS.join(", ")
        ));
    }
    let setting = parse_limit_setting(key, value).map_err(|e| format!("{key}: {e}"))?;
    settings.render_limits.set(key, setting);
    Ok(())
}

fn show(settings: &Settings) {
    let limits = combine(settings, &FLAGS.get().cloned().unwrap_or_default());
    let saved = if settings.render_limits.off {
        "off"
    } else {
        "on"
    };
    println!("render_limits = {saved}");
    for (key, setting) in settings.render_limits.iter() {
        println!(
            "{key} = {}    (this run: {})",
            pdfcer_settings::format_limit_setting(key, setting),
            shown(limits.get(key).flatten())
        );
    }
}
