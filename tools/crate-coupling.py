#!/usr/bin/env python3
"""Coupling survey of pdfcer-core's top-level modules (X161, decision 230).

For each top-level module: its production lines (before `#[cfg(test)]`) and
the other core-owned top-level modules it names through `crate::` paths.
Modules re-exported from a lower crate count as base, not as core edges.
The order of the feature-crate split is read from this output: a module whose
edges all point at base or at already-split crates is ready to move.

Usage: crate-coupling.py [OUT.json]
"""
import json
import os
import re
import sys
from collections import defaultdict

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "pdfcer-core", "src")


def leaf_modules(lib: str) -> set[str]:
    leaf = {"asn1", "cms"}
    for m in re.finditer(r"pub use (pdfcer_\w+)(?:::\{([^}]*)\}|::(\w+)|\s+as\s+(\w+))", lib):
        if m.group(2):
            leaf |= {n.strip() for n in m.group(2).split(",") if n.strip()[:1].islower()}
        else:
            leaf.add(m.group(3) or m.group(4))
    return leaf


def top_of(path: str) -> str:
    first = os.path.relpath(path, ROOT).replace("\\", "/").split("/")[0]
    return first[:-3] if first.endswith(".rs") else first


def survey() -> dict:
    leaf = leaf_modules(open(os.path.join(ROOT, "lib.rs"), encoding="utf-8").read())
    lines: dict[str, int] = defaultdict(int)
    edges: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    for dp, _, fs in os.walk(ROOT):
        for f in fs:
            if not f.endswith(".rs"):
                continue
            p = os.path.join(dp, f)
            t = top_of(p)
            if t == "lib":
                continue
            txt = open(p, encoding="utf-8").read()
            cut = txt.find("#[cfg(test)]")
            prod = txt if cut < 0 else txt[:cut]
            lines[t] += prod.count("\n")
            names = re.findall(r"crate::(\w+)", prod)
            for g in re.findall(r"use crate::\{([^;]*)\};", prod, re.S):
                names += re.findall(r"(?:^|[,{\s])(\w+)(?=::|\s*[,}]|$)", g)
            for n in names:
                if n != t and n not in leaf and n[:1].islower() and n not in ("self", "super"):
                    edges[t][n] += 1
    mods = {}
    for t in sorted(lines, key=lambda k: -lines[k]):
        deps = dict(sorted(edges[t].items(), key=lambda kv: -kv[1]))
        mods[t] = {"lines": lines[t], "deps": deps}
    return {"leaf": sorted(leaf), "mods": mods}


def main() -> int:
    out = survey()
    if len(sys.argv) > 1:
        with open(sys.argv[1], "w", encoding="utf-8") as fh:
            json.dump(out, fh, indent=1)
    for t, v in out["mods"].items():
        print(f"{v['lines']:7d} {t:24s} -> {', '.join(v['deps'])}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
