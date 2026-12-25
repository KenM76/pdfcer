#!/usr/bin/env python3
"""public-api-dump.py -- flatten one crate's rustdoc JSON into sorted API lines.

Used by tools/public-api-snapshot.sh; run that, not this. Reads the JSON that
`cargo +nightly rustdoc -- -Z unstable-options --output-format json` writes and
prints one line per public item reachable from the crate root, as
`<public path> | <kind> | <signature>`, sorted, so two dumps diff cleanly.

Covered: modules, structs (public fields), enums (variants and their fields),
unions, traits (their items), functions and methods (full signature), consts,
statics, type aliases, `pub use` re-exports (an item from another crate is
recorded as `reexport <source path>`, its own crate's dump owns its shape),
inherent impl items and non-blanket trait impls (`impl Trait for Type`).
Not covered: private items, auto/blanket impls, doc text, attributes such as
`#[deprecated]` (recorded as a `deprecated` marker on the item).

The rustdoc JSON format is unstable. FORMAT_OK lists the format_version values
this script was written against; any other fails loudly rather than diffing
garbage. The first line of the dump is `# format_version N`.

Usage:  public-api-dump.py <crate.json>
"""

from __future__ import annotations

import json
import sys

FORMAT_OK = {61}


def ty(t) -> str:
    """Render a rustdoc JSON type compactly; unknown shapes fall back to JSON."""
    if t is None:
        return "()"
    if isinstance(t, str):
        return t
    (k, v), = t.items()
    if k == "primitive" or k == "generic":
        return v
    if k == "resolved_path":
        args = gen_args(v.get("args"))
        return v["path"] + args
    if k == "borrowed_ref":
        lt = (v["lifetime"] + " ") if v.get("lifetime") else ""
        return "&" + lt + ("mut " if v["is_mutable"] else "") + ty(v["type"])
    if k == "raw_pointer":
        return "*" + ("mut " if v["is_mutable"] else "const ") + ty(v["type"])
    if k == "tuple":
        return "(" + ", ".join(ty(x) for x in v) + ")"
    if k == "slice":
        return "[" + ty(v) + "]"
    if k == "array":
        return "[" + ty(v["type"]) + "; " + str(v["len"]) + "]"
    if k == "qualified_path":
        return f"<{ty(v['self_type'])} as {(v.get('trait') or {}).get('path', '?')}>::{v['name']}"
    if k == "impl_trait":
        return "impl " + " + ".join(bound(b) for b in v)
    if k == "dyn_trait":
        return "dyn " + " + ".join(bound({"trait_bound": {"trait": x["trait"], "modifier": "none"}}) for x in v["traits"])
    if k == "function_pointer":
        s = v["sig"]
        return "fn(" + ", ".join(ty(i[1]) for i in s["inputs"]) + ") -> " + ty(s["output"])
    return json.dumps(strip(t), sort_keys=True)


def strip(o):
    if isinstance(o, dict):
        return {k: strip(v) for k, v in o.items() if k != "id"}
    if isinstance(o, list):
        return [strip(v) for v in o]
    return o


def gen_args(a) -> str:
    if not a:
        return ""
    if "angle_bracketed" in a:
        parts = []
        for x in a["angle_bracketed"]["args"]:
            (k, v), = x.items()
            parts.append(ty(v) if k == "type" else (v if k == "lifetime" else json.dumps(strip(v), sort_keys=True)))
        for c in a["angle_bracketed"].get("constraints", []):
            parts.append(c["name"] + " = " + json.dumps(strip(c.get("binding")), sort_keys=True))
        return "<" + ", ".join(parts) + ">" if parts else ""
    return json.dumps(strip(a), sort_keys=True)


def bound(b) -> str:
    if "trait_bound" in b:
        t = b["trait_bound"]
        m = "" if t.get("modifier", "none") == "none" else "?"
        return m + t["trait"]["path"] + gen_args(t["trait"].get("args"))
    if "outlives" in b:
        return b["outlives"]
    return json.dumps(strip(b), sort_keys=True)


def generics(g) -> str:
    out = []
    for p in g.get("params", []):
        k = p["kind"]
        if "lifetime" in k:
            out.append(p["name"])
        elif "type" in k:
            if k["type"].get("is_synthetic"):
                continue
            bs = " + ".join(bound(b) for b in k["type"].get("bounds", []))
            out.append(p["name"] + (": " + bs if bs else ""))
        else:
            out.append(p["name"] + ": " + ty(k["const"]["type"]))
    s = "<" + ", ".join(out) + ">" if out else ""
    wh = []
    for w in g.get("where_predicates", []):
        if "bound_predicate" in w:
            b = w["bound_predicate"]
            wh.append(ty(b["type"]) + ": " + " + ".join(bound(x) for x in b["bounds"]))
        else:
            wh.append(json.dumps(strip(w), sort_keys=True))
    return s + (" where " + ", ".join(wh) if wh else "")


def fn_sig(f) -> str:
    h = f["header"]
    pre = "".join(w + " " for w, on in (("const", h["is_const"]), ("async", h["is_async"]), ("unsafe", h["is_unsafe"])) if on)
    ins = ", ".join(ty(t) for _, t in f["sig"]["inputs"])  # types only: a parameter rename is not an API change
    out = f["sig"]["output"]
    return f"{pre}fn{generics(f['generics'])}({ins})" + (f" -> {ty(out)}" if out is not None else "")


class Dump:
    def __init__(self, data):
        self.idx = data["index"]
        self.root = data["root"]
        self.lines: set[str] = set()
        self.impls: dict[int, list[int]] = {}
        for i in self.idx.values():
            if "impl" in i["inner"]:
                f = i["inner"]["impl"]["for"]
                if isinstance(f, dict) and "resolved_path" in f:
                    self.impls.setdefault(f["resolved_path"]["id"], []).append(i["id"])
        self.seen: set[tuple[int, str]] = set()

    def add(self, path, kind, sig, item=None):
        dep = " [deprecated]" if item is not None and item.get("deprecation") else ""
        self.lines.add(f"{path} | {kind} | {sig}{dep}")

    def public(self, item) -> bool:
        return item.get("visibility") in ("public", "default")

    def walk_module(self, mid, path):
        if (mid, path) in self.seen:
            return
        self.seen.add((mid, path))
        for cid in self.idx[str(mid)]["inner"]["module"]["items"]:
            self.visit(cid, path)

    def visit(self, iid, path):
        item = self.idx.get(str(iid))
        if item is None:
            return
        kind, body = next(iter(item["inner"].items()))
        name = item.get("name")
        if kind == "use":
            self.visit_use(body, path)
            return
        if not self.public(item) or kind == "impl":
            return
        here = f"{path}::{name}" if name else path
        self.emit(item, kind, body, here)

    def visit_use(self, u, path):
        tid = u.get("id")
        target = self.idx.get(str(tid)) if tid is not None else None
        alias = u["name"]
        if target is None:
            self.add(f"{path}::{alias}", "reexport", u["source"])
            return
        if u.get("is_glob"):
            if "module" in target["inner"]:
                self.walk_module(target["id"], path)
            elif "enum" in target["inner"]:
                for v in target["inner"]["enum"]["variants"]:
                    self.visit(v, f"{path}")
            return
        kind, body = next(iter(target["inner"].items()))
        self.emit(target, kind, body, f"{path}::{alias}", via_use=True)

    def emit(self, item, kind, body, here, via_use=False):
        if kind == "module":
            self.add(here, "mod", "")
            self.walk_module(item["id"], here)
        elif kind == "function":
            self.add(here, "fn", fn_sig(body), item)
        elif kind in ("struct", "union"):
            self.add(here, kind, generics(body["generics"]), item)
            self.fields(body, here)
            self.type_impls(item["id"], here)
        elif kind == "enum":
            self.add(here, "enum", generics(body["generics"]), item)
            for vid in body["variants"]:
                v = self.idx[str(vid)]
                vb = v["inner"]["variant"]
                self.add(f"{here}::{v['name']}", "variant", self.variant(vb), v)
                self.fields(vb["kind"] if "kind" in vb and isinstance(vb["kind"], dict) else {}, f"{here}::{v['name']}")
            self.type_impls(item["id"], here)
        elif kind == "trait":
            bs = " + ".join(bound(b) for b in body.get("bounds", []))
            self.add(here, "trait", generics(body["generics"]) + (": " + bs if bs else ""), item)
            for cid in body["items"]:
                c = self.idx[str(cid)]
                ck, cb = next(iter(c["inner"].items()))
                sig = fn_sig(cb) if ck == "function" else ck
                self.add(f"{here}::{c['name']}", f"trait-{ck}", sig, c)
            self.type_impls(item["id"], here)
        elif kind in ("constant", "static"):
            self.add(here, kind, ty(body.get("type") or body.get("const", {}).get("type")), item)
        elif kind == "type_alias":
            self.add(here, "type", generics(body["generics"]) + " = " + ty(body["type"]), item)
            self.type_impls(item["id"], here)
        elif kind in ("macro", "proc_macro"):
            self.add(here, kind, "", item)
        elif kind in ("variant", "struct_field", "assoc_type", "assoc_const", "extern_crate", "primitive", "trait_alias"):
            self.add(here, kind, "", item)
        else:
            self.add(here, kind, "?", item)

    def variant(self, vb) -> str:
        k = vb.get("kind")
        if isinstance(k, dict) and "tuple" in k:
            return "(" + ", ".join(self.field_ty(f) for f in k["tuple"]) + ")"
        if isinstance(k, dict) and "struct" in k:
            return "{" + ", ".join(self.idx[str(f)]["name"] + ": " + self.field_ty(f) for f in k["struct"]["fields"]) + "}"
        return ""

    def field_ty(self, fid) -> str:
        if fid is None:
            return "_"
        f = self.idx.get(str(fid))
        return ty(f["inner"]["struct_field"]) if f else "_"

    def fields(self, body, here):
        k = body.get("kind", body)
        if isinstance(k, dict) and "plain" in k:
            for fid in k["plain"]["fields"]:
                f = self.idx[str(fid)]
                if self.public(f):
                    self.add(f"{here}.{f['name']}", "field", ty(f["inner"]["struct_field"]), f)
        elif isinstance(k, dict) and "tuple" in k:
            for n, fid in enumerate(k["tuple"]):
                f = self.idx.get(str(fid)) if fid is not None else None
                if f and self.public(f):
                    self.add(f"{here}.{n}", "field", ty(f["inner"]["struct_field"]), f)

    def type_impls(self, tid, here):
        for iid in self.impls.get(tid, []):
            im = self.idx[str(iid)]
            b = im["inner"]["impl"]
            if b.get("is_synthetic") or b.get("blanket_impl"):
                continue
            if b.get("trait"):
                self.add(f"{here}", "impl", b["trait"]["path"] + gen_args(b["trait"].get("args")) + generics(b["generics"]))
                continue
            for cid in b["items"]:
                c = self.idx[str(cid)]
                if not self.public(c):
                    continue
                ck, cb = next(iter(c["inner"].items()))
                sig = fn_sig(cb) if ck == "function" else (ty(cb.get("type")) if ck == "assoc_const" else ck)
                self.add(f"{here}::{c['name']}", "method" if ck == "function" else ck, sig, c)


def main() -> int:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(sys.argv[1], encoding="utf-8") as fh:
        data = json.load(fh)
    fv = data["format_version"]
    if fv not in FORMAT_OK:
        sys.exit(f"public-api-dump: rustdoc JSON format_version {fv} not in {sorted(FORMAT_OK)}; "
                 "check the pinned nightly or extend FORMAT_OK after reviewing the schema")
    d = Dump(data)
    root = d.idx[str(d.root)]
    d.walk_module(d.root, root["name"])
    print(f"# format_version {fv}")
    for line in sorted(d.lines):
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main())
