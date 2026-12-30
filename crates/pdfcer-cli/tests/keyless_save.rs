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

const DISCLOSED: &str = "was written NOT encrypted";
const READABLE: &str = "anyone can read it without the password";
const STRICT: &str = "--refuse-unencrypted-attachment";

/// Whether `haystack` holds `needle`.
fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// A default save that added one embedded file: the base is a byte prefix
/// (so the locked stream, `/Encrypt` and `ID[0]` are as stored), the new
/// stream carries an Identity crypt filter, and the old one still needs the
/// password.
fn assert_added_in_the_clear(input: &Path, out: &Path, err: &str, tag: &str) {
    assert!(
        err.contains(DISCLOSED) && err.contains(READABLE) && err.contains(STRICT),
        "{tag}: {err}"
    );
    assert!(err.contains("1 encrypted embedded"), "{tag}: {err}");
    assert!(!err.contains("--allow-unencrypted"), "{tag}: {err}");
    let (base, saved) = (std::fs::read(input).unwrap(), std::fs::read(out).unwrap());
    assert!(
        saved.len() > base.len() && saved.starts_with(&base),
        "{tag}"
    );
    let appended = &saved[base.len()..];
    assert!(holds(appended, b"/Filter [/Crypt"), "{tag}");
    assert!(holds(appended, b"/Name /Identity"), "{tag}");
    assert!(
        holds(appended, b"/Encrypt "),
        "{tag}: trailer keeps /Encrypt"
    );
    assert!(extract(out, "a.txt", None).is_err(), "{tag}");
    assert_eq!(extract(out, "a.txt", Some("pw")).unwrap(), ATTACHMENT);
}

/// The three verbs that embed a new file, each ending in `--apply`.
fn embedding_verbs<'a>(input: &'a Path, added: &'a Path) -> [Vec<&'a str>; 3] {
    let at = ["--page", "1", "--rect", "10,10,30,30", "--apply"];
    let mut pinned = vec!["attach-file-annotation", s(input), "--file", s(added)];
    pinned.extend(at);
    let mime = ["--content-type", "video/mp4"];
    let mut screen = vec!["add-screen", s(input), "--file", s(added)];
    screen.extend(mime);
    screen.extend(at);
    [
        vec!["attach-file", s(input), "--file", s(added), "--apply"],
        pinned,
        screen,
    ]
}

#[test]
fn a_new_attachment_is_stored_unencrypted_by_default_and_always_disclosed() {
    let dir = dir("attach");
    let added = dir.join("b.txt");
    std::fs::write(&added, b"added in the clear").unwrap();
    for algo in ALGOS {
        let input = fixture(&dir, algo);
        for (n, verb) in embedding_verbs(&input, &added).into_iter().enumerate() {
            let tag = format!("{algo:?} {}", verb[0]);
            let out = dir.join(format!("out-{algo:?}-{n}.pdf"));
            let mut args = verb.clone();
            args.extend(["-o", s(&out)]);
            let (code, _, err) = run(&args);
            assert_eq!(code, 0, "{tag}: {err}");
            assert_added_in_the_clear(&input, &out, &err, &tag);
            if n == 0 {
                assert_eq!(extract(&out, "b.txt", None).unwrap(), b"added in the clear");
                assert_eq!(
                    extract(&out, "b.txt", Some("pw")).unwrap(),
                    b"added in the clear"
                );
            }
        }
    }
}

#[test]
fn the_strict_flag_refuses_a_new_attachment_before_anything_is_written() {
    let dir = dir("strict");
    let added = dir.join("b.txt");
    std::fs::write(&added, b"added in the clear").unwrap();
    for algo in ALGOS {
        let input = fixture(&dir, algo);
        for (n, verb) in embedding_verbs(&input, &added).into_iter().enumerate() {
            let tag = format!("{algo:?} {}", verb[0]);
            let out = dir.join(format!("out-{algo:?}-{n}.pdf"));
            let mut args = vec![STRICT];
            args.extend(verb);
            args.extend(["-o", s(&out)]);
            let (code, shown, err) = run(&args);
            assert_eq!(code, 9, "{tag}: {err}");
            assert!(
                err.contains("cannot be encrypted")
                    && err.contains("refused because --refuse-unencrypted-attachment was given"),
                "{tag}: {err}"
            );
            assert!(!err.contains(DISCLOSED), "{tag}: {err}");
            assert!(!shown.contains("applied="), "{tag}: {shown}");
            assert!(!out.exists(), "{tag}: nothing written");
        }
        // The flag refuses nothing else.
        let out = dir.join(format!("rotated-{algo:?}.pdf"));
        let rotate = ["rotate-page", s(&input), "--page", "1", "--degrees", "90"];
        let mut args = vec![STRICT];
        args.extend(rotate);
        args.extend(["-o", s(&out)]);
        let (code, _, err) = run(&args);
        assert_eq!(code, 0, "{algo:?}: {err}");
        assert!(out.exists(), "{algo:?}");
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
