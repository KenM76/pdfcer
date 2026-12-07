#!/usr/bin/env python3
"""Crate-size gate: no workspace crate grows past MAX_CRATE_LINES.

Counts PRODUCTION Rust lines per crate under `crates/`: each `src/` file up
to its first `#[cfg(test)]`, skipping `tests.rs`, `*_tests.rs` and anything
under a `tests/`, `benches/` or `examples/` directory. A deprecated
forwarder (`#[deprecated(... forwarder: ...)]`, with its doc comment and body)
is not counted: it is scaffolding whose deletion `check-forwarders.py`
enforces, not capability (decision 234 item 3a).

A crate over the cap is listed in tools/crate-size-baseline.txt with its
ceiling. The baseline is DEBT, not an allowlist:
* a crate over its ceiling (or over the cap with no entry) fails -- new
  capability code belongs in a feature crate (decision 230);
* a crate more than SLACK lines under its ceiling fails until the ceiling is
  lowered (`--write-baseline`), so every split ratchets the ceiling down;
* `--write-baseline` only lowers: it never admits a new crate or raises a
  ceiling, so the list cannot be regenerated to excuse growth;
* an entry for a crate now under the cap fails until it is deleted.

Usage: check-crate-size.py [--root DIR] [--write-baseline]
Exit 0 clean, 1 otherwise.
"""

import argparse
import sys
from pathlib import Path

MAX_CRATE_LINES = 40_000
SLACK = 2_000
BASELINE = Path("tools/crate-size-baseline.txt")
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
            if any(part in SKIP_DIRS for part in rel.parts[:-1]):
                continue
            if path.name == "tests.rs" or path.name.endswith("_tests.rs"):
                continue
            total += production_line_count(path.read_text(encoding="utf-8"))
        sizes[crate.name] = total
    return sizes


def read_baseline(path: Path) -> dict[str, int]:
    out: dict[str, int] = {}
    if not path.exists():
        return out
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        name, ceiling = line.split("|")
        out[name.strip()] = int(ceiling.strip())
    return out


def write_baseline(path: Path, sizes: dict[str, int]) -> None:
    """Lower ceilings to measured sizes; never add a crate or raise a ceiling."""
    old = read_baseline(path)
    rows = [
        "# crate | production-line ceiling. DEBT: only ever lowered. See",
        "# tools/check-crate-size.py and decision 230.",
    ]
    rows += [f"{n} | {min(s, old[n])}" for n, s in sorted(sizes.items()) if s > MAX_CRATE_LINES and n in old]
    path.write_bytes(("\n".join(rows) + "\n").encode("utf-8"))


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    ap.add_argument("--write-baseline", action="store_true")
    args = ap.parse_args()
    sizes = measure(args.root)
    base_path = args.root / BASELINE
    if args.write_baseline:
        write_baseline(base_path, sizes)
        print(f"crate-size: baseline written to {BASELINE}")
        return 0
    baseline = read_baseline(base_path)
    bad = []
    for name, size in sorted(sizes.items()):
        ceiling = baseline.get(name)
        if ceiling is None:
            if size > MAX_CRATE_LINES:
                bad.append(f"{name}: {size} production lines, over the {MAX_CRATE_LINES} cap; "
                           "move a capability into its own crate")
        elif size > ceiling:
            bad.append(f"{name}: {size} production lines, over its ceiling {ceiling}; "
                       "new capability code belongs in a feature crate, not here")
        elif size <= MAX_CRATE_LINES:
            bad.append(f"{name}: now {size}, under the cap; delete its baseline line")
        elif ceiling - size > SLACK:
            bad.append(f"{name}: {size}, {ceiling - size} under its ceiling {ceiling}; "
                       "lower it with --write-baseline")
    for name in sorted(set(baseline) - set(sizes)):
        bad.append(f"{name}: in the baseline but no such crate; delete the line")
    if bad:
        print("crate-size: FAIL")
        for b in bad:
            print(f"  {b}")
        return 1
    over = sum(1 for n in sizes if n in baseline)
    print(f"crate-size: clean -- {len(sizes)} crate(s), {over} over the cap carried as DEBT")
    return 0


if __name__ == "__main__":
    sys.exit(main())
