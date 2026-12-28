#!/usr/bin/env python3
"""Core-ceiling gate: pdfcer-core may only shrink, and gains no new file.

Features live in their own crates from their first commit (global rule
"Code structure"; decisions 235-237). This gate makes that binding for the
core instead of advisory:

* counts pdfcer-core's CODE lines (each `src/` file up to its first
  `#[cfg(test)]`, skipping test files as check-crate-size.py does; blank lines and `//` comment lines are not counted, so
  deleting comments cannot make room);
* fails when that count is over the ceiling in tools/core-ceiling.txt;
* fails when the count is more than SLACK under the ceiling (lower it, so
  freed room cannot be refilled);
* fails when a `src/` file exists that the ceiling file does not list (a new
  module in core needs an operator-approved edit to the list), or when a
  listed file is gone (delete its line).

`--lower` rewrites the ceiling to the current count and drops vanished
files; it never raises the ceiling or adds a file.
Usage: check-core-ceiling.py [--root DIR] [--lower]
Exit 0 clean, 1 otherwise.
"""
import argparse
import sys
from pathlib import Path

SLACK = 200
SKIP_DIRS = {"tests", "benches", "examples"}  # as tools/check-crate-size.py
CORE_SRC = Path("crates/pdfcer-core/src")
CEILING = Path("tools/core-ceiling.txt")


def code_lines(text: str) -> int:
    n = 0
    for line in text.split("\n"):
        s = line.strip()
        if s.startswith("#[cfg(test)]"):
            break
        if s and not s.startswith("//"):
            n += 1
    return n


def measure(root: Path) -> tuple[int, set[str]]:
    files = set()
    for p in (root / CORE_SRC).rglob("*.rs"):
        rel = p.relative_to(root / CORE_SRC)
        if any(part in SKIP_DIRS or part.endswith("_tests") for part in rel.parts[:-1]):
            continue
        if p.name == "tests.rs" or p.name.endswith("_tests.rs"):
            continue
        files.add(rel.as_posix())
    total = sum(code_lines((root / CORE_SRC / f).read_text(encoding="utf-8")) for f in files)
    return total, files


def read_ceiling(path: Path) -> tuple[int, set[str]]:
    ceiling, files = None, set()
    for raw in path.read_text(encoding="utf-8").split("\n"):
        s = raw.strip()
        if not s or s.startswith("#"):
            continue
        if s.startswith("ceiling ="):
            ceiling = int(s.split("=", 1)[1].strip())
        else:
            files.add(s)
    if ceiling is None:
        raise SystemExit(f"core-ceiling: {path} has no 'ceiling = N' line")
    return ceiling, files


def write_ceiling(path: Path, ceiling: int, files: set[str]) -> None:
    head = ("# pdfcer-core code-line ceiling and file list (tools/check-core-ceiling.py).\n"
            "# Only ever lowered or shortened: run the gate with --lower after a move out.\n"
            f"ceiling = {ceiling}\n")
    path.write_bytes((head + "".join(f + "\n" for f in sorted(files))).encode("utf-8"))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    ap.add_argument("--lower", action="store_true")
    args = ap.parse_args()
    root = args.root
    count, files = measure(root)
    ceiling, listed = read_ceiling(root / CEILING)
    if args.lower:
        write_ceiling(root / CEILING, min(ceiling, count), listed & files)
        print(f"core-ceiling: ceiling {min(ceiling, count)}, {len(listed & files)} file(s)")
        return 0
    problems = []
    if count > ceiling:
        problems.append(f"pdfcer-core has {count} code lines, over its ceiling {ceiling}. "
                        "Put the feature in its own crate; the core holds only the shared model.")
    elif ceiling - count > SLACK:
        problems.append(f"pdfcer-core has {count} code lines, {ceiling - count} under its ceiling "
                        f"{ceiling}. Lower it: python tools/check-core-ceiling.py --lower")
    for f in sorted(files - listed):
        problems.append(f"new file in pdfcer-core: {f}. A feature gets its own crate; a genuinely "
                        "shared-model file needs the operator's OK to be listed")
    for f in sorted(listed - files):
        problems.append(f"listed file is gone: {f}. Run --lower to drop it")
    for p in problems:
        print("core-ceiling: " + p)
    print(f"core-ceiling: {count}/{ceiling} code lines, {len(files)} file(s)"
          + (", FAIL" if problems else ", ok"))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
