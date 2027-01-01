# Decision 251 — a PDF Arena version-pin pull request after a release that might affect results is standing-authorized

Date: 2027-01-01 (2079th filing). **Operator ruling**, verbatim: *"Always ask the arena to re-measure the latest version of we have touched something that might affect results."*

## Decides

1. After a release whose changes might move arena results, the engineer opens the pull request that moves pdfcer's pin in the `pdf-arena` repository to the new release tag, **without asking first**. The release's own standing authorization (decision 121) is separate and unchanged.
2. **Anything else posted to the arena's repository still needs an explicit, current go-ahead**: a wording change, a comment to the maintainers beyond the pin request, an issue, a change to another file. (Example: the description change carried in pull request 235 was asked of the operator and approved before it was sent.)
3. The pull request body states what the build measures and what it does not. The benchmark-testing limits stay as decision 246 item 5 records; the body lists known unfixed defects rather than implying they are fixed.
4. "Might affect results" is the engineer's judgement at release time; a release touching only docs, CLI verbs with no render path, or tooling does not need a pin request. When unsure, send it.

## Record

- First use: pull request 235 "pdfcer: actualiza a la v0.210.0", sent 2027-01-01, open and unmerged at filing, pins `f84f849f1f65d1b97c5ee82114057b698f287c38` (tag `v0.210.0`).
- Whether the arena merges or re-measures is theirs; nothing on their site changes until they do.
