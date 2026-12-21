---
name: one-target-dir-per-worktree
description: two worktrees sharing CARGO_TARGET_DIR clobber each other's workspace-crate artifacts; a verification run then compiles another tree's code
metadata:
  type: feedback
---

Never let two worktrees build into the same `CARGO_TARGET_DIR` at the same time, including my own verification run beside a worker.

**Why:** 2026-12-14, Pass 857.0 combined check. It failed twice with `AnnotEditError::ObjectCreationWouldExposeHiddenObjects not covered`, a variant that does not exist in the tree being checked. The 3D worker (858.0) was building in the same `target`. Cargo's `-C metadata` hash for path crates is stable across checkout locations, so both trees write the same artifact names and each build links the other's. A bare `cargo check` minutes later was clean, which made it look intermittent.

**How to apply:** one target dir per live tree (`target`, `target-b`, `target-v`…), deleted afterwards. A compile error naming code absent from the tree means a shared target dir, not a real defect. And a worker's green result is suspect if another tree built in its dir during its run.

**Also:** `D:\dev\rag\rust\` already held three files on exactly this (E0063 missing-field form). I set up the parallel workers without grepping it. Grep the rust RAG for "target dir" before choosing a build layout.
