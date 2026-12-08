#!/usr/bin/env python3
"""Crate-layering gate (decision 235): no crate is tangled into another.

Reads every `crates/*/Cargo.toml` (normal, build and target-specific
dependencies; dev-dependencies are exempt) and `tools/crate-layering.toml`.
Fails when:
* a workspace crate is in no tier, or in two, or a tier names a missing crate;
* a crate depends on a crate in a higher tier, or on another feature-tier
  crate, without an [[edge]] entry giving the reason;
* an [[edge]] entry names a dependency that no longer exists (delete it).

An edge marked `debt` is a known tangle with the Passes that remove it; it is
printed on every run so it stays visible.

Usage: check-crate-layering.py [--root DIR]
Exit 0 clean, 1 otherwise.
"""
import argparse
import sys
import tomllib
from pathlib import Path

FEATURE_TIER = 2


def crate_deps(manifest: Path) -> set[str]:
    t = tomllib.loads(manifest.read_text(encoding="utf-8"))
    tables = [t.get("dependencies", {}), t.get("build-dependencies", {})]
    for target in t.get("target", {}).values():
        tables += [target.get("dependencies", {}), target.get("build-dependencies", {})]
    return {d for table in tables for d in table if d.startswith("pdfcer")}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=".")
    root = Path(ap.parse_args().root)
    cfg = tomllib.loads((root / "tools/crate-layering.toml").read_text(encoding="utf-8"))
    graph = {m.parent.name: crate_deps(m) for m in sorted((root / "crates").glob("*/Cargo.toml"))}

    errors: list[str] = []
    tier: dict[str, int] = {}
    for i, names in enumerate(cfg["tiers"]):
        for n in names:
            if n in tier:
                errors.append(f"{n} is listed in tiers {tier[n]} and {i}")
            tier[n] = i
    errors += [f"{n} is in no tier of tools/crate-layering.toml" for n in graph if n not in tier]
    errors += [f"tier entry {n} is not a workspace crate" for n in tier if n not in graph]

    edges = {(e["from"], e["to"]): e for e in cfg.get("edge", [])}
    for (a, b), e in edges.items():
        if b not in graph.get(a, set()):
            errors.append(f"edge {a} -> {b} no longer exists; delete it from tools/crate-layering.toml")
        elif "debt" in e:
            print(f"crate-layering: known tangle {a} -> {b} ({e['debt']})")

    for a, deps in graph.items():
        for b in sorted(deps):
            if a not in tier or b not in tier or (a, b) in edges:
                continue
            ta, tb = tier[a], tier[b]
            if tb > ta:
                errors.append(f"{a} (tier {ta}) depends UP on {b} (tier {tb})")
            elif tb == ta == FEATURE_TIER:
                errors.append(f"feature crate {a} depends on feature crate {b} with no listed reason")

    for e in errors:
        print(f"crate-layering: {e}")
    if errors:
        print("crate-layering: move the shared item down a tier, or list the edge with its reason (decision 235)")
        return 1
    print(f"crate-layering: clean -- {len(graph)} crates, {len(edges)} listed edge(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
