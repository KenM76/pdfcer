#!/usr/bin/env python3
"""Crate-size GUIDE (decision 235): reports large crates, never fails.

Size is a prompt to look, not a reason to split: a crate is split when it
holds things that do not belong together, which tools/check-crate-layering.py
enforces. This report lists every crate over GUIDE_LINES production Rust lines
(each `src/` file up to its first `#[cfg(test)]`, skipping `tests.rs`,
`*_tests.rs` and `tests/`, `*_tests/`, `benches/`, `examples/` directories; deprecated
forwarders are not counted, decision 234 item 3a).

Usage: check-crate-size.py [--root DIR]
Exit 0 always.
"""

import argparse
import sys
from pathlib import Path

GUIDE_LINES = 40_000
SKIP_DIRS = {"tests", "benches", "examples"}


def forwarder_lines(lines: list[str]) -> int:
    """Lines taken by deprecated forwarders: doc comment, attribute, body and
    the blank line after it."""
    total, i = 0, 0
    while i < len(lines):
        attr = " ".join(l.strip() for l in lines[i : i + 4])
        if not (lines[i].strip().startswith("#[deprecated") and "forwarder:" in attr):
            i += 1
            continue
        start = i
        while start > 0 and lines[start - 1].strip().startswith("///"):
            start -= 1
        depth, opened, j = 0, False, i
        while j < len(lines):
            code = lines[j].split("//", 1)[0]
            depth += code.count("{") - code.count("}")
            opened = opened or "{" in code
            if opened and depth <= 0:
                break
            j += 1
        if j + 1 < len(lines) and not lines[j + 1].strip():
            j += 1  # the blank line separating it from the next item
        total += j - start + 1
        i = j + 1
    return total


def production_line_count(text: str) -> int:
    lines = text.split("\n")
    for i, line in enumerate(lines):
        if line.strip().startswith("#[cfg(test)]"):
            lines = lines[:i]
            break
    return len(lines) - forwarder_lines(lines)


def measure(root: Path) -> dict[str, int]:
    sizes: dict[str, int] = {}
    for manifest in sorted((root / "crates").glob("*/Cargo.toml")):
        crate = manifest.parent
        total = 0
        for path in sorted((crate / "src").rglob("*.rs")):
            rel = path.relative_to(crate / "src")
            if any(part in SKIP_DIRS or part.endswith("_tests") for part in rel.parts[:-1]):
                continue
            if path.name == "tests.rs" or path.name.endswith("_tests.rs"):
                continue
            total += production_line_count(path.read_text(encoding="utf-8"))
        sizes[crate.name] = total
    return sizes


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    sizes = measure(ap.parse_args().root)
    big = [(n, v) for n, v in sorted(sizes.items(), key=lambda kv: -kv[1]) if v > GUIDE_LINES]
    for name, size in big:
        print(f"crate-size: guide -- {name} has {size} production lines (guide {GUIDE_LINES}); "
              "check it holds one capability")
    print(f"crate-size: {len(sizes)} crate(s), {len(big)} over the {GUIDE_LINES}-line guide (advisory)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
