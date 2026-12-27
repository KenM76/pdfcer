//! The text clap prints: the `--version` banner and the `--help` scrub.

/// pdfcer — a scriptable PDF toolkit (open-source Acrobat-Pro-parity engine).
/// The multi-line provenance banner behind `pdfcer --version`.
///
/// # Why this is a leaked `String` rather than a `const`
///
/// `clap`'s `long_version` wants a `&'static str`, and the banner is
/// *formatted* from [`pdfcer_core::build::BuildInfo`] rather than being a
/// literal. Leaking one small allocation, once, in a process that is about to
/// print it and exit is the honest trade; the alternatives are a `OnceLock`
/// whose value can never be dropped anyway, or duplicating the format string
/// as a `const` that would then have to be kept in step with `BuildInfo`'s
/// own `Display`.
///
/// # What it prints, and why the second timestamp earns its line
///
/// The crate version, the build time, the git revision, the *commit* time,
/// and the `icccer` line. Build time and commit time together say how stale
/// the source was when the binary was made — a build from today off a
/// six-week-old commit is a different situation from one off this morning's,
/// and only the pair distinguishes them.
///
/// The `icccer` line reports the colour engine's version, the pin the
/// manifest asked for, the resolved git revision and when that revision was
/// committed — all four halves of what the operator asked for on 2026-08-18.
///
/// **It said `not-linked-yet` from `Pass 199.2` to `Pass 223.0`, and that
/// was false for six days.** The dependency landed and the stamp went on
/// announcing that it had not. Worth remembering as a shape rather than as
/// an incident: the disclosure was accurate when written, was falsified by
/// an improvement to the very thing it described, and nothing failed —
/// because the code that would have noticed was waiting on a signal
/// (`DEP_ICCCER_PROVENANCE`) that its subject never emits.
pub(crate) fn build_banner() -> &'static str {
    let b = pdfcer_core::build::BuildInfo::current();
    // The FIRST line is the version alone, because clap already prints the
    // binary name in front of whatever this returns -- rendering `BuildInfo`
    // directly gave "pdfcer pdfcer 0.7.0", the product named twice. The
    // remaining lines mirror `BuildInfo`'s own `Display` on purpose, so a
    // stamp copied out of `--version` and one copied out of a crash report
    // read the same.
    let mut text = format!(
        "{}\n  built:     {}\n  revision:  {}\n  committed: {}\n  icccer:    {}",
        b.version, b.built_at, b.revision, b.committed_at, b.icccer
    );
    // Mirrors `BuildInfo`'s own Display, deliberately -- a stamp copied out
    // of `--version` and one copied out of a crash report must read the same.
    // This branch is the out-of-workspace case and never fires for a shipped
    // pdfcer, which links pdfcer-render and therefore links icccer.
    if b.icccer == "not-linked" {
        text.push_str(
            " (this build links pdfcer-core alone; icccer is pdfcer-render's dependency)",
        );
    }
    if b.is_dirty() {
        text.push_str(
            "\n  NOTE: built from a MODIFIED working tree - this binary is not the commit it names",
        );
    }
    Box::leak(text.into_boxed_str())
}

/// Strip source-only markup from one shipped `--help` string.
///
/// In `clap`-derive a `///` doc comment IS the operator-facing help text, so
/// this crate's doc comments serve two readers at once: `cargo doc`, which
/// renders Markdown, and a terminal, which does not. The house style writes
/// for the first — a bold lead-in per subcommand, backticks around flags and
/// PDF keys, and the originating Pass ID in a trailing parenthetical — and the
/// second ships it verbatim: `**Send pages to a printer.**` with the asterisks
/// visible, and `(Pass 155.0)` naming an internal identifier that means
/// nothing outside this repository.
///
/// The transform is applied at startup rather than in the source because the
/// bold lead-in is load-bearing: `tools/check-cli-help-leads.py` uses `**` at
/// the start of a `///` line as its structural marker for "this is a summary",
/// and that is how it catches a summary spliced into the preceding variant's
/// doc block. Scrubbing the source would blind that gate; scrubbing the
/// rendered string keeps both readers correct.
///
/// # What it removes
///
/// * `**` and `` ` `` — Markdown emphasis and code spans, which no terminal
///   renders.
/// * Pass IDs inside a parenthetical — `(Pass 5.4)` goes entirely,
///   `(Pass 6.1, §12.5.6)` keeps the clause citation. Spec citations are kept
///   deliberately: they are true outside this repository and a technical
///   operator can look them up, which is the opposite of a Pass ID.
///
/// A Pass ID written into running prose rather than a parenthetical is left
/// alone here and rejected by `cli_help_ships_no_internal_markup`, because
/// rewriting a sentence is an authoring decision and a silent half-fix would
/// read as a clean one.
pub(crate) fn plain_help(s: &str) -> String {
    let out = drop_pass_id_parentheticals(s);
    out.replace("**", "").replace('`', "")
}

/// Whether one comma/semicolon-separated item inside a parenthetical is purely
/// an internal Pass reference — `Pass 5.4`, `` `Pass 182.0/183.0` ``,
/// `Pass 7`. Markup is stripped before the test so a backticked ID is not
/// missed.
pub(crate) fn is_pass_reference(item: &str) -> bool {
    let t = item.replace("**", "").replace('`', "");
    let t = t.trim();
    let Some(rest) = t.strip_prefix("Pass ") else {
        return false;
    };
    !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '/')
}

/// Remove Pass references from every parenthetical in `s`, and remove the
/// parenthetical itself when nothing else was in it.
///
/// Parentheticals are found by depth so a nested pair cannot truncate the
/// scan early. The items inside are re-joined with `", "`, which normalises a
/// doc comment's hard-wrapped whitespace at the same time — clap has already
/// joined the source lines into one paragraph by the time this runs.
pub(crate) fn drop_pass_id_parentheticals(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '(' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut depth = 0usize;
        let mut end = None;
        for (j, c) in chars.iter().enumerate().skip(i) {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            // Unbalanced: copy the rest verbatim rather than guess.
            out.extend(&chars[i..]);
            break;
        };
        let inner: String = chars[i + 1..end].iter().collect();
        let kept: Vec<&str> = inner
            .split([',', ';'])
            .map(str::trim)
            .filter(|item| !item.is_empty() && !is_pass_reference(item))
            .collect();
        if kept.is_empty() {
            // Nothing but Pass IDs: drop the parenthetical, and the single
            // space that separated it from the preceding word, so the line
            // does not end in " ." or a double space.
            if out.ends_with(' ') {
                out.pop();
            }
        } else {
            out.push('(');
            out.push_str(&kept.join(", "));
            out.push(')');
        }
        i = end + 1;
    }
    out
}

/// Apply [`plain_help`] to a command's own help text, its arguments' help
/// text, and — recursively — every subcommand.
///
/// `mut_subcommand` is driven from a pre-collected name list because the
/// closure takes the subcommand by value, so the parent cannot be borrowed
/// while the iteration runs.
pub(crate) fn scrub_help(cmd: clap::Command) -> clap::Command {
    let about = cmd.get_about().map(|s| plain_help(&s.to_string()));
    let long_about = cmd.get_long_about().map(|s| plain_help(&s.to_string()));
    let names: Vec<String> = cmd
        .get_subcommands()
        .map(|c| c.get_name().to_string())
        .collect();

    let mut cmd = cmd.mut_args(|arg| {
        let help = arg.get_help().map(|s| plain_help(&s.to_string()));
        let long_help = arg.get_long_help().map(|s| plain_help(&s.to_string()));
        let mut arg = arg;
        if let Some(h) = help {
            arg = arg.help(h);
        }
        if let Some(h) = long_help {
            arg = arg.long_help(h);
        }
        arg
    });
    if let Some(a) = about {
        cmd = cmd.about(a);
    }
    if let Some(a) = long_about {
        cmd = cmd.long_about(a);
    }
    for name in names {
        cmd = cmd.mut_subcommand(name, scrub_help);
    }
    cmd
}
