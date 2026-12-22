# Workflow rollback (X179)

The X179 session-economy workflow changed only workflow files. The local tag
`workflow-pre-x179` (on `d4365117`) marks the state before it.

## Files the change touches

- `CLAUDE.md` (rule 17, *Read first*)
- `.claude/agents/pdfcer-engineer.md` (*Model routing*, *Replace a rule in place*)
- `.claude/agent-memory/pdfcer-engineer/` (memory entries)
- `docs/NEXT_SESSION.md` (slimmed to current state)
- `docs/ROADMAP.md` (old Shipped entries moved to `docs/history/`)
- New, read-only extras that may stay after a rollback:
  `docs/decisions-in-force.md`, `docs/history/next-session-through-2026-12-21.md`,
  `docs/history/roadmap-shipped-*.md`, `tools/check-session-hygiene.py`,
  this file.

## Restore

Run alone, as its own command:

```
git restore --source workflow-pre-x179 -- CLAUDE.md .claude/agents/pdfcer-engineer.md docs/NEXT_SESSION.md
```

This puts back the instructions and the old hand-off only. Source code and
roadmap, log and feature data written since are untouched. Do not restore
`docs/ROADMAP.md` from the tag: it would drop every filing made since. The
archived Shipped entries stay readable in `docs/history/`; to merge them
back, append that file's body under `## Shipped` instead.

Check that only workflow files changed:

```
git diff workflow-pre-x179 --stat -- CLAUDE.md .claude/agents docs/NEXT_SESSION.md docs/decisions-in-force.md docs/WORKFLOW-ROLLBACK.md tools/check-session-hygiene.py
```
