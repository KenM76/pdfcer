#!/usr/bin/env python3
"""check-session-write-path.py -- only the session kernel writes the command log.

`SessionCore` (crates/pdfcer-session) owns four fields that together ARE the
document's edit state: `state` (the overlay), `deleted`, `undo` and `redo`.
Every mutation must go through the kernel's command log (`apply::commit`,
`undo`, `redo`, the checkpoint and history-transfer routines) so that the
`SessionHost` hooks run in their pinned order. A feature crate or core that
writes one of those fields directly bypasses the hooks and the undo record.

What counts as a write, on a receiver that is `core`, `self.core`,
`core_mut()`, or a binding of either (`let c = host.core_mut();`, a parameter
typed `&mut SessionCore`):

* a mutating call: `.state.insert(..)`, `.undo.last_mut()`, `.redo.clear()`, ...
* assignment, compound assignment (`=`, `|=`, `+=`, ...) of the field, of an
  index into it (`.undo[0].kind = k`) or of something under that index;
* a `&mut` borrow of the field;
* destructuring or constructing `SessionCore { .. }`.

Source is normalised first (comments, strings and char literals blanked, all
whitespace runs collapsed) so a rustfmt chain split across lines is one
expression. Items gated by `#[cfg(test)]` are skipped by brace matching; code
after them is still scanned.

Scope:
* Kernel (allowed): everything under `crates/pdfcer-session/src/`.
* Not scanned: `tests/` directories and `*_tests.rs` files.
* EXCEPTIONS are the existing out-of-kernel writers, one per write site:
  (file, enclosing fn, normalised write text) -> count. A new site, a changed
  site or a higher count fails; a listed site that no longer exists must be
  deleted from the list, so a write cannot be swapped for another silently.

Usage:  python tools/check-session-write-path.py
Exit:   0 clean, 1 on any finding.
"""

from __future__ import annotations

import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
KERNEL = "crates/pdfcer-session/src/"
FIELDS = r"(?:state|deleted|undo|redo)"
MUTATORS = (
    r"insert|remove|clear|push|pop|extend|retain|drain|truncate|entry|get_mut|"
    r"iter_mut|values_mut|swap_remove|append|take|split_off|last_mut|first_mut|"
    r"resize|push_back|push_front|pop_back|pop_front|sort\w*|dedup\w*|replace|"
    r"as_mut|as_deref_mut|get_or_insert\w*|swap|reverse|rotate_\w+|fill|"
    r"remove_entry|pop_first|pop_last|first_entry|last_entry|extract_if|"
    r"split_at_mut|chunks_mut|iter_mut|splice|insert_\w+|set_len"
)
ASSIGN = r"(?:=(?![=>])|[-+*/%^|&]=|<<=|>>=)"
BASE_RECV = r"(?:\bcore\b|\bcore_mut\(\))"

# Fn-parameter and let bindings that alias the core.
PARAM_ALIAS = re.compile(r"\b(\w+)\s*:\s*&\s*mut\s+(?:[\w]+::)*SessionCore\b")
LET_ALIAS = re.compile(
    r"\blet\s+(?:mut\s+)?(\w+)\s*(?::[^=;]+)?=\s*&?\s*(?:mut\s+)?"
    r"(?:[\w.]*?\.)?(?:core_mut\(\)|core\b)\s*;"
)
# A pattern or literal, not a return type (`-> &SessionCore {`) or an impl header.
DESTRUCTURE = re.compile(r"(?<!->)(?<!->&)(?<!-> &)(?<!&mut )(?<!-> &mut )(?<!for )(?<!impl )(?<!struct )\bSessionCore\s*\{")


def blank(text: str) -> str:
    """Comments, strings and char literals replaced by spaces; newlines kept."""
    out: list[str] = []
    i, n = 0, len(text)

    def fill(a: int, b: int) -> None:
        out.append("".join(c if c == "\n" else " " for c in text[a:b]))

    while i < n:
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            fill(i, j)
            i = j
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            fill(i, j)
            i = j
        elif c == "r" and re.match(r'r#*"', text[i:i + 8]) and not (
            i and (text[i - 1].isalnum() or text[i - 1] == "_")
        ):
            hashes = len(re.match(r"r(#*)", text[i:]).group(1))
            end = text.find('"' + "#" * hashes, i + 2 + hashes)
            j = n if end < 0 else end + 1 + hashes
            fill(i, j)
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            fill(i, j + 1)
            i = j + 1
        elif c == "'":
            m = re.match(r"'(?:\\.[^']*|[^\\'])'", text[i:])
            if m:
                fill(i, i + m.end())
                i += m.end()
            else:
                out.append(c)
                i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def strip_cfg_test(text: str) -> str:
    """Blank every `#[cfg(test)]` item (attribute through the item's end)."""
    chars = list(text)
    for m in re.finditer(r"#\[cfg\(test\)\]", text):
        if chars[m.start()] == " ":
            continue  # nested inside an item already blanked
        i = m.end()
        n = len(text)
        while True:  # further attributes on the same item
            k = re.compile(r"\s*#\[").match(text, i)
            if not k:
                break
            depth, j = 1, k.end()
            while j < n and depth:
                depth += (text[j] == "[") - (text[j] == "]")
                j += 1
            i = j
        j = i
        while j < n and text[j] not in "{;":
            j += 1
        if j < n and text[j] == "{":
            depth = 0
            while j < n:
                depth += (text[j] == "{") - (text[j] == "}")
                j += 1
                if depth == 0:
                    break
        else:
            j += 1
        for p in range(m.start(), min(j, n)):
            if chars[p] != "\n":
                chars[p] = " "
    return "".join(chars)


def normalise(text: str) -> tuple[str, list[int]]:
    """Whitespace collapsed to single spaces, with the source line of every char;
    spaces next to `.`, `(`, `)` and `[` are dropped so a split chain is one."""
    clean = strip_cfg_test(blank(text))
    out: list[str] = []
    lines: list[int] = []
    line = 1
    for ch in clean:
        if ch.isspace():
            if ch == "\n":
                line += 1
            if out and out[-1] != " ":
                out.append(" ")
                lines.append(line)
            continue
        out.append(ch)
        lines.append(line)
    norm = "".join(out)
    squeezed: list[str] = []
    sq_lines: list[int] = []
    for i, ch in enumerate(norm):
        if ch == " ":
            prev = squeezed[-1] if squeezed else ""
            nxt = norm[i + 1] if i + 1 < len(norm) else ""
            if prev in ".([" or nxt in ".)]":
                continue
        squeezed.append(ch)
        sq_lines.append(lines[i])
    return "".join(squeezed), sq_lines


def write_regex(aliases: set[str]) -> re.Pattern[str]:
    recv = BASE_RECV
    if aliases:
        names = "|".join(sorted(re.escape(a) for a in aliases))
        recv = rf"(?:{BASE_RECV}|\b(?:{names})\b)"
    tail = (
        rf"(?:\.(?:{MUTATORS})\(|\s*{ASSIGN}"
        rf"|(?:\[[^\]]*\])+(?:\.\w+)*(?:\.(?:{MUTATORS})\(|\s*{ASSIGN}))"
    )
    return re.compile(
        rf"{recv}\.{FIELDS}{tail}"
        rf"|&\s*mut\s+(?:[\w.]*?\.)?{recv}\.{FIELDS}\b"
        rf"|&\s*mut\s+(?:[\w.]*?\.)?{recv}\s*\.{FIELDS}\b"
    )


def writes(text: str) -> list[tuple[int, str, str]]:
    """(line, enclosing fn, normalised matched text) for each write site."""
    norm, lines = normalise(text)
    aliases = {m.group(1) for m in PARAM_ALIAS.finditer(norm)}
    aliases |= {m.group(1) for m in LET_ALIAS.finditer(norm)}
    aliases -= {"self", "_"}
    hits = []
    for m in list(write_regex(aliases).finditer(norm)) + list(DESTRUCTURE.finditer(norm)):
        fns = re.findall(r"\bfn\s+(\w+)", norm[: m.start()])
        hits.append((lines[m.start()], fns[-1] if fns else "-", m.group(0).strip()))
    return sorted(set(hits))


def scan(root: Path) -> dict[str, list[tuple[int, str, str]]]:
    found: dict[str, list[tuple[int, str, str]]] = {}
    for path in sorted((root / "crates").glob("*/src/**/*.rs")):
        rel = path.relative_to(root).as_posix()
        if rel.startswith(KERNEL) or path.name.endswith("_tests.rs"):
            continue
        hits = writes(path.read_text(encoding="utf-8", errors="replace"))
        if hits:
            found[rel] = hits
    return found


# (file, enclosing fn, normalised write text) -> sites allowed (ratchet).
EXCEPTIONS: dict[tuple[str, str, str], int] = {
    ("crates/pdfcer-core/src/edit/history.rs", "coalesce_top", "&mut self.core.undo"): 1,
    ("crates/pdfcer-optimize/src/verbs/fold.rs", "finish", "core_mut().undo.last_mut("): 1,
    ("crates/pdfcer-preflight/src/verbs/conversion_txn.rs", "settle_claim", "&mut host.core_mut().undo"): 1,
}


def self_test() -> None:
    def n(src: str) -> int:
        return len(writes(src))

    assert n("core.state.insert(a, b);") == 1
    assert n("host.core_mut().undo.last_mut();") == 1
    assert n("f(&mut self.core.undo, 1);") == 1
    assert n("self.core.redo = v;") == 1
    # rustfmt chains split over lines
    assert n("self\n    .core_mut()\n    .undo\n    .last_mut();") == 1
    assert n("host.core_mut()\n.state\n.insert(a, b);") == 1
    assert n("f(&mut\n  host\n  .core_mut()\n  .undo);") == 1
    # index assignment
    assert n("core.undo[0].kind = k;") == 1
    assert n("self.core.undo[i] = e;") == 1
    assert n("core.state[&id].x += 1;") == 1
    # alias binding then a field write
    assert n("let c = host.core_mut();\nc.state.insert(a, b);") == 1
    assert n("let mut c = &mut self.core;\nc.redo.clear();") == 1
    assert n("fn f(c: &mut SessionCore) { c.deleted.insert(i); }") == 1
    # destructuring
    assert n("let SessionCore { state, .. } = host.core_mut();") == 1
    assert n("fn core(&self) -> &SessionCore { &self.core }") == 0
    assert n("fn core_mut(&mut self) -> &mut SessionCore { &mut self.core }") == 0
    # compound assignment
    assert n("core.undo |= x;") == 1
    assert n("self.core.session_serial += 1; core.redo += 1;") == 1
    # reads and look-alikes are fine
    assert n("core.state.get(&id).cloned()") == 0
    assert n("if core.undo.len() == 2 {}") == 0
    assert n("if core.undo == other {}") == 0
    assert n("let c = host.core();\nc.state.len();") == 0
    assert n("// core.state.insert(a, b)") == 0
    assert n('let s = "core.state.insert(a, b)";') == 0
    assert n("fn a(){}\n#[cfg(test)]\nmod t { core.state.clear(); }") == 0
    # only cfg(test) items are skipped; code after them is still scanned
    assert n("#[cfg(test)]\nmod t { fn x() { core.state.clear(); } }\nfn y() { core.state.clear(); }") == 1
    assert n("#[cfg(test)]\nfn x() { core.state.clear(); }\nfn y() { core.undo.push(e); }") == 1
    assert n("#[cfg(test)]\nuse a::b;\nfn y() { core.undo.push(e); }") == 1
    # the fn name and text identify a site
    assert writes("fn a() { core.undo.push(e); }")[0][1:] == ("a", "core.undo.push(")


def main() -> int:
    self_test()
    found = scan(ROOT)
    counts: Counter[tuple[str, str, str]] = Counter()
    where: dict[tuple[str, str, str], list[int]] = {}
    for rel, hits in found.items():
        for line, fn, text in hits:
            key = (rel, fn, text)
            counts[key] += 1
            where.setdefault(key, []).append(line)
    bad = []
    for key, count in sorted(counts.items()):
        allowed = EXCEPTIONS.get(key, 0)
        if count > allowed:
            rel, fn, text = key
            lines = ",".join(map(str, where[key]))
            bad.append(
                f"WRITE  {rel}:{lines} fn {fn}: `{text}` writes session state "
                f"outside the kernel (allowed {allowed}, found {count})"
            )
    for key, allowed in sorted(EXCEPTIONS.items()):
        if counts.get(key, 0) < allowed:
            bad.append(
                f"STALE  {key[0]} fn {key[1]}: `{key[2]}` no longer found "
                f"{allowed} time(s); lower or delete its EXCEPTIONS entry"
            )
    for line in bad:
        print(line)
    if bad:
        print(f"session-write-path: FAIL -- {len(bad)} finding(s); route the write through pdfcer-session")
        return 1
    total = sum(counts.values())
    print(f"session-write-path: clean -- {total} write(s) outside the kernel, all listed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
