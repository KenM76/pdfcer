//! A file encrypted only for its attachments (ISO 32000-1 §7.6.5 `/EFF`),
//! opened without the password, is edited and saved by the CLI: the save
//! says what stayed locked, and every edit needing the password is refused.

use std::path::{Path, PathBuf};
use std::process::Command;

use pdfcer_model::crypto::test_support::{ATTACHMENT, Algo, Shape, attachments_only_pdf_as};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcer");
const ALGOS: [Algo; 3] = [Algo::Rc4, Algo::Aes128, Algo::Aes256];

fn dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcer-keyless-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// The fixture for `algo`, written into `dir`.
fn fixture(dir: &Path, algo: Algo) -> PathBuf {
    let p = dir.join(format!("in-{algo:?}.pdf"));
    std::fs::write(
        &p,
        attachments_only_pdf_as(b"pw", Shape::EffOnly, algo).unwrap(),
    )
    .expect("write");
    p
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(BIN).args(args).output().expect("pdfcer runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// The bytes `name` extracts to from `pdf`, opened with `password`.
fn extract(pdf: &Path, name: &str, password: Option<&str>) -> Result<Vec<u8>, String> {
    let dest = pdf.with_extension(format!("{name}.bin"));
    let _ = std::fs::remove_file(&dest);
    let mut args = vec![];
    if let Some(pw) = password {
        args.extend(["--open-password", pw]);
    }
    args.extend(["extract-attachment", "--name", name, "--output", s(&dest)]);
    args.push(s(pdf));
    let (code, _, err) = run(&args);
    if code == 0 {
        Ok(std::fs::read(&dest).unwrap())
    } else {
        Err(err)
    }
}

#[test]
fn a_page_edit_saves_and_says_what_stayed_locked() {
    let dir = dir("edit");
    for algo in ALGOS {
        let input = fixture(&dir, algo);
        let out = dir.join(format!("out-{algo:?}.pdf"));
        let (code, _, err) = run(&[
            "rotate-page",
            s(&input),
            "--page",
            "1",
            "--degrees",
            "90",
            "-o",
            s(&out),
        ]);
        assert_eq!(code, 0, "{algo:?}: {err}");
        assert!(
            err.contains("1 encrypted embedded file stream(s) remain locked and were carried")
                && err.contains("still encrypted"),
            "{algo:?}: {err}"
        );
        let (base, saved) = (std::fs::read(&input).unwrap(), std::fs::read(&out).unwrap());
        assert!(saved.len() > base.len() && saved.starts_with(&base));

        let (code, shown, err) = run(&["list-attachments", s(&out)]);
        assert_eq!(code, 0, "{algo:?}: {err}");
        assert!(
            err.contains("stay encrypted") && shown.contains("a.txt"),
            "{algo:?}: {err}{shown}"
        );
        assert!(extract(&out, "a.txt", None).is_err(), "{algo:?}");
        assert_eq!(extract(&out, "a.txt", Some("pw")).unwrap(), ATTACHMENT);
    }
}

#[test]
fn a_new_attachment_needs_the_flag_and_is_then_reported_unencrypted() {
    let dir = dir("attach");
    let added = dir.join("b.txt");
    std::fs::write(&added, b"added in the clear").unwrap();
    for algo in ALGOS {
        let input = fixture(&dir, algo);
        let out = dir.join(format!("out-{algo:?}.pdf"));
        let verb = ["attach-file", s(&input), "--file", s(&added), "--apply"];
        let mut args = verb.to_vec();
        args.extend(["-o", s(&out)]);
        let (code, _, err) = run(&args);
        assert_eq!(code, 9, "{algo:?}: {err}");
        assert!(
            err.contains("cannot be encrypted") && err.contains("--allow-unencrypted-attachment"),
            "{algo:?}: {err}"
        );
        assert!(!out.exists(), "{algo:?}: nothing written");

        let mut args = vec!["--allow-unencrypted-attachment"];
        args.extend(verb);
        args.extend(["-o", s(&out)]);
        let (code, _, err) = run(&args);
        assert_eq!(code, 0, "{algo:?}: {err}");
        assert!(
            err.contains("was written NOT encrypted") && err.contains("1 encrypted embedded"),
            "{algo:?}: {err}"
        );
        assert_eq!(extract(&out, "b.txt", None).unwrap(), b"added in the clear");
        assert!(extract(&out, "a.txt", None).is_err(), "{algo:?}");
        assert_eq!(extract(&out, "a.txt", Some("pw")).unwrap(), ATTACHMENT);
        assert_eq!(
            extract(&out, "b.txt", Some("pw")).unwrap(),
            b"added in the clear"
        );

        // An attachment annotation embeds a file too; its save is refused.
        let pinned = dir.join(format!("pinned-{algo:?}.pdf"));
        let verb = [
            "attach-file-annotation",
            s(&input),
            "--file",
            s(&added),
            "--page",
            "1",
            "--rect",
            "10,10,30,30",
            "--apply",
            "-o",
            s(&pinned),
        ];
        let (code, _, err) = run(&verb);
        assert_eq!(code, 8, "{algo:?}: {err}");
        assert!(
            err.contains("--allow-unencrypted-attachment") && !pinned.exists(),
            "{algo:?}: {err}"
        );
        let mut args = vec!["--allow-unencrypted-attachment"];
        args.extend(verb);
        let (code, _, err) = run(&args);
        assert_eq!(code, 0, "{algo:?}: {err}");
        assert!(err.contains("was written NOT encrypted"), "{algo:?}: {err}");
    }
}

#[test]
fn detaching_a_locked_attachment_is_allowed_and_disclosed() {
    let dir = dir("detach");
    for algo in ALGOS {
        let input = fixture(&dir, algo);
        let out = dir.join(format!("out-{algo:?}.pdf"));
        let (code, _, err) = run(&[
            "detach-file",
            s(&input),
            "--name",
            "a.txt",
            "--apply",
            "-o",
            s(&out),
        ]);
        assert_eq!(code, 0, "{algo:?}: {err}");
        assert!(
            err.contains("1 locked embedded file stream(s) were removed without being read"),
            "{algo:?}: {err}"
        );
        let (code, listed, err) = run(&["list-attachments", s(&out)]);
        assert_eq!(code, 0, "{algo:?}: {err}");
        assert!(!listed.contains("a.txt"), "{algo:?}: {listed}");
    }
}

#[test]
fn a_full_rewrite_redaction_and_security_changes_stay_refused() {
    let dir = dir("refuse");
    for algo in ALGOS {
        let input = fixture(&dir, algo);
        let out = dir.join(format!("out-{algo:?}.pdf"));
        let (code, _, err) = run(&[
            "rotate-page",
            s(&input),
            "--page",
            "1",
            "--degrees",
            "90",
            "--mode",
            "full",
            "-o",
            s(&out),
        ]);
        assert_eq!(code, 8, "{algo:?}: {err}");
        assert!(
            err.contains("cannot be rewritten in full"),
            "{algo:?}: {err}"
        );
        assert!(!out.exists(), "{algo:?}");

        // Marking is an ordinary annotation edit; applying needs the rewrite.
        let marked = dir.join(format!("marked-{algo:?}.pdf"));
        let (code, _, err) = run(&[
            "redact-mark",
            s(&input),
            "--page",
            "1",
            "--rect",
            "60,705,200,735",
            "-o",
            s(&marked),
        ]);
        assert_eq!(code, 0, "{algo:?}: {err}");
        let (code, _, err) = run(&["redact-apply", s(&marked), "-o", s(&out)]);
        assert_ne!(code, 0, "{algo:?}: {err}");
        assert!(err.contains("redaction refused"), "{algo:?}: {err}");
        assert!(!out.exists(), "{algo:?}");

        let (code, _, err) = run(&["remove-encryption", s(&input), s(&out)]);
        assert_ne!(code, 0, "{algo:?}: {err}");
        assert!(!out.exists(), "{algo:?}: {err}");
        let (code, _, err) = run(&[
            "set-permissions",
            s(&input),
            s(&out),
            "--user-password",
            "x",
        ]);
        assert_ne!(code, 0, "{algo:?}: {err}");
        assert!(!out.exists(), "{algo:?}: {err}");
        let (code, _, err) = run(&["encrypt", s(&input), s(&out), "--user-password", "x"]);
        assert_ne!(code, 0, "{algo:?}: {err}");
        assert!(!out.exists(), "{algo:?}: {err}");
    }
}
