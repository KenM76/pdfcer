# pdfcer-print-ready

The print-prep verbs, generic over a host session. Depends on the model and
session layers, never on `pdfcer-core`; `pdfcer-core`'s `EditSession`
implements the host traits and keeps one-line delegators.

Public surface:

- `print_ready::to_print_ready`, `PrintReadyHost`, `PrintReadyCopy`,
  `PrintReadyLoss`, `PrintReadyReport`, `PrintReadyError<E>`,
  `PrintReadyFault`, `check_print_permission`: a print-ready copy of a
  document (annotations and appearances burned in, print layers applied).
- `flatten_transparency::flatten_transparency`, `FlattenHost`,
  `FlattenFault`: transparency flattening through a caller-supplied
  `TransparencyFlattener`.
- `ink_manager::{alias_ink, spot_to_process}`, `InkHost`, `InkFault`: ink
  aliasing and spot-to-process conversion.

Untrusted input: cyclic page trees, oversized counts and truncated files give
an error or an empty result, never a panic (`tests/robustness.rs`).
