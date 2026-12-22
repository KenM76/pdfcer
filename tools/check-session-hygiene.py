#!/usr/bin/env python3
"""Session hygiene: keep the files every session reads small (request X179).

Checks, each reported as OK or WARN:
  * every always-read file is under its byte budget;
  * `## Shipped` in ROADMAP.md holds at most KEEP_SHIPPED entries;
  * `docs/decisions-in-force.md` lists every decision number that exists.

A WARN means condense that file in the same session. `--archive` moves the
oldest Shipped entries (beyond KEEP_SHIPPED) to the top of
`docs/history/roadmap-shipped-archive.md`, which the filing gates already read
(they glob `docs/history/*.md`). `--strict` exits 1 on any WARN.
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"

BUDGETS = {
    "CLAUDE.md": 16_000,
    "docs/NEXT_SESSION.md": 16_000,
    "docs/decisions-in-force.md": 32_000,
    ".claude/agents/pdfcer-engineer.md": 20_000,
    ".claude/agent-memory/pdfcer-engineer/MEMORY.md": 24_000,
}
KEEP_SHIPPED = 40
ARCHIVE = DOCS / "history" / "roadmap-shipped-archive.md"
ARCHIVE_HEAD = (
    "# ROADMAP Shipped archive\n\n"
    "Shipped entries moved out of `docs/ROADMAP.md` by "
    "`tools/check-session-hygiene.py --archive`, newest first. Grep it; do "
    "not read it.\n\n"
)
DECISION_RE = re.compile(r"\bdecision (\d{3})\b", re.IGNORECASE)


def read(path: Path) -> str:
    return path.read_bytes().decode("utf-8")


def write(path: Path, text: str) -> None:
    path.write_bytes(text.encode("utf-8"))


def check_budgets() -> list[str]:
    out = []
    for rel, cap in BUDGETS.items():
        path = ROOT / rel
        if not path.exists():
            out.append(f"WARN {rel}: missing (budget {cap:,} bytes)")
            continue
        size = path.stat().st_size
        tag = "OK  " if size <= cap else "WARN"
        out.append(f"{tag} {rel}: {size:,} / {cap:,} bytes")
    return out


def split_shipped(text: str) -> tuple[str, list[str], str]:
    """Return (before, entries, after) for the `## Shipped` section.

    `before` ends with the section heading and any preamble before the first
    `### ` entry; `after` starts at the next `## ` heading.
    """
    start = text.index("\n## Shipped\n") + 1
    end = text.index("\n## ", start + 1) + 1
    body = text[start:end]
    parts = re.split(r"(?m)^(?=### )", body)
    return text[:start] + parts[0], parts[1:], text[end:]


def check_shipped(archive: bool) -> list[str]:
    path = DOCS / "ROADMAP.md"
    text = read(path)
    before, entries, after = split_shipped(text)
    if len(entries) <= KEEP_SHIPPED:
        return [f"OK   ROADMAP.md Shipped: {len(entries)} / {KEEP_SHIPPED} entries"]
    if not archive:
        return [
            f"WARN ROADMAP.md Shipped: {len(entries)} / {KEEP_SHIPPED} entries "
            "(run with --archive)"
        ]
    keep, move = entries[:KEEP_SHIPPED], entries[KEEP_SHIPPED:]
    moved = "".join(move)
    if not moved.endswith("\n\n"):
        moved = moved.rstrip("\n") + "\n\n"
    old = read(ARCHIVE)[len(ARCHIVE_HEAD) :] if ARCHIVE.exists() else ""
    write(ARCHIVE, ARCHIVE_HEAD + moved + old)
    write(path, before + "".join(keep) + after)
    return [f"OK   ROADMAP.md Shipped: archived {len(move)}, kept {len(keep)}"]


def decision_numbers() -> set[str]:
    found = set()
    sources = [DOCS / "ARCHITECTURE.md", DOCS / "history" / "architecture-decisions-before-2026-09.md"]
    for src in sources:
        for line in read(src).splitlines():
            if line.startswith("###"):
                found.update(DECISION_RE.findall(line))
    for f in (DOCS / "decisions").glob("[0-9][0-9][0-9]-*.md"):
        found.add(f.name[:3])
    return found


def check_digest() -> list[str]:
    digest = DOCS / "decisions-in-force.md"
    if not digest.exists():
        return ["WARN decisions-in-force.md: missing"]
    listed = set(re.findall(r"\*\*(\d{3})\*\*", read(digest)))
    missing = sorted(decision_numbers() - listed)
    if missing:
        shown = ", ".join(missing[:20]) + (" ..." if len(missing) > 20 else "")
        return [f"WARN decisions-in-force.md: {len(missing)} decision(s) missing: {shown}"]
    return [f"OK   decisions-in-force.md: all {len(listed)} decisions listed"]


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--archive", action="store_true", help="move old Shipped entries to docs/history/")
    ap.add_argument("--strict", action="store_true", help="exit 1 on any WARN")
    args = ap.parse_args()
    lines = check_budgets() + check_shipped(args.archive) + check_digest()
    print("\n".join(lines))
    warned = any(line.startswith("WARN") for line in lines)
    print("session-hygiene: " + ("WARN — condense the files above this session" if warned else "clean"))
    return 1 if warned and args.strict else 0


if __name__ == "__main__":
    sys.exit(main())
