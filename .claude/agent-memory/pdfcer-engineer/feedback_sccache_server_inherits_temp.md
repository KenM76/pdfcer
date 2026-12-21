---
name: sccache-server-inherits-temp
description: the shared sccache server keeps the TEMP of whoever started it; deleting that worker's target-X/tmp breaks every later build, and a grep-filtered verify reads it as silent green
metadata:
  type: feedback
---
sccache runs ONE server for all worktrees, and it keeps the TEMP of the build that started it. A worker ran with TEMP=target-c/tmp, then deleted target-c; every later compile failed "Failed to create temp dir ... target-c\tmp". My verify grepped only `^(error|warning)`/`test result`, so it printed nothing and looked green.

**Why:** 2026-12-14, Pass 864.0 merge: clippy+test log showed only the DONE markers.
**How to apply:** after a worker deletes its target dir, run `sccache --stop-server` before verifying; verify logs must print the exit code and the count of `test result: ok` lines, never only a filtered grep. Related: [[verify-greps-errors-before-warnings]].
