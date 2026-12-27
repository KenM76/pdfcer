---
name: speed-mode-crating
description: Ken 2026-12-25 allows bigger, less-checked crate-move batches ("we can put things back"); per-move checks drop, merge-time gates stay
metadata:
  type: feedback
---
For moving code out of pdfcer-core, run bigger batches in parallel with fewer per-move checks: no per-feature A/B, no base-vs-base noise run, cargo check only as needed.

**Why:** Ken, 2026-12-25: "It's okay to do this even if it is less careful. We can put things back after all!"

**How to apply:** this covers code relocation only. Keep one A/B, the tests and the CI gates at merge, the public-repo push checks, and the GUI migration note before a merge that deprecates paths. Redaction correctness is never relaxed. This does not override [[keep-the-error-catching]], which is about gates that detect errors.
