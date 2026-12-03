# Decision 232 — a dependency/licence gate, revert-proven bug-fix tests, advisory mutation runs

Date: 2026-12-03 (1834th filing). Commit `05136d8a`. Request `X163`
(FeatureRequests channel, operator-relayed). Engineer-reported; git and CI not
checked by the filing role.

## Decides

1. **Dependencies are gated in CI.** `deny.toml` carries the licence
   allow-list (identical to `about.toml`'s accepted list; GPL/AGPL never,
   LGPL/MPL only by a named exception), all CI targets and features, an
   explicit dated advisories ignore list (empty at filing), and bans on
   wildcard dependencies and unknown registries/git sources. CI job
   `dependency-gate` runs `cargo deny check licenses advisories bans sources`;
   `tools/check-ci-parity.py` registers it LOCAL, so `tools/run-gates.sh` runs
   it. An ignore entry needs a date and a reason and is re-justified at each
   bump of the crate concerned.
2. **A bug-fix test is revert-proven.** The engineer runs the test once with
   the fix reverted; it must fail; the commit message quotes
   `revert-proof: <test> — <assertion>`. Rule text: `.claude/agents/pdfcer-engineer.md`.
3. **Mutation testing is advisory.** `tools/mutants-on-diff.sh` runs
   `cargo-mutants --in-diff` on touched crates. It is not a gate.

## Closes

`RUSTSEC-2023-0071` ("Marvin"): `rsa 0.10.0` is the first release patched, and
`05136d8a` moves to it from `0.10.0-rc.18` and removes the ignore. Decision
137's "accepted for the signing path" is closed; the 137 entry is left as
written. The gate's first run also found six real advisories in the
operator-fetch TLS stack, fixed by dependency updates (see `ROADMAP.md`
`Pass 802.1`).

## Not in scope

The `pdfcer-gui` half of `X163` (its `run-all.sh` and hosted CI) belongs to
the `pdfcer-gui` engineer.
