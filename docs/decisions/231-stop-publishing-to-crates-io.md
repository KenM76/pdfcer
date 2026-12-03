# Decision 231 — pdfcer stops publishing to crates.io

Date: 2026-12-03 (1828th filing). Commit `0876c2c2`. Engineer-reported; git and
CI not checked by the filing role. Answers the open question in decision 230's
§12 note; withdraws two standing authorities.

## Ruling

Ken, 2026-12-03, verbatim: *"We can stop publishing entirely if that makes
sense. We won't be able to maintain these the way an entire crew can at
Artcraft. Long term we will probably start to rely on their versions of our
crates as bugs are found."*

Option (1) of decision 230's open question is chosen: no crate is published,
from any workspace member, at any release.

## What changed (`0876c2c2`)

- All 16 workspace crates that were `publish = true` are `publish = false`.
- CI's four `cargo package` steps and their `tools/check-ci-parity.py` map
  entries are removed.
- `docs/NEXT_SESSION.md` release recipe drops `cargo publish` (engineer-owned).
- Versions already on crates.io are left as they are. They are not yanked.

## Withdrawn

- The 2026-11-08 approval that the 14 engine crates carry `publish = true`
  (`Pass 690.1`, `X061` part 2, tag `v0.137.0`), and every later widening of
  that set (16 crates at `v0.161.0`, 17 at `v0.172.0`).
- The agent-may-publish authority recorded at `19df5115`. A release no longer
  includes a crates.io step, so there is nothing for it to authorise.

## Consequences

- A release is: green `tools/run-gates.sh`, tag, package, fresh-folder smoke,
  gh-release, OneDrive deploy, `verify-release.py`. Nothing else.
- Decision 230's 801.x crates, `pdfcer-session` first, need no separate
  `publish = false` handling; the workspace default now covers them.
- The registry copies are frozen at their last published version
  (0.193.0 for the 17-crate set, per the ROADMAP `v0.193.0` entry). Downstream consumers who
  want fixes take them from the other projects' versions of these crates, per
  Ken's long-term note, or from a git dependency on this repository.
- Decisions 196 and 197 and the `Pass 637.0` / `675.1` / `690.1` entries
  describe publish preconditions and publications that were true when written;
  they stay as written and are marked superseded here.

## Reversal

Publishing again needs a new decision and an explicit operator go-ahead.
Nothing in this one is irreversible: flipping `publish` back is a manifest edit.
