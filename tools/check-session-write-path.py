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
# Deny by default: ANY method call on a protected field is a write unless the
# method is listed here as read-only.
READ_ONLY = frozenset(
    "len is_empty iter get first last contains contains_key keys values clone cloned "
    "to_vec to_owned range get_key_value first_key_value last_key_value binary_search "
    "binary_search_by binary_search_by_key windows chunks chunks_exact starts_with "
    "ends_with as_slice capacity eq ne cmp partial_cmp hash borrow as_ref iter_sorted "
    "rchunks split_first split_last concat join".split()
)
ASSIGN = r"(?:=(?![=>])|[-+*/%^|&]=|<<=|>>=)"
RECV_TOK = r"(?:\bcore\b(?!\s*\()|core_mut\(\))"
ASSIGN_RE = re.compile(rf"\s*{ASSIGN}")

# Fn-parameter and closure-parameter bindings that alias the core.
PARAM_ALIAS = re.compile(r"\b(\w+)\s*:\s*&\s*mut\s+(?:[\w]+::)*SessionCore\b")
# `let PATTERN = RHS;` and `if let PATTERN = RHS {`.
LET_ANY = re.compile(r"\blet\s+([^=;]+?)\s*=(?!=)\s*([^;{]*)")
# RHS that is itself a core: `core`, `&mut *self.core`, `h.session_mut().core_mut()?`.
ENDS_CORE = re.compile(
    r"&?\s*(?:mut\s+)?\*?\s*(?:[\w.()]*?\.)?(?:core_mut\(\)|core\b(?!\())"
    r"(?:\?|\.unwrap\(\)|\.expect\([^)]*\)|\.as_mut\(\)|\.borrow_mut\(\))*\s*"
)
# Untyped closure parameters of a call that hands out a core.
CLOSURE_ALIAS = (
    re.compile(r"\b\w*core\w*\(\s*(?:move\s*)?\|([^|]*)\|"),
    re.compile(r"core_mut\(\)\.\w+\(\s*(?:move\s*)?\|([^|]*)\|"),
)
PAT_SKIP = {"mut", "ref", "let", "_"}
MEM_CALL = re.compile(r"(?<![\w.])(?:(?:std::)?mem::)?(?:replace|swap|take)\(")
WHOLE_ASSIGN = re.compile(r"(?<![\w])(?:[\w]+\.)+core\s*" + ASSIGN)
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


def balanced(norm: str, i: int, open_: str, close: str) -> int:
    """Index just past the group opened at norm[i]."""
    depth = 0
    while i < len(norm):
        depth += (norm[i] == open_) - (norm[i] == close)
        i += 1
        if depth == 0:
            break
    return i


def tail_write(norm: str, pos: int) -> int:
    """After `recv.FIELD` at `pos`: end of the write expression; -1 if the tail
    is a read-only method call; -2 if it is a bare place (a write only under
    `&mut`). Walks index and field steps, then a method call (a write unless
    read-only) or an assignment operator."""
    while pos < len(norm):
        ch = norm[pos]
        if ch == "[":
            pos = balanced(norm, pos, "[", "]")
            continue
        m = re.compile(r"\.(\w+)").match(norm, pos)
        if m:
            after = m.end()
            turbofish = re.compile(r"::<[^()]*>").match(norm, after)
            if turbofish:
                after = turbofish.end()
            if after < len(norm) and norm[after] == "(":
                return after + 1 if m.group(1) not in READ_ONLY else -1
            pos = m.end()
            continue
        a = ASSIGN_RE.match(norm, pos)
        return a.end() if a else -2
    return -2


def aliases_of(norm: str) -> set[str]:
    names = {m.group(1) for m in PARAM_ALIAS.finditer(norm)}
    for rx in CLOSURE_ALIAS:
        for m in rx.finditer(norm):
            for part in m.group(1).split(","):
                names.add(part.split(":")[0].strip().lstrip("&").replace("mut ", "").strip())
    for m in LET_ANY.finditer(norm):
        pat, rhs = m.group(1), m.group(2)
        simple = re.fullmatch(r"(?:mut\s+)?(\w+)\s*(?::.*)?", pat)
        if simple:
            if ENDS_CORE.fullmatch(rhs.strip()):
                names.add(simple.group(1))
        elif re.search(r"core_mut\(\)", rhs) or any(
            ENDS_CORE.fullmatch(part.strip())
            for part in re.sub(r"^(?:Some|Ok)?\(|\)$", "", rhs.strip()).split(",")
        ):
            names |= {w for w in re.findall(r"\b[a-z_]\w*\b", pat) if w not in PAT_SKIP}
    return {n for n in names if re.fullmatch(r"\w+", n)} - {"self", "_", ""}


def writes(text: str) -> list[tuple[int, str, str]]:
    """(line, enclosing fn, normalised matched text) for each write site."""
    norm, lines = normalise(text)
    aliases = aliases_of(norm)
    recv = RECV_TOK
    if aliases:
        names = "|".join(sorted(re.escape(a) for a in aliases))
        recv = rf"(?:{RECV_TOK}|\b(?:{names})\b)"
    found: list[tuple[int, str]] = []  # (start, text)
    for m in re.finditer(rf"{recv}\.{FIELDS}\b", norm):
        end = tail_write(norm, m.end())
        start = m.start()
        borrow = re.search(r"&\s*mut\s+\*?\s*(?:[\w()]+\.)*$", norm[:start])
        if borrow:
            start = borrow.start()
        if end >= 0:
            found.append((start, norm[start:end]))
        elif end == -2 and borrow:
            found.append((start, norm[start: m.end()]))
    names_rx = rf"(?:{RECV_TOK}|\b(?:{'|'.join(sorted(re.escape(a) for a in aliases))})\b)" if aliases else RECV_TOK
    # whole-core replacement
    for m in WHOLE_ASSIGN.finditer(norm):
        if not re.search(r"\blet\s+(?:mut\s+)?$", norm[: m.start()]):
            found.append((m.start(), m.group(0).strip()))
    for m in re.finditer(rf"\*\s*(?:[\w.()]*?\.)?{names_rx}\s*{ASSIGN}", norm):
        found.append((m.start(), m.group(0).strip()))
    for m in MEM_CALL.finditer(norm):
        close = balanced(norm, m.end() - 1, "(", ")")
        arg = re.search(names_rx, norm[m.end(): close])
        if arg:
            found.append((m.start(), norm[m.start(): m.end() + arg.end()]))
    found += [(m.start(), m.group(0).strip()) for m in DESTRUCTURE.finditer(norm)]
    hits = set()
    for start, txt in found:
        fns = re.findall(r"\bfn\s+(\w+)", norm[:start])
        hits.add((lines[start], fns[-1] if fns else "-", txt.strip()))
    return sorted(hits)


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
    ("crates/pdfcer-core/src/edit/history.rs", "coalesce_top", "&mut session.core.undo"): 1,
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
    # deny-by-default mutators on any protected field
    for m in ("extend_from_slice(&v)", "retain_mut(f)", "as_mut_slice()", "clone_from(&o)",
              "range_mut(..)", "drain(..)", "sort_by_key(f)", "frobnicate()", "iter_mut()"):
        assert n(f"core.redo.{m};") == 1, m
        assert n(f"host.core_mut().state.{m};") == 1, m
    for m in ("len()", "is_empty()", "iter()", "get(&k)", "last()", "first()", "contains_key(&k)",
              "keys()", "values()", "clone()", "iter().map(f).count()"):
        assert n(f"let _ = core.undo.{m};") == 0, m
        assert n(f"let _ = self.core.state.{m};") == 0, m
    assert n("core.undo.last().unwrap().clone();") == 0
    assert n("core.undo::<T>.x;") == 0
    # whole-core replacement
    assert n("fn f(&mut self) { self.core = SessionCore::new(a); }") == 1
    assert n("*host.core_mut() = fresh;") == 1
    assert n("fn f(core: &mut SessionCore) { *core = fresh; }") == 1
    assert n("fn f(c: &mut SessionCore) { *c = fresh; }") == 1
    assert n("let old = std::mem::replace(&mut self.core, fresh);") == 1
    assert n("std::mem::swap(host.core_mut(), &mut other);") == 1
    assert n("let t = mem::take(core);") == 1
    assert n("fn f(c: &mut SessionCore) { mem::swap(c, &mut o); }") == 1
    assert n("let old = std::mem::replace(&mut self.other, fresh);") == 0
    assert n("let core = make(); let mut core = make();") == 0
    assert n("if self.core == other.core {}") == 0
    # aliases the plain binding rule would miss
    assert n("let c = host.session_mut().core_mut();\nc.undo.push(e);") == 1
    assert n("let c = &mut *self.core;\nc.redo.clear();") == 1
    assert n("let c: &mut SessionCore = host.core_mut();\nc.state.clear();") == 1
    assert n("let (c, n) = (host.core_mut(), 3);\nc.undo.push(e);") == 1
    assert n("if let Some(c) = host.core_mut() { c.undo.push(e); }") == 1
    assert n("if let Some(c) = self.session.core_mut() { c.redo.clear(); }") == 1
    assert n("host.with_core(|c| c.undo.push(e));") == 1
    assert n("host.with_core(move |c, x| { c.state.clear(); });") == 1
    assert n("host.core_mut().map(|c| c.redo.clear());") == 1
    assert n("let f = |c: &mut SessionCore| c.undo.push(e);") == 1
    assert n("let c = host.core();\nc.undo.len();") == 0
    assert n("let x = other.value();\nx.undo.push(e);") == 0
    assert n("let (t, d) = locate(core, id)?;\nd.state.insert(a, b);") == 0
    # nested index
    assert n("core.undo[v[0]].kind = k;") == 1
    assert n("core.undo[i].kind.push(x);") == 1
    assert n("core.state[&id].list[v[2]] += 1;") == 1
    assert n("core.undo[i].kind.len();") == 0
    # a bare `&mut` borrow is a write, a `&` borrow is not
    assert n("let r = &mut core.deleted;") == 1
    assert n("let r = &core.deleted;") == 0
    assert n("let r = &mut core.undo.len();") == 0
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
