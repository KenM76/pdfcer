# pdfcer-session

The edit-session base of pdfcer: the labels the command log records
(`CommandKind` and the small enums its variants carry). The object overlay,
undo/redo/checkpoint and save move here as the split of `pdfcer-core` into
feature crates proceeds (decision 230). `pdfcer-core` re-exports everything
from its historical paths.

Part of [pdfcer](https://github.com/KenM76/pdfcer), an MIT-licensed PDF engine
and command-line tool. The version follows the pdfcer workspace and the API is
not yet stable (0.x).

No GUI or network dependency; builds for wasm32.

Licence: MIT.
