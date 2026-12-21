---
name: read-ci-colour-after-push
description: After every push to main, read GitHub CI's result (gh run list -b main); local gates miss cargo-deny advisories and cross-crate clippy
metadata:
  type: feedback
---

After every push, check `gh run list -b main -L 3` on the next tick. Green local gates are not CI green.

**Why:** On 2026-12-14 main went red for four pushes in a row and nobody noticed:
- cargo-deny tripped on a newly published advisory, RUSTSEC-2026-0675 (ecdsa).
- Then clippy failed: dropping `#[non_exhaustive]` made a `_ =>` arm in the CLI unreachable, and clippy had only been re-run on core/annot.

CLAUDE.md rule 8 already says to read CI's colour from GitHub.

**How to apply:**
- After a push, check the run once it finishes.
- After dropping `#[non_exhaustive]` from an enum, grep every crate for matches on it and run workspace clippy.
- Include `cargo deny check advisories` in the pre-push gates.
