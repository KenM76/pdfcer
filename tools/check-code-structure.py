#!/usr/bin/env python3
"""Structure gate: long functions, long files, god types, copy-pasted helpers.

Measures PRODUCTION Rust code only (everything before a file's first
`#[cfg(test)]`; with `--past-tests`, everything outside test-only items,
which are skipped to their closing brace, and files loaded only through a
test-only `mod x;`; files under `tests/`, `benches/`, `fuzz/` and `examples/`
are skipped):

* `fn`   -- a function longer than MAX_FN_LINES lines;
* `file` -- a file whose production part is longer than MAX_FILE_LINES lines;
* `type` -- a type with more than MAX_TYPE_METHODS inherent methods across
  all its `impl Type { .. }` blocks in one crate (trait impls not counted);
* `dup`  -- a private helper defined with the same name AND the same body
  (whitespace ignored) in two or more files of one crate.

Existing violations live in tools/code-structure-baseline.txt, each sized
entry as `<kind> <id> | <size>`. The baseline is DEBT, not an allowlist, and
it is a RATCHET -- the measured size of a listed item is its ceiling:

* an item over a limit with no entry fails (NEW);
* a listed item that grew past its recorded size fails (GREW) -- a listed
  file is not licence to keep adding to it;
* a listed item now within the limits fails (STALE) until its line is deleted.

`--write-baseline` only LOWERS: it shrinks sizes to what is measured and
drops fixed entries. It never adds an entry or raises a size, so the list
cannot be regenerated to admit new debt. A file moved by `git mv` keeps its
debt by renaming its line by hand.

Usage: check-code-structure.py [--root DIR] [--write-baseline]
Exit 0 clean, 1 on any new, grown or stale entry.
"""

import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

MAX_FN_LINES = 80
MAX_FILE_LINES = 800
MAX_TYPE_METHODS = 50
SKIP_DIRS = {"tests", "benches", "fuzz", "examples", "target", ".git", ".claude"}
FN_RE = re.compile(r"^\s*(?:pub(?:\([a-z]+\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)")
# An inherent impl: `impl Foo {`, `impl<'a> Foo<'a> {`; `impl Trait for Foo` never matches.
IMPL_RE = re.compile(r"^(\s*)impl(?:<[^{]*?>)?\s+([A-Z]\w*)(?:<[^{]*>)?\s*\{\s*$")


TEST_ATTR = ("#[cfg(test)]", "#[cfg(all(test,")


def lines_before_first_test(text: str) -> list[str]:
    """The default measure: everything before a file's first test-only line.

    Blind to production code after a mid-file `#[cfg(test)]` item; kept as the
    default because `--past-tests` reveals debt the ratchet cannot admit
    (Pass 959.0 report). Flip the default once that debt is filed and paid.
    """
    lines = text.split("\n")
    for i, line in enumerate(lines):
        if line.strip().startswith("#[cfg(test)]"):
            return lines[:i]
    return lines


def production_lines(text: str) -> list[str]:
    """The file minus each test-only item; code after a test item still counts.

    A test-only item is one under `#[cfg(test)]` or `#[cfg(all(test, ..))]`.
    It ends on its header line when that line ends in `;` or balances its
    braces, else at the first later line equal to its indent plus `}`
    (rustfmt places the closing brace there).
    """
    lines = text.split("\n")
    out: list[str] = []
    i = 0
    while i < len(lines):
        stripped = lines[i].strip()
        if not stripped.startswith(TEST_ATTR):
            out.append(lines[i])
            i += 1
            continue
        depth = 0
        while i < len(lines):  # the attribute run, comments and blank lines before the item
            s = lines[i].strip()
            if depth == 0 and s and not s.startswith(("#[", "//")):
                break
            if depth == 0 and s.startswith("#[") and s.count("[") == s.count("]"):
                rest = s[s.rindex("]") + 1 :].strip()
                if rest and not rest.startswith("//"):  # attribute and item share a line
                    lines[i] = lines[i][: len(lines[i]) - len(lines[i].lstrip())] + rest
                    break
            elif not s.startswith("//"):
                depth += s.count("[") - s.count("]")
            i += 1
        if i >= len(lines):
            break
        head = lines[i]
        code = head.split("//", 1)[0].rstrip()
        i += 1
        if code.endswith(";") or ("{" in code and code.count("{") == code.count("}")):
            continue
        close = head[: len(head) - len(head.lstrip())] + "}"
        while i < len(lines) and lines[i].rstrip() not in (close, close + ";", close + ","):
            i += 1
        i += 1
        # Only blank lines left: the default measure stops before the attribute,
        # so the final newline's empty line must not count here either.
        if all(not rest.strip() for rest in lines[i:]):
            break
    return out


MOD_DECL_RE = re.compile(r"^\s*(?:pub(?:\([a-z:\s]+\))?\s+)?mod\s+(\w+)\s*;")
PATH_ATTR_RE = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')


def _module_file(decl: Path, name: str, path_attr: str | None) -> Path | None:
    """The file a `mod name;` in `decl` loads (the Reference's module path rules)."""
    if path_attr:
        return (decl.parent / path_attr).resolve()
    base = decl.parent if decl.name in ("mod.rs", "lib.rs", "main.rs") else decl.parent / decl.stem
    for cand in (base / f"{name}.rs", base / name / "mod.rs"):
        if cand.exists():
            return cand.resolve()
    return None


def test_only_files(paths: list[Path]) -> set[Path]:
    """Files loaded only by a `#[cfg(test)] mod x;` declaration, and their submodules."""
    texts = {p.resolve(): p.read_text(encoding="utf-8", errors="replace") for p in paths}
    found: set[Path] = set()

    def scan(path: Path, text: str, all_mods: bool) -> list[Path]:
        out, in_test, path_attr = [], False, None
        for line in text.split("\n"):
            s = line.strip()
            if s.startswith("#["):
                in_test = in_test or s.startswith(TEST_ATTR)
                m = PATH_ATTR_RE.search(s)
                path_attr = m.group(1) if m else path_attr
                continue
            if not s or s.startswith("//"):
                continue
            m = MOD_DECL_RE.match(line)
            if m and (in_test or all_mods):
                target = _module_file(path, m.group(1), path_attr)
                if target is not None:
                    out.append(target)
            in_test, path_attr = False, None
        return out

    pending = [t for p, text in texts.items() for t in scan(p, text, False)]
    while pending:
        target = pending.pop()
        if target in found or target not in texts:
            continue
        found.add(target)
        pending.extend(scan(target, texts[target], True))
    return found


def functions(lines: list[str]):
    """Yield (name, first_line_index, length, body_text) per top-level-ish fn."""
    i = 0
    while i < len(lines):
        m = FN_RE.match(lines[i])
        if not m:
            i += 1
            continue
        depth, started, j = 0, False, i
        while j < len(lines):
            code = lines[j].split("//", 1)[0]
            if not started and ";" in code and "{" not in code:
                break  # trait method declaration, no body
            depth += code.count("{") - code.count("}")
            if "{" in code:
                started = True
            if started and depth <= 0:
                break
            j += 1
        if started:
            body = "".join("".join(l.split()) for l in lines[i + 1 : j + 1])
            yield m.group(1), i, j - i + 1, body
            i = j + 1
        else:
            i = j + 1


def inherent_methods(lines: list[str]):
    """Yield the type name once per method declared directly in an inherent impl.

    A `#[deprecated]` method is a forwarder to a feature handle; it is not
    counted here, because `tools/check-forwarders.py` schedules its deletion.
    """
    owner, indent, deprecated = None, "", False
    for line in lines:
        if owner is None:
            m = IMPL_RE.match(line)
            if m:
                indent, owner = m.group(1), m.group(2)
            continue
        if line == indent + "}":
            owner = None
        elif line.strip().startswith("#[deprecated"):
            deprecated = True
        elif FN_RE.match(line) and line.startswith(indent + "    ") and not line.startswith(indent + "     "):
            if not deprecated:
                yield owner
            deprecated = False


def crate_of(path: Path, root: Path) -> str:
    for parent in path.parents:
        if (parent / "Cargo.toml").exists():
            return parent.relative_to(root).as_posix() or "."
    return "."


def measure(root: Path, past_tests: bool = False) -> dict[str, int]:
    """Every violation, keyed `<kind> <id>`, valued by its size (0 for `dup`)."""
    found: dict[str, int] = {}
    helpers: dict[tuple[str, str, str], set[str]] = defaultdict(set)
    methods: dict[str, int] = defaultdict(int)
    paths = [p for p in sorted(root.rglob("*.rs")) if not SKIP_DIRS.intersection(p.relative_to(root).parts)]
    tests_only = test_only_files(paths) if past_tests else set()
    for path in paths:
        rel = path.relative_to(root)
        if path.resolve() in tests_only:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        lines = production_lines(text) if past_tests else lines_before_first_test(text)
        name, crate = rel.as_posix(), crate_of(path, root)
        if len(lines) > MAX_FILE_LINES:
            found[f"file {name}"] = len(lines)
        for fn, start, length, body in functions(lines):
            if length > MAX_FN_LINES:
                found[f"fn {name}::{fn}"] = max(length, found.get(f"fn {name}::{fn}", 0))
            if lines[start].startswith("fn "):  # private free fn; impl methods may legitimately repeat
                helpers[(crate, fn, body)].add(name)
        for owner in inherent_methods(lines):
            methods[f"type {crate}::{owner}"] += 1
    for (crate, fn, _), files in helpers.items():
        if len(files) > 1:
            found[f"dup {crate}::{fn} in {', '.join(sorted(files))}"] = 0
    found.update({k: n for k, n in methods.items() if n > MAX_TYPE_METHODS})
    return found


def read_baseline(path: Path) -> dict[str, int]:
    entries: dict[str, int] = {}
    if not path.exists():
        return entries
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        key, _, size = line.rpartition(" | ") if " | " in line else (line, "", "0")
        entries[key] = int(size)
    return entries


def write_baseline(path: Path, baseline: dict[str, int], found: dict[str, int]) -> None:
    """Lower sizes and drop fixed entries; never add or raise (the ratchet)."""
    kept = {k: min(v, found[k]) for k, v in baseline.items() if k in found}
    text = "".join(f"{k} | {v}\n" if not k.startswith("dup ") else f"{k}\n" for k, v in sorted(kept.items()))
    path.write_bytes(text.encode())
    refused = sorted(set(found) - set(baseline))
    print(f"code-structure: baseline lowered, {len(kept)} entr(ies); {len(refused)} new violation(s) NOT admitted")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--root", default=str(Path(__file__).resolve().parent.parent))
    ap.add_argument("--write-baseline", action="store_true")
    ap.add_argument("--past-tests", action="store_true",
                    help="skip only test-only items, measuring code after them (honest; not yet the default)")
    args = ap.parse_args()
    root = Path(args.root)
    baseline_path = Path(__file__).resolve().parent / "code-structure-baseline.txt"
    crates = root / "crates" if (root / "crates").is_dir() else root
    found = measure(crates, args.past_tests)
    baseline = read_baseline(baseline_path)
    if args.write_baseline and args.past_tests:
        print("code-structure: --write-baseline measures the default way only")
        return 2
    if args.write_baseline:
        write_baseline(baseline_path, baseline, found)
        return 0
    new = sorted(set(found) - set(baseline))
    grew = sorted(k for k in set(found) & set(baseline) if found[k] > baseline[k])
    stale = sorted(set(baseline) - set(found))
    for entry in new:
        print(f"NEW   {entry} | {found[entry]}")
    for entry in grew:
        print(f"GREW  {entry} | {baseline[entry]} -> {found[entry]}  (split it; a listed item may not grow)")
    for entry in stale:
        print(f"STALE {entry}  (fixed -- delete this baseline line)")
    if new or grew or stale:
        print(f"code-structure: FAIL -- {len(new)} new, {len(grew)} grown, {len(stale)} stale; "
              f"limits fn {MAX_FN_LINES} lines, file {MAX_FILE_LINES} production lines, "
              f"type {MAX_TYPE_METHODS} inherent methods, no duplicated private helpers")
        return 1
    print(f"code-structure: clean -- {len(found)} baseline entr(ies) of debt, none new or grown")
    return 0


if __name__ == "__main__":
    sys.exit(main())
