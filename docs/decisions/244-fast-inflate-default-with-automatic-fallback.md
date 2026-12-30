# Decision 244 — FlateDecode uses the fast inflate backend by default and falls back automatically on any damaged stream

Date: 2026-12-30 (2058th filing). Pass `981.0` (IN FLIGHT, a worker is running). **Operator ruling**, answering
operator question `(cn)` (raised by the 2056th filing from `Pass 976.0`'s measurements). Nothing is built at filing
time.

## Ruling

Question `(cn)`: which inflate backend is the default, today's miniz_oxide or the faster `zlib-rs` (through
`flate2`)? Operator, verbatim: "Yes faster unpacking for undamaged files as default. Fall back automatically for
damaged files."

## Decides

1. **Default.** FlateDecode inflates with the `zlib-rs` backend (via `flate2`).
2. **Automatic fallback.** On any outcome other than a clean, complete stream, the fast result is DISCARDED and the
   current miniz_oxide path runs on the same input, so a damaged file behaves exactly as it does today (error text,
   partial-output byte counts, truncated-versus-corrupt classification, accepted-to-stream-end cases).
3. **The old backend stays selectable.**

## Why this answers the evidence

`Pass 976.0` measured `zlib-rs` 25 to 70% faster on Flate images (inflate is 125 to 540 ms per large-image page). A
replay over 2,561 damaged inputs differed from miniz on 2,219 (error text only), 22 (partial-output byte counts), 62
(truncated under miniz, corrupt under `zlib-rs`) and 11 (accepted by miniz to stream end, rejected by `zlib-rs`); 35
clean and 212 truncated were identical (35 + 212 + 2,219 + 22 + 62 + 11 = 2,561). The fallback removes every one of
those differences by construction, because the only inputs the fast path may answer are the ones both backends agree
on: a clean complete stream.

## Not decided

- Whether the fast path also needs to check its output against the miniz path on clean streams (the ruling reads as
  no; the Pass measures the clean-input agreement and reports it).
- The licence classification of the added dependency feature (`LEGAL.md` §6.1, `docs/PRIOR_ART.md`) is done in the
  Pass; weak copyleft would be flagged to the operator, not decided.
- wasm32 must keep building (the wasm check stays a gate).

## Amends

Nothing. Supersedes the `Pass 981.0` scope of the 2056th filing on one point only: the backend is the default, not an
opt-in feature off by default.
