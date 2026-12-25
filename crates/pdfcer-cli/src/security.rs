use super::*;

/// Map a CLI permission-bit name to a `PermissionBit`.
pub(crate) fn parse_permission_bit(
    name: &str,
) -> Result<pdfcer_model::crypto::PermissionBit, String> {
    use pdfcer_model::crypto::PermissionBit as B;
    Ok(match name.trim().to_ascii_lowercase().as_str() {
        "print" => B::Print,
        "print-high-quality" | "print-hq" => B::PrintHighQuality,
        "modify-contents" | "modify" => B::ModifyContents,
        "copy" | "extract" => B::Copy,
        "annotate" => B::Annotate,
        "fill-forms" | "fill" => B::FillForms,
        "accessibility-extract" | "accessibility" => B::AccessibilityExtract,
        "assemble" => B::Assemble,
        other => {
            return Err(format!(
                "unknown permission bit {other:?} (expected one of: print, print-high-quality, \
                 modify-contents, copy, annotate, fill-forms, accessibility-extract, assemble)"
            ));
        }
    })
}

/// Resolve `--allow`/`--deny` into the granted `PermissionBit` set. Default
/// (no `--allow`) is ALL granted; `--deny` removes bits.
pub(crate) fn resolve_permissions(
    allow: &[String],
    deny: &[String],
) -> Result<Vec<pdfcer_model::crypto::PermissionBit>, String> {
    use pdfcer_model::crypto::PermissionBit;
    let mut granted: Vec<PermissionBit> = if allow.is_empty() {
        PermissionBit::all().to_vec()
    } else {
        let mut v = Vec::new();
        for a in allow {
            let bit = parse_permission_bit(a)?;
            if !v.contains(&bit) {
                v.push(bit);
            }
        }
        v
    };
    for d in deny {
        let bit = parse_permission_bit(d)?;
        granted.retain(|g| *g != bit);
    }
    Ok(granted)
}

/// Arguments for [`cmd_encrypt`], shared by `encrypt` and `set-permissions`.
pub(crate) struct EncryptCliArgs<'a> {
    pub(crate) input: &'a Path,
    pub(crate) output: &'a Path,
    pub(crate) user_password: Option<String>,
    pub(crate) user_password_file: Option<PathBuf>,
    pub(crate) owner_password: Option<String>,
    pub(crate) owner_password_file: Option<PathBuf>,
    pub(crate) allow: &'a [String],
    pub(crate) deny: &'a [String],
    pub(crate) encrypt_metadata: bool,
    /// `true` for `set-permissions` (re-key an already-encrypted document,
    /// owner-only); `false` for `encrypt` (a plaintext document).
    pub(crate) rekey: bool,
}

/// Implement `pdfcer encrypt` and `pdfcer set-permissions` (`Pass 5.4`).
pub(crate) fn cmd_encrypt(args: &EncryptCliArgs<'_>) -> u8 {
    use pdfcer_core::edit::{EditSession, EncryptError, EncryptionSettings};
    use pdfcer_model::writer::SaveOptions;

    let user =
        match resolve_cli_password(args.user_password.clone(), args.user_password_file.clone()) {
            Ok(p) => p.unwrap_or_default(),
            Err(msg) => {
                eprintln!("pdfcer: {msg}");
                return exit::IO_ERROR;
            }
        };
    let owner = match resolve_cli_password(
        args.owner_password.clone(),
        args.owner_password_file.clone(),
    ) {
        Ok(p) => p.unwrap_or_default(),
        Err(msg) => {
            eprintln!("pdfcer: {msg}");
            return exit::IO_ERROR;
        }
    };
    let permissions = match resolve_permissions(args.allow, args.deny) {
        Ok(p) => p,
        Err(msg) => {
            eprintln!("pdfcer: {msg}");
            return exit::RUNTIME_ERROR;
        }
    };

    let doc = match open_document(args.input) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", args.input.display());
            return exit_code_for_doc(&err);
        }
    };
    let mut session = EditSession::new(doc);
    let mut settings = EncryptionSettings::new(user, owner);
    settings.permissions = permissions;
    settings.encrypt_metadata = args.encrypt_metadata;
    let save = SaveOptions::identity();
    let result = if args.rekey {
        session.output_mut().set_permissions(&settings, &save)
    } else {
        session.output().set_encryption(&settings, &save)
    };
    let (bytes, _report) = match result {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("pdfcer: encryption refused: {err}");
            return match err {
                EncryptError::Write(_) => exit::SAVE_REFUSED,
                EncryptError::Rng(_) => exit::RUNTIME_ERROR,
                _ => exit::EDIT_REFUSED,
            };
        }
    };

    if let Err(err) = write_output(args.output, &bytes) {
        eprintln!("pdfcer: {}: {err}", args.output.display());
        return exit::IO_ERROR;
    }

    let verb = if args.rekey {
        "set-permissions"
    } else {
        "encrypt"
    };
    println!(
        "{verb} {} -> {}",
        args.input.display(),
        args.output.display()
    );
    println!(
        "  scheme=AES-256/R6 permissions_granted={} encrypt_metadata={} out_bytes={}",
        settings.permissions.len(),
        settings.encrypt_metadata,
        bytes.len(),
    );
    // Disclose the SASLprep gap when a password could be affected (rule 4, W20).
    if settings.has_non_ascii_password() {
        println!("  note: {}", EncryptionSettings::SASLPREP_GAP);
    }
    // The permissions notice, verbatim (criterion 9).
    println!("  {PERMISSIONS_NOTICE}");
    exit::SUCCESS
}

/// Implement `pdfcer remove-encryption` (`Pass 5.4`). Owner-only.
pub(crate) fn cmd_remove_encryption(input: &Path, output: &Path) -> u8 {
    use pdfcer_core::edit::{EditSession, EncryptError};
    use pdfcer_model::writer::SaveOptions;

    let doc = match open_document(input) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", input.display());
            return exit_code_for_doc(&err);
        }
    };
    let mut session = EditSession::new(doc);
    let (bytes, _report) = match session
        .output_mut()
        .remove_encryption(&SaveOptions::identity())
    {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("pdfcer: remove-encryption refused: {err}");
            return match err {
                EncryptError::Write(_) => exit::SAVE_REFUSED,
                _ => exit::EDIT_REFUSED,
            };
        }
    };
    if let Err(err) = write_output(output, &bytes) {
        eprintln!("pdfcer: {}: {err}", output.display());
        return exit::IO_ERROR;
    }
    println!(
        "remove-encryption {} -> {}",
        input.display(),
        output.display()
    );
    println!("  the output is a plaintext document that opens with no password");
    exit::SUCCESS
}

/// Auto-locate an installed Acrobat/Reader `addressbook.acrodata` across the
/// track directories a real install may use. Platform-neutral by construction:
/// `%APPDATA%` is Windows-only, so `env::var` simply returns `Err` elsewhere
/// and the list is empty (no `cfg(windows)`, so every target still compiles and
/// lints — the CLI-cross-target rule).
pub(crate) fn acrobat_trust_store_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        for track in ["DC", "2020", "2017", "11.0"] {
            out.push(
                PathBuf::from(&appdata)
                    .join("Adobe")
                    .join("Acrobat")
                    .join(track)
                    .join("Security")
                    .join("addressbook.acrodata"),
            );
        }
    }
    out
}

/// Implement `pdfcer trust-store-list` (`Pass 10.2`) — READ-ONLY.
pub(crate) fn cmd_trust_store_list(file: Option<&Path>, source: &str, identities: bool) -> u8 {
    use pdfcer_pkix::trust_store::{self, SourceFilter};

    let filter = match source.trim().to_ascii_lowercase().as_str() {
        "all" => SourceFilter::All,
        "aatl" => SourceFilter::Aatl,
        "eutl" => SourceFilter::Eutl,
        "adbe" => SourceFilter::Adbe,
        other => {
            eprintln!("pdfcer: unknown --source {other:?} (expected all, aatl, eutl or adbe)");
            return exit::RUNTIME_ERROR;
        }
    };

    // Resolve the store path: explicit --file, else the first auto-located one.
    let path = match file {
        Some(p) => p.to_path_buf(),
        None => match acrobat_trust_store_paths().into_iter().find(|p| p.exists()) {
            Some(p) => p,
            None => {
                eprintln!(
                    "pdfcer: no installed Acrobat/Reader trust store found under \
                     %APPDATA%\\Adobe\\Acrobat\\<track>\\Security\\addressbook.acrodata. \
                     Pass --file to read a specific one."
                );
                return exit::IO_ERROR;
            }
        },
    };

    let set = match trust_store::load_from_path(&path) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", path.display());
            return exit::RUNTIME_ERROR;
        }
    };

    // Freshness disclosure: the store is only as current as Acrobat's last
    // refresh, so name the file's own mtime (rule 4).
    let mtime = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or_else(
            || "unknown".to_owned(),
            |d| format!("{}s since epoch", d.as_secs()),
        );

    let c = set.counts();
    println!("trust-store {}", path.display());
    println!(
        "  anchors={} aatl={} eutl={} adbe={} other={} undecodable={} last_refresh={}",
        c.total, c.aatl, c.eutl, c.adbe, c.other, set.undecodable, mtime,
    );
    // The provisional-/Trust disclosure (rule 4): the bit meanings are
    // Adobe-unpublished, so we show the raw integer and never interpret it.
    println!(
        "  note: /Trust bit meanings are not published by Adobe; the raw integer is shown, \
         not an interpreted privilege set. /Source is the authoritative provenance."
    );

    if identities {
        for a in set.filter(filter) {
            let src = if a.sources.is_empty() {
                "(none)".to_owned()
            } else {
                a.sources.join(",")
            };
            println!(
                "  [{src}] trust={} serial={} subject={}",
                a.trust_bits, a.serial_hex, a.subject
            );
        }
    } else {
        let shown = set.filter(filter).len();
        println!("  {shown} anchor(s) match --source {source} (use --identities to list them)");
    }
    exit::SUCCESS
}

/// `list-redactions`: report the `/Redact` marks awaiting apply, from the
/// document's own annotations (never a session counter).
pub(crate) fn cmd_list_redactions(input: &Path) -> u8 {
    let source = match std::fs::read(input) {
        Ok(b) => b,
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", input.display());
            return exit::IO_ERROR;
        }
    };
    let doc = match open_document_bytes(source) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("pdfcer: {}: {err}", input.display());
            return exit_code_for_doc(&err);
        }
    };
    let count = pdfcer_redact::count_redaction_marks(&doc);
    println!(
        "list-redactions {}: {count} unapplied /Redact mark(s)",
        input.display()
    );
    if count > 0 {
        eprintln!(
            "pdfcer: WARNING — this document carries {count} UNAPPLIED redaction mark(s); its \
             content is NOT yet redacted. Run `redact-apply` before sharing it."
        );
    }
    exit::SUCCESS
}

/// The permissions notice printed by every encryption subcommand, verbatim
/// (rule 4, criterion 9 — the same wording sent to `pdfceGUI` and carried by
/// [`pdfcer_core::edit::EncryptionSettings::PERMISSIONS_DISCLOSURE`]).
pub(crate) const PERMISSIONS_NOTICE: &str = "PDF permissions are a request, not a lock. A conforming reader honours them; any program that ignores the flag can print, copy or change this document freely. Only the password protects the content -- and only the user password, which controls opening it.";
