"""check-forwarders.py -- every `#[deprecated]` forwarder is scheduled for deletion.

When a verb moves off a god type onto a feature handle (decision 234 item 3),
its old name stays as a `#[deprecated]` forwarder. The type-size gate does not
count forwarders, so this gate is what stops them from becoming permanent.

Each `#[deprecated(...)]` on a `fn` in production code under `crates/*/src`
must carry (a deprecated type or variant is not a forwarder and is skipped):

* `since = "X.Y.Z"` -- the release it ships in: the workspace version or the
  next minor release, never later.
* a `note` ending `forwarder: gui` or `forwarder: engine`.

Schedule (decision 234 item 3a):

* `engine` (engine- or CLI-only feature): FAILS once the workspace version is
  two minor releases past `since`. Delete the forwarder.
* `gui` (a feature with a pdfcer-gui caller): deleted only when pdfcer-gui
  sends `open/reply_X166_migrated_<feature>.md`, never on a timer. Two minor
  releases past `since` this prints a PING line (the engine owes the GUI
  channel a reminder) and still passes.

Exit 0 clean, 1 on any finding.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ATTR_RE = re.compile(r"#\[deprecated\((.*?)\)\]", re.S)
SINCE_RE = re.compile(r'since\s*=\s*"(\d+)\.(\d+)\.(\d+)"')
FN_RE = re.compile(r"(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?fn\s")
KIND_RE = re.compile(r"forwarder:\s*(gui|engine)\s*\"")


def workspace_version() -> tuple[int, int]:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^\[workspace\.package\][^\[]*?^version\s*=\s*"(\d+)\.(\d+)\.\d+"', text, re.M | re.S)
    if not m:
        sys.exit("check-forwarders: no [workspace.package] version in Cargo.toml")
    return int(m.group(1)), int(m.group(2))


def production(text: str) -> str:
    i = text.find("#[cfg(test)]")
    return text if i < 0 else text[:i]


def main() -> int:
    major, minor = workspace_version()
    findings, pings, count = [], [], 0
    for path in sorted((ROOT / "crates").glob("*/src/**/*.rs")):
        text = production(path.read_text(encoding="utf-8", errors="replace"))
        rel = path.relative_to(ROOT).as_posix()
        for m in ATTR_RE.finditer(text):
            after = text[m.end() :].lstrip().splitlines()[0] if text[m.end() :].strip() else ""
            if not FN_RE.match(after):
                continue
            count += 1
            line = text.count("\n", 0, m.start()) + 1
            where = f"{rel}:{line}"
            since, kind = SINCE_RE.search(m.group(1)), KIND_RE.search(m.group(1))
            if not since or not kind:
                findings.append(f"{where}: needs since = \"X.Y.Z\" and a note ending `forwarder: gui|engine`")
                continue
            s_major, s_minor = int(since.group(1)), int(since.group(2))
            if (s_major, s_minor) > (major, minor + 1):
                findings.append(f"{where}: since {s_major}.{s_minor} is past the next release")
                continue
            due = s_major == major and minor >= s_minor + 2 or s_major < major
            if due and kind.group(1) == "engine":
                findings.append(f"{where}: engine forwarder since {s_major}.{s_minor} is two releases old -- delete it")
            elif due:
                pings.append(f"{where}: gui forwarder since {s_major}.{s_minor}, migration unconfirmed -- ping pdfcer-gui")
    for p in pings:
        print("PING ", p)
    for f in findings:
        print("FAIL ", f)
    verdict = "FAIL" if findings else "clean"
    print(f"forwarders: {verdict} -- {count} forwarder(s), {len(pings)} ping(s) owed, workspace {major}.{minor}")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
