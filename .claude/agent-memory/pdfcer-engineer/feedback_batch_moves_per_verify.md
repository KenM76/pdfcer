---
name: batch-moves-per-verify
description: Ken 2026-12-14 — batch several crate-split moves per full verify cycle; cargo check between moves, one A/B + test sweep at the end
metadata:
  type: feedback
---

Batch several crate-split moves before the full recompile and verify, rather than one move per build cycle.

**Why:** Ken, 2026-12-14: "Can you do several before spending the time to recompile." Each move cost about an hour, mostly release builds, the A/B and tests. The size of the move hardly changed that time.

**How to apply:**
- Brief each worker with 3–5 independent moves, using a cheap `cargo check` between them.
- Run one before/after A/B covering every moved subcommand, and one test and gate sweep, at the end.
- Keep each move as its own commit, so a failure can still be bisected.
- On my side, merge several finished workers before one combined re-verify, and file them in one filing.
- This doesn't change [[keep-the-error-catching]]: every check still runs, only less often.
