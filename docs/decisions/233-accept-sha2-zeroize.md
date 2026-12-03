# Decision 233 — accept `sha2/zeroize`, as a consequence of `rsa 0.10.0`

Date: 2026-12-03 (1835th filing). Commit `17d24e92`. Engineer-reported; git and
CI not checked by the filing role. Extends decision 039 (extended to `sha2`) and
decision 138 (which added `oid`).

## Decides

1. **`sha2` may carry the `zeroize` feature in `pdfcer-core`'s tree.** `rsa
   0.10.0` (`05136d8a`, the `RUSTSEC-2023-0071` fix, decision 232) declares
   `sha2` with features `["oid", "zeroize"]`, not optional, so the feature
   cannot be switched off per dependency. The CI guard "decision 039
   (extended) — assert `sha2` carries no extra features" in
   `.github/workflows/ci.yml` now allows `oid` (138) and `zeroize` (233);
   **`alloc` stays denied** and still needs its own decision.
2. **What the feature does:** a wiping `Drop` on hasher state. No backend
   change, no new `unsafe` beyond the `zeroize` crate already in the tree (via
   `crypto-bigint` and `rsa`).

## Why not the alternative

Staying on `rsa 0.10.0-rc.18` avoids the feature and reopens `RUSTSEC-2023-0071`,
which decision 232 closed. A known advisory on the signing path outweighs a
hasher-state wipe.

## What this is NOT

**It is not a defence.** The earlier `ci.yml` note that `zeroize` on `sha2`
would be theatre while `FileKey` keeps keys in a plain `Vec<u8>` STILL HOLDS:
the secret material that matters is not wiped by this feature. **`FileKey`
zeroization stays an open item.**

## Also in `17d24e92` (no decision)

- `tools/check-bypass-paths.sh` sanctions `crates/pdfcer-session/src/save.rs`
  (`DirtySet` / `save_incremental` / `save_full`) alongside `edit.rs`: it is the
  save diff `EditSession` delegates to (decision 230). Red since `adc9b4e8`.
- `fuzz/Cargo.lock`: `rsa 0.10.0-rc.18` -> `0.10.0`, `crypto-bigint 0.7.5` ->
  `0.7.11`; the fuzz-target build had been red on the stale pin.
